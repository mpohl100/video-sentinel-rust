//! Preview-class implementations backed by the Rust service.
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::runtime::Runtime;
use tokio::sync::watch;
use vs_core::math::Vec2D;
use vs_imaging::mosaics::Results;
use vs_imaging::slices::{Color, Rectangle, WrappedRgbImage};
use vs_service::service::{
    AddObjectToBeDetectedResult, BasicParamsInput, CreateEyeSessionResult,
    CreateObjectSessionResult, CreateOrdinarySessionResult, DeleteReferenceObjectResult,
    EyeParamsInput, GetRectanglesResult, ObjectDetectionParamsInput, Service, TileParamsInput,
    TraceParamsInput,
};

static NEXT_SESSION: AtomicU64 = AtomicU64::new(0);
static RUNTIME: OnceLock<Result<Arc<Runtime>, String>> = OnceLock::new();

/// C++ frame calculation state mapped to Rust-style variants.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FrameCalculationStatus {
    /// No frame has been submitted.
    #[default]
    NotStarted,
    /// The service calculation is active.
    InProgress,
    /// A submitted calculation has finished.
    Done,
}
/// C++ rectangle query state mapped to Rust-style variants.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RectanglesQueryStatus {
    /// Results have not been requested.
    #[default]
    NotRequested,
    /// Results have been requested.
    Requested,
}
/// Rectangle color exposed to Kotlin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreviewColor {
    /// Red scanner color.
    Red,
    /// Green mosaic color.
    Green,
    /// Blue mosaic color.
    Blue,
}
/// Enriched result type exposed to Kotlin.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreviewMosaicType {
    /// One detected mosaic.
    Mosaic,
    /// One aggregate object detection.
    Object,
}
/// Preview operation failures exposed over the FFI.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreviewError {
    /// Invalid packed RGB frame.
    InvalidFrame,
    /// A shared service mutex was poisoned.
    ServiceLockPoisoned,
    /// The requested service session could not be configured.
    SessionConfigurationFailed,
    /// An ASCII-art color-map key is not exactly one character.
    InvalidColorMap,
    /// The Tokio runtime could not be created.
    RuntimeUnavailable,
    /// The service reported a computation failure.
    CalculationFailed,
}
impl std::fmt::Display for PreviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "preview error: {self:?}")
    }
}
impl std::error::Error for PreviewError {}
impl Default for VideoSentinelService {
    fn default() -> Self {
        Self::new()
    }
}

/// Returns the C++ uppercase representation of a frame status.
#[must_use]
pub fn to_string(status: FrameCalculationStatus) -> String {
    match status {
        FrameCalculationStatus::NotStarted => "NOT_STARTED",
        FrameCalculationStatus::InProgress => "IN_PROGRESS",
        FrameCalculationStatus::Done => "DONE",
    }
    .to_owned()
}

/// Basic session settings directly supported by Service.
#[derive(Clone, Copy, Debug)]
pub struct BasicPreviewParams {
    /// Enable grayscale preprocessing.
    pub do_grayscale: bool,
    /// Gradient threshold forwarded to Service.
    pub gradient_threshold: u8,
    /// Square RGB blur kernel size; zero disables blur.
    pub blur_kernel_size: u32,
    /// Number of slice-matrix expansions applied when constructing mosaics.
    pub num_mosaic_expansions: u32,
    /// Include ASCII art in preview results; defaults to false.
    pub include_ascii_art: Option<bool>,
    /// Include whole-frame ASCII when ASCII art is enabled; defaults to true.
    pub include_complete_image_ascii: Option<bool>,
    /// Minimum slice mass required for a mosaic; defaults to zero.
    pub min_area: Option<f64>,
}
impl From<BasicPreviewParams> for BasicParamsInput {
    fn from(p: BasicPreviewParams) -> Self {
        Self {
            do_grayscale: p.do_grayscale,
            gradient_threshold: p.gradient_threshold,
            blur_kernel_size: p.blur_kernel_size,
            num_mosaic_expansions: p.num_mosaic_expansions,
            include_ascii_art: p.include_ascii_art.unwrap_or(false),
            include_complete_image_ascii: p.include_complete_image_ascii.unwrap_or(true),
            min_area: p.min_area.unwrap_or(0.0),
        }
    }
}
/// Eye-session settings directly supported by Service.
#[derive(Clone, Copy, Debug)]
pub struct EyePreviewParams {
    /// Horizontal tile proportion.
    pub tile_x: f64,
    /// Vertical tile proportion.
    pub tile_y: f64,
    /// Eye bucket delta.
    pub bucket_delta: f64,
    /// Skeleton count.
    pub num_skeleton: u64,
    /// Target similarity threshold.
    pub target_similarity: f64,
    /// Weight similarity by closeness; defaults to true when absent.
    pub do_adjust_similarity: Option<bool>,
}
impl TryFrom<EyePreviewParams> for EyeParamsInput {
    type Error = PreviewError;
    fn try_from(p: EyePreviewParams) -> Result<Self, Self::Error> {
        Ok(Self {
            tile_params: TileParamsInput {
                tile_x: p.tile_x,
                tile_y: p.tile_y,
            },
            bucket_delta: p.bucket_delta,
            trace_params: TraceParamsInput {
                num_skeleton: usize::try_from(p.num_skeleton)
                    .map_err(|_| PreviewError::SessionConfigurationFailed)?,
            },
            target_similarity: p.target_similarity,
            do_adjust_similarity: p.do_adjust_similarity.unwrap_or(true),
        })
    }
}
/// Object-session settings directly supported by Service.
#[derive(Clone, Copy, Debug)]
pub struct ObjectPreviewParams {
    /// Horizontal tile proportion.
    pub tile_x: f64,
    /// Vertical tile proportion.
    pub tile_y: f64,
    /// Object bucket delta.
    pub bucket_delta: f64,
    /// Skeleton count.
    pub num_skeleton: u64,
    /// Target similarity threshold.
    pub target_similarity: f64,
    /// Weight similarity by closeness; defaults to true when absent.
    pub do_adjust_similarity: Option<bool>,
    /// Include detected child mosaics as top-level rectangles.
    pub show_sub_mosaics: Option<bool>,
}
impl TryFrom<ObjectPreviewParams> for ObjectDetectionParamsInput {
    type Error = PreviewError;
    fn try_from(p: ObjectPreviewParams) -> Result<Self, Self::Error> {
        Ok(Self {
            tile_params: TileParamsInput {
                tile_x: p.tile_x,
                tile_y: p.tile_y,
            },
            bucket_delta: p.bucket_delta,
            trace_params: TraceParamsInput {
                num_skeleton: usize::try_from(p.num_skeleton)
                    .map_err(|_| PreviewError::SessionConfigurationFailed)?,
            },
            target_similarity: p.target_similarity,
            do_adjust_similarity: p.do_adjust_similarity.unwrap_or(true),
            show_sub_mosaics: p.show_sub_mosaics.unwrap_or(true),
        })
    }
}
/// Service-supported reference object input; nonempty ASCII art has precedence.
#[derive(Clone, Debug)]
pub struct ReferenceObjectInput {
    /// Reference ID, also used as result label.
    pub object_id: String,
    /// ASCII-art reference accepted by Service.
    pub ascii_art: String,
    /// Optional per-character RGB colors for ASCII-art references.
    pub color_map: HashMap<String, PreviewRgbColor>,
    /// RGB image width.
    pub image_width: u32,
    /// RGB image height.
    pub image_height: u32,
    /// Packed RGB image bytes.
    pub image_rgb: Vec<u8>,
    /// Rectangle left coordinate.
    pub rectangle_x: f64,
    /// Rectangle top coordinate.
    pub rectangle_y: f64,
    /// Rectangle width.
    pub rectangle_width: f64,
    /// Rectangle height.
    pub rectangle_height: f64,
    /// Optional maximum number of comparison mosaics; zero or absent includes all.
    pub include_biggest_mosaics_number: Option<u32>,
}

