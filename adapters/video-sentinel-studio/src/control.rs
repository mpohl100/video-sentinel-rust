use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_graphql::{Context, Error, ID, Object, Result, Schema, Subscription};
use futures::{Stream, stream};
use opencv::prelude::MatTraitConst;
use openh264::OpenH264API;
use openh264::encoder::{Encoder, EncoderConfig, FrameRate, Level, Profile};
use openh264::formats::{RgbSliceU8, YUVBuffer};
use tokio::sync::oneshot;
use uuid::Uuid;
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;

use crate::camera;
use crate::model::{
    CamSession, CameraDevice, CameraDiscoveryEvent, PreviewOutputMode, WebcamSession,
};
use crate::state::{RunningSession, StudioState};
use crate::whip::WhipSession;

pub type StudioSchema = Schema<QueryRoot, MutationRoot, SubscriptionRoot>;

pub fn create_schema(state: StudioState) -> StudioSchema {
    Schema::build(QueryRoot, MutationRoot, SubscriptionRoot)
        .data(state)
        .finish()
}

pub struct QueryRoot;
pub struct MutationRoot;
pub struct SubscriptionRoot;

#[Object]
impl QueryRoot {
    #[allow(clippy::unused_async)]
    async fn cameras(&self, ctx: &Context<'_>) -> Result<Vec<CameraDevice>> {
        studio_state(ctx)?.cameras().map_err(Error::new)
    }

    async fn webcam_sessions(&self, ctx: &Context<'_>) -> Result<Vec<WebcamSession>> {
        let state = studio_state(ctx)?;
        let sessions = state.inner.sessions.lock().await;
        let mut results = Vec::with_capacity(sessions.len());
        for (session_id, session) in sessions.iter() {
            results.push(WebcamSession {
                session_id: session_id.clone(),
                device_id: session.device_id.clone(),
                preview_output_mode: session.preview_output_mode,
                whep_url: session.whep_url.clone(),
                active: !session.task.is_finished(),
                last_error: session
                    .last_error
                    .lock()
                    .map_err(|_| Error::new("webcam-session error lock was poisoned"))?
                    .clone(),
            });
        }
        results.sort_by(|left, right| left.session_id.cmp(&right.session_id));
        Ok(results)
    }

    async fn preview_files(&self, ctx: &Context<'_>, session_id: ID) -> Result<Vec<String>> {
        let state = studio_state(ctx)?;
        let sessions = state.inner.sessions.lock().await;
        let session = sessions
            .get(session_id.as_str())
            .ok_or_else(|| Error::new("webcam session was not found"))?;
        let files = session
            .preview_files
            .lock()
            .map_err(|_| Error::new("preview-file registry lock was poisoned"))?;
        Ok(files
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect())
    }
}

