#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::funcs::frame_success;
use super::{GetRectanglesResult, Session};
use crate::slices::WrappedRgbImage;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, watch};

type ImageFactory = Box<dyn FnOnce() -> Result<WrappedRgbImage, String> + Send + 'static>;

struct ActiveCalculation {
    id: u64,
    result: watch::Receiver<Option<GetRectanglesResult>>,
}

#[derive(Default)]
struct CalculationState {
    next_id: u64,
    active: Option<ActiveCalculation>,
}

struct ImageJob {
    id: u64,
    session: Session,
    image: WrappedRgbImage,
    result: watch::Sender<Option<GetRectanglesResult>>,
}

pub(super) struct SessionCalculation {
    sender: mpsc::Sender<ImageJob>,
    receiver: Mutex<Option<mpsc::Receiver<ImageJob>>>,
    state: Arc<tokio::sync::Mutex<CalculationState>>,
}

impl SessionCalculation {
    pub(super) fn new() -> Self {
        let (sender, receiver) = mpsc::channel(1);
        Self {
            sender,
            receiver: Mutex::new(Some(receiver)),
            state: Arc::new(tokio::sync::Mutex::new(CalculationState::default())),
        }
    }

    fn start_worker(&self) {
        let Some(receiver) = self.receiver.lock().unwrap().take() else {
            return;
        };
        tokio::spawn(run_worker(receiver, Arc::clone(&self.state)));
    }

    async fn is_active(&self) -> bool {
        self.state.lock().await.active.is_some()
    }

    async fn start<F>(
        &self,
        mut session: Session,
        image_factory: F,
    ) -> (watch::Receiver<Option<GetRectanglesResult>>, bool)
    where
        F: FnOnce() -> Result<WrappedRgbImage, String> + Send + 'static,
    {
        self.start_worker();

        let (result_receiver, calculation_id) = {
            let mut state = self.state.lock().await;
            if let Some(active) = &state.active {
                (active.result.clone(), None)
            } else {
                let id = state.next_id;
                state.next_id = state.next_id.wrapping_add(1);
                let (result_sender, result_receiver) = watch::channel(None);
                state.active = Some(ActiveCalculation {
                    id,
                    result: result_receiver.clone(),
                });
                (result_receiver, Some((id, result_sender)))
            }
        };

        let started = calculation_id.is_some();
        if let Some((id, result_sender)) = calculation_id {
            refresh_cache_for_admission(&mut session);
            let sender = self.sender.clone();
            let state = Arc::clone(&self.state);
            tokio::spawn(async move {
                submit_image_job(
                    id,
                    session,
                    Box::new(image_factory),
                    sender,
                    state,
                    result_sender,
                )
                .await;
            });
        } else {
            drop(image_factory);
        }

        (result_receiver, started)
    }
}

fn refresh_cache_for_admission(session: &mut Session) {
    if let Session::Eye(eye_session) = session {
        let cache = eye_session.cache_state.lock().unwrap();
        eye_session.cached_previous_mosaics = if cache.0 == eye_session.cache_generation {
            cache.1.clone()
        } else {
            None
        };
    }
}

pub struct GetRectanglesRequest {
    session: Session,
}

pub struct GetRectanglesCalculation {
    result: watch::Receiver<Option<GetRectanglesResult>>,
}

fn frame_result(
    mosaics: Vec<super::EnrichedMosaic>,
    complete_image_ascii: Option<super::AsciiArt>,
) -> GetRectanglesResult {
    match frame_success(mosaics, complete_image_ascii) {
        Ok(frame_result) => GetRectanglesResult::Success(frame_result),
        Err(error) => GetRectanglesResult::ComputationFailed(error),
    }
}

impl GetRectanglesCalculation {
    pub async fn result(self) -> GetRectanglesResult {
        wait_for_result(self.result).await
    }
}

impl GetRectanglesRequest {
    pub(super) fn new(session: Session) -> Self {
        Self { session }
    }

    /// Returns whether this session currently has a rectangle calculation in progress.
    pub async fn is_calculation_active(&self) -> bool {
        self.session.calculation().is_active().await
    }

