use std::collections::{HashMap, HashSet};
use std::time::Duration;

use async_graphql::ID;
use tokio::sync::{broadcast, oneshot, watch};
use tokio::task::JoinHandle;

use crate::control::{connect_capture_session, disconnect_capture_session};
use crate::model::{CamSession, CaptureSource, CaptureSourceDiscoveryEvent, PreviewOutputMode};
use crate::state::StudioState;

const RETRY_MIN: Duration = Duration::from_secs(1);
const RETRY_MAX: Duration = Duration::from_secs(30);

struct SourceTask {
    source: CaptureSource,
    updates: watch::Sender<Option<CaptureSource>>,
    task: JoinHandle<()>,
}

pub fn start(
    state: StudioState,
    events: broadcast::Receiver<CaptureSourceDiscoveryEvent>,
) -> (oneshot::Sender<()>, JoinHandle<Result<(), String>>) {
    let (stop, receiver) = oneshot::channel();
    (stop, tokio::spawn(run(state, events, receiver)))
}

async fn run(
    state: StudioState,
    mut events: broadcast::Receiver<CaptureSourceDiscoveryEvent>,
    mut stop: oneshot::Receiver<()>,
) -> Result<(), String> {
    let mut tasks: HashMap<String, SourceTask> = HashMap::new();
    let mut retired = Vec::new();
    let mut scan = tokio::time::interval(Duration::from_secs(3));
    let result = loop {
        let sources = match state.capture_sources() {
            Ok(sources) => sources,
            Err(error) => break Err(error),
        };
        let current: HashSet<_> = sources
            .iter()
            .map(|source| source.uuid.to_string())
            .collect();
        let removed: Vec<_> = tasks
            .keys()
            .filter(|uuid| !current.contains(*uuid))
            .cloned()
            .collect();
        for uuid in removed {
            if let Some(task) = tasks.remove(&uuid) {
                let _ = task.updates.send(None);
                retired.push(task.task);
            }
        }
        for source in sources {
            let uuid = source.uuid.to_string();
            if let Some(task) = tasks.get_mut(&uuid) {
                if task.task.is_finished() {
                    if let Some(task) = tasks.remove(&uuid) {
                        if let Err(error) = task.task.await {
                            eprintln!("auto-stream source {uuid} task failed: {error}");
                        }
                        disconnect(&state, &session_id(&task.source)).await;
                    }
                } else {
                    if task.source != source {
                        task.source = source.clone();
                        let _ = task.updates.send(Some(source));
                    }
                    continue;
                }
            }
            let (updates, receiver) = watch::channel(Some(source.clone()));
            let task = tokio::spawn(manage_source(state.clone(), receiver));
            tasks.insert(
                uuid,
                SourceTask {
                    source,
                    updates,
                    task,
                },
            );
        }
        let mut index = 0;
        while index < retired.len() {
            if retired[index].is_finished() {
                let task: JoinHandle<()> = retired.swap_remove(index);
                if let Err(error) = task.await {
                    eprintln!("removed auto-stream source task failed: {error}");
                }
            } else {
                index += 1;
            }
        }
        tokio::select! {
            _ = &mut stop => break Ok(()),
            _ = scan.tick() => {}
            event = events.recv() => match event {
                Ok(_) => {}
                Err(broadcast::error::RecvError::Lagged(count)) => {
                    eprintln!("auto-stream discovery missed {count} events; refreshing sources");
                }
                Err(broadcast::error::RecvError::Closed) => {
                    break Err("auto-stream discovery channel closed".to_owned());
                }
            }
        }
    };
    for task in tasks.into_values() {
        let _ = task.updates.send(None);
        retired.push(task.task);
    }
    for task in retired {
        if let Err(error) = task.await {
            eprintln!("auto-stream source task failed during shutdown: {error}");
        }
    }
    result
}

fn session_id(source: &CaptureSource) -> String {
    format!("auto-stream-{}", source.uuid.as_str())
}

fn preview_session(source: &CaptureSource) -> CamSession {
    CamSession {
        kind: source.kind,
        uuid: source.uuid.clone(),
        label: source.label.clone(),
        prompt: None,
        changed_area_threshold_percentage: 0.0,
        num_preview_frames_per_second: 1,
        preview_frame_width: 320,
        preview_output_mode: PreviewOutputMode::PngFile,
        preview_num_retain_files: 1,
    }
}

fn next_retry(delay: Duration) -> Duration {
    delay.saturating_mul(2).min(RETRY_MAX)
}

async fn disconnect(state: &StudioState, id: &str) {
    if let Err(error) = disconnect_capture_session(state.clone(), id).await {
        eprintln!(
            "auto-stream session {id} disconnect failed: {}",
            error.message
        );
    }
}