#[Object]
impl MutationRoot {
    async fn connect_webcam(
        &self,
        ctx: &Context<'_>,
        device_id: ID,
        session_id: ID,
        session: CamSession,
        #[graphql(name = "whipUrl")] publish_endpoint: Option<String>,
        #[graphql(name = "whepUrl")] receive_endpoint: Option<String>,
    ) -> Result<WebcamSession> {
        let state = studio_state(ctx)?;
        validate_session(&session)?;

        if !state
            .cameras()
            .map_err(Error::new)?
            .iter()
            .any(|camera| camera.device_id == device_id.as_str())
        {
            return Err(Error::new("camera is not currently available"));
        }

        {
            let sessions = state.inner.sessions.lock().await;
            if sessions.contains_key(session_id.as_str()) {
                return Err(Error::new("webcam session already exists"));
            }
        }

        let mut whip = match session.preview_output_mode {
            PreviewOutputMode::WebRtc => {
                let url = publish_endpoint
                    .as_deref()
                    .ok_or_else(|| Error::new("whipUrl is required for WEB_RTC output"))?;
                let receive_url = receive_endpoint
                    .as_deref()
                    .ok_or_else(|| Error::new("whepUrl is required for WEB_RTC output"))?;
                let parsed_whep_url = reqwest::Url::parse(receive_url)
                    .map_err(|error| Error::new(format!("invalid WHEP URL: {error}")))?;
                if !matches!(parsed_whep_url.scheme(), "http" | "https") {
                    return Err(Error::new("WHEP URL must use http or https"));
                }
                let url = reqwest::Url::parse(url)
                    .map_err(|error| Error::new(format!("invalid WHIP URL: {error}")))?;
                if !matches!(url.scheme(), "http" | "https") {
                    return Err(Error::new("WHIP URL must use http or https"));
                }
                Some(
                    WhipSession::connect(
                        url,
                        session_id.as_str(),
                        &state.inner.ice_server_urls,
                        &state.inner.turn_username,
                        &state.inner.turn_credential,
                    )
                    .await
                    .map_err(Error::new)?,
                )
            }
            PreviewOutputMode::PngFile => {
                if publish_endpoint.is_some() || receive_endpoint.is_some() {
                    return Err(Error::new(
                        "whipUrl and whepUrl are only valid for WEB_RTC output",
                    ));
                }
                None
            }
        };

        let session_output_dir = if session.preview_output_mode == PreviewOutputMode::PngFile {
            let directory = state.inner.preview_dir.join(Uuid::new_v4().to_string());
            fs::create_dir_all(&directory).map_err(|error| {
                Error::new(format!("failed to create preview directory: {error}"))
            })?;
            Some(directory)
        } else {
            None
        };

        let stop = Arc::new(AtomicBool::new(false));
        let preview_files = Arc::new(Mutex::new(VecDeque::new()));
        let last_error = Arc::new(Mutex::new(None));
        let (ready_sender, ready_receiver) = oneshot::channel();
        let runtime = tokio::runtime::Handle::current();
        let device_id_string = device_id.to_string();
        let session_id_string = session_id.to_string();
        let platform = state.inner.platform;
        let session_config = session.clone();
        let output_dir = session_output_dir.clone();
        let worker_files = Arc::clone(&preview_files);
        let worker_stop = Arc::clone(&stop);
        let worker_error = Arc::clone(&last_error);
        let track = whip.as_ref().map(|publisher| Arc::clone(&publisher.track));
        let task = tokio::task::spawn_blocking(move || {
            let result = run_capture(
                &device_id_string,
                platform,
                &session_config,
                output_dir.as_deref(),
                worker_files.as_ref(),
                worker_stop.as_ref(),
                track.as_deref(),
                &runtime,
                ready_sender,
            );
            if let Err(error) = &result {
                eprintln!("webcam session {session_id_string} stopped: {error}");
                match worker_error.lock() {
                    Ok(mut last_error) => *last_error = Some(error.clone()),
                    Err(_) => eprintln!("webcam-session error lock was poisoned"),
                }
            }
            result
        });

        match ready_receiver.await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                if let Some(publisher) = whip.take()
                    && let Err(close_error) = publisher.close().await
                {
                    return Err(Error::new(format!("{error}; additionally, {close_error}")));
                }
                return Err(Error::new(error));
            }
            Err(_) => {
                if let Some(publisher) = whip.take()
                    && let Err(close_error) = publisher.close().await
                {
                    return Err(Error::new(format!(
                        "webcam capture worker stopped during startup; additionally, {close_error}"
                    )));
                }
                return Err(Error::new("webcam capture worker stopped during startup"));
            }
        }

        let session_info = WebcamSession {
            session_id: session_id.to_string(),
            device_id: device_id.to_string(),
            preview_output_mode: session.preview_output_mode,
            active: true,
            last_error: None,
            whep_url: receive_endpoint.clone(),
        };
        let mut sessions = state.inner.sessions.lock().await;
        if sessions.contains_key(session_id.as_str()) {
            stop.store(true, Ordering::Release);
            drop(sessions);
            let _ = task.await;
            if let Some(publisher) = whip {
                publisher.close().await.map_err(|error| {
                    Error::new(format!("webcam session already exists; {error}"))
                })?;
            }
            return Err(Error::new("webcam session already exists"));
        }
        sessions.insert(
            session_id.to_string(),
            RunningSession {
                device_id: device_id.to_string(),
                preview_output_mode: session.preview_output_mode,
                whep_url: receive_endpoint.clone(),
                stop,
                task,
                whip,
                preview_files,
                last_error,
            },
        );
        Ok(session_info)
    }

    async fn disconnect_webcam(&self, ctx: &Context<'_>, session_id: ID) -> Result<bool> {
        let state = studio_state(ctx)?;
        let session = state
            .inner
            .sessions
            .lock()
            .await
            .remove(session_id.as_str());
        let Some(session) = session else {
            return Ok(false);
        };
        session.stop.store(true, Ordering::Release);
        let worker_result = match session.task.await {
            Ok(result) => result,
            Err(error) => Err(format!("webcam capture worker failed: {error}")),
        };
        let publisher_result = match session.whip {
            Some(publisher) => publisher.close().await,
            None => Ok(()),
        };
        worker_result.map_err(Error::new)?;
        publisher_result.map_err(Error::new)?;
        Ok(true)
    }
}