fn service_mosaic_limit(limit: Option<u32>) -> Result<Option<usize>, PreviewError> {
    limit
        .map(|number| usize::try_from(number).map_err(|_| PreviewError::SessionConfigurationFailed))
        .transpose()
}

/// RGB color exposed in preview mosaic metadata.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PreviewRgbColor {
    /// Red channel.
    pub red: u8,
    /// Green channel.
    pub green: u8,
    /// Blue channel.
    pub blue: u8,
}

/// ASCII-art representation of a mosaic and its character colors.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewAsciiArt {
    /// Newline-separated ASCII pixel rows.
    pub ascii_str: String,
    /// RGB colors keyed by ASCII character.
    pub color_map: HashMap<String, PreviewRgbColor>,
}

/// Rectangle and color record returned to Kotlin.
#[derive(Clone, Debug)]
pub struct PreviewRectangle {
    /// Left coordinate.
    pub x: f64,
    /// Top coordinate.
    pub y: f64,
    /// Rectangle width.
    pub width: f64,
    /// Rectangle height.
    pub height: f64,
    /// Service label, empty if absent.
    pub label: String,
    /// Service mosaic color.
    pub color: PreviewColor,
    /// Enriched result type; absent for synthetic scanner rectangles.
    pub mosaic_type: Option<PreviewMosaicType>,
    /// Per-instance enriched result identity; absent for synthetic scanner rectangles.
    pub uuid: Option<String>,
    /// Average RGB color of the mosaic, absent for the scanning rectangle.
    pub average_color: Option<PreviewRgbColor>,
    /// Optional ASCII mosaic metadata.
    pub ascii_art: Option<PreviewAsciiArt>,
}
/// Shared service handle; preview classes use the same Arc<Mutex<Service>>.
pub struct VideoSentinelService {
    /// Shared mutable service instance.
    service: Arc<Mutex<Service>>,
}
impl VideoSentinelService {
    /// Creates an empty service instance.
    #[must_use]
    pub fn new() -> Self {
        Self {
            service: Arc::new(Mutex::new(Service::new())),
        }
    }

    /// Returns the shared service handle used by Rust-native preview constructors.
    #[must_use]
    pub fn shared_service(&self) -> Arc<Mutex<Service>> {
        Arc::clone(&self.service)
    }
}
/// Converts an FFI wrapper or a native shared handle into the service shared by previews.
pub trait IntoSharedService {
    /// Returns the shared service mutex.
    fn into_shared_service(self) -> Arc<Mutex<Service>>;
}
impl IntoSharedService for Arc<VideoSentinelService> {
    fn into_shared_service(self) -> Arc<Mutex<Service>> {
        self.shared_service()
    }
}
impl IntoSharedService for Arc<Mutex<Service>> {
    fn into_shared_service(self) -> Arc<Mutex<Service>> {
        self
    }
}

