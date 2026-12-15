use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::{Mutex as AsyncMutex, broadcast};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::llm::ConfiguredLlm;
use crate::model::{
    CameraChange, CameraDevice, CameraDiscoveryEvent, CaptureKind, CaptureSource,
    CaptureSourceDiscoveryEvent, CaptureSourceStatus, LlmConfigInput, LlmConfigStatus,
    LlmResponseEvent, NothingChangedEvent, PreviewArtifact, PreviewOutputMode, PromptEvent,
    SourceChange, StudioFrameEvent,
};
use crate::whip::WhipSession;

pub struct StudioState {
    pub(crate) inner: Arc<StudioStateInner>,
}

pub(crate) struct StudioStateInner {
    pub platform: crate::model::Platform,
    pub camera_index_limit: u32,
    pub preview_dir: PathBuf,
    pub ice_server_urls: Vec<String>,
    pub turn_username: String,
    pub turn_credential: String,
    pub auto_stream_enabled: bool,
    pub llm_config: Arc<RwLock<Option<Arc<ConfiguredLlm>>>>,
    pub sources: RwLock<BTreeMap<String, RegisteredSource>>,
    pub source_statuses: RwLock<Vec<CaptureSourceStatus>>,
    pub sessions: AsyncMutex<HashMap<String, RunningSession>>,
    pub discovery_events: broadcast::Sender<CaptureSourceDiscoveryEvent>,
    pub camera_discovery_events: broadcast::Sender<CameraDiscoveryEvent>,
    pub frame_events: broadcast::Sender<StudioFrameEvent>,
    pub prompt_events: broadcast::Sender<PromptEvent>,
    pub llm_response_events: broadcast::Sender<LlmResponseEvent>,
    pub nothing_changed_events: broadcast::Sender<NothingChangedEvent>,
}

#[derive(Clone, Debug)]
pub(crate) struct RegisteredSource {
    pub source: CaptureSource,
    pub provider_id: String,
}

pub(crate) struct RunningSession {
    pub source: CaptureSource,
    pub provider_id: String,
    pub preview_output_mode: PreviewOutputMode,
    pub whep_url: Option<String>,
    pub stop: Arc<AtomicBool>,
    pub task: JoinHandle<Result<(), String>>,
    pub whip: Option<WhipSession>,
    pub preview_artifacts: Arc<Mutex<VecDeque<PreviewArtifact>>>,
    pub last_error: Arc<Mutex<Option<String>>>,
    pub cleanup_preview_dir: Option<PathBuf>,
}