#[Subscription]
impl SubscriptionRoot {
    #[allow(clippy::unused_async)]
    async fn camera_discovery(
        &self,
        ctx: &Context<'_>,
    ) -> Result<impl Stream<Item = Result<CameraDiscoveryEvent>>> {
        let state = studio_state(ctx)?;
        let devices = state
            .inner
            .devices
            .read()
            .map_err(|_| Error::new("camera registry lock was poisoned"))?;
        let receiver = state.subscribe_discovery();
        let initial_devices: Vec<_> = devices.values().cloned().collect();
        drop(devices);
        Ok(stream::unfold(
            (receiver, initial_devices.into_iter()),
            |(mut receiver, mut initial_devices)| async move {
                if let Some(device) = initial_devices.next() {
                    return Some((
                        Ok(CameraDiscoveryEvent {
                            change: crate::model::CameraChange::Added,
                            device,
                        }),
                        (receiver, initial_devices),
                    ));
                }
                match receiver.recv().await {
                    Ok(event) => Some((Ok(event), (receiver, initial_devices))),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(count)) => Some((
                        Err(Error::new(format!(
                            "camera discovery subscription lagged and missed {count} event(s)"
                        ))),
                        (receiver, initial_devices),
                    )),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => None,
                }
            },
        ))
    }
}

fn studio_state(ctx: &Context<'_>) -> Result<StudioState> {
    ctx.data::<StudioState>()
        .cloned()
        .map_err(|_| Error::new("Studio GraphQL state is unavailable"))
}