/// Per-preview local output and lifecycle state.
#[derive(Default)]
struct PreviewState {
    /// Whether a frame request has been submitted.
    submitted: bool,
    /// Latest status observed from the service.
    status: FrameCalculationStatus,
    /// Last rectangle-query transition.
    query: RectanglesQueryStatus,
    /// Results from the last completed calculation.
    rectangles: Vec<PreviewRectangle>,
    /// Whole-frame ASCII from the last completed calculation.
    complete_image_ascii: Option<PreviewAsciiArt>,
    /// Signal used to ensure local results are stored before reporting completion.
    completion: Option<watch::Receiver<bool>>,
    /// Detailed failure message from the service.
    error: Option<String>,
}
/// Shared session-backed implementation for preview classes.
struct PreviewCore {
    /// Shared service used by this preview session.
    service: Arc<Mutex<Service>>,
    /// Unique session identifier configured for this preview.
    session_id: String,
    /// Local lifecycle and service result snapshot.
    state: Arc<Mutex<PreviewState>>,
    /// Dimensions of the latest valid frame.
    frame_dimensions: Mutex<Option<(u32, u32)>>,
    /// Configured relative scanner rectangle, when this preview supports scanning.
    red_rectangle: Mutex<Option<PreviewRectangle>>,
}
impl PreviewCore {
    /// Creates the common implementation for one configured service session.
    fn new(
        service: Arc<Mutex<Service>>,
        session_id: String,
        red_rectangle: Option<PreviewRectangle>,
    ) -> Self {
        Self {
            service,
            session_id,
            state: Arc::new(Mutex::new(PreviewState::default())),
            frame_dimensions: Mutex::new(None),
            red_rectangle: Mutex::new(red_rectangle),
        }
    }
    /// Converts admitted RGB data and submits it to the service session.
    fn set_mat(&self, width: u32, height: u32, data: Vec<u8>) -> Result<(), PreviewError> {
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?;
            state.query = RectanglesQueryStatus::NotRequested;
            state.error = None;
        }
        let expected_len = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .and_then(|height| width.checked_mul(height))
            })
            .and_then(|pixels| pixels.checked_mul(3));
        if expected_len != Some(data.len()) {
            return Err(PreviewError::InvalidFrame);
        }
        *self
            .frame_dimensions
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)? = Some((width, height));
        let request = {
            let service = self
                .service
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?;
            service
                .get_rectangles_request(&self.session_id)
                .ok_or(PreviewError::SessionConfigurationFailed)?
        };
        let calculation = runtime()?.block_on(async move {
            request
                .try_start_with(move || {
                    WrappedRgbImage::from_rgb_data(width, height, &data)
                        .map_err(|error| error.to_string())
                })
                .await
        });
        let Some(calculation) = calculation else {
            let mut state = self
                .state
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?;
            state.submitted = true;
            state.status = FrameCalculationStatus::InProgress;
            return Ok(());
        };
        let (completion_sender, completion_receiver) = watch::channel(false);
        {
            let mut state = self
                .state
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?;
            state.submitted = true;
            state.status = FrameCalculationStatus::InProgress;
            state.completion = Some(completion_receiver);
        }
        let state = Arc::clone(&self.state);
        runtime()?.spawn(async move {
            save_result(&state, calculation.result().await);
            completion_sender.send_replace(true);
        });
        Ok(())
    }
    /// Queries service activity and waits for local result storage after completion.
    fn update_status(&self) -> Result<FrameCalculationStatus, PreviewError> {
        let submitted = self
            .state
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?
            .submitted;
        if !submitted {
            return Ok(FrameCalculationStatus::NotStarted);
        }
        let request = {
            let service = self
                .service
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?;
            service
                .get_rectangles_request(&self.session_id)
                .ok_or(PreviewError::SessionConfigurationFailed)?
        };
        let active = runtime()?.block_on(request.is_calculation_active());
        if !active {
            let mut completion = self
                .state
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .completion
                .clone();
            if let Some(receiver) = completion.as_mut() {
                runtime()?.block_on(async {
                    while !*receiver.borrow_and_update() {
                        if receiver.changed().await.is_err() {
                            return Err(PreviewError::CalculationFailed);
                        }
                    }
                    Ok(())
                })?;
            }
        }
        let status = if active {
            FrameCalculationStatus::InProgress
        } else {
            FrameCalculationStatus::Done
        };
        self.state
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?
            .status = status;
        Ok(status)
    }
    /// Marks results requested and appends the configured scanner rectangle when present.
    fn get_all_rectangles(&self) -> Result<Vec<PreviewRectangle>, PreviewError> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        state.query = RectanglesQueryStatus::Requested;
        if state.error.is_some() {
            return Err(PreviewError::CalculationFailed);
        }
        let mut rectangles = state.rectangles.clone();
        drop(state);
        if let Some(red_rectangle) = self.configured_red_rectangle() {
            let frame_dimensions = self.frame_dimensions();
            rectangles.push(
                frame_dimensions.map_or(red_rectangle.clone(), |(width, height)| {
                    scale_relative_rectangle(&red_rectangle, width, height)
                }),
            );
        }
        Ok(rectangles)
    }
    fn get_complete_image_ascii(&self) -> Result<Option<PreviewAsciiArt>, PreviewError> {
        let state = self
            .state
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if state.error.is_some() {
            return Err(PreviewError::CalculationFailed);
        }
        Ok(state.complete_image_ascii.clone())
    }
    /// Reads the local rectangles-query transition.
    fn query_status(&self) -> Result<RectanglesQueryStatus, PreviewError> {
        self.state
            .lock()
            .map(|state| state.query)
            .map_err(|_| PreviewError::ServiceLockPoisoned)
    }
    /// Returns the detailed error from the last service calculation.
    fn last_error(&self) -> Result<Option<String>, PreviewError> {
        self.state
            .lock()
            .map(|state| state.error.clone())
            .map_err(|_| PreviewError::ServiceLockPoisoned)
    }
    /// Returns the configured scanner rectangle, when present.
    fn configured_red_rectangle(&self) -> Option<PreviewRectangle> {
        match self.red_rectangle.lock() {
            Ok(rectangle) => rectangle.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
    fn frame_dimensions(&self) -> Option<(u32, u32)> {
        match self.frame_dimensions.lock() {
            Ok(dimensions) => *dimensions,
            Err(poisoned) => *poisoned.into_inner(),
        }
    }
    /// Returns the frame-scaled rectangle, or its relative configuration before a frame.
    fn red_rectangle(&self) -> PreviewRectangle {
        let rectangle = self
            .configured_red_rectangle()
            .unwrap_or_else(default_red_rectangle);
        self.frame_dimensions()
            .map_or(rectangle.clone(), |(width, height)| {
                scale_relative_rectangle(&rectangle, width, height)
            })
    }
}
impl Drop for PreviewCore {
    fn drop(&mut self) {
        remove_session(&self.service, &self.session_id);
    }
}

/// Creates a unique name for a service-owned session.
fn session_id(prefix: &str) -> String {
    format!("{prefix}-{}", NEXT_SESSION.fetch_add(1, Ordering::Relaxed))
}
/// Creates the internal Tokio runtime used for service futures.
fn runtime() -> Result<Arc<Runtime>, PreviewError> {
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
        .map_err(|_| PreviewError::RuntimeUnavailable)
}
/// Returns the red 1×1 default used before a scanner receives a frame.
fn default_red_rectangle() -> PreviewRectangle {
    PreviewRectangle {
        x: 0.0,
        y: 0.0,
        width: 1.0,
        height: 1.0,
        label: String::new(),
        color: PreviewColor::Red,
        mosaic_type: None,
        uuid: None,
        average_color: None,
        ascii_art: None,
    }
}
/// Converts a normalized rectangle into image-pixel coordinates.
fn scale_relative_rectangle(
    rectangle: &PreviewRectangle,
    frame_width: u32,
    frame_height: u32,
) -> PreviewRectangle {
    PreviewRectangle {
        x: rectangle.x * f64::from(frame_width),
        y: rectangle.y * f64::from(frame_height),
        width: rectangle.width * f64::from(frame_width),
        height: rectangle.height * f64::from(frame_height),
        label: rectangle.label.clone(),
        color: rectangle.color,
        mosaic_type: rectangle.mosaic_type,
        uuid: rectangle.uuid.clone(),
        average_color: rectangle.average_color,
        ascii_art: rectangle.ascii_art.clone(),
    }
}
/// Converts enriched service mosaics into their public rectangle records.
fn convert_rectangles(mosaics: Vec<vs_service::service::EnrichedMosaic>) -> Vec<PreviewRectangle> {
    mosaics
        .into_iter()
        .map(|mosaic| {
            let point = mosaic.bounding_box.get_top_left();
            let color = match mosaic.color {
                Color::Red => PreviewColor::Red,
                Color::Green => PreviewColor::Green,
                Color::Blue => PreviewColor::Blue,
            };
            PreviewRectangle {
                x: point.x,
                y: point.y,
                width: mosaic.bounding_box.get_width(),
                height: mosaic.bounding_box.get_height(),
                label: mosaic.label.unwrap_or_default(),
                color,
                mosaic_type: Some(match mosaic.mosaic_type {
                    vs_service::service::MosaicType::Mosaic => PreviewMosaicType::Mosaic,
                    vs_service::service::MosaicType::Object => PreviewMosaicType::Object,
                }),
                uuid: Some(mosaic.uuid.to_string()),
                average_color: Some(PreviewRgbColor {
                    red: mosaic.average_color.red,
                    green: mosaic.average_color.green,
                    blue: mosaic.average_color.blue,
                }),
                ascii_art: mosaic.ascii_art.map(|ascii_art| PreviewAsciiArt {
                    ascii_str: ascii_art.ascii_str,
                    color_map: ascii_art
                        .color_map
                        .into_iter()
                        .map(|(key, color)| {
                            (
                                key.to_string(),
                                PreviewRgbColor {
                                    red: color.red,
                                    green: color.green,
                                    blue: color.blue,
                                },
                            )
                        })
                        .collect(),
                }),
            }
        })
        .collect()
}
/// Saves service results and preserves calculation failures for callers.
fn save_result(state: &Mutex<PreviewState>, result: GetRectanglesResult) {
    let mut state = match state.lock() {
        Ok(state) => state,
        Err(poisoned) => poisoned.into_inner(),
    };
    match result {
        GetRectanglesResult::Success(frame_result) => {
            state.rectangles = convert_rectangles(frame_result.mosaics);
            state.complete_image_ascii = frame_result
                .complete_image_ascii
                .map(convert_preview_ascii_art);
            state.error = None;
        }
        GetRectanglesResult::SessionNotFound => {
            state.error = Some("service session disappeared during calculation".to_owned());
        }
        GetRectanglesResult::ComputationFailed(message) => state.error = Some(message),
    }
}
fn convert_preview_ascii_art(ascii_art: vs_service::service::AsciiArt) -> PreviewAsciiArt {
    PreviewAsciiArt {
        ascii_str: ascii_art.ascii_str,
        color_map: ascii_art
            .color_map
            .into_iter()
            .map(|(key, color)| {
                (
                    key.to_string(),
                    PreviewRgbColor {
                        red: color.red,
                        green: color.green,
                        blue: color.blue,
                    },
                )
            })
            .collect(),
    }
}
/// Configures an ordinary session and returns its generated identifier.
fn create_ordinary(
    service: &Mutex<Service>,
    basic: BasicPreviewParams,
) -> Result<String, PreviewError> {
    let id = session_id("preview-ordinary");
    let result = service
        .lock()
        .map_err(|_| PreviewError::ServiceLockPoisoned)?
        .create_ordinary_session(&id, basic.into(), Results::Absolute);
    if matches!(result, CreateOrdinarySessionResult::Success) {
        Ok(id)
    } else {
        Err(PreviewError::SessionConfigurationFailed)
    }
}
/// Configures an eye session and returns its generated identifier.
fn create_eye(
    service: &Mutex<Service>,
    basic: BasicPreviewParams,
    eye: EyePreviewParams,
) -> Result<String, PreviewError> {
    let id = session_id("preview-eye");
    let result = service
        .lock()
        .map_err(|_| PreviewError::ServiceLockPoisoned)?
        .create_eye_session(
            &id,
            basic.into(),
            EyeParamsInput::try_from(eye)?,
            Results::Absolute,
        );
    if matches!(result, CreateEyeSessionResult::Success) {
        Ok(id)
    } else {
        Err(PreviewError::SessionConfigurationFailed)
    }
}
/// Configures an object session and returns its generated identifier.
fn create_object(
    service: &Mutex<Service>,
    basic: BasicPreviewParams,
    params: ObjectPreviewParams,
) -> Result<String, PreviewError> {
    let id = session_id("preview-object");
    let result = service
        .lock()
        .map_err(|_| PreviewError::ServiceLockPoisoned)?
        .create_object_session(
            &id,
            basic.into(),
            ObjectDetectionParamsInput::try_from(params)?,
            Results::Absolute,
        );
    if matches!(result, CreateObjectSessionResult::Success) {
        Ok(id)
    } else {
        Err(PreviewError::SessionConfigurationFailed)
    }
}

/// Deletes a preview-owned session during teardown or failed construction.
fn remove_session(service: &Mutex<Service>, id: &str) {
    let mut service = match service.lock() {
        Ok(service) => service,
        Err(poisoned) => poisoned.into_inner(),
    };
    let _deletion_result = service.delete_session(id);
}

/// Adds an ASCII-art or image-backed reference through the service API.
fn add_reference(
    service: &Mutex<Service>,
    id: &str,
    reference: &ReferenceObjectInput,
) -> Result<(), PreviewError> {
    let include_biggest_mosaics_number =
        service_mosaic_limit(reference.include_biggest_mosaics_number)?;
    let mut service = service
        .lock()
        .map_err(|_| PreviewError::ServiceLockPoisoned)?;
    let result = if reference.ascii_art.is_empty() {
        let image = WrappedRgbImage::from_rgb_data(
            reference.image_width,
            reference.image_height,
            &reference.image_rgb,
        )
        .map_err(|_| PreviewError::InvalidFrame)?;
        let rect = Rectangle::new_from_dims(
            Vec2D::new(reference.rectangle_x, reference.rectangle_y),
            reference.rectangle_width,
            reference.rectangle_height,
        );
        service.add_object_to_be_detected_as_image(
            id,
            &reference.object_id,
            &image,
            rect,
            include_biggest_mosaics_number,
        )
    } else {
        let colors = reference
            .color_map
            .iter()
            .map(|(key, color)| {
                let mut characters = key.chars();
                let character = characters
                    .next()
                    .filter(|_| characters.next().is_none())
                    .ok_or(PreviewError::InvalidColorMap)?;
                Ok((character, [color.red, color.green, color.blue]))
            })
            .collect::<Result<BTreeMap<_, _>, PreviewError>>()?;
        service.add_object_to_be_detected_as_ascii_art_with_colors(
            id,
            &reference.object_id,
            &reference.ascii_art,
            &colors,
            include_biggest_mosaics_number,
        )
    };
    if matches!(result, AddObjectToBeDetectedResult::Success) {
        Ok(())
    } else {
        Err(PreviewError::SessionConfigurationFailed)
    }
}

/// Ordinary preview using a Rust service ordinary session.
pub struct VideoPreview {
    /// Shared calculation core.
    core: PreviewCore,
}
impl VideoPreview {
    #[allow(clippy::needless_pass_by_value)]
    /// Creates one ordinary session for this preview.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn new(
        service: impl IntoSharedService,
        basic: BasicPreviewParams,
    ) -> Result<Self, PreviewError> {
        let service = service.into_shared_service();
        let id = create_ordinary(&service, basic)?;
        Ok(Self {
            core: PreviewCore::new(service, id, None),
        })
    }
}
/// Eye preview using a Rust service eye session.
pub struct EyePreview {
    /// Shared calculation core.
    core: PreviewCore,
}
impl EyePreview {
    #[allow(clippy::needless_pass_by_value)]
    /// Creates one eye session for this preview.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn new(
        service: impl IntoSharedService,
        basic: BasicPreviewParams,
        eye: EyePreviewParams,
    ) -> Result<Self, PreviewError> {
        let service = service.into_shared_service();
        let id = create_eye(&service, basic, eye)?;
        Ok(Self {
            core: PreviewCore::new(service, id, None),
        })
    }
    /// Updates the supported eye-session parameters in Service.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn update_eye_params(&self, params: EyePreviewParams) -> Result<(), PreviewError> {
        let input = EyeParamsInput::try_from(params)?;
        let result = self
            .core
            .service
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?
            .update_eye_params(&self.core.session_id, input);
        if matches!(result, vs_service::service::EyeParamsUpdateResult::Success) {
            Ok(())
        } else {
            Err(PreviewError::SessionConfigurationFailed)
        }
    }
}
/// Eye preview that also returns its configured red scanning rectangle.
pub struct ScanningPreview {
    /// Shared calculation core.
    core: PreviewCore,
}
impl ScanningPreview {
    #[allow(clippy::needless_pass_by_value)]
    /// Creates one eye session with a red rectangle normalized to frame dimensions.
    /// The rectangle's `x` and `width` are fractions of frame width; `y` and `height` are
    /// fractions of frame height.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn new(
        service: impl IntoSharedService,
        basic: BasicPreviewParams,
        eye: EyePreviewParams,
        red_rectangle: PreviewRectangle,
    ) -> Result<Self, PreviewError> {
        let service = service.into_shared_service();
        let id = create_eye(&service, basic, eye)?;
        Ok(Self {
            core: PreviewCore::new(service, id, Some(red_rectangle)),
        })
    }
    #[allow(clippy::needless_pass_by_value)]
    /// Submits an RGB frame while preserving the configured red rectangle.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn set_mat(&self, width: u32, height: u32, data: Vec<u8>) -> Result<(), PreviewError> {
        self.core.set_mat(width, height, data)
    }
    /// Updates the supported eye-session parameters in Service.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn update_eye_params(&self, params: EyePreviewParams) -> Result<(), PreviewError> {
        let input = EyeParamsInput::try_from(params)?;
        let result = self
            .core
            .service
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?
            .update_eye_params(&self.core.session_id, input);
        if matches!(result, vs_service::service::EyeParamsUpdateResult::Success) {
            Ok(())
        } else {
            Err(PreviewError::SessionConfigurationFailed)
        }
    }
    /// Returns eye rectangles and the red rectangle scaled to the latest valid frame dimensions.
    /// Before a frame is submitted, the configured relative rectangle is returned unchanged.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_all_rectangles(&self) -> Result<Vec<PreviewRectangle>, PreviewError> {
        self.core.get_all_rectangles()
    }
    /// Returns complete-frame ASCII from the most recent calculation, if enabled.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_complete_image_ascii(&self) -> Result<Option<PreviewAsciiArt>, PreviewError> {
        self.core.get_complete_image_ascii()
    }
    /// Returns the red rectangle in frame coordinates, or its relative configuration beforehand.
    pub fn get_red_rectangle(&self) -> PreviewRectangle {
        self.core.red_rectangle()
    }
}
/// Single-reference object preview; this is the declaration name in SingleObjectPreview.h.
pub struct SingleShapePreview {
    /// Shared calculation core.
    core: PreviewCore,
}
impl SingleShapePreview {
    /// Creates an empty object session for the combined scanned-object view.
    fn new_empty(
        service: Arc<Mutex<Service>>,
        basic: BasicPreviewParams,
        params: ObjectPreviewParams,
    ) -> Result<Self, PreviewError> {
        let id = create_object(&service, basic, params)?;
        Ok(Self {
            core: PreviewCore::new(service, id, None),
        })
    }
    /// Replaces the scanned reference with the last RGB frame and relative red rectangle.
    fn set_scanned_reference(
        &self,
        width: u32,
        height: u32,
        data: &[u8],
        red_rectangle: &PreviewRectangle,
        include_biggest_mosaics_number: Option<usize>,
    ) -> Result<(), PreviewError> {
        let image = WrappedRgbImage::from_rgb_data(width, height, data)
            .map_err(|_| PreviewError::InvalidFrame)?;
        let pixel_rectangle = scale_relative_rectangle(red_rectangle, width, height);
        let rect = Rectangle::new_from_dims(
            Vec2D::new(pixel_rectangle.x, pixel_rectangle.y),
            pixel_rectangle.width,
            pixel_rectangle.height,
        );
        let mut service = self
            .core
            .service
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        match service.delete_reference_object(&self.core.session_id, "scanned-target") {
            DeleteReferenceObjectResult::Success
            | DeleteReferenceObjectResult::ReferenceObjectNotFound => {}
            _ => return Err(PreviewError::SessionConfigurationFailed),
        }
        match service.add_object_to_be_detected_as_image(
            &self.core.session_id,
            "scanned-target",
            &image,
            rect,
            include_biggest_mosaics_number,
        ) {
            AddObjectToBeDetectedResult::Success
            | AddObjectToBeDetectedResult::NoReferenceMosaicsDetected => Ok(()),
            _ => Err(PreviewError::SessionConfigurationFailed),
        }
    }
    /// Creates one object session containing an ASCII-art or RGB reference object.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    #[allow(clippy::needless_pass_by_value)]
    pub fn new(
        service: impl IntoSharedService,
        basic: BasicPreviewParams,
        params: ObjectPreviewParams,
        reference: ReferenceObjectInput,
    ) -> Result<Self, PreviewError> {
        let service = service.into_shared_service();
        let id = create_object(&service, basic, params)?;
        if let Err(error) = add_reference(&service, &id, &reference) {
            remove_session(&service, &id);
            return Err(error);
        }
        Ok(Self {
            core: PreviewCore::new(service, id, None),
        })
    }
}
/// Multiple-reference object preview using one Rust service object session.
pub struct MultipleObjectPreview {
    /// Shared calculation core.
    core: PreviewCore,
}
impl MultipleObjectPreview {
    /// Creates one object session populated with all supplied references.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    #[allow(clippy::needless_pass_by_value)]
    pub fn new(
        service: impl IntoSharedService,
        basic: BasicPreviewParams,
        params: ObjectPreviewParams,
        references: Vec<ReferenceObjectInput>,
    ) -> Result<Self, PreviewError> {
        let service = service.into_shared_service();
        let id = create_object(&service, basic, params)?;
        for reference in &references {
            if let Err(error) = add_reference(&service, &id, reference) {
                remove_session(&service, &id);
                return Err(error);
            }
        }
        Ok(Self {
            core: PreviewCore::new(service, id, None),
        })
    }
}