async fn manage_source(state: StudioState, mut updates: watch::Receiver<Option<CaptureSource>>) {
    let mut retry = RETRY_MIN;
    loop {
        let Some(source) = updates.borrow_and_update().clone() else {
            break;
        };
        let id = session_id(&source);
        let registered = match state.source_by_uuid(source.uuid.as_str()) {
            Ok(Some(registered)) if registered.source == source => Some(registered),
            Ok(_) => None,
            Err(error) => {
                eprintln!(
                    "auto-stream source {} lookup failed: {error}",
                    source.uuid.as_str()
                );
                None
            }
        };
        if let Some(registered) = registered {
            let started = tokio::time::Instant::now();
            let result = connect_capture_session(
                state.clone(),
                registered,
                ID::from(id.clone()),
                preview_session(&source),
                None,
                None,
                true,
            )
            .await;
            match result {
                Ok(_) => {
                    let source_changed = loop {
                        tokio::select! {
                            changed = updates.changed() => {
                                if changed.is_err() {
                                    disconnect(&state, &id).await;
                                    return;
                                }
                                break true;
                            }
                            () = tokio::time::sleep(Duration::from_secs(1)) => {
                                let active = state.inner.sessions.lock().await
                                    .get(&id)
                                    .is_some_and(|session| !session.task.is_finished());
                                if !active {
                                    eprintln!("auto-stream session {id} stopped; retrying");
                                    break false;
                                }
                            }
                        }
                    };
                    disconnect(&state, &id).await;
                    if source_changed {
                        retry = RETRY_MIN;
                        continue;
                    }
                    if started.elapsed() >= RETRY_MAX {
                        retry = RETRY_MIN;
                    }
                }
                Err(error) => {
                    eprintln!(
                        "auto-stream source {} connect failed: {}",
                        source.uuid.as_str(),
                        error.message
                    );
                }
            }
        }
        tokio::select! {
            () = tokio::time::sleep(retry) => retry = next_retry(retry),
            changed = updates.changed() => {
                if changed.is_err() {
                    return;
                }
                retry = RETRY_MIN;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{RETRY_MAX, RETRY_MIN, manage_source, next_retry, preview_session, session_id};
    use crate::model::{CaptureKind, CaptureSource, Platform, PreviewOutputMode};
    use crate::state::{RegisteredSource, StudioState};
    use async_graphql::ID;
    use std::time::Duration;
    use tokio::sync::watch;

    #[test]
    fn preview_defaults_apply_to_each_source_kind() {
        for kind in [CaptureKind::App, CaptureKind::Desktop, CaptureKind::Webcam] {
            let source = CaptureSource {
                uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
                kind,
                label: "source".to_owned(),
            };
            let session = preview_session(&source);
            assert_eq!(
                session_id(&source),
                "auto-stream-a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"
            );
            assert_eq!(session.kind, kind);
            assert_eq!(session.uuid, source.uuid);
            assert_eq!(session.label, source.label);
            assert_eq!(session.num_preview_frames_per_second, 1);
            assert_eq!(session.preview_frame_width, 320);
            assert_eq!(session.preview_output_mode, PreviewOutputMode::PngFile);
            assert_eq!(session.preview_num_retain_files, 1);
        }
    }

    #[test]
    fn retry_delay_increases_and_is_bounded() {
        assert_eq!(next_retry(RETRY_MIN), Duration::from_secs(2));
        assert_eq!(next_retry(Duration::from_secs(16)), RETRY_MAX);
        assert_eq!(next_retry(RETRY_MAX), RETRY_MAX);
    }

    #[tokio::test]
    async fn removed_source_stops_during_failed_connection_retries() {
        let directory = tempfile::tempdir().unwrap();
        let state = StudioState::new(
            Platform::Auto,
            1,
            directory.path().to_owned(),
            Vec::new(),
            String::new(),
            String::new(),
            true,
        );
        let source = CaptureSource {
            uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
            kind: CaptureKind::App,
            label: "test source".to_owned(),
        };
        state.inner.sources.write().unwrap().insert(
            source.uuid.to_string(),
            RegisteredSource {
                source: source.clone(),
                provider_id: "invalid-window-id".to_owned(),
            },
        );
        let (updates, receiver) = watch::channel(Some(source));
        let task = tokio::spawn(manage_source(state, receiver));
        tokio::time::sleep(Duration::from_millis(50)).await;
        updates.send(None).unwrap();
        tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .expect("removed source must stop without waiting for backoff")
            .unwrap();
    }
}