fn validate_session(session: &CamSession) -> Result<()> {
    let max_fps = match session.preview_output_mode {
        PreviewOutputMode::WebRtc => 30,
        PreviewOutputMode::PngFile => 60,
    };
    if !(1..=max_fps).contains(&session.num_preview_frames_per_second) {
        return Err(Error::new(
            "numPreviewFramesPerSecond exceeds the selected preview mode's limit",
        ));
    }
    let max_width = match session.preview_output_mode {
        PreviewOutputMode::WebRtc => 1280,
        PreviewOutputMode::PngFile => 4096,
    };
    if !(2..=max_width).contains(&session.preview_frame_width) {
        return Err(Error::new(format!(
            "previewFrameWidth must be between 2 and {max_width}"
        )));
    }
    if session.preview_output_mode == PreviewOutputMode::WebRtc
        && !session.preview_frame_width.is_multiple_of(2)
    {
        return Err(Error::new(
            "WEB_RTC previewFrameWidth must be an even number",
        ));
    }
    if session.preview_output_mode == PreviewOutputMode::PngFile
        && session.preview_num_retain_files == 0
    {
        return Err(Error::new(
            "PNG_FILE previewNumRetainFiles must be greater than zero",
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_capture(
    device_id: &str,
    platform: crate::model::Platform,
    session: &CamSession,
    output_dir: Option<&Path>,
    preview_files: &Mutex<VecDeque<PathBuf>>,
    stop: &AtomicBool,
    track: Option<&TrackLocalStaticSample>,
    runtime: &tokio::runtime::Handle,
    ready: oneshot::Sender<Result<(), String>>,
) -> Result<(), String> {
    let mut capture = match camera::open_camera(device_id, platform) {
        Ok(capture) => capture,
        Err(error) => {
            let _ = ready.send(Err(error.clone()));
            return Err(error);
        }
    };

    let mut encoder = if track.is_some() {
        let config = EncoderConfig::new()
            .profile(Profile::Baseline)
            .level(Level::Level_3_1)
            .max_frame_rate(FrameRate::from_hz(f32::from(
                session.num_preview_frames_per_second,
            )));
        match Encoder::with_api_config(OpenH264API::from_source(), config) {
            Ok(encoder) => Some(encoder),
            Err(error) => {
                let message = format!("failed to initialize H.264 encoder: {error}");
                let _ = ready.send(Err(message.clone()));
                return Err(message);
            }
        }
    } else {
        None
    };
    let mut ready = Some(ready);
    let frame_period =
        Duration::from_secs_f64(1.0 / f64::from(session.num_preview_frames_per_second));
    let mut next_index = 0_u64;
    while !stop.load(Ordering::Acquire) {
        let next_frame_time = Instant::now() + frame_period;
        let frame = match camera::read_preview_frame(
            &mut capture,
            session.preview_frame_width,
            session.preview_output_mode == PreviewOutputMode::WebRtc,
        ) {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                let error = format!("camera {device_id} stopped producing frames");
                if let Some(sender) = ready.take() {
                    let _ = sender.send(Err(error.clone()));
                }
                return Err(error);
            }
            Err(error) => {
                if let Some(sender) = ready.take() {
                    let _ = sender.send(Err(error.clone()));
                }
                return Err(error);
            }
        };
        if let Some(sender) = ready.take() {
            if track.is_some() && (frame.cols() > 1280 || frame.rows() > 720) {
                let error = format!(
                    "H.264 preview dimensions {}x{} exceed the negotiated baseline level limit 1280x720",
                    frame.cols(),
                    frame.rows()
                );
                let _ = sender.send(Err(error.clone()));
                return Err(error);
            }
            let _ = sender.send(Ok(()));
        }

        if let Some(directory) = output_dir {
            let path = directory.join(format!("{next_index:012}.png"));
            camera::write_png(&path, &frame)?;
            retain_preview_file(preview_files, path, session.preview_num_retain_files)?;
        }

        if let (Some(encoder), Some(track)) = (encoder.as_mut(), track) {
            let rgb = camera::rgb_bytes(&frame)?;
            let source = RgbSliceU8::new(
                &rgb,
                (
                    usize::try_from(frame.cols())
                        .map_err(|error| format!("invalid frame width: {error}"))?,
                    usize::try_from(frame.rows())
                        .map_err(|error| format!("invalid frame height: {error}"))?,
                ),
            );
            let yuv = YUVBuffer::from_rgb8_source(source);
            let h264_frame = encoder
                .encode(&yuv)
                .map_err(|error| format!("failed to encode H.264 preview: {error}"))?
                .to_vec();
            if !h264_frame.is_empty() {
                runtime
                    .block_on(WhipSession::write_sample(track, h264_frame, frame_period))
                    .map_err(|error| format!("failed to send webcam preview: {error}"))?;
            }
        }

        next_index = next_index.saturating_add(1);
        if let Some(remaining) = next_frame_time.checked_duration_since(Instant::now()) {
            std::thread::sleep(remaining);
        }
    }
    Ok(())
}

fn retain_preview_file(
    preview_files: &Mutex<VecDeque<PathBuf>>,
    path: PathBuf,
    max_files: usize,
) -> Result<(), String> {
    let mut retained = preview_files
        .lock()
        .map_err(|_| "preview-file registry lock was poisoned".to_owned())?;
    retained.push_back(path);
    while retained.len() > max_files {
        if let Some(oldest) = retained.pop_front() {
            fs::remove_file(&oldest).map_err(|error| {
                format!(
                    "failed to remove expired preview {}: {error}",
                    oldest.display()
                )
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;

    use super::{
        CamSession, PreviewOutputMode, create_schema, retain_preview_file, validate_session,
    };
    use crate::model::Platform;
    use crate::state::StudioState;

    #[test]
    fn public_schema_contains_the_camera_discovery_and_control_contract() {
        let schema = create_schema(StudioState::new(
            Platform::Auto,
            8,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
        ));
        let sdl = schema.sdl();
        let public_sdl = include_str!("../schema.graphql");
        for field in [
            "cameraDiscovery: CameraDiscoveryEvent!",
            "connectWebcam(",
            "disconnectWebcam(sessionId: ID!): Boolean!",
            "previewFiles(sessionId: ID!): [String!]!",
            "whepUrl: String",
            "whipUrl: String",
            "input CamSession {",
            "numPreviewFramesPerSecond: Int!",
            "previewFrameWidth: Int!",
            "previewOutputMode: PreviewOutputMode!",
            "previewNumRetainFiles: Int!",
            "WEB_RTC",
            "PNG_FILE",
        ] {
            assert!(sdl.contains(field), "runtime schema is missing {field}");
            assert!(
                public_sdl.contains(field),
                "schema.graphql is missing {field}"
            );
        }
    }

    #[test]
    fn rejects_invalid_preview_limits_and_accepts_png_without_web_rtc_constraints() {
        let valid_png = CamSession {
            num_preview_frames_per_second: 1,
            preview_frame_width: 321,
            preview_output_mode: PreviewOutputMode::PngFile,
            preview_num_retain_files: 1,
        };
        assert!(validate_session(&valid_png).is_ok());

        let invalid_png = CamSession {
            preview_num_retain_files: 0,
            ..valid_png.clone()
        };
        assert!(validate_session(&invalid_png).is_err());
        let invalid_rate = CamSession {
            num_preview_frames_per_second: 0,
            ..valid_png
        };
        assert!(validate_session(&invalid_rate).is_err());
        let invalid_webrtc = CamSession {
            num_preview_frames_per_second: 31,
            preview_frame_width: 321,
            preview_output_mode: PreviewOutputMode::WebRtc,
            preview_num_retain_files: 0,
        };
        assert!(validate_session(&invalid_webrtc).is_err());
    }

    #[test]
    fn rolling_preview_retention_deletes_the_oldest_file() {
        let directory = tempfile::tempdir().unwrap();
        let retained = Mutex::new(std::collections::VecDeque::new());
        let first = directory.path().join("first.png");
        let second = directory.path().join("second.png");
        let third = directory.path().join("third.png");
        fs::write(&first, []).unwrap();
        fs::write(&second, []).unwrap();
        fs::write(&third, []).unwrap();

        retain_preview_file(&retained, first.clone(), 2).unwrap();
        retain_preview_file(&retained, second.clone(), 2).unwrap();
        retain_preview_file(&retained, third.clone(), 2).unwrap();

        assert!(!first.exists());
        assert!(second.exists());
        assert!(third.exists());
        assert_eq!(retained.lock().unwrap().len(), 2);
    }
}
