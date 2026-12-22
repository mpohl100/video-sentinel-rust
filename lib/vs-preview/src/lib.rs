//! Shared frame-submission and calculation lifecycle for preview clients.

use std::sync::{Arc, Mutex, OnceLock};

use tokio::runtime::Runtime;
use tokio::sync::watch;
use vs_core::slices::WrappedRgbImage;
use vs_service::service::{GetRectanglesResult, GetRectanglesSuccess, Service};

static RUNTIME: OnceLock<Result<Arc<Runtime>, String>> = OnceLock::new();

/// Failures produced by the shared preview frame processor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionPreviewError {
    /// The packed RGB data does not match the specified frame dimensions.
    InvalidFrame,
    /// A shared service mutex was poisoned.
    ServiceLockPoisoned,
    /// The requested service session could not be found.
    SessionConfigurationFailed,
    /// The Tokio runtime could not be created.
    RuntimeUnavailable,
    /// The service calculation failed.
    CalculationFailed,
}

impl std::fmt::Display for SessionPreviewError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "preview error: {self:?}")
    }
}

impl std::error::Error for SessionPreviewError {}

#[derive(Default)]
struct PreviewState {
    submitted: bool,
    result: Option<GetRectanglesSuccess>,
    completion: Option<watch::Receiver<bool>>,
    error: Option<String>,
}

/// Submits frames to a caller-configured service session and retrieves completed results.
///
/// The processor does not own or delete the session. A submission made while the service is
/// already calculating is discarded and returns `false`; frames are never queued.
pub struct SessionPreview {
    service: Arc<Mutex<Service>>,
    session_id: String,
    state: Arc<Mutex<PreviewState>>,
}

impl SessionPreview {
    /// Attaches to an existing service session without taking ownership of it.
    ///
    /// # Errors
    /// Returns an error if the service lock is poisoned or the session does not exist.
    pub fn new(
        service: Arc<Mutex<Service>>,
        session_id: impl Into<String>,
    ) -> Result<Self, SessionPreviewError> {
        let session_id = session_id.into();
        let exists = service
            .lock()
            .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?
            .get_rectangles_request(&session_id)
            .is_some();
        if !exists {
            return Err(SessionPreviewError::SessionConfigurationFailed);
        }
        Ok(Self {
            service,
            session_id,
            state: Arc::new(Mutex::new(PreviewState::default())),
        })
    }

    /// Tries to submit one packed RGB frame; returns `false` if a calculation is active.
    ///
    /// # Errors
    /// Returns an error if the frame is invalid or the service cannot accept it.
    pub fn try_set_mat(
        &self,
        width: u32,
        height: u32,
        data: Vec<u8>,
    ) -> Result<bool, SessionPreviewError> {
        runtime()?.block_on(self.try_set_mat_async(width, height, data))
    }

    /// Asynchronously tries to submit one packed RGB frame without blocking the caller's runtime.
    ///
    /// # Errors
    /// Returns an error if the frame is invalid or the service cannot accept it.
    pub async fn try_set_mat_async(
        &self,
        width: u32,
        height: u32,
        data: Vec<u8>,
    ) -> Result<bool, SessionPreviewError> {
        let expected_len = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .and_then(|pixels| pixels.checked_mul(3));
        if expected_len != Some(data.len()) {
            return Err(SessionPreviewError::InvalidFrame);
        }

        let request = {
            let service = self
                .service
                .lock()
                .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?;
            service
                .get_rectangles_request(&self.session_id)
                .ok_or(SessionPreviewError::SessionConfigurationFailed)?
        };
        let calculation = request
            .try_start_with(move || {
                WrappedRgbImage::from_rgb_data(width, height, &data)
                    .map_err(|error| error.to_string())
            })
            .await;
        let Some(calculation) = calculation else {
            self.state
                .lock()
                .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?
                .submitted = true;
            return Ok(false);
        };

        let (completion_sender, completion_receiver) = watch::channel(false);
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?;
            state.submitted = true;
            state.result = None;
            state.error = None;
            state.completion = Some(completion_receiver);
        }
        let state = Arc::clone(&self.state);
        tokio::spawn(async move {
            save_result(&state, calculation.result().await);
            completion_sender.send_replace(true);
        });
        Ok(true)
    }

    /// Returns the latest observed status of the submitted calculation.
    ///
    /// # Errors
    /// Returns an error if the service status cannot be queried.
    pub fn get_frame_calculation_status(
        &self,
    ) -> Result<FrameCalculationStatus, SessionPreviewError> {
        runtime()?.block_on(self.get_frame_calculation_status_async())
    }

    /// Asynchronously returns the latest status of the submitted calculation.
    ///
    /// # Errors
    /// Returns an error if the service status cannot be queried.
    pub async fn get_frame_calculation_status_async(
        &self,
    ) -> Result<FrameCalculationStatus, SessionPreviewError> {
        let submitted = self
            .state
            .lock()
            .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?
            .submitted;
        if !submitted {
            return Ok(FrameCalculationStatus::NotStarted);
        }
        let request = {
            let service = self
                .service
                .lock()
                .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?;
            service
                .get_rectangles_request(&self.session_id)
                .ok_or(SessionPreviewError::SessionConfigurationFailed)?
        };
        let active = request.is_calculation_active().await;
        if !active {
            let mut completion = self
                .state
                .lock()
                .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?
                .completion
                .clone();
            if let Some(receiver) = completion.as_mut() {
                while !*receiver.borrow_and_update() {
                    if receiver.changed().await.is_err() {
                        return Err(SessionPreviewError::CalculationFailed);
                    }
                }
            }
        }
        Ok(if active {
            FrameCalculationStatus::InProgress
        } else {
            FrameCalculationStatus::Done
        })
    }

    /// Takes the result once the calculation has completed.
    ///
    /// # Errors
    /// Returns an error when the service calculation failed.
    pub fn take_completed_result(
        &self,
    ) -> Result<Option<GetRectanglesSuccess>, SessionPreviewError> {
        runtime()?.block_on(self.take_completed_result_async())
    }

    /// Asynchronously takes the result once the calculation has completed.
    ///
    /// # Errors
    /// Returns an error when the service calculation failed.
    pub async fn take_completed_result_async(
        &self,
    ) -> Result<Option<GetRectanglesSuccess>, SessionPreviewError> {
        if self.get_frame_calculation_status_async().await? != FrameCalculationStatus::Done {
            return Ok(None);
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| SessionPreviewError::ServiceLockPoisoned)?;
        if state.error.is_some() {
            return Err(SessionPreviewError::CalculationFailed);
        }
        Ok(state.result.take())
    }

    /// Returns the detailed error from the last calculation, if one occurred.
    ///
    /// # Errors
    /// Returns an error if the shared state lock is poisoned.
    pub fn get_last_error(&self) -> Result<Option<String>, SessionPreviewError> {
        self.state
            .lock()
            .map(|state| state.error.clone())
            .map_err(|_| SessionPreviewError::ServiceLockPoisoned)
    }
}