#[derive(Clone)]
struct SourceCandidate {
    key: String,
    provider_id: String,
    kind: CaptureKind,
    label: String,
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
        platform: crate::model::Platform,
        camera_index_limit: u32,
        preview_dir: PathBuf,
        ice_server_urls: Vec<String>,
        turn_username: String,
        turn_credential: String,
        auto_stream_enabled: bool,
    ) -> Self {
        let (discovery_events, _) = broadcast::channel(64);
        let (camera_discovery_events, _) = broadcast::channel(32);
        let (frame_events, _) = broadcast::channel(256);
        let (prompt_events, _) = broadcast::channel(128);
        let (llm_response_events, _) = broadcast::channel(128);
        let (nothing_changed_events, _) = broadcast::channel(128);
        Self {
            inner: Arc::new(StudioStateInner {
                platform,
                camera_index_limit,
                preview_dir,
                ice_server_urls,
                turn_username,
                turn_credential,
                auto_stream_enabled,
                llm_config: Arc::new(RwLock::new(None)),
                sources: RwLock::new(BTreeMap::new()),
                source_statuses: RwLock::new(vec![
                    CaptureSourceStatus {
                        kind: CaptureKind::Webcam,
                        supported: true,
                        error: None,
                    },
                    CaptureSourceStatus {
                        kind: CaptureKind::App,
                        supported: false,
                        error: Some("app-window discovery has not run yet".to_owned()),
                    },
                    CaptureSourceStatus {
                        kind: CaptureKind::Desktop,
                        supported: false,
                        error: Some("display discovery has not run yet".to_owned()),
                    },
                ]),
                sessions: AsyncMutex::new(HashMap::new()),
                discovery_events,
                camera_discovery_events,
                frame_events,
                prompt_events,
                llm_response_events,
                nothing_changed_events,
            }),
        }
    }

    pub async fn configure_llm(
        &self,
        config: Option<LlmConfigInput>,
    ) -> Result<LlmConfigStatus, String> {
        let configured = match config {
            Some(config) => Some(Arc::new(ConfiguredLlm::new(config).await?)),
            None => None,
        };
        let status = configured.as_ref().map_or(
            LlmConfigStatus {
                configured: false,
                provider: None,
                model: None,
            },
            |config| config.status(),
        );
        let mut current = self
            .inner
            .llm_config
            .write()
            .map_err(|_| "LLM configuration lock was poisoned".to_owned())?;
        *current = configured;
        Ok(status)
    }

    pub fn llm_config_status(&self) -> Result<LlmConfigStatus, String> {
        let current = self
            .inner
            .llm_config
            .read()
            .map_err(|_| "LLM configuration lock was poisoned".to_owned())?;
        Ok(current.as_ref().map_or(
            LlmConfigStatus {
                configured: false,
                provider: None,
                model: None,
            },
            |config| config.status(),
        ))
    }

    pub fn subscribe_discovery(&self) -> broadcast::Receiver<CaptureSourceDiscoveryEvent> {
        self.inner.discovery_events.subscribe()
    }

    pub fn subscribe_camera_discovery(&self) -> broadcast::Receiver<CameraDiscoveryEvent> {
        self.inner.camera_discovery_events.subscribe()
    }

    pub fn subscribe_frame_events(&self) -> broadcast::Receiver<StudioFrameEvent> {
        self.inner.frame_events.subscribe()
    }

    pub fn subscribe_prompt_events(&self) -> broadcast::Receiver<PromptEvent> {
        self.inner.prompt_events.subscribe()
    }

    pub fn subscribe_llm_response_events(&self) -> broadcast::Receiver<LlmResponseEvent> {
        self.inner.llm_response_events.subscribe()
    }

    pub fn subscribe_nothing_changed_events(&self) -> broadcast::Receiver<NothingChangedEvent> {
        self.inner.nothing_changed_events.subscribe()
    }

    pub fn publish_prompt_event(&self, event: PromptEvent) -> usize {
        self.inner.prompt_events.send(event).unwrap_or_default()
    }

    pub fn capture_sources(&self) -> Result<Vec<CaptureSource>, String> {
        let sources = self
            .inner
            .sources
            .read()
            .map_err(|_| "capture-source registry lock was poisoned".to_owned())?;
        Ok(sources
            .values()
            .map(|registered| registered.source.clone())
            .collect())
    }

    pub fn source_statuses(&self) -> Result<Vec<CaptureSourceStatus>, String> {
        let statuses = self
            .inner
            .source_statuses
            .read()
            .map_err(|_| "capture-source status lock was poisoned".to_owned())?;
        Ok(statuses.clone())
    }

    pub fn source_by_uuid(&self, uuid: &str) -> Result<Option<RegisteredSource>, String> {
        let sources = self
            .inner
            .sources
            .read()
            .map_err(|_| "capture-source registry lock was poisoned".to_owned())?;
        Ok(sources.get(uuid).cloned())
    }

    pub fn source_by_provider_id(
        &self,
        kind: CaptureKind,
        provider_id: &str,
    ) -> Result<Option<RegisteredSource>, String> {
        let sources = self
            .inner
            .sources
            .read()
            .map_err(|_| "capture-source registry lock was poisoned".to_owned())?;
        Ok(sources
            .values()
            .find(|registered| {
                registered.source.kind == kind && registered.provider_id == provider_id
            })
            .cloned())
    }

    pub fn cameras(&self) -> Result<Vec<CameraDevice>, String> {
        let sources = self
            .inner
            .sources
            .read()
            .map_err(|_| "capture-source registry lock was poisoned".to_owned())?;
        Ok(sources
            .values()
            .filter(|registered| registered.source.kind == CaptureKind::Webcam)
            .map(|registered| CameraDevice {
                device_id: registered.provider_id.clone(),
                name: registered.source.label.clone(),
            })
            .collect())
    }
}