    pub async fn get_rectangles_with<F>(self, image_factory: F) -> GetRectanglesResult
    where
        F: FnOnce() -> Result<WrappedRgbImage, String> + Send + 'static,
    {
        let calculation = self.session.calculation().clone();
        let (result, _) = calculation.start(self.session, image_factory).await;
        wait_for_result(result).await
    }

    /// Starts a calculation only if the session is idle.
    ///
    /// When another calculation is active, the image factory is dropped without
    /// being called and this returns `None`.
    pub async fn try_start_with<F>(self, image_factory: F) -> Option<GetRectanglesCalculation>
    where
        F: FnOnce() -> Result<WrappedRgbImage, String> + Send + 'static,
    {
        let calculation = self.session.calculation().clone();
        let (result, started) = calculation.start(self.session, image_factory).await;
        started.then_some(GetRectanglesCalculation { result })
    }
}

async fn submit_image_job(
    id: u64,
    session: Session,
    image_factory: ImageFactory,
    sender: mpsc::Sender<ImageJob>,
    state: Arc<tokio::sync::Mutex<CalculationState>>,
    result: watch::Sender<Option<GetRectanglesResult>>,
) {
    let Ok(permit) = sender.reserve_owned().await else {
        finish_calculation(
            id,
            GetRectanglesResult::ComputationFailed("session image job channel closed".to_owned()),
            state,
            result,
        )
        .await;
        return;
    };
    let image = match tokio::task::spawn_blocking(image_factory).await {
        Ok(Ok(image)) => image,
        Ok(Err(error)) => {
            finish_calculation(
                id,
                GetRectanglesResult::ComputationFailed(error),
                state,
                result,
            )
            .await;
            return;
        }
        Err(error) => {
            finish_calculation(
                id,
                GetRectanglesResult::ComputationFailed(format!(
                    "image conversion task failed: {error}"
                )),
                state,
                result,
            )
            .await;
            return;
        }
    };

    let job = ImageJob {
        id,
        session,
        image,
        result: result.clone(),
    };
    permit.send(job);
}

async fn run_worker(
    mut receiver: mpsc::Receiver<ImageJob>,
    state: Arc<tokio::sync::Mutex<CalculationState>>,
) {
    while let Some(job) = receiver.recv().await {
        let ImageJob {
            id,
            session,
            image,
            result,
        } = job;
        let calculation_result = tokio::spawn(calculate(session, image))
            .await
            .unwrap_or_else(|error| {
                GetRectanglesResult::ComputationFailed(format!(
                    "session calculation task failed: {error}"
                ))
            });
        finish_calculation(id, calculation_result, Arc::clone(&state), result).await;
    }
}

async fn finish_calculation(
    id: u64,
    result: GetRectanglesResult,
    state: Arc<tokio::sync::Mutex<CalculationState>>,
    result_sender: watch::Sender<Option<GetRectanglesResult>>,
) {
    let mut state = state.lock().await;
    if state.active.as_ref().is_some_and(|active| active.id == id) {
        let _ = result_sender.send(Some(result));
        state.active = None;
    }
}

async fn wait_for_result(
    mut receiver: watch::Receiver<Option<GetRectanglesResult>>,
) -> GetRectanglesResult {
    loop {
        if let Some(result) = receiver.borrow_and_update().clone() {
            return result;
        }
        if receiver.changed().await.is_err() {
            return GetRectanglesResult::ComputationFailed(
                "session calculation task stopped unexpectedly".to_owned(),
            );
        }
    }
}