/// The calculation state observed for a preview session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameCalculationStatus {
    /// No frame has been submitted.
    NotStarted,
    /// A service calculation is active.
    InProgress,
    /// The last submitted calculation has finished.
    Done,
}

fn runtime() -> Result<Arc<Runtime>, SessionPreviewError> {
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map(Arc::new)
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .cloned()
        .map_err(|_| SessionPreviewError::RuntimeUnavailable)
}

fn save_result(state: &Mutex<PreviewState>, result: GetRectanglesResult) {
    let mut state = match state.lock() {
        Ok(state) => state,
        Err(poisoned) => poisoned.into_inner(),
    };
    match result {
        GetRectanglesResult::Success(frame_result) => {
            state.result = Some(frame_result);
            state.error = None;
        }
        GetRectanglesResult::SessionNotFound => {
            state.error = Some("service session disappeared during calculation".to_owned());
            state.result = None;
        }
        GetRectanglesResult::ComputationFailed(message) => {
            state.error = Some(message);
            state.result = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vs_imaging::mosaics::Results;
    use vs_service::service::{BasicParamsInput, CreateOrdinarySessionResult};

    fn configured_service() -> Arc<Mutex<Service>> {
        let service = Arc::new(Mutex::new(Service::new()));
        let result = service.lock().unwrap().create_ordinary_session(
            "caller-owned-session",
            BasicParamsInput {
                do_grayscale: false,
                gradient_threshold: 15,
                blur_kernel_size: 0,
                num_mosaic_expansions: 1,
                include_ascii_art: false,
                include_complete_image_ascii: false,
                min_area: 0.0,
                ..Default::default()
            },
            Results::Absolute,
        );
        assert!(matches!(result, CreateOrdinarySessionResult::Success));
        service
    }

    #[test]
    fn processor_returns_results_without_deleting_the_callers_session() {
        let service = configured_service();
        let preview = SessionPreview::new(Arc::clone(&service), "caller-owned-session").unwrap();
        assert!(preview.try_set_mat(2, 2, vec![128; 12]).unwrap());

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while preview.get_frame_calculation_status().unwrap() == FrameCalculationStatus::InProgress
        {
            assert!(
                std::time::Instant::now() < deadline,
                "calculation timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(preview.take_completed_result().unwrap().is_some());

        drop(preview);
        assert!(
            service
                .lock()
                .unwrap()
                .get_rectangles_request("caller-owned-session")
                .is_some()
        );
    }

    #[test]
    fn processor_rejects_mismatched_rgb_frame_dimensions() {
        let service = configured_service();
        let preview = SessionPreview::new(service, "caller-owned-session").unwrap();
        assert_eq!(
            preview.try_set_mat(2, 2, vec![0; 3]),
            Err(SessionPreviewError::InvalidFrame)
        );
    }
}