/// Adds the common C++ preview methods to single-view preview classes.
macro_rules! common_preview_methods {
    ($class:ty) => {
        impl $class {
            /// Submits one packed RGB frame through the preview service.
            ///
            /// # Errors
            /// Returns `PreviewError` if this operation cannot be completed.
            pub fn set_mat(
                &self,
                width: u32,
                height: u32,
                data: Vec<u8>,
            ) -> Result<(), PreviewError> {
                self.core.set_mat(width, height, data)
            }
            /// Queries the service-backed calculation status.
            ///
            /// # Errors
            /// Returns `PreviewError` if this operation cannot be completed.
            pub fn get_frame_calculation_status(
                &self,
            ) -> Result<FrameCalculationStatus, PreviewError> {
                self.core.update_status()
            }
            /// Returns whether rectangle results have been requested.
            ///
            /// # Errors
            /// Returns `PreviewError` if this operation cannot be completed.
            pub fn get_rectangles_query_status(
                &self,
            ) -> Result<RectanglesQueryStatus, PreviewError> {
                self.core.query_status()
            }
            /// Returns completed service rectangles and marks the result query requested.
            ///
            /// # Errors
            /// Returns `PreviewError` if this operation cannot be completed.
            pub fn get_all_rectangles(&self) -> Result<Vec<PreviewRectangle>, PreviewError> {
                self.core.get_all_rectangles()
            }
            /// Returns complete-frame ASCII from the most recent calculation, if enabled.
            ///
            /// # Errors
            /// Returns `PreviewError` if this operation cannot be completed.
            pub fn get_complete_image_ascii(
                &self,
            ) -> Result<Option<PreviewAsciiArt>, PreviewError> {
                self.core.get_complete_image_ascii()
            }
            /// Returns the default red rectangle for non-scanning previews.
            pub fn get_red_rectangle(&self) -> PreviewRectangle {
                default_red_rectangle()
            }
            /// Does nothing for a preview with only one view.
            pub fn toggle_view(&self) {}
            /// Retained as the per-preview session-configuration hook replacing the C++ task graph.
            ///
            /// Service session configuration is applied when this preview is constructed.
            pub fn adjust_task_graph(&self) {}
            /// Polls service activity without returning a new result.
            ///
            /// # Errors
            /// Returns `PreviewError` if this operation cannot be completed.
            pub fn update_calculation_status(&self) -> Result<(), PreviewError> {
                self.core.update_status().map(|_| ())
            }
            /// Returns the last calculation failure message, if present.
            ///
            /// # Errors
            /// Returns `PreviewError` if this operation cannot be completed.
            pub fn get_last_error(&self) -> Result<Option<String>, PreviewError> {
                self.core.last_error()
            }
        }
    };
}
common_preview_methods!(VideoPreview);
common_preview_methods!(EyePreview);
common_preview_methods!(SingleShapePreview);
common_preview_methods!(MultipleObjectPreview);