async fn calculate(session: Session, image: WrappedRgbImage) -> GetRectanglesResult {
    use super::funcs::create_complete_image_ascii;
    use super::{
        calculate_eye, calculate_object, calculate_ordinary, deduce_enriched_mosaic,
        deduce_enriched_object,
    };

    let include_complete_image_ascii = match &session {
        Session::Eye(session) => {
            session.basic_params.include_ascii_art()
                && session.basic_params.include_complete_image_ascii()
        }
        Session::Object(session) => {
            session.basic_params.include_ascii_art()
                && session.basic_params.include_complete_image_ascii()
        }
        Session::Ordinary(session) => {
            session.basic_params.include_ascii_art()
                && session.basic_params.include_complete_image_ascii()
        }
    };
    let complete_image_ascii = if include_complete_image_ascii {
        let frame = image.clone();
        match tokio::task::spawn_blocking(move || create_complete_image_ascii(&frame)).await {
            Ok(Ok(ascii_art)) => Some(ascii_art),
            Ok(Err(error)) => return GetRectanglesResult::ComputationFailed(error),
            Err(error) => {
                return GetRectanglesResult::ComputationFailed(format!(
                    "failed to generate complete-frame ASCII art: {error}"
                ));
            }
        }
    } else {
        None
    };

    match session {
        Session::Eye(eye_session) => {
            let result_mode = eye_session.results;
            match calculate_eye(&eye_session, image).await {
                Ok((mosaics, new_cache)) => {
                    {
                        let mut cache = eye_session.cache_state.lock().unwrap();
                        if cache.0 == eye_session.cache_generation {
                            cache.1 = Some(new_cache);
                        }
                    }
                    match tokio::task::spawn_blocking(move || {
                        mosaics
                            .into_iter()
                            .map(|mosaic| {
                                deduce_enriched_mosaic(
                                    mosaic.mosaic(),
                                    mosaic.color().clone(),
                                    mosaic.label().cloned(),
                                    result_mode,
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                    .await
                    {
                        Ok(mosaics) => frame_result(mosaics, complete_image_ascii),
                        Err(error) => GetRectanglesResult::ComputationFailed(format!(
                            "failed to enrich eye calculation result: {error}"
                        )),
                    }
                }
                Err(error) => GetRectanglesResult::ComputationFailed(error),
            }
        }
        Session::Object(object_session) => match calculate_object(&object_session, image).await {
            Ok(mosaics) => {
                let result_mode = object_session.results;
                let show_sub_mosaics = object_session.object_detection_params.show_sub_mosaics;
                let result = tokio::task::spawn_blocking(move || {
                    mosaics
                        .into_iter()
                        .map(|mosaic| {
                            deduce_enriched_object(
                                mosaic.mosaics(),
                                mosaic.color(),
                                mosaic.label(),
                                result_mode,
                                show_sub_mosaics,
                            )
                        })
                        .collect::<Result<Vec<_>, _>>()
                        .map(|groups| groups.into_iter().flatten().collect())
                })
                .await;
                match result {
                    Ok(Ok(mosaics)) => frame_result(mosaics, complete_image_ascii),
                    Ok(Err(error)) => GetRectanglesResult::ComputationFailed(error),
                    Err(error) => GetRectanglesResult::ComputationFailed(format!(
                        "failed to enrich object calculation result: {error}"
                    )),
                }
            }
            Err(error) => GetRectanglesResult::ComputationFailed(error),
        },
        Session::Ordinary(ordinary_session) => {
            let color_filters = ordinary_session.color_filters.clone();
            let mosaics = match tokio::task::spawn_blocking(move || {
                calculate_ordinary(&ordinary_session, &image).map(|mosaics| {
                    mosaics
                        .into_iter()
                        .map(|mosaic| {
                            deduce_enriched_mosaic(
                                mosaic.mosaic(),
                                mosaic.color().clone(),
                                mosaic.label().cloned(),
                                ordinary_session.results,
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .await
            {
                Ok(Ok(mosaics)) if color_filters.is_empty() => mosaics,
                Ok(Ok(mosaics)) if mosaics.is_empty() => mosaics,
                Ok(Ok(mosaics)) => {
                    let nb_threads = match std::thread::available_parallelism() {
                        Ok(count) => count.get(),
                        Err(error) => {
                            return GetRectanglesResult::ComputationFailed(format!(
                                "failed to determine color filtering parallelism: {error}"
                            ));
                        }
                    };
                    match filter_by_color(mosaics, color_filters, nb_threads).await {
                        Ok(mosaics) => mosaics,
                        Err(error) => return GetRectanglesResult::ComputationFailed(error),
                    }
                }
                Ok(Err(error)) => return GetRectanglesResult::ComputationFailed(error),
                Err(error) => {
                    return GetRectanglesResult::ComputationFailed(format!(
                        "ordinary calculation task failed: {error}"
                    ));
                }
            };
            frame_result(mosaics, complete_image_ascii)
        }
    }
}

async fn filter_by_color(
    mosaics: Vec<super::EnrichedMosaic>,
    filters: Vec<super::ColorFilter>,
    nb_threads: usize,
) -> Result<Vec<super::EnrichedMosaic>, String> {
    let chunk_size = mosaics.len().div_ceil(nb_threads);
    let filters = Arc::new(filters);
    let mut mosaics = mosaics.into_iter();
    let mut tasks = tokio::task::JoinSet::new();
    for index in 0..nb_threads {
        let chunk: Vec<_> = mosaics.by_ref().take(chunk_size).collect();
        if chunk.is_empty() {
            break;
        }
        let filters = Arc::clone(&filters);
        tasks.spawn_blocking(move || {
            let matching = chunk
                .into_iter()
                .filter(|mosaic| {
                    filters
                        .iter()
                        .any(|filter| filter.matches(mosaic.average_color))
                })
                .collect::<Vec<_>>();
            (index, matching)
        });
    }
    let mut chunks = Vec::new();
    while let Some(result) = tasks.join_next().await {
        chunks
            .push(result.map_err(|error| format!("failed to join color filtering task: {error}"))?);
    }
    chunks.sort_by_key(|(index, _)| *index);
    Ok(chunks.into_iter().flat_map(|(_, chunk)| chunk).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mosaics::Results;
    use crate::service::{
        BasicParamsInput, EyeParamsInput, Service, TileParamsInput, TraceParamsInput,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Condvar};

    struct DropSignal(Option<tokio::sync::oneshot::Sender<()>>);

    #[tokio::test]
    async fn service_reports_not_started_active_finished_and_independent_sessions() {
        let mut service = ordinary_service();
        service.create_ordinary_session("independent", basic_params(), Results::Absolute);

        assert_eq!(service.is_calculation_active("ordinary").await, Some(false));
        assert_eq!(
            service.is_calculation_active("independent").await,
            Some(false)
        );
        assert_eq!(service.is_calculation_active("missing").await, None);

        let request = service.get_rectangles_request("ordinary").unwrap();
        let calculation = request
            .try_start_with(|| {
                std::thread::sleep(std::time::Duration::from_millis(100));
                Ok(WrappedRgbImage::new_with_color(8, 8, [255, 255, 255]))
            })
            .await
            .unwrap();
        assert_eq!(service.is_calculation_active("ordinary").await, Some(true));
        assert_eq!(
            service.is_calculation_active("independent").await,
            Some(false)
        );

        let _result = calculation.result().await;
        assert_eq!(service.is_calculation_active("ordinary").await, Some(false));
    }

    #[tokio::test]
    async fn color_filter_parallel_chunks_preserve_order_and_match_any_filter() {
        let service = ordinary_service();
        let image = WrappedRgbImage::new_with_color(90, 50, [0, 0, 0]);
        image.fill_polygon(&[(5, 5), (25, 5), (25, 25), (5, 25)], [255, 0, 0]);
        image.fill_circle((60, 25), 12, [0, 255, 0]);
        let mosaics = success(service.get_rectangles("ordinary", image).await);
        assert!(mosaics.len() >= 3);
        let colors: Vec<_> = mosaics.iter().map(|mosaic| mosaic.average_color).collect();
        let zero = super::super::RgbColor {
            red: 0,
            green: 0,
            blue: 0,
        };
        let filters = vec![
            super::super::ColorFilter {
                color: colors[0],
                threshold_for_color: zero,
            },
            super::super::ColorFilter {
                color: colors[2],
                threshold_for_color: zero,
            },
        ];
        let expected: Vec<_> = mosaics
            .iter()
            .filter(|mosaic| {
                filters
                    .iter()
                    .any(|filter| filter.matches(mosaic.average_color))
            })
            .map(mosaic_signature)
            .collect();
        let filtered = filter_by_color(mosaics, filters, 4).await.unwrap();
        assert_eq!(
            filtered.iter().map(mosaic_signature).collect::<Vec<_>>(),
            expected
        );
    }

    #[tokio::test]
    async fn color_filter_uses_request_snapshot_and_can_reject_every_mosaic() {
        use super::super::{AddColorFilterResult, RgbColor};

        let mut service = ordinary_service();
        let old_request = service.get_rectangles_request("ordinary").unwrap();
        let black = RgbColor {
            red: 0,
            green: 0,
            blue: 0,
        };
        assert_eq!(
            service.add_color_filter("ordinary", black, black),
            AddColorFilterResult::Success
        );
        assert_eq!(
            service.add_color_filter("missing", black, black),
            AddColorFilterResult::SessionNotFound
        );
        service.create_three_d_triangle_session("triangle", None);
        assert_eq!(
            service.add_color_filter("triangle", black, black),
            AddColorFilterResult::SessionTypeDoesNotSupportColorFilters
        );
        let image = WrappedRgbImage::new_with_color(32, 32, [255, 255, 255]);
        assert!(
            !success(
                old_request
                    .get_rectangles_with({
                        let image = image.clone();
                        move || Ok(image)
                    })
                    .await
            )
            .is_empty()
        );
        assert!(success(service.get_rectangles("ordinary", image).await).is_empty());
    }

    impl Drop for DropSignal {
        fn drop(&mut self) {
            if let Some(sender) = self.0.take() {
                let _ = sender.send(());
            }
        }
    }

    #[tokio::test]
    async fn concurrent_requests_share_results_and_skip_joined_conversion() {
        let service = ordinary_service();
        let first = service.get_rectangles_request("ordinary").unwrap();
        let joined = service.get_rectangles_request("ordinary").unwrap();
        let first_conversions = Arc::new(AtomicUsize::new(0));
        let joined_conversions = Arc::new(AtomicUsize::new(0));
        let (started_sender, started_receiver) = tokio::sync::oneshot::channel();
        let release_lock = Arc::new((std::sync::Mutex::new(false), Condvar::new()));
        let first_release = Arc::clone(&release_lock);
        let first_count = Arc::clone(&first_conversions);

        let first_task = tokio::spawn(async move {
            first
                .get_rectangles_with(move || {
                    first_count.fetch_add(1, Ordering::SeqCst);
                    let _ = started_sender.send(());
                    let (lock, condvar) = &*first_release;
                    let mut released = lock.lock().unwrap();
                    while !*released {
                        released = condvar.wait(released).unwrap();
                    }
                    Ok(WrappedRgbImage::new_with_color(80, 80, [255, 255, 255]))
                })
                .await
        });
        started_receiver.await.unwrap();

        let joined_count = Arc::clone(&joined_conversions);
        let (joined_dropped_sender, joined_dropped) = tokio::sync::oneshot::channel();
        let joined_drop_signal = DropSignal(Some(joined_dropped_sender));
        let joined_task = tokio::spawn(async move {
            joined
                .get_rectangles_with(move || {
                    let _signal = joined_drop_signal;
                    joined_count.fetch_add(1, Ordering::SeqCst);
                    Ok(WrappedRgbImage::new_with_color(80, 80, [0, 0, 0]))
                })
                .await
        });
        joined_dropped.await.unwrap();
        {
            let (lock, condvar) = &*release_lock;
            *lock.lock().unwrap() = true;
            condvar.notify_all();
        }

        let first_result = first_task.await.unwrap();
        let joined_result = joined_task.await.unwrap();
        let first_mosaics = success(first_result);
        let joined_mosaics = success(joined_result);
        assert_eq!(first_conversions.load(Ordering::SeqCst), 1);
        assert_eq!(joined_conversions.load(Ordering::SeqCst), 0);
        assert_eq!(first_mosaics.len(), joined_mosaics.len());
        assert_eq!(
            first_mosaics
                .iter()
                .map(mosaic_signature)
                .collect::<Vec<_>>(),
            joined_mosaics
                .iter()
                .map(mosaic_signature)
                .collect::<Vec<_>>()
        );
        assert!(!first_mosaics.is_empty());
        assert_eq!(first_mosaics[0].average_color.red, 255);

        let next = service.get_rectangles_request("ordinary").unwrap();
        let next_conversions = Arc::new(AtomicUsize::new(0));
        let next_count = Arc::clone(&next_conversions);
        let next_result = next
            .get_rectangles_with(move || {
                next_count.fetch_add(1, Ordering::SeqCst);
                Ok(WrappedRgbImage::new_with_color(80, 80, [0, 0, 0]))
            })
            .await;
        let next_mosaics = success(next_result);
        assert_eq!(next_conversions.load(Ordering::SeqCst), 1);
        assert!(!next_mosaics.is_empty());
    }

    #[tokio::test]
    async fn cancellation_does_not_cancel_shared_calculation() {
        let service = ordinary_service();
        let owner = service.get_rectangles_request("ordinary").unwrap();
        let waiter = service.get_rectangles_request("ordinary").unwrap();
        let (started_sender, started_receiver) = tokio::sync::oneshot::channel();
        let (waiter_dropped_sender, waiter_dropped) = tokio::sync::oneshot::channel();
        let waiter_drop_signal = DropSignal(Some(waiter_dropped_sender));
        let release_lock = Arc::new((std::sync::Mutex::new(false), Condvar::new()));
        let owner_release = Arc::clone(&release_lock);
        let owner_task = tokio::spawn(async move {
            owner
                .get_rectangles_with(move || {
                    let _ = started_sender.send(());
                    let (lock, condvar) = &*owner_release;
                    let mut released = lock.lock().unwrap();
                    while !*released {
                        released = condvar.wait(released).unwrap();
                    }
                    Ok(WrappedRgbImage::new_with_color(64, 64, [255, 255, 255]))
                })
                .await
        });
        started_receiver.await.unwrap();
        let waiter_task = tokio::spawn(async move {
            waiter
                .get_rectangles_with(move || {
                    let _signal = waiter_drop_signal;
                    Ok(WrappedRgbImage::new_with_color(64, 64, [0, 0, 0]))
                })
                .await
        });
        waiter_dropped.await.unwrap();
        owner_task.abort();
        {
            let (lock, condvar) = &*release_lock;
            *lock.lock().unwrap() = true;
            condvar.notify_all();
        }
        let mosaics = success(waiter_task.await.unwrap());
        assert!(!mosaics.is_empty());
        assert_eq!(mosaics[0].average_color.red, 255);
    }

    #[tokio::test]
    async fn conversion_failure_releases_admission_for_next_frame() {
        let service = ordinary_service();
        let invalid = service.get_rectangles_request("ordinary").unwrap();
        let result = invalid
            .get_rectangles_with(|| Err("invalid image".to_owned()))
            .await;
        assert!(matches!(
            result,
            GetRectanglesResult::ComputationFailed(error) if error == "invalid image"
        ));

        let valid = service.get_rectangles_request("ordinary").unwrap();
        assert!(
            !success(
                valid
                    .get_rectangles_with(|| {
                        Ok(WrappedRgbImage::new_with_color(64, 64, [255, 255, 255]))
                    })
                    .await
            )
            .is_empty()
        );
    }

    #[tokio::test]
    async fn eye_getter_and_delayed_request_refresh_completed_cache() {
        let mut service = Service::new();
        service.create_eye_session(
            "eye",
            BasicParamsInput {
                do_grayscale: false,
                gradient_threshold: 15,
                blur_kernel_size: 0,
                num_mosaic_expansions: 1,
                include_ascii_art: true,
                include_complete_image_ascii: false,
                min_area: 0.0,
                ..Default::default()
            },
            EyeParamsInput {
                tile_params: TileParamsInput {
                    tile_x: 0.5,
                    tile_y: 0.5,
                },
                bucket_delta: 0.25,
                trace_params: TraceParamsInput { num_skeleton: 12 },
                target_similarity: 1.1,
                do_adjust_similarity: true,
            },
            Results::Absolute,
        );
        let delayed_request = service.get_rectangles_request("eye").unwrap();

        assert!(matches!(
            service
                .get_rectangles(
                    "eye",
                    WrappedRgbImage::new_with_color(16, 16, [255, 255, 255])
                )
                .await,
            GetRectanglesResult::Success(_)
        ));
        assert!(
            service
                .get_eye_session("eye")
                .unwrap()
                .cached_previous_mosaics
                .is_some()
        );

        let delayed_result = delayed_request
            .get_rectangles_with(|| Ok(WrappedRgbImage::new_with_color(16, 16, [255, 255, 255])))
            .await;
        let mosaics = success(delayed_result);
        assert!(!mosaics.is_empty());
        assert!(
            mosaics
                .iter()
                .all(|mosaic| mosaic.color == crate::slices::Color::Red)
        );

        let invalidated_request = service.get_rectangles_request("eye").unwrap();
        service.update_basic_params(
            "eye",
            BasicParamsInput {
                do_grayscale: false,
                gradient_threshold: 15,
                blur_kernel_size: 0,
                num_mosaic_expansions: 1,
                include_ascii_art: true,
                include_complete_image_ascii: false,
                min_area: 0.0,
                ..Default::default()
            },
        );
        let invalidated_result = invalidated_request
            .get_rectangles_with(|| Ok(WrappedRgbImage::new_with_color(16, 16, [255, 255, 255])))
            .await;
        let mosaics = success(invalidated_result);
        assert!(!mosaics.is_empty());
        assert!(
            mosaics
                .iter()
                .all(|mosaic| mosaic.color == crate::slices::Color::Red)
        );
        assert!(
            service
                .get_eye_session("eye")
                .unwrap()
                .cached_previous_mosaics
                .is_none()
        );
    }

    #[tokio::test]
    async fn ordinary_calculation_does_not_block_current_thread_runtime() {
        let service = ordinary_service();
        let request = service.get_rectangles_request("ordinary").unwrap();
        let (image_ready_sender, image_ready_receiver) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async move {
            request
                .get_rectangles_with(move || {
                    let _ = image_ready_sender.send(());
                    Ok(WrappedRgbImage::new_with_color(700, 700, [255, 255, 255]))
                })
                .await
        });
        image_ready_receiver.await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        assert!(!task.is_finished());
        assert!(!success(task.await.unwrap()).is_empty());
    }

    fn basic_params() -> BasicParamsInput {
        BasicParamsInput {
            do_grayscale: false,
            gradient_threshold: 15,
            blur_kernel_size: 0,
            num_mosaic_expansions: 1,
            include_ascii_art: true,
            include_complete_image_ascii: false,
            min_area: 0.0,
            ..Default::default()
        }
    }

    fn ordinary_service() -> Service {
        let mut service = Service::new();
        service.create_ordinary_session(
            "ordinary",
            BasicParamsInput {
                do_grayscale: false,
                gradient_threshold: 15,
                blur_kernel_size: 0,
                num_mosaic_expansions: 1,
                include_ascii_art: true,
                include_complete_image_ascii: false,
                min_area: 0.0,
                ..Default::default()
            },
            Results::Absolute,
        );
        service
    }

    fn success(result: GetRectanglesResult) -> Vec<super::super::EnrichedMosaic> {
        match result {
            GetRectanglesResult::Success(frame_result) => frame_result.mosaics,
            GetRectanglesResult::SessionNotFound => panic!("session should exist"),
            GetRectanglesResult::ComputationFailed(error) => panic!("calculation failed: {error}"),
        }
    }

    fn mosaic_signature(mosaic: &super::super::EnrichedMosaic) -> String {
        let top_left = mosaic.bounding_box.get_top_left();
        let bottom_right = mosaic.bounding_box.get_bottom_right();
        let circle_center = mosaic.bounding_circle.center;
        let center = mosaic.center_of_mass;
        let color = match &mosaic.color {
            crate::slices::Color::Red => "red",
            crate::slices::Color::Green => "green",
            crate::slices::Color::Blue => "blue",
        };
        let results = match mosaic.results {
            Results::Absolute => "absolute",
            Results::Relative => "relative",
        };
        let slices: Vec<_> = mosaic
            .slice_matrix
            .iter()
            .map(|line| {
                (
                    line.line_number,
                    line.slices
                        .iter()
                        .map(|slice| (slice.start.x, slice.start.y, slice.end.x, slice.end.y))
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        format!(
            "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{color}|{results}",
            (top_left.x, top_left.y),
            (bottom_right.x, bottom_right.y),
            (circle_center.x, circle_center.y),
            mosaic.bounding_circle.radius,
            (center.x, center.y),
            mosaic.area,
            (
                mosaic.average_color.red,
                mosaic.average_color.green,
                mosaic.average_color.blue
            ),
            mosaic.label,
            mosaic.slice_matrix.len(),
            slices
        )
    }
}
