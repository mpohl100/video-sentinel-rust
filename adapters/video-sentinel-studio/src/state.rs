use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::{Mutex as AsyncMutex, broadcast};
use tokio::task::JoinHandle;

use crate::model::{CameraDevice, CameraDiscoveryEvent, Platform, PreviewOutputMode};
use crate::whip::WhipSession;

pub struct StudioState {
    pub(crate) inner: Arc<StudioStateInner>,
}

pub(crate) struct StudioStateInner {
    pub platform: Platform,
    pub camera_index_limit: u32,
    pub preview_dir: PathBuf,
    pub ice_server_urls: Vec<String>,
    pub turn_username: String,
    pub turn_credential: String,
    pub devices: RwLock<BTreeMap<String, CameraDevice>>,
    pub sessions: AsyncMutex<HashMap<String, RunningSession>>,
    pub discovery_events: broadcast::Sender<CameraDiscoveryEvent>,
}

pub(crate) struct RunningSession {
    pub device_id: String,
    pub preview_output_mode: PreviewOutputMode,
    pub whep_url: Option<String>,
    pub stop: Arc<AtomicBool>,
    pub task: JoinHandle<Result<(), String>>,
    pub whip: Option<WhipSession>,
    pub preview_files: Arc<Mutex<VecDeque<PathBuf>>>,
    pub last_error: Arc<Mutex<Option<String>>>,
}

impl Clone for StudioState {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl StudioState {
    #[must_use]
    pub fn new(
        platform: Platform,
        camera_index_limit: u32,
        preview_dir: PathBuf,
        ice_server_urls: Vec<String>,
        turn_username: String,
        turn_credential: String,
    ) -> Self {
        let (discovery_events, _) = broadcast::channel(32);
        Self {
            inner: Arc::new(StudioStateInner {
                platform,
                camera_index_limit,
                preview_dir,
                ice_server_urls,
                turn_username,
                turn_credential,
                devices: RwLock::new(BTreeMap::new()),
                sessions: AsyncMutex::new(HashMap::new()),
                discovery_events,
            }),
        }
    }

    pub fn subscribe_discovery(&self) -> broadcast::Receiver<CameraDiscoveryEvent> {
        self.inner.discovery_events.subscribe()
    }

    pub fn cameras(&self) -> Result<Vec<CameraDevice>, String> {
        let devices = self
            .inner
            .devices
            .read()
            .map_err(|_| "camera registry lock was poisoned".to_owned())?;
        Ok(devices.values().cloned().collect())
    }
}

pub fn start_camera_discovery(state: StudioState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut previous = BTreeMap::<String, CameraDevice>::new();
        let mut reported_empty = false;
        loop {
            let platform = state.inner.platform;
            let camera_index_limit = state.inner.camera_index_limit;
            let cameras = match tokio::task::spawn_blocking(move || {
                crate::camera::discover_cameras(platform, camera_index_limit)
            })
            .await
            {
                Ok(cameras) => cameras,
                Err(error) => {
                    eprintln!("camera discovery worker failed: {error}");
                    return;
                }
            };
            let discovered: BTreeMap<String, CameraDevice> = cameras
                .into_iter()
                .map(|device| (device.device_id.clone(), device))
                .collect();
            if discovered.is_empty() && !reported_empty {
                eprintln!(
                    "no webcam detected through OpenCV backend {}; verify backend support and camera permissions",
                    state.inner.platform.label()
                );
                reported_empty = true;
            } else if !discovered.is_empty() {
                reported_empty = false;
            }

            if let Ok(mut devices) = state.inner.devices.write() {
                let mut events = Vec::new();
                for (device_id, device) in &discovered {
                    if !previous.contains_key(device_id) {
                        events.push(CameraDiscoveryEvent {
                            change: crate::model::CameraChange::Added,
                            device: device.clone(),
                        });
                    }
                }
                for (device_id, device) in &previous {
                    if !discovered.contains_key(device_id) {
                        events.push(CameraDiscoveryEvent {
                            change: crate::model::CameraChange::Removed,
                            device: device.clone(),
                        });
                    }
                }
                *devices = discovered.clone();
                for event in events {
                    if state.inner.discovery_events.send(event).is_err() {
                        // No event consumer is connected yet; the query remains current.
                    }
                }
            } else {
                eprintln!("camera registry lock was poisoned; discovery stopped");
                return;
            }
            previous = discovered;
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
}