/// Scanner preview implementation for the shared C++ preview interface.
impl ScanningPreview {
    /// Queries service activity for the frame calculation.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_frame_calculation_status(&self) -> Result<FrameCalculationStatus, PreviewError> {
        self.core.update_status()
    }
    /// Returns the latest query status.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_rectangles_query_status(&self) -> Result<RectanglesQueryStatus, PreviewError> {
        self.core.query_status()
    }
    /// Does nothing because scanning has one view.
    pub fn toggle_view(&self) {}
    /// Retained as the per-preview session-configuration hook replacing the C++ task graph.
    ///
    /// Service session configuration is applied when this preview is constructed.
    pub fn adjust_task_graph(&self) {}
    /// Polls service activity.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn update_calculation_status(&self) -> Result<(), PreviewError> {
        self.core.update_status().map(|_| ())
    }
    /// Returns the latest service calculation failure, if any.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_last_error(&self) -> Result<Option<String>, PreviewError> {
        self.core.last_error()
    }
}

/// Two-preview composition that keeps both sessions on one shared service handle.
pub struct ScannedObjectPreview {
    /// Eye preview with a red scanning rectangle; replaced on each return to scanning.
    scanning: Mutex<Arc<ScanningPreview>>,
    /// Object preview whose reference is sourced from the last scanning frame.
    single: Arc<SingleShapePreview>,
    /// Whether scanning is the selected view.
    scanning_active: Mutex<bool>,
    /// Last submitted frame retained for reference-object initialization.
    last_frame: Mutex<Option<(u32, u32, Vec<u8>)>>,
    /// Shared service handle used to recreate the scanning session on toggle.
    service: Arc<Mutex<Service>>,
    /// Basic settings retained for fresh scanning sessions.
    basic: BasicPreviewParams,
    /// Eye settings retained for fresh scanning sessions.
    eye: EyePreviewParams,
    /// Red rectangle retained for scanning and scanned-reference setup.
    red_rectangle: PreviewRectangle,
    /// Optional maximum number of comparison mosaics for the generated reference.
    include_biggest_mosaics_number: Option<usize>,
}
impl ScannedObjectPreview {
    #[allow(clippy::needless_pass_by_value)]
    /// Creates both sessions with a red rectangle normalized to frame dimensions.
    /// The rectangle's `x` and `width` are fractions of frame width; `y` and `height` are
    /// fractions of frame height.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn new(
        service: impl IntoSharedService,
        basic: BasicPreviewParams,
        eye: EyePreviewParams,
        object: ObjectPreviewParams,
        red_rectangle: PreviewRectangle,
        include_biggest_mosaics_number: Option<u32>,
    ) -> Result<Self, PreviewError> {
        let service = service.into_shared_service();
        let include_biggest_mosaics_number = service_mosaic_limit(include_biggest_mosaics_number)?;
        let scanning = Arc::new(ScanningPreview::new(
            Arc::clone(&service),
            basic,
            eye,
            red_rectangle.clone(),
        )?);
        let single = Arc::new(SingleShapePreview::new_empty(
            Arc::clone(&service),
            basic,
            object,
        )?);
        Ok(Self {
            scanning: Mutex::new(scanning),
            single,
            scanning_active: Mutex::new(true),
            last_frame: Mutex::new(None),
            service,
            basic,
            eye,
            red_rectangle,
            include_biggest_mosaics_number,
        })
    }
    /// Submits to only the selected preview.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn set_mat(&self, width: u32, height: u32, data: Vec<u8>) -> Result<(), PreviewError> {
        let active = self
            .scanning_active
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if *active {
            self.scanning
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .set_mat(width, height, data.clone())?;
            *self
                .last_frame
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)? = Some((width, height, data));
            Ok(())
        } else {
            self.single.core.set_mat(width, height, data)
        }
    }
    /// Returns rectangles for the selected preview.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_all_rectangles(&self) -> Result<Vec<PreviewRectangle>, PreviewError> {
        let active = self
            .scanning_active
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if *active {
            self.scanning
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .get_all_rectangles()
        } else {
            self.single.core.get_all_rectangles()
        }
    }
    /// Returns complete-frame ASCII from the selected preview's most recent calculation.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_complete_image_ascii(&self) -> Result<Option<PreviewAsciiArt>, PreviewError> {
        let active = self
            .scanning_active
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if *active {
            self.scanning
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .core
                .get_complete_image_ascii()
        } else {
            self.single.core.get_complete_image_ascii()
        }
    }
    /// Returns the frame-scaled red rectangle, or its relative configuration before a frame.
    pub fn get_red_rectangle(&self) -> PreviewRectangle {
        match self.scanning.lock() {
            Ok(scanning) => scanning.get_red_rectangle(),
            Err(poisoned) => poisoned.into_inner().get_red_rectangle(),
        }
    }
    /// Queries the service status for the selected preview.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_frame_calculation_status(&self) -> Result<FrameCalculationStatus, PreviewError> {
        let active = self
            .scanning_active
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if *active {
            self.scanning
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .get_frame_calculation_status()
        } else {
            self.single.core.update_status()
        }
    }
    /// Returns the selected preview query status.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_rectangles_query_status(&self) -> Result<RectanglesQueryStatus, PreviewError> {
        let active = self
            .scanning_active
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if *active {
            self.scanning
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .get_rectangles_query_status()
        } else {
            self.single.core.query_status()
        }
    }
    /// Polls service activity for the selected preview.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn update_calculation_status(&self) -> Result<(), PreviewError> {
        self.get_frame_calculation_status().map(|_| ())
    }
    /// Toggles between the scanning and single-object views.
    ///
    /// The scanning-to-shape transition uses the scanner's positioned red rectangle as the
    /// image-backed reference region. Returning to scanning creates a new eye session, resetting
    /// its status and query results while preserving the configured red rectangle.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn toggle_view(&self) -> Result<(), PreviewError> {
        let mut active = self
            .scanning_active
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if *active {
            let frame = self
                .last_frame
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .clone();
            if let Some((width, height, data)) = frame {
                self.single.set_scanned_reference(
                    width,
                    height,
                    &data,
                    &self.red_rectangle,
                    self.include_biggest_mosaics_number,
                )?;
            }
            *active = false;
        } else {
            let scanning = Arc::new(ScanningPreview::new(
                Arc::clone(&self.service),
                self.basic,
                self.eye,
                self.red_rectangle.clone(),
            )?);
            *self
                .scanning
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)? = scanning;
            *active = true;
        }
        Ok(())
    }
    /// Returns the selected preview calculation failure, if any.
    ///
    /// # Errors
    /// Returns `PreviewError` if this operation cannot be completed.
    pub fn get_last_error(&self) -> Result<Option<String>, PreviewError> {
        let active = self
            .scanning_active
            .lock()
            .map_err(|_| PreviewError::ServiceLockPoisoned)?;
        if *active {
            self.scanning
                .lock()
                .map_err(|_| PreviewError::ServiceLockPoisoned)?
                .get_last_error()
        } else {
            self.single.core.last_error()
        }
    }
    /// Retained as the per-preview session-configuration hook replacing the C++ task graph.
    ///
    /// Service session configuration is applied when this preview is constructed.
    pub fn adjust_task_graph(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn service() -> Arc<Mutex<Service>> {
        Arc::new(Mutex::new(Service::new()))
    }
    fn basic() -> BasicPreviewParams {
        BasicPreviewParams {
            do_grayscale: false,
            gradient_threshold: 15,
            blur_kernel_size: 0,
            num_mosaic_expansions: 1,
            include_ascii_art: Some(true),
            include_complete_image_ascii: Some(true),
            min_area: None,
        }
    }
    fn eye() -> EyePreviewParams {
        EyePreviewParams {
            tile_x: 0.5,
            tile_y: 0.5,
            bucket_delta: 0.25,
            num_skeleton: 12,
            target_similarity: 0.9,
            do_adjust_similarity: None,
        }
    }
    fn object() -> ObjectPreviewParams {
        ObjectPreviewParams {
            tile_x: 0.5,
            tile_y: 0.5,
            bucket_delta: 0.25,
            num_skeleton: 12,
            target_similarity: 0.9,
            do_adjust_similarity: None,
            show_sub_mosaics: Some(true),
        }
    }
    fn red_rectangle() -> PreviewRectangle {
        PreviewRectangle {
            x: 0.25,
            y: 0.25,
            width: 0.5,
            height: 0.5,
            label: "scanner".to_owned(),
            color: PreviewColor::Red,
            mosaic_type: None,
            uuid: None,
            average_color: None,
            ascii_art: None,
        }
    }
    fn scaled_rectangle(
        rectangle: &PreviewRectangle,
        frame_width: u32,
        frame_height: u32,
    ) -> PreviewRectangle {
        scale_relative_rectangle(rectangle, frame_width, frame_height)
    }
    fn matches_rectangle(actual: &PreviewRectangle, expected: &PreviewRectangle) -> bool {
        actual.x.to_bits() == expected.x.to_bits()
            && actual.y.to_bits() == expected.y.to_bits()
            && actual.width.to_bits() == expected.width.to_bits()
            && actual.height.to_bits() == expected.height.to_bits()
            && actual.label == expected.label
            && actual.color == expected.color
            && actual.mosaic_type == expected.mosaic_type
            && actual.uuid == expected.uuid
            && actual.average_color == expected.average_color
            && actual.ascii_art == expected.ascii_art
    }

    fn frame_with_reference_shapes() -> Vec<u8> {
        let mut frame = vec![255; 32 * 32 * 3];
        for y in 8..24 {
            for x in 8..24 {
                let offset = (y * 32 + x) * 3;
                frame[offset..offset + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
        for y in 2..6 {
            for x in 2..6 {
                let offset = (y * 32 + x) * 3;
                frame[offset..offset + 3].copy_from_slice(&[0, 0, 0]);
            }
        }
        frame
    }

    #[test]
    fn enriched_mosaic_conversion_preserves_average_color_and_ascii_art() {
        let color = vs_service::service::RgbColor {
            red: 12,
            green: 34,
            blue: 56,
        };
        let uuid = uuid::Uuid::new_v4();
        let uuid_string = uuid.to_string();
        let mosaics = convert_rectangles(vec![vs_service::service::EnrichedMosaic {
            uuid,
            mosaic_type: vs_service::service::MosaicType::Object,
            bounding_box: Rectangle::new(Vec2D::new(1.0, 2.0), Vec2D::new(3.0, 4.0)),
            bounding_circle: vs_service::service::Circle {
                center: Vec2D::new(2.0, 3.0),
                radius: 2.0,
            },
            color: Color::Green,
            label: Some("target".to_owned()),
            area: 1.0,
            center_of_mass: Vec2D::new(2.0, 3.0),
            slice_matrix: Vec::new(),
            average_color: color,
            ascii_art: Some(vs_service::service::AsciiArt {
                ascii_str: "a".to_owned(),
                color_map: BTreeMap::from([('a', color)]),
            }),
            results: Results::Absolute,
            sub_mosaics: Vec::new(),
        }]);

        assert_eq!(mosaics[0].mosaic_type, Some(PreviewMosaicType::Object));
        assert_eq!(mosaics[0].uuid.as_deref(), Some(uuid_string.as_str()));
        assert_eq!(
            mosaics[0].average_color,
            Some(PreviewRgbColor {
                red: 12,
                green: 34,
                blue: 56,
            })
        );
        assert_eq!(mosaics[0].ascii_art.as_ref().unwrap().ascii_str, "a");
        assert_eq!(
            mosaics[0].ascii_art.as_ref().unwrap().color_map.get("a"),
            Some(&PreviewRgbColor {
                red: 12,
                green: 34,
                blue: 56,
            })
        );
    }

    #[test]
    fn object_preview_params_default_sub_mosaics_to_enabled() {
        let params = ObjectPreviewParams {
            show_sub_mosaics: None,
            ..object()
        };
        let input = ObjectDetectionParamsInput::try_from(params).unwrap();
        assert!(input.show_sub_mosaics);
    }

    #[test]
    fn similarity_adjustment_preview_defaults_to_true_and_accepts_false() {
        for (setting, expected) in [(None, true), (Some(true), true), (Some(false), false)] {
            let eye_input = EyeParamsInput::try_from(EyePreviewParams {
                do_adjust_similarity: setting,
                ..eye()
            })
            .unwrap();
            let object_input = ObjectDetectionParamsInput::try_from(ObjectPreviewParams {
                do_adjust_similarity: setting,
                ..object()
            })
            .unwrap();
            assert_eq!(eye_input.do_adjust_similarity, expected);
            assert_eq!(object_input.do_adjust_similarity, expected);
        }
    }

    #[test]
    fn android_previews_honor_ascii_settings() {
        for (include_ascii_art, expected) in
            [(None, false), (Some(true), true), (Some(false), false)]
        {
            let input: BasicParamsInput = BasicPreviewParams {
                include_ascii_art,
                ..basic()
            }
            .into();

            assert_eq!(input.include_ascii_art, expected);
            assert!(input.include_complete_image_ascii);
        }
    }

    #[test]
    fn android_basic_params_defaults_and_explicit_values_are_forwarded() {
        let default_input: BasicParamsInput = basic().into();
        assert_eq!(default_input.blur_kernel_size, 0);
        assert_eq!(default_input.min_area, 0.0);
        let explicit: BasicParamsInput = BasicPreviewParams {
            min_area: Some(12.5),
            blur_kernel_size: 5,
            ..basic()
        }
        .into();
        assert_eq!(explicit.blur_kernel_size, 5);
        assert_eq!(explicit.min_area, 12.5);
    }

    fn reference() -> ReferenceObjectInput {
        ReferenceObjectInput {
            object_id: "target".to_owned(),
            ascii_art: "#######
#######
#######
#######
#######
#######
#######"
                .to_owned(),
            color_map: HashMap::new(),
            image_width: 0,
            image_height: 0,
            image_rgb: Vec::new(),
            rectangle_x: 0.0,
            rectangle_y: 0.0,
            rectangle_width: 0.0,
            rectangle_height: 0.0,
            include_biggest_mosaics_number: None,
        }
    }
    #[test]
    fn status_strings_match_cpp_and_empty_preview_starts_not_started() {
        assert_eq!(to_string(FrameCalculationStatus::NotStarted), "NOT_STARTED");
        assert_eq!(to_string(FrameCalculationStatus::InProgress), "IN_PROGRESS");
        assert_eq!(to_string(FrameCalculationStatus::Done), "DONE");
        let preview = VideoPreview::new(service(), basic()).unwrap();
        assert_eq!(
            preview.get_frame_calculation_status().unwrap(),
            FrameCalculationStatus::NotStarted
        );
        assert_eq!(
            preview.get_rectangles_query_status().unwrap(),
            RectanglesQueryStatus::NotRequested
        );
    }
    #[test]
    fn eye_and_scanning_previews_configure_service_eye_sessions() {
        let service = service();
        let preview = EyePreview::new(Arc::clone(&service), basic(), eye()).unwrap();
        preview.update_eye_params(eye()).unwrap();
        let configured_rectangle = red_rectangle();
        let scanning =
            ScanningPreview::new(service, basic(), eye(), configured_rectangle.clone()).unwrap();
        let rectangles = scanning.get_all_rectangles().unwrap();
        assert_eq!(rectangles.len(), 1);
        assert!(matches_rectangle(&rectangles[0], &configured_rectangle));
        scanning.set_mat(4, 4, vec![255; 48]).unwrap();
        let pixel_rectangle = scaled_rectangle(&configured_rectangle, 4, 4);
        assert!(matches_rectangle(
            &scanning.get_red_rectangle(),
            &pixel_rectangle
        ));
        let rectangles = scanning.get_all_rectangles().unwrap();
        assert_eq!(
            rectangles
                .iter()
                .filter(|rectangle| matches_rectangle(rectangle, &pixel_rectangle))
                .count(),
            1
        );
    }
    #[test]
    fn object_previews_and_dual_preview_share_the_service_instance() {
        let service = service();
        let single =
            SingleShapePreview::new(Arc::clone(&service), basic(), object(), reference()).unwrap();
        let multiple =
            MultipleObjectPreview::new(Arc::clone(&service), basic(), object(), vec![reference()])
                .unwrap();
        let scanned = ScannedObjectPreview::new(
            Arc::clone(&service),
            basic(),
            eye(),
            object(),
            red_rectangle(),
            None,
        )
        .unwrap();
        scanned.toggle_view().unwrap();
        assert_eq!(
            scanned.get_frame_calculation_status().unwrap(),
            FrameCalculationStatus::NotStarted
        );
        assert!(Arc::ptr_eq(&service, &single.core.service));
        assert!(Arc::ptr_eq(&service, &multiple.core.service));
        let scanning = scanned.scanning.lock().unwrap();
        assert!(Arc::ptr_eq(&service, &scanning.core.service));
        assert!(Arc::ptr_eq(
            &scanning.core.service,
            &scanned.single.core.service
        ));
    }
    #[test]
    fn submitted_frame_is_calculated_and_rectangle_query_transitions() {
        let preview = VideoPreview::new(service(), basic()).unwrap();
        preview.set_mat(16, 16, vec![255; 16 * 16 * 3]).unwrap();
        assert_eq!(
            preview.get_rectangles_query_status().unwrap(),
            RectanglesQueryStatus::NotRequested
        );
        let mut status = FrameCalculationStatus::InProgress;
        for _ in 0..200 {
            status = preview.get_frame_calculation_status().unwrap();
            if status == FrameCalculationStatus::Done {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(status, FrameCalculationStatus::Done);
        let complete_image_ascii = preview
            .get_complete_image_ascii()
            .unwrap()
            .expect("complete-frame ASCII should be enabled");
        assert_eq!(complete_image_ascii.ascii_str.lines().count(), 16);
        assert_eq!(complete_image_ascii.color_map["a"].red, 255);
        let _rectangles = preview.get_all_rectangles().unwrap();
        assert_eq!(
            preview.get_rectangles_query_status().unwrap(),
            RectanglesQueryStatus::Requested
        );
    }

    #[test]
    fn scanned_object_switch_uses_the_last_scanning_frame_as_reference() {
        let service = service();
        let configured_rectangle = red_rectangle();
        let preview = ScannedObjectPreview::new(
            Arc::clone(&service),
            basic(),
            eye(),
            object(),
            configured_rectangle.clone(),
            Some(1),
        )
        .unwrap();
        let frame = frame_with_reference_shapes();
        preview.set_mat(32, 32, frame.clone()).unwrap();
        let pixel_rectangle = scaled_rectangle(&configured_rectangle, 32, 32);
        let scanning_rectangle = preview.scanning.lock().unwrap().get_red_rectangle();
        assert!(matches_rectangle(&scanning_rectangle, &pixel_rectangle));
        preview.toggle_view().unwrap();
        let object_session = service
            .lock()
            .unwrap()
            .get_object_session(&preview.single.core.session_id)
            .unwrap();
        assert_eq!(object_session.objects_to_be_detected.len(), 1);
        let positioned_reference_count = object_session.objects_to_be_detected[0]
            .get_mosaics(usize::MAX)
            .len();
        assert_eq!(
            object_session.objects_to_be_detected[0]
                .get_mosaics_for_comparison()
                .len(),
            1
        );
        assert_eq!(positioned_reference_count, 1);
        assert!(matches_rectangle(
            &preview.get_red_rectangle(),
            &pixel_rectangle
        ));

        let mut service_guard = service.lock().unwrap();
        assert!(matches!(
            service_guard.create_object_session(
                "full-frame-reference-test",
                basic().into(),
                ObjectDetectionParamsInput::try_from(object()).unwrap(),
                Results::Absolute,
            ),
            CreateObjectSessionResult::Success
        ));
        let image = WrappedRgbImage::from_rgb_data(32, 32, &frame).unwrap();
        assert!(matches!(
            service_guard.add_object_to_be_detected_as_image(
                "full-frame-reference-test",
                "full-frame-target",
                &image,
                Rectangle::new_from_dims(Vec2D::new(0.0, 0.0), 32.0, 32.0),
                None,
            ),
            AddObjectToBeDetectedResult::Success
        ));
        let full_frame_count = service_guard
            .get_object_session("full-frame-reference-test")
            .unwrap()
            .objects_to_be_detected[0]
            .get_mosaics(usize::MAX)
            .len();
        drop(service_guard);
        assert!(positioned_reference_count < full_frame_count);
        assert_eq!(
            preview.get_frame_calculation_status().unwrap(),
            FrameCalculationStatus::NotStarted
        );
        assert_eq!(
            preview.get_rectangles_query_status().unwrap(),
            RectanglesQueryStatus::NotRequested
        );
        preview.toggle_view().unwrap();
        assert_eq!(
            preview.get_frame_calculation_status().unwrap(),
            FrameCalculationStatus::NotStarted
        );
        assert_eq!(
            preview.get_rectangles_query_status().unwrap(),
            RectanglesQueryStatus::NotRequested
        );
        assert!(matches_rectangle(
            &preview.scanning.lock().unwrap().get_red_rectangle(),
            &configured_rectangle
        ));
        preview.set_mat(20, 10, vec![255; 20 * 10 * 3]).unwrap();
        assert!(matches_rectangle(
            &preview.scanning.lock().unwrap().get_red_rectangle(),
            &scaled_rectangle(&configured_rectangle, 20, 10)
        ));
    }

    #[test]
    fn ffi_service_wrapper_and_native_service_handle_share_storage() {
        let wrapper = Arc::new(VideoSentinelService::new());
        let shared = wrapper.shared_service();
        let preview = VideoPreview::new(Arc::clone(&wrapper), basic()).unwrap();
        assert!(Arc::ptr_eq(&shared, &preview.core.service));
        let native = VideoPreview::new(Arc::clone(&shared), basic()).unwrap();
        assert!(Arc::ptr_eq(&shared, &native.core.service));
    }

    #[test]
    fn invalid_rgb_frames_are_reported_and_rectangle_status_resets() {
        let preview = VideoPreview::new(service(), basic()).unwrap();
        assert!(matches!(
            preview.set_mat(2, 2, vec![0; 3]),
            Err(PreviewError::InvalidFrame)
        ));
        assert_eq!(
            preview.get_rectangles_query_status().unwrap(),
            RectanglesQueryStatus::NotRequested
        );
    }
}
