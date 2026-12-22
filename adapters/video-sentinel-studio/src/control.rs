use std::collections::VecDeque;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use async_graphql::{Context, Error, ID, Object, Result, Schema, Subscription};
use futures::{Stream, stream};
use opencv::prelude::MatTraitConst;
use openh264::OpenH264API;
use openh264::encoder::{Encoder, EncoderConfig, FrameRate, Level, Profile};
use openh264::formats::{RgbSliceU8, YUVBuffer};
use tokio::sync::{broadcast, oneshot};
use tokio::task::JoinHandle;
use uuid::Uuid;
use vs_imaging::mosaics::Results;
use vs_imaging::slices::{Color, WrappedRgbImage};
use vs_service::service::{
    BasicParamsInput, CreateEyeSessionResult, EyeParamsInput, GetRectanglesResult, Service,
    TileParamsInput, TraceParamsInput,
};
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;

use crate::camera;
use crate::llm::ConfiguredLlm;
use crate::model::{
    CamSession, CameraDevice, CameraDiscoveryEvent, CaptureKind, CaptureSession, CaptureSource,
    CaptureSourceDiscoveryEvent, CaptureSourceStatus, LlmConfigInput, LlmConfigStatus,
    LlmResponseEvent, NothingChangedEvent, PreviewArtifact, PreviewOutputMode, PromptEvent,
    PromptEventInput, StudioFrameEvent, WebcamPreviewSettings, WebcamSession,
};
use crate::state::{RegisteredSource, RunningSession, StudioState};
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
    async fn auto_stream_enabled(&self, ctx: &Context<'_>) -> Result<bool> {
        Ok(studio_state(ctx)?.inner.auto_stream_enabled)
    }

    #[allow(clippy::unused_async)]
    async fn llm_config(&self, ctx: &Context<'_>) -> Result<LlmConfigStatus> {
        studio_state(ctx)?.llm_config_status().map_err(Error::new)
    }

    #[allow(clippy::unused_async)]
    async fn cameras(&self, ctx: &Context<'_>) -> Result<Vec<CameraDevice>> {
        studio_state(ctx)?.cameras().map_err(Error::new)
    }

    #[allow(clippy::unused_async)]
    async fn capture_sources(&self, ctx: &Context<'_>) -> Result<Vec<CaptureSource>> {
        studio_state(ctx)?.capture_sources().map_err(Error::new)
    }

    #[allow(clippy::unused_async)]
    async fn capture_source_statuses(&self, ctx: &Context<'_>) -> Result<Vec<CaptureSourceStatus>> {
        studio_state(ctx)?.source_statuses().map_err(Error::new)
    }

    async fn webcam_sessions(&self, ctx: &Context<'_>) -> Result<Vec<WebcamSession>> {
        let state = studio_state(ctx)?;
        let sessions = state.inner.sessions.lock().await;
        let mut results = Vec::with_capacity(sessions.len());
        for (session_id, session) in sessions.iter() {
            if session.source.kind != CaptureKind::Webcam {
                continue;
            }
            results.push(WebcamSession {
                session_id: session_id.clone(),
                device_id: session.provider_id.clone(),
                source_uuid: session.source.uuid.clone(),
                kind: session.source.kind,
                label: session.source.label.clone(),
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

    async fn capture_sessions(&self, ctx: &Context<'_>) -> Result<Vec<CaptureSession>> {
        let state = studio_state(ctx)?;
        let sessions = state.inner.sessions.lock().await;
        let mut results = Vec::with_capacity(sessions.len());
        for (session_id, session) in sessions.iter() {
            results.push(CaptureSession {
                session_id: session_id.clone(),
                source_uuid: session.source.uuid.clone(),
                kind: session.source.kind,
                label: session.source.label.clone(),
                preview_output_mode: session.preview_output_mode,
                whep_url: session.whep_url.clone(),
                active: !session.task.is_finished(),
                last_error: session
                    .last_error
                    .lock()
                    .map_err(|_| Error::new("capture-session error lock was poisoned"))?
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
        let artifacts = session
            .preview_artifacts
            .lock()
            .map_err(|_| Error::new("preview-file registry lock was poisoned"))?;
        Ok(artifacts
            .iter()
            .map(|artifact| artifact.path.clone())
            .collect())
    }

    async fn preview_artifacts(
        &self,
        ctx: &Context<'_>,
        session_id: ID,
    ) -> Result<Vec<PreviewArtifact>> {
        let state = studio_state(ctx)?;
        let sessions = state.inner.sessions.lock().await;
        let session = sessions
            .get(session_id.as_str())
            .ok_or_else(|| Error::new("capture session was not found"))?;
        let artifacts = session
            .preview_artifacts
            .lock()
            .map_err(|_| Error::new("preview-file registry lock was poisoned"))?;
        Ok(artifacts.iter().cloned().collect())
    }
}

#[Object]
impl MutationRoot {
    async fn configure_llm(
        &self,
        ctx: &Context<'_>,
        config: Option<LlmConfigInput>,
    ) -> Result<LlmConfigStatus> {
        studio_state(ctx)?
            .configure_llm(config)
            .await
            .map_err(Error::new)
    }

    async fn connect_webcam(
        &self,
        ctx: &Context<'_>,
        device_id: ID,
        session_id: ID,
        session: WebcamPreviewSettings,
        #[graphql(name = "whipUrl")] publish_endpoint: Option<String>,
        #[graphql(name = "whepUrl")] receive_endpoint: Option<String>,
    ) -> Result<WebcamSession> {
        let state = studio_state(ctx)?;
        let source = state
            .source_by_provider_id(CaptureKind::Webcam, device_id.as_str())
            .map_err(Error::new)?
            .ok_or_else(|| Error::new("camera is not currently available"))?;
        let session = CamSession {
            kind: CaptureKind::Webcam,
            uuid: source.source.uuid.clone(),
            label: source.source.label.clone(),
            prompt: session.prompt,
            changed_area_threshold_percentage: session.changed_area_threshold_percentage,
            num_preview_frames_per_second: session.num_preview_frames_per_second,
            preview_frame_width: session.preview_frame_width,
            preview_output_mode: session.preview_output_mode,
            preview_num_retain_files: session.preview_num_retain_files,
        };
        let capture_session = connect_capture_session(
            state,
            source,
            session_id,
            session,
            publish_endpoint,
            receive_endpoint,
            false,
        )
        .await?;
        Ok(WebcamSession {
            session_id: capture_session.session_id,
            device_id: device_id.to_string(),
            source_uuid: capture_session.source_uuid,
            kind: capture_session.kind,
            label: capture_session.label,
            preview_output_mode: capture_session.preview_output_mode,
            active: capture_session.active,
            last_error: capture_session.last_error,
            whep_url: capture_session.whep_url,
        })
    }

    async fn connect_source(
        &self,
        ctx: &Context<'_>,
        session_id: ID,
        session: CamSession,
        #[graphql(name = "whipUrl")] publish_endpoint: Option<String>,
        #[graphql(name = "whepUrl")] receive_endpoint: Option<String>,
    ) -> Result<CaptureSession> {
        let state = studio_state(ctx)?;
        validate_session(&session)?;
        let source = state
            .source_by_uuid(session.uuid.as_str())
            .map_err(Error::new)?
            .ok_or_else(|| Error::new("capture source is not currently available"))?;
        if source.source.kind != session.kind {
            return Err(Error::new(
                "capture source kind does not match the selected UUID",
            ));
        }
        if source.source.label != session.label {
            return Err(Error::new(
                "capture source label is stale or does not match the selected UUID",
            ));
        }
        connect_capture_session(
            state,
            source,
            session_id,
            session,
            publish_endpoint,
            receive_endpoint,
            false,
        )
        .await
    }

    async fn disconnect_webcam(&self, ctx: &Context<'_>, session_id: ID) -> Result<bool> {
        disconnect_capture_session(studio_state(ctx)?, session_id.as_str()).await
    }

    async fn disconnect_source(&self, ctx: &Context<'_>, session_id: ID) -> Result<bool> {
        disconnect_capture_session(studio_state(ctx)?, session_id.as_str()).await
    }

    async fn publish_prompt_event(
        &self,
        ctx: &Context<'_>,
        input: PromptEventInput,
    ) -> Result<PromptEvent> {
        let state = studio_state(ctx)?;
        let monitor_id = input.monitor_id.as_str();
        if monitor_id.trim().is_empty() || monitor_id.chars().count() > 180 {
            return Err(Error::new(
                "monitorId must contain between 1 and 180 characters",
            ));
        }
        if input.session_id.trim().is_empty() {
            return Err(Error::new("sessionId must not be empty"));
        }
        if input.frame_index < 0 {
            return Err(Error::new("frameIndex must not be negative"));
        }
        if !input.captured_at_ms.is_finite() || input.captured_at_ms < 0.0 {
            return Err(Error::new(
                "capturedAtMs must be a finite non-negative number",
            ));
        }
        if input.summary.trim().is_empty() || input.summary.chars().count() > 500 {
            return Err(Error::new(
                "summary must contain between 1 and 500 characters",
            ));
        }

        let sessions = state.inner.sessions.lock().await;
        let session = sessions
            .get(&input.session_id)
            .filter(|session| !session.task.is_finished())
            .ok_or_else(|| Error::new("active capture session was not found"))?;
        let event = PromptEvent {
            event_id: ID::from(Uuid::new_v4().to_string()),
            monitor_id: input.monitor_id,
            session_id: input.session_id,
            source_uuid: session.source.uuid.clone(),
            kind: session.source.kind,
            frame_index: input.frame_index,
            captured_at_ms: input.captured_at_ms,
            transition: input.transition,
            summary: input.summary,
        };
        drop(sessions);

        if state.publish_prompt_event(event.clone()) == 0 {
            return Err(Error::new(
                "prompt event was not delivered because no monitor-event subscriber is active",
            ));
        }
        Ok(event)
    }
}

pub(crate) async fn disconnect_capture_session(
    state: StudioState,
    session_id: &str,
) -> Result<bool> {
    let session = state.inner.sessions.lock().await.remove(session_id);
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
    let cleanup_result = match session.cleanup_preview_dir {
        Some(directory) => fs::remove_dir_all(&directory).map_err(|error| {
            format!(
                "failed to remove auto-stream preview directory {}: {error}",
                directory.display()
            )
        }),
        None => Ok(()),
    };
    if let Err(error) = &cleanup_result {
        eprintln!("{error}");
    }
    worker_result.map_err(Error::new)?;
    publisher_result.map_err(Error::new)?;
    cleanup_result.map_err(Error::new)?;
    Ok(true)
}

pub(crate) async fn connect_capture_session(
    state: StudioState,
    source: RegisteredSource,
    session_id: ID,
    session: CamSession,
    publish_endpoint: Option<String>,
    receive_endpoint: Option<String>,
    cleanup_preview_on_disconnect: bool,
) -> Result<CaptureSession> {
    validate_session(&session)?;
    if source.source.kind != session.kind || source.source.uuid != session.uuid {
        return Err(Error::new(
            "capture source identity does not match the session",
        ));
    }

    {
        let sessions = state.inner.sessions.lock().await;
        if sessions.contains_key(session_id.as_str()) {
            return Err(Error::new("capture session already exists"));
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
        fs::create_dir_all(&directory)
            .map_err(|error| Error::new(format!("failed to create preview directory: {error}")))?;
        Some(directory)
    } else {
        None
    };

    let stop = Arc::new(AtomicBool::new(false));
    let preview_artifacts = Arc::new(Mutex::new(VecDeque::new()));
    let last_error = Arc::new(Mutex::new(None));
    let (ready_sender, ready_receiver) = oneshot::channel();
    let runtime = tokio::runtime::Handle::current();
    let session_id_string = session_id.to_string();
    let worker_session_id = session_id_string.clone();
    let platform = state.inner.platform;
    let session_config = session.clone();
    let output_dir = session_output_dir.clone();
    let worker_source = source.clone();
    let worker_artifacts = Arc::clone(&preview_artifacts);
    let worker_stop = Arc::clone(&stop);
    let worker_error = Arc::clone(&last_error);
    let worker_frame_events = state.inner.frame_events.clone();
    let worker_llm_config = Arc::clone(&state.inner.llm_config);
    let worker_llm_response_events = state.inner.llm_response_events.clone();
    let worker_nothing_changed_events = state.inner.nothing_changed_events.clone();
    let track = whip.as_ref().map(|publisher| Arc::clone(&publisher.track));
    let task = tokio::task::spawn_blocking(move || {
        let result = run_capture(
            &worker_source,
            &worker_session_id,
            platform,
            &session_config,
            output_dir.as_deref(),
            worker_artifacts.as_ref(),
            &worker_frame_events,
            worker_llm_config.as_ref(),
            &worker_llm_response_events,
            &worker_nothing_changed_events,
            worker_stop.as_ref(),
            track.as_deref(),
            &runtime,
            ready_sender,
        );
        if let Err(error) = &result {
            eprintln!("capture session {session_id_string} stopped: {error}");
            match worker_error.lock() {
                Ok(mut last_error) => *last_error = Some(error.clone()),
                Err(_) => eprintln!("capture-session error lock was poisoned"),
            }
        }
        result
    });

    match ready_receiver.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => {
            let error = cleanup_failed_preview_directory(error, session_output_dir.as_deref());
            if let Some(publisher) = whip.take()
                && let Err(close_error) = publisher.close().await
            {
                return Err(Error::new(format!("{error}; additionally, {close_error}")));
            }
            return Err(Error::new(error));
        }
        Err(_) => {
            let error = cleanup_failed_preview_directory(
                "capture worker stopped during startup".to_owned(),
                session_output_dir.as_deref(),
            );
            if let Some(publisher) = whip.take()
                && let Err(close_error) = publisher.close().await
            {
                return Err(Error::new(format!("{error}; additionally, {close_error}")));
            }
            return Err(Error::new(error));
        }
    }

    let session_info = CaptureSession {
        session_id: session_id.to_string(),
        source_uuid: source.source.uuid.clone(),
        kind: source.source.kind,
        label: source.source.label.clone(),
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
            publisher
                .close()
                .await
                .map_err(|error| Error::new(format!("capture session already exists; {error}")))?;
        }
        return Err(Error::new("capture session already exists"));
    }
    sessions.insert(
        session_id.to_string(),
        RunningSession {
            source: source.source,
            provider_id: source.provider_id,
            preview_output_mode: session.preview_output_mode,
            whep_url: receive_endpoint,
            stop,
            task,
            whip,
            preview_artifacts,
            last_error,
            cleanup_preview_dir: if cleanup_preview_on_disconnect {
                session_output_dir
            } else {
                None
            },
        },
    );
    Ok(session_info)
}

fn cleanup_failed_preview_directory(message: String, directory: Option<&Path>) -> String {
    let Some(directory) = directory else {
        return message;
    };
    match fs::remove_dir(directory) {
        Ok(()) => message,
        Err(error) => format!(
            "{message}; additionally, failed to remove empty preview directory {}: {error}",
            directory.display()
        ),
    }
}

#[Subscription]
impl SubscriptionRoot {
    #[allow(clippy::unused_async)]
    async fn studio_frames(
        &self,
        ctx: &Context<'_>,
    ) -> Result<impl Stream<Item = Result<StudioFrameEvent>>> {
        let state = studio_state(ctx)?;
        let receiver = state.subscribe_frame_events();
        tokio::task::yield_now().await;
        Ok(stream::unfold(receiver, |mut receiver| async move {
            match receiver.recv().await {
                Ok(event) => Some((Ok(event), receiver)),
                Err(broadcast::error::RecvError::Lagged(count)) => Some((
                    Err(Error::new(format!(
                        "studio-frame subscription lagged and missed {count} event(s)"
                    ))),
                    receiver,
                )),
                Err(broadcast::error::RecvError::Closed) => None,
            }
        }))
    }

    #[allow(clippy::unused_async)]
    async fn monitor_events(
        &self,
        ctx: &Context<'_>,
        monitor_id: Option<ID>,
    ) -> Result<impl Stream<Item = Result<PromptEvent>>> {
        let state = studio_state(ctx)?;
        let receiver = state.subscribe_prompt_events();
        tokio::task::yield_now().await;
        Ok(stream::unfold(
            (receiver, monitor_id),
            |(mut receiver, monitor_id)| async move {
                loop {
                    match receiver.recv().await {
                        Ok(event)
                            if monitor_id.as_ref().is_none_or(|id| id == &event.monitor_id) =>
                        {
                            return Some((Ok(event), (receiver, monitor_id)));
                        }
                        Ok(_) => {}
                        Err(broadcast::error::RecvError::Lagged(count)) => {
                            return Some((
                                Err(Error::new(format!(
                                    "monitor-event subscription lagged and missed {count} event(s)"
                                ))),
                                (receiver, monitor_id),
                            ));
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            },
        ))
    }

    #[allow(clippy::unused_async)]
    async fn llm_responses(
        &self,
        ctx: &Context<'_>,
        session_id: Option<ID>,
    ) -> Result<impl Stream<Item = Result<LlmResponseEvent>>> {
        let state = studio_state(ctx)?;
        let receiver = state.subscribe_llm_response_events();
        tokio::task::yield_now().await;
        Ok(stream::unfold(
            (receiver, session_id),
            |(mut receiver, session_id)| async move {
                loop {
                    match receiver.recv().await {
                        Ok(event)
                            if session_id
                                .as_ref()
                                .is_none_or(|id| id.as_str() == event.session_id) =>
                        {
                            return Some((Ok(event), (receiver, session_id)));
                        }
                        Ok(_) => {}
                        Err(broadcast::error::RecvError::Lagged(count)) => {
                            return Some((
                                Err(Error::new(format!(
                                    "LLM-response subscription lagged and missed {count} event(s)"
                                ))),
                                (receiver, session_id),
                            ));
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
                }
            },
        ))
    }

    #[allow(clippy::unused_async)]
    async fn camera_discovery(
        &self,
        ctx: &Context<'_>,
    ) -> Result<impl Stream<Item = Result<CameraDiscoveryEvent>>> {
        let state = studio_state(ctx)?;
        let sources = state
            .inner
            .sources
            .read()
            .map_err(|_| Error::new("capture-source registry lock was poisoned"))?;
        let receiver = state.subscribe_camera_discovery();
        let initial_devices: Vec<_> = sources
            .values()
            .filter(|registered| registered.source.kind == CaptureKind::Webcam)
            .map(|registered| CameraDevice {
                device_id: registered.provider_id.clone(),
                name: registered.source.label.clone(),
            })
            .collect();
        drop(sources);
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

    #[allow(clippy::unused_async)]
    async fn source_discovery(
        &self,
        ctx: &Context<'_>,
    ) -> Result<impl Stream<Item = Result<CaptureSourceDiscoveryEvent>>> {
        let state = studio_state(ctx)?;
        let sources = state
            .inner
            .sources
            .read()
            .map_err(|_| Error::new("capture-source registry lock was poisoned"))?;
        let receiver = state.subscribe_discovery();
        let initial_sources: Vec<_> = sources
            .values()
            .map(|registered| registered.source.clone())
            .collect();
        drop(sources);
        Ok(stream::unfold(
            (receiver, initial_sources.into_iter()),
            |(mut receiver, mut initial_sources)| async move {
                if let Some(source) = initial_sources.next() {
                    return Some((
                        Ok(CaptureSourceDiscoveryEvent {
                            change: crate::model::SourceChange::Added,
                            source,
                        }),
                        (receiver, initial_sources),
                    ));
                }
                match receiver.recv().await {
                    Ok(event) => Some((Ok(event), (receiver, initial_sources))),
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(count)) => Some((
                        Err(Error::new(format!(
                            "source discovery subscription lagged and missed {count} event(s)"
                        ))),
                        (receiver, initial_sources),
                    )),
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => None,
                }
            },
        ))
    }

    #[allow(clippy::unused_async)]
    async fn nothing_changed(
        &self,
        ctx: &Context<'_>,
        session_id: Option<ID>,
    ) -> Result<impl Stream<Item = Result<NothingChangedEvent>>> {
        let state = studio_state(ctx)?;
        let receiver = state.subscribe_nothing_changed_events();
        tokio::task::yield_now().await;
        Ok(stream::unfold(
            (receiver, session_id),
            |(mut receiver, session_id)| async move {
                loop {
                    match receiver.recv().await {
                        Ok(event)
                            if session_id
                                .as_ref()
                                .is_none_or(|id| id.as_str() == event.session_id) =>
                        {
                            return Some((Ok(event), (receiver, session_id)));
                        }
                        Ok(_) => {}
                        Err(broadcast::error::RecvError::Lagged(count)) => {
                            return Some((
                                Err(Error::new(format!(
                                    "nothing-changed subscription lagged and missed {count} event(s)"
                                ))),
                                (receiver, session_id),
                            ));
                        }
                        Err(broadcast::error::RecvError::Closed) => return None,
                    }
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
    Uuid::parse_str(session.uuid.as_str())
        .map_err(|error| Error::new(format!("uuid must be a valid UUID: {error}")))?;
    if session.label.trim().is_empty() {
        return Err(Error::new("label must not be empty"));
    }
    if session.label.chars().count() > 180 {
        return Err(Error::new("label must not exceed 180 characters"));
    }
    if !session.changed_area_threshold_percentage.is_finite()
        || !(0.0..=100.0).contains(&session.changed_area_threshold_percentage)
    {
        return Err(Error::new(
            "changedAreaThresholdPercentage must be between 0 and 100",
        ));
    }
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

fn create_eye_service(session_id: &str) -> Result<Service, String> {
    let mut service = Service::new();
    match service.create_eye_session(
        session_id,
        BasicParamsInput {
            do_grayscale: true,
            gradient_threshold: 15,
            blur_kernel_size: 3,
            num_mosaic_expansions: 1,
            include_ascii_art: true,
            include_complete_image_ascii: true,
            min_area: 0.0,
            ..Default::default()
        },
        EyeParamsInput {
            tile_params: TileParamsInput {
                tile_x: 0.1,
                tile_y: 0.1,
            },
            bucket_delta: 0.05,
            trace_params: TraceParamsInput { num_skeleton: 18 },
            target_similarity: 0.7,
            do_adjust_similarity: true,
        },
        Results::Absolute,
    ) {
        CreateEyeSessionResult::Success => Ok(service),
        CreateEyeSessionResult::SessionAlreadyExists => {
            Err(format!("eye-analysis session {session_id} already exists"))
        }
    }
}

fn changed_area_percentage(
    service: &Service,
    session_id: &str,
    frame: &opencv::core::Mat,
    runtime: &tokio::runtime::Handle,
) -> Result<f64, String> {
    let width = u32::try_from(frame.cols())
        .map_err(|error| format!("invalid frame width for eye analysis: {error}"))?;
    let height = u32::try_from(frame.rows())
        .map_err(|error| format!("invalid frame height for eye analysis: {error}"))?;
    if width == 0 || height == 0 {
        return Err("eye analysis received an empty frame".to_owned());
    }
    let rgb = camera::rgb_bytes(frame)?;
    let image = WrappedRgbImage::from_rgb_data(width, height, &rgb)
        .map_err(|error| format!("failed to construct RGB image for eye analysis: {error}"))?;
    let result = runtime.block_on(service.get_rectangles(session_id, image));
    let mosaics = match result {
        GetRectanglesResult::Success(result) => result.mosaics,
        GetRectanglesResult::SessionNotFound => {
            return Err(format!("eye-analysis session {session_id} was not found"));
        }
        GetRectanglesResult::ComputationFailed(error) => {
            return Err(format!("eye-analysis calculation failed: {error}"));
        }
    };
    let changed_area = mosaics
        .iter()
        .filter(|mosaic| mosaic.color != Color::Blue)
        .map(|mosaic| mosaic.bounding_box.get_area())
        .sum::<f64>();
    let frame_area = f64::from(width) * f64::from(height);
    if !changed_area.is_finite() || changed_area < 0.0 {
        return Err("eye analysis returned an invalid changed area".to_owned());
    }
    Ok(changed_area / frame_area * 100.0)
}

fn changed_area_exceeds_threshold(changed_percentage: f64, threshold: f64) -> bool {
    changed_percentage > threshold
}

#[allow(clippy::too_many_arguments)]
fn run_capture(
    source: &RegisteredSource,
    session_id: &str,
    platform: crate::model::Platform,
    session: &CamSession,
    output_dir: Option<&Path>,
    preview_artifacts: &Mutex<VecDeque<PreviewArtifact>>,
    frame_events: &broadcast::Sender<StudioFrameEvent>,
    llm_config: &RwLock<Option<Arc<ConfiguredLlm>>>,
    llm_response_events: &broadcast::Sender<LlmResponseEvent>,
    nothing_changed_events: &broadcast::Sender<NothingChangedEvent>,
    stop: &AtomicBool,
    track: Option<&TrackLocalStaticSample>,
    runtime: &tokio::runtime::Handle,
    ready: oneshot::Sender<Result<(), String>>,
) -> Result<(), String> {
    let mut ready = Some(ready);
    let mut camera_capture = if source.source.kind == CaptureKind::Webcam {
        match camera::open_camera(&source.provider_id, platform) {
            Ok(capture) => Some(capture),
            Err(error) => {
                if let Some(sender) = ready.take() {
                    let _ = sender.send(Err(error.clone()));
                }
                return Err(error);
            }
        }
    } else {
        None
    };
    let screen_target = if source.source.kind == CaptureKind::Webcam {
        None
    } else {
        match crate::screen_capture::open_screen_source(source.source.kind, &source.provider_id) {
            Ok(target) => Some(target),
            Err(error) => {
                if let Some(sender) = ready.take() {
                    let _ = sender.send(Err(error.clone()));
                }
                return Err(error);
            }
        }
    };

    let eye_service = if session.preview_output_mode == PreviewOutputMode::PngFile {
        match create_eye_service(session_id) {
            Ok(service) => Some(service),
            Err(error) => {
                if let Some(sender) = ready.take() {
                    let _ = sender.send(Err(error.clone()));
                }
                return Err(error);
            }
        }
    } else {
        None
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
                if let Some(sender) = ready.take() {
                    let _ = sender.send(Err(message.clone()));
                }
                return Err(message);
            }
        }
    } else {
        None
    };
    let frame_period =
        Duration::from_secs_f64(1.0 / f64::from(session.num_preview_frames_per_second));
    let mut next_index = 0_u64;
    let mut llm_task: Option<JoinHandle<()>> = None;
    while !stop.load(Ordering::Acquire) {
        let next_frame_time = Instant::now() + frame_period;
        let frame_result = if let Some(capture) = camera_capture.as_mut() {
            camera::read_preview_frame(
                capture,
                session.preview_frame_width,
                session.preview_output_mode == PreviewOutputMode::WebRtc,
            )
        } else if let Some(target) = screen_target.as_ref() {
            target
                .read_preview_frame(
                    session.preview_frame_width,
                    session.preview_output_mode == PreviewOutputMode::WebRtc,
                )
                .map(Some)
        } else {
            Err("capture session has no source backend".to_owned())
        };
        let frame = match frame_result {
            Ok(Some(frame)) => frame,
            Ok(None) => {
                let error = format!(
                    "capture source {} stopped producing frames",
                    source.source.uuid.as_str()
                );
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

        let frame_index = i32::try_from(next_index)
            .map_err(|error| format!("preview frame index is out of range: {error}"))?;
        let captured_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|error| format!("system clock is before the Unix epoch: {error}"))?
            .as_secs_f64()
            * 1000.0;
        let preview_path = if let Some(directory) = output_dir {
            let path = directory.join(format!("{next_index:012}.png"));
            camera::write_png(&path, &frame)?;
            retain_preview_file(
                preview_artifacts,
                PreviewArtifact {
                    source_uuid: source.source.uuid.clone(),
                    kind: source.source.kind,
                    label: source.source.label.clone(),
                    path: path.to_string_lossy().into_owned(),
                    frame_index,
                    captured_at_ms,
                },
                session.preview_num_retain_files,
            )?;
            Some(path.to_string_lossy().into_owned())
        } else {
            None
        };
        let _ = frame_events.send(StudioFrameEvent {
            session_id: session_id.to_owned(),
            source_uuid: source.source.uuid.clone(),
            kind: source.source.kind,
            frame_index,
            captured_at_ms,
            preview_path: preview_path.clone(),
        });

        let request_slot_available = llm_request_slot_available(&mut llm_task, runtime, session_id);
        if let (Some(prompt), Some(path)) = (
            session
                .prompt
                .as_deref()
                .filter(|prompt| !prompt.trim().is_empty()),
            preview_path.as_deref(),
        ) {
            let configured = llm_config
                .read()
                .map_err(|_| "LLM configuration lock was poisoned".to_owned())?
                .clone();
            if let Some(configured) = configured {
                let eye_service = eye_service
                    .as_ref()
                    .ok_or_else(|| "PNG_FILE session has no eye-analysis service".to_owned())?;
                let changed_percentage =
                    match changed_area_percentage(eye_service, session_id, &frame, runtime) {
                        Ok(percentage) => Some(percentage),
                        Err(error) => {
                            eprintln!("eye analysis for session {session_id} failed: {error}");
                            let _ = llm_response_events.send(LlmResponseEvent {
                                session_id: session_id.to_owned(),
                                source_uuid: source.source.uuid.clone(),
                                kind: source.source.kind,
                                frame_index,
                                captured_at_ms,
                                response: None,
                                error: Some(format!("failed to analyze image change: {error}")),
                            });
                            None
                        }
                    };
                if let Some(changed_percentage) = changed_percentage {
                    if !changed_area_exceeds_threshold(
                        changed_percentage,
                        session.changed_area_threshold_percentage,
                    ) {
                        let _ = nothing_changed_events.send(NothingChangedEvent {
                            session_id: session_id.to_owned(),
                            source_uuid: source.source.uuid.clone(),
                            kind: source.source.kind,
                            frame_index,
                            captured_at_ms,
                        });
                    } else if request_slot_available {
                        let png = match fs::read(path) {
                            Ok(png) => Some(png),
                            Err(error) => {
                                eprintln!(
                                    "LLM request for session {session_id} failed to read captured PNG {path}: {error}"
                                );
                                let event = LlmResponseEvent {
                                    session_id: session_id.to_owned(),
                                    source_uuid: source.source.uuid.clone(),
                                    kind: source.source.kind,
                                    frame_index,
                                    captured_at_ms,
                                    response: None,
                                    error: Some(format!(
                                        "failed to read captured PNG {path}: {error}"
                                    )),
                                };
                                let _ = llm_response_events.send(event);
                                None
                            }
                        };
                        if let Some(png) = png {
                            let request_prompt = prompt.to_owned();
                            let request_session_id = session_id.to_owned();
                            let request_source_uuid = source.source.uuid.clone();
                            let request_kind = source.source.kind;
                            let response_events = llm_response_events.clone();
                            llm_task = Some(runtime.spawn(async move {
                                let result = configured.complete_png(request_prompt, png).await;
                                if let Err(error) = &result {
                                    eprintln!(
                                        "LLM request for session {request_session_id} failed: {error}"
                                    );
                                }
                                let (response, error) = match result {
                                    Ok(response) => (Some(response), None),
                                    Err(error) => (None, Some(error)),
                                };
                                let event = LlmResponseEvent {
                                    session_id: request_session_id,
                                    source_uuid: request_source_uuid,
                                    kind: request_kind,
                                    frame_index,
                                    captured_at_ms,
                                    response,
                                    error,
                                };
                                let _ = response_events.send(event);
                            }));
                        }
                    }
                }
            }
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
                    .map_err(|error| format!("failed to send capture preview: {error}"))?;
            }
        }

        next_index = next_index.saturating_add(1);
        if let Some(remaining) = next_frame_time.checked_duration_since(Instant::now()) {
            std::thread::sleep(remaining);
        }
    }
    if let Some(task) = llm_task {
        task.abort();
        let _ = runtime.block_on(task);
    }
    Ok(())
}

fn retain_preview_file(
    preview_artifacts: &Mutex<VecDeque<PreviewArtifact>>,
    artifact: PreviewArtifact,
    max_files: usize,
) -> Result<(), String> {
    let mut retained = preview_artifacts
        .lock()
        .map_err(|_| "preview-file registry lock was poisoned".to_owned())?;
    retained.push_back(artifact);
    while retained.len() > max_files {
        if let Some(oldest) = retained.pop_front() {
            fs::remove_file(&oldest.path).map_err(|error| {
                format!("failed to remove expired preview {}: {error}", oldest.path)
            })?;
        }
    }
    Ok(())
}

fn llm_request_slot_available(
    task: &mut Option<JoinHandle<()>>,
    runtime: &tokio::runtime::Handle,
    session_id: &str,
) -> bool {
    if task.as_ref().is_some_and(|task| !task.is_finished()) {
        return false;
    }
    if let Some(task) = task.take()
        && let Err(error) = runtime.block_on(task)
    {
        eprintln!("LLM request task for session {session_id} failed: {error}");
    }
    true
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicBool;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use opencv::{
        core::{self, Mat, Scalar},
        prelude::*,
    };

    use super::{
        CamSession, PreviewArtifact, PreviewOutputMode, changed_area_exceeds_threshold,
        changed_area_percentage, cleanup_failed_preview_directory, create_eye_service,
        create_schema, disconnect_capture_session, llm_request_slot_available, retain_preview_file,
        validate_session,
    };
    use crate::model::{
        CaptureKind, CaptureSource, LlmResponseEvent, NothingChangedEvent, Platform, PromptEvent,
        PromptEventTransition, StudioFrameEvent,
    };
    use crate::state::{RunningSession, StudioState};
    use async_graphql::{ID, Request};
    use futures::StreamExt;

    #[test]
    fn public_schema_contains_the_camera_discovery_and_control_contract() {
        let schema = create_schema(StudioState::new(
            Platform::Auto,
            8,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        ));
        let sdl = schema.sdl();
        let public_sdl = include_str!("../schema.graphql");
        for field in [
            "cameraDiscovery: CameraDiscoveryEvent!",
            "sourceDiscovery: CaptureSourceDiscoveryEvent!",
            "captureSources: [CaptureSource!]!",
            "captureSourceStatuses: [CaptureSourceStatus!]!",
            "captureSessions: [CaptureSession!]!",
            "autoStreamEnabled: Boolean!",
            "llmConfig: LlmConfigStatus!",
            "connectSource(",
            "configureLlm(config: LlmConfigInput): LlmConfigStatus!",
            "disconnectSource(sessionId: ID!): Boolean!",
            "connectWebcam(",
            "disconnectWebcam(sessionId: ID!): Boolean!",
            "previewFiles(sessionId: ID!): [String!]!",
            "studioFrames: StudioFrameEvent!",
            "monitorEvents(monitorId: ID): PromptEvent!",
            "llmResponses(sessionId: ID): LlmResponseEvent!",
            "nothingChanged(sessionId: ID): NothingChangedEvent!",
            "nothingChanged(sessionId: ID): NothingChangedEvent!",
            "publishPromptEvent(input: PromptEventInput!): PromptEvent!",
            "whepUrl: String",
            "whipUrl: String",
            "type StudioFrameEvent {",
            "previewPath: String",
            "type PromptEvent {",
            "enum PromptEventTransition {",
            "input PromptEventInput {",
            "transition: PromptEventTransition!",
            "summary: String!",
            "input CamSession {",
            "kind: CaptureKind!",
            "uuid: ID!",
            "label: String!",
            "prompt: String",
            "changedAreaThresholdPercentage: Float!",
            "changedAreaThresholdPercentage: Float! = 0.0",
            "changedAreaThresholdPercentage: Float!",
            "enum LlmProvider {",
            "input LlmConfigInput {",
            "apiKey: String",
            "type LlmConfigStatus {",
            "type LlmResponseEvent {",
            "type NothingChangedEvent {",
            "type NothingChangedEvent {",
            "previewArtifacts(sessionId: ID!): [PreviewArtifact!]!",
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

    #[tokio::test]
    async fn studio_frame_subscription_multiplexes_multiple_active_sessions() {
        let state = StudioState::new(
            Platform::Auto,
            1,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        );
        let schema = create_schema(state.clone());
        let query = Request::new(
            "subscription { studioFrames { sessionId sourceUuid kind frameIndex capturedAtMs previewPath } }",
        );
        let mut events = Box::pin(schema.execute_stream(query));

        let publisher_state = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            for (session_id, source_uuid, kind, frame_index, preview_path) in [
                (
                    "app-session",
                    "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
                    CaptureKind::App,
                    7,
                    Some("C:\\previews\\app.png".to_owned()),
                ),
                (
                    "webcam-session",
                    "b0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
                    CaptureKind::Webcam,
                    3,
                    None,
                ),
            ] {
                let _ = publisher_state.inner.frame_events.send(StudioFrameEvent {
                    session_id: session_id.to_owned(),
                    source_uuid: ID::from(source_uuid),
                    kind,
                    frame_index,
                    captured_at_ms: 1234.0,
                    preview_path,
                });
            }
        });

        for expected in [
            (
                "app-session",
                "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
                "APP",
                7,
                Some("C:\\previews\\app.png"),
            ),
            (
                "webcam-session",
                "b0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
                "WEBCAM",
                3,
                None,
            ),
        ] {
            let response = tokio::time::timeout(Duration::from_secs(2), events.next())
                .await
                .expect("frame subscription should receive an event")
                .expect("frame subscription should remain open");
            assert!(response.errors.is_empty(), "{:?}", response.errors);
            let data = response.data.into_json().unwrap();
            let frame = &data["studioFrames"];
            assert_eq!(frame["sessionId"], expected.0);
            assert_eq!(frame["sourceUuid"], expected.1);
            assert_eq!(frame["kind"], expected.2);
            assert_eq!(frame["frameIndex"], expected.3);
            assert_eq!(frame["capturedAtMs"], 1234.0);
            assert_eq!(frame["previewPath"].as_str(), expected.4);
        }
    }

    #[tokio::test]
    async fn studio_frame_subscription_reports_lag_and_resumes() {
        let state = StudioState::new(
            Platform::Auto,
            1,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        );
        let schema = create_schema(state.clone());
        let query = Request::new(
            "subscription { studioFrames { sessionId sourceUuid kind frameIndex capturedAtMs previewPath } }",
        );
        let mut events = Box::pin(schema.execute_stream(query));

        let publisher_state = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            for frame_index in 0..257 {
                let _ = publisher_state.inner.frame_events.send(StudioFrameEvent {
                    session_id: "busy-session".to_owned(),
                    source_uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
                    kind: CaptureKind::App,
                    frame_index,
                    captured_at_ms: f64::from(frame_index),
                    preview_path: None,
                });
            }
        });

        let lagged = tokio::time::timeout(Duration::from_secs(2), events.next())
            .await
            .expect("frame subscription should report lag")
            .expect("frame subscription should remain open");
        assert!(
            lagged
                .errors
                .iter()
                .any(|error| error.message.contains("lagged and missed")),
            "{:?}",
            lagged.errors
        );

        let resumed = tokio::time::timeout(Duration::from_secs(2), events.next())
            .await
            .expect("frame subscription should resume after reporting lag")
            .expect("frame subscription should remain open");
        assert!(resumed.errors.is_empty(), "{:?}", resumed.errors);
        assert_eq!(
            resumed.data.into_json().unwrap()["studioFrames"]["frameIndex"],
            1
        );
    }

    #[tokio::test]
    async fn prompt_event_mutation_publishes_to_the_matching_subscription() {
        let state = StudioState::new(
            Platform::Auto,
            1,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        );
        let source = CaptureSource {
            uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
            kind: CaptureKind::App,
            label: "Browser".to_owned(),
        };
        state.inner.sessions.lock().await.insert(
            "app-session".to_owned(),
            RunningSession {
                source: source.clone(),
                provider_id: "test-window".to_owned(),
                preview_output_mode: PreviewOutputMode::PngFile,
                whep_url: None,
                stop: Arc::new(AtomicBool::new(false)),
                task: tokio::spawn(std::future::pending::<Result<(), String>>()),
                whip: None,
                preview_artifacts: Arc::new(Mutex::new(VecDeque::new())),
                last_error: Arc::new(Mutex::new(None)),
                cleanup_preview_dir: None,
            },
        );
        let publisher_state = state.clone();
        let schema = create_schema(state);
        let subscription = Request::new(
            r#"subscription {
                monitorEvents(monitorId: "monitor-a") {
                    eventId monitorId sessionId sourceUuid kind frameIndex
                    capturedAtMs transition summary
                }
            }"#,
        );
        let mut events = Box::pin(schema.execute_stream(subscription));
        let publisher_schema = schema.clone();
        let expected_source_uuid = source.uuid.to_string();
        let event_source_uuid = source.uuid.clone();
        let publish_task = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let _ = publisher_state.inner.prompt_events.send(PromptEvent {
                event_id: ID::from("irrelevant-event"),
                monitor_id: ID::from("monitor-b"),
                session_id: "app-session".to_owned(),
                source_uuid: event_source_uuid.clone(),
                kind: CaptureKind::App,
                frame_index: 6,
                captured_at_ms: 1233.0,
                transition: PromptEventTransition::Initial,
                summary: "Not for this monitor".to_owned(),
            });
            publisher_schema
                .execute(Request::new(
                    r#"mutation {
                        publishPromptEvent(input: {
                            monitorId: "monitor-a"
                            sessionId: "app-session"
                            frameIndex: 7
                            capturedAtMs: 1234.0
                            transition: INITIAL
                            summary: "Browser is showing the expected page"
                        }) {
                            eventId monitorId sessionId sourceUuid kind frameIndex
                            capturedAtMs transition summary
                        }
                    }"#,
                ))
                .await
        });

        let response = tokio::time::timeout(Duration::from_secs(2), events.next())
            .await
            .expect("monitor-event subscription should receive an event")
            .expect("monitor-event subscription should remain open");
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let event = response.data.into_json().unwrap();
        assert_eq!(event["monitorEvents"]["monitorId"], "monitor-a");
        assert_eq!(event["monitorEvents"]["sessionId"], "app-session");
        assert_eq!(event["monitorEvents"]["sourceUuid"], expected_source_uuid);
        assert_eq!(event["monitorEvents"]["transition"], "INITIAL");

        let publish_response = publish_task.await.unwrap();
        assert!(
            publish_response.errors.is_empty(),
            "{:?}",
            publish_response.errors
        );
        let published_event = publish_response.data.into_json().unwrap();
        assert_eq!(
            published_event["publishPromptEvent"]["summary"],
            "Browser is showing the expected page"
        );

        drop(events);
        let no_listener = schema
            .execute(Request::new(
                r#"mutation {
                    publishPromptEvent(input: {
                        monitorId: "monitor-a"
                        sessionId: "app-session"
                        frameIndex: 8
                        capturedAtMs: 2234.0
                        transition: CHANGED
                        summary: "The page changed"
                    }) {
                        eventId
                    }
                }"#,
            ))
            .await;
        assert!(
            no_listener
                .errors
                .iter()
                .any(|error| error.message.contains("no monitor-event subscriber")),
            "{:?}",
            no_listener.errors
        );
    }

    #[tokio::test]
    async fn graphql_reports_auto_stream_configuration() {
        for enabled in [false, true] {
            let schema = create_schema(StudioState::new(
                Platform::Auto,
                1,
                PathBuf::from("unused-test-preview-dir"),
                Vec::new(),
                String::new(),
                String::new(),
                enabled,
            ));
            let result = schema.execute("{ autoStreamEnabled }").await;
            assert_eq!(result.errors, Vec::new());
            assert_eq!(
                result.data.into_json().unwrap(),
                serde_json::json!({ "autoStreamEnabled": enabled })
            );
        }
    }

    #[tokio::test]
    async fn graphql_llm_configuration_is_global_and_redacts_credentials() {
        let schema = create_schema(StudioState::new(
            Platform::Auto,
            1,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        ));
        let configured = schema
            .execute(
                r#"mutation {
                    configureLlm(config: {
                        provider: OPENAI_COMPATIBLE
                        model: "vision-model"
                        baseUrl: "http://localhost:8000/v1"
                        apiKey: "sensitive-test-key"
                    }) {
                        configured
                        provider
                        model
                    }
                }"#,
            )
            .await;
        assert_eq!(configured.errors, Vec::new());
        assert_eq!(
            configured.data.into_json().unwrap(),
            serde_json::json!({
                "configureLlm": {
                    "configured": true,
                    "provider": "OPENAI_COMPATIBLE",
                    "model": "vision-model"
                }
            })
        );

        let status = schema
            .execute("{ llmConfig { configured provider model } }")
            .await;
        assert_eq!(status.errors, Vec::new());
        assert_eq!(
            status.data.into_json().unwrap(),
            serde_json::json!({
                "llmConfig": {
                    "configured": true,
                    "provider": "OPENAI_COMPATIBLE",
                    "model": "vision-model"
                }
            })
        );
        assert!(
            schema
                .execute("{ llmConfig { apiKey } }")
                .await
                .errors
                .iter()
                .any(|error| error.message.contains("apiKey"))
        );

        let cleared = schema
            .execute("mutation { configureLlm(config: null) { configured provider model } }")
            .await;
        assert_eq!(cleared.errors, Vec::new());
        assert_eq!(
            cleared.data.into_json().unwrap(),
            serde_json::json!({
                "configureLlm": {
                    "configured": false,
                    "provider": null,
                    "model": null
                }
            })
        );
    }

    #[tokio::test]
    async fn llm_response_subscription_publishes_response_and_frame_metadata() {
        let state = StudioState::new(
            Platform::Auto,
            1,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        );
        let schema = create_schema(state.clone());
        let query = Request::new(
            "subscription { llmResponses { sessionId sourceUuid kind frameIndex capturedAtMs response error } }",
        );
        let mut events = Box::pin(schema.execute_stream(query));

        let publisher = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let _ = publisher.inner.llm_response_events.send(LlmResponseEvent {
                session_id: "desktop-session".to_owned(),
                source_uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
                kind: CaptureKind::Desktop,
                frame_index: 12,
                captured_at_ms: 1234.5,
                response: Some("A document is visible.".to_owned()),
                error: None,
            });
        });

        let response = tokio::time::timeout(Duration::from_secs(2), events.next())
            .await
            .expect("LLM response subscription should receive an event")
            .expect("LLM response stream should remain open");
        assert_eq!(response.errors, Vec::new());
        let value = response.data.into_json().unwrap();
        let event = &value["llmResponses"];
        assert_eq!(event["sessionId"], "desktop-session");
        assert_eq!(event["kind"], "DESKTOP");
        assert_eq!(event["frameIndex"], 12);
        assert_eq!(event["response"], "A document is visible.");
        assert!(event["error"].is_null());
    }

    #[tokio::test]
    async fn nothing_changed_subscription_filters_and_publishes_frame_metadata() {
        let state = StudioState::new(
            Platform::Auto,
            1,
            PathBuf::from("unused-test-preview-dir"),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        );
        let schema = create_schema(state.clone());
        let query = Request::new(
            r#"subscription {
                nothingChanged(sessionId: "desktop-session") {
                    sessionId sourceUuid kind frameIndex capturedAtMs
                }
            }"#,
        );
        let mut events = Box::pin(schema.execute_stream(query));

        let publisher = state.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(25)).await;
            for session_id in ["other-session", "desktop-session"] {
                let _ = publisher
                    .inner
                    .nothing_changed_events
                    .send(NothingChangedEvent {
                        session_id: session_id.to_owned(),
                        source_uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
                        kind: CaptureKind::Desktop,
                        frame_index: 12,
                        captured_at_ms: 1234.5,
                    });
            }
        });

        let response = tokio::time::timeout(Duration::from_secs(2), events.next())
            .await
            .expect("NothingChanged subscription should receive an event")
            .expect("NothingChanged subscription should remain open");
        assert_eq!(response.errors, Vec::new());
        let event = &response.data.into_json().unwrap()["nothingChanged"];
        assert_eq!(event["sessionId"], "desktop-session");
        assert_eq!(event["sourceUuid"], "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11");
        assert_eq!(event["kind"], "DESKTOP");
        assert_eq!(event["frameIndex"], 12);
        assert_eq!(event["capturedAtMs"], 1234.5);
    }

    #[tokio::test]
    async fn busy_llm_request_slot_drops_new_frames_until_the_request_finishes() {
        let runtime = tokio::runtime::Handle::current();
        let task = tokio::spawn(async {
            tokio::time::sleep(Duration::from_millis(50)).await;
        });
        let (busy, available, empty) = tokio::task::spawn_blocking(move || {
            let mut task = Some(task);
            let busy = !llm_request_slot_available(&mut task, &runtime, "test-session");
            let not_finished = task.is_some();
            std::thread::sleep(Duration::from_millis(60));
            let available = llm_request_slot_available(&mut task, &runtime, "test-session");
            (busy && not_finished, available, task.is_none())
        })
        .await
        .unwrap();
        assert!(busy);
        assert!(available);
        assert!(empty);
    }

    #[test]
    fn rejects_invalid_preview_limits_and_accepts_png_without_web_rtc_constraints() {
        let valid_png = CamSession {
            kind: CaptureKind::Webcam,
            uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
            label: "Camera 0".to_owned(),
            prompt: None,
            changed_area_threshold_percentage: 0.0,
            num_preview_frames_per_second: 1,
            preview_frame_width: 321,
            preview_output_mode: PreviewOutputMode::PngFile,
            preview_num_retain_files: 1,
        };
        assert!(validate_session(&valid_png).is_ok());

        for invalid_threshold in [-0.01, 100.01, f64::NAN] {
            let invalid_threshold = CamSession {
                changed_area_threshold_percentage: invalid_threshold,
                ..valid_png.clone()
            };
            assert!(validate_session(&invalid_threshold).is_err());
        }
        let max_threshold = CamSession {
            changed_area_threshold_percentage: 100.0,
            ..valid_png.clone()
        };
        assert!(validate_session(&max_threshold).is_ok());

        let invalid_uuid = CamSession {
            uuid: ID::from("not-a-uuid"),
            ..valid_png.clone()
        };
        assert!(validate_session(&invalid_uuid).is_err());
        let invalid_label = CamSession {
            label: " ".to_owned(),
            ..valid_png.clone()
        };
        assert!(validate_session(&invalid_label).is_err());
        let excessive_label = CamSession {
            label: "x".repeat(181),
            ..valid_png.clone()
        };
        assert!(validate_session(&excessive_label).is_err());

        let invalid_png = CamSession {
            preview_num_retain_files: 0,
            ..valid_png.clone()
        };
        assert!(validate_session(&invalid_png).is_err());
        let invalid_rate = CamSession {
            num_preview_frames_per_second: 0,
            ..valid_png.clone()
        };
        assert!(validate_session(&invalid_rate).is_err());
        let invalid_webrtc = CamSession {
            num_preview_frames_per_second: 31,
            preview_frame_width: 321,
            preview_output_mode: PreviewOutputMode::WebRtc,
            preview_num_retain_files: 0,
            ..valid_png
        };
        assert!(validate_session(&invalid_webrtc).is_err());
    }

    fn test_frame(with_vertical_edge: bool) -> Mat {
        let mut frame =
            Mat::new_rows_cols_with_default(64, 64, core::CV_8UC3, Scalar::default()).unwrap();
        if with_vertical_edge {
            for (pixel_index, pixel) in frame
                .data_bytes_mut()
                .unwrap()
                .as_chunks_mut::<3>()
                .0
                .iter_mut()
                .enumerate()
            {
                if pixel_index % 64 >= 32 {
                    pixel.fill(255);
                }
            }
        }
        frame
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn eye_session_reports_first_frame_as_changed_and_threshold_is_strict() {
        let runtime = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            let service = create_eye_service("changed-area-session").unwrap();
            let baseline = changed_area_percentage(
                &service,
                "changed-area-session",
                &test_frame(false),
                &runtime,
            )
            .unwrap();
            assert!(baseline > 0.0);
            assert!(changed_area_exceeds_threshold(baseline, 0.0));
            assert!(!changed_area_exceeds_threshold(baseline, baseline));

            let changed = changed_area_percentage(
                &service,
                "changed-area-session",
                &test_frame(true),
                &runtime,
            )
            .unwrap();
            assert!(changed > 0.0);
            assert!(changed_area_exceeds_threshold(changed, 0.0));
            assert!(!changed_area_exceeds_threshold(changed, changed));
        })
        .await
        .unwrap();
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

        let artifact = |path: &std::path::Path| PreviewArtifact {
            source_uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
            kind: CaptureKind::Webcam,
            label: "Camera 0".to_owned(),
            path: path.to_string_lossy().into_owned(),
            frame_index: 0,
            captured_at_ms: 0.0,
        };
        retain_preview_file(&retained, artifact(&first), 2).unwrap();
        retain_preview_file(&retained, artifact(&second), 2).unwrap();
        retain_preview_file(&retained, artifact(&third), 2).unwrap();

        assert!(!first.exists());
        assert!(second.exists());
        assert!(third.exists());
        assert_eq!(retained.lock().unwrap().len(), 2);
    }

    #[test]
    fn failed_png_startup_removes_its_empty_preview_directory() {
        let parent = tempfile::tempdir().unwrap();
        let directory = parent.path().join("failed-session");
        fs::create_dir(&directory).unwrap();

        let message = cleanup_failed_preview_directory(
            "capture failed".to_owned(),
            Some(directory.as_path()),
        );

        assert_eq!(message, "capture failed");
        assert!(!directory.exists());
    }

    #[tokio::test]
    async fn disconnect_removes_only_auto_stream_preview_directory() {
        let parent = tempfile::tempdir().unwrap();
        let state = StudioState::new(
            Platform::Auto,
            1,
            parent.path().to_owned(),
            Vec::new(),
            String::new(),
            String::new(),
            false,
        );
        for automatic in [false, true] {
            let id = if automatic { "automatic" } else { "manual" };
            let directory = parent.path().join(id);
            fs::create_dir(&directory).unwrap();
            fs::write(directory.join("frame.png"), []).unwrap();
            state.inner.sessions.lock().await.insert(
                id.to_owned(),
                RunningSession {
                    source: CaptureSource {
                        uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
                        kind: CaptureKind::App,
                        label: "test source".to_owned(),
                    },
                    provider_id: "test".to_owned(),
                    preview_output_mode: PreviewOutputMode::PngFile,
                    whep_url: None,
                    stop: Arc::new(AtomicBool::new(false)),
                    task: tokio::spawn(async { Ok(()) }),
                    whip: None,
                    preview_artifacts: Arc::new(Mutex::new(VecDeque::new())),
                    last_error: Arc::new(Mutex::new(None)),
                    cleanup_preview_dir: automatic.then(|| directory.clone()),
                },
            );
            assert!(disconnect_capture_session(state.clone(), id).await.unwrap());
            assert_eq!(directory.exists(), !automatic);
        }
    }
}