pub fn start_capture_source_discovery(state: StudioState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut previous = BTreeMap::<String, RegisteredSource>::new();
        let mut uuid_by_key = HashMap::<String, String>::new();
        let mut reported_no_camera = false;
        loop {
            let platform = state.inner.platform;
            let camera_index_limit = state.inner.camera_index_limit;
            let scan = match tokio::task::spawn_blocking(move || {
                let cameras = crate::camera::discover_cameras(platform, camera_index_limit);
                let screens = crate::screen_capture::discover_screen_sources();
                (cameras, screens)
            })
            .await
            {
                Ok(scan) => scan,
                Err(error) => {
                    eprintln!("capture-source discovery worker failed: {error}");
                    return;
                }
            };
            let (cameras, screens) = scan;

            if cameras.is_empty() && !reported_no_camera {
                eprintln!(
                    "no webcam detected through OpenCV backend {}; verify backend support and camera permissions",
                    state.inner.platform.label()
                );
                reported_no_camera = true;
            } else if !cameras.is_empty() {
                reported_no_camera = false;
            }

            let mut candidates: Vec<SourceCandidate> = cameras
                .into_iter()
                .map(|device| SourceCandidate {
                    key: device.device_id.clone(),
                    provider_id: device.device_id,
                    kind: CaptureKind::Webcam,
                    label: device.name,
                })
                .collect();
            candidates.extend(screens.sources.into_iter().map(|screen| SourceCandidate {
                key: screen.key,
                provider_id: screen.provider_id,
                kind: screen.kind,
                label: screen.label,
            }));

            let unsupported_kinds: Vec<_> = screens
                .statuses
                .iter()
                .filter(|status| !status.supported)
                .map(|status| status.kind)
                .collect();
            for registered in previous.values() {
                if unsupported_kinds.contains(&registered.source.kind) {
                    candidates.push(SourceCandidate {
                        key: registered.provider_id.clone(),
                        provider_id: registered.provider_id.clone(),
                        kind: registered.source.kind,
                        label: registered.source.label.clone(),
                    });
                }
            }

            let mut discovered = BTreeMap::new();
            let mut active_keys = HashSet::new();
            for candidate in candidates {
                active_keys.insert(candidate.key.clone());
                let uuid = uuid_by_key
                    .entry(candidate.key)
                    .or_insert_with(|| Uuid::new_v4().to_string())
                    .clone();
                let source = CaptureSource {
                    uuid: uuid.clone().into(),
                    kind: candidate.kind,
                    label: candidate.label,
                };
                discovered.insert(
                    uuid,
                    RegisteredSource {
                        source,
                        provider_id: candidate.provider_id,
                    },
                );
            }
            uuid_by_key.retain(|key, _| active_keys.contains(key));

            let mut statuses = vec![CaptureSourceStatus {
                kind: CaptureKind::Webcam,
                supported: true,
                error: None,
            }];
            statuses.extend(screens.statuses);

            let mut events = Vec::new();
            for (uuid, registered) in &discovered {
                match previous.get(uuid) {
                    None => events.push(CaptureSourceDiscoveryEvent {
                        change: SourceChange::Added,
                        source: registered.source.clone(),
                    }),
                    Some(old) if old.source.label != registered.source.label => {
                        events.push(CaptureSourceDiscoveryEvent {
                            change: SourceChange::Updated,
                            source: registered.source.clone(),
                        });
                    }
                    Some(_) => {}
                }
            }
            for (uuid, registered) in &previous {
                if !discovered.contains_key(uuid) {
                    events.push(CaptureSourceDiscoveryEvent {
                        change: SourceChange::Removed,
                        source: registered.source.clone(),
                    });
                }
            }

            if let Ok(mut sources) = state.inner.sources.write() {
                *sources = discovered.clone();
            } else {
                eprintln!("capture-source registry lock was poisoned; discovery stopped");
                return;
            }
            if let Ok(mut current) = state.inner.source_statuses.write() {
                *current = statuses;
            } else {
                eprintln!("capture-source status lock was poisoned; discovery stopped");
                return;
            }

            for event in events {
                if let CaptureKind::Webcam = event.source.kind {
                    let camera_event = match event.change {
                        SourceChange::Added => Some(CameraDiscoveryEvent {
                            change: CameraChange::Added,
                            device: CameraDevice {
                                device_id: discovered
                                    .get(event.source.uuid.as_str())
                                    .map_or_else(String::new, |source| source.provider_id.clone()),
                                name: event.source.label.clone(),
                            },
                        }),
                        SourceChange::Updated => None,
                        SourceChange::Removed => {
                            previous.get(event.source.uuid.as_str()).map(|source| {
                                CameraDiscoveryEvent {
                                    change: CameraChange::Removed,
                                    device: CameraDevice {
                                        device_id: source.provider_id.clone(),
                                        name: source.source.label.clone(),
                                    },
                                }
                            })
                        }
                    };
                    if let Some(camera_event) = camera_event {
                        let _ = state.inner.camera_discovery_events.send(camera_event);
                    }
                }
                let _ = state.inner.discovery_events.send(event);
            }
            previous = discovered;
            tokio::time::sleep(Duration::from_secs(3)).await;
        }
    })
}
