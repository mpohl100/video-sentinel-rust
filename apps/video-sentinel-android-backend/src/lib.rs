//! Android-facing preview bindings for Video Sentinel.
//!
//! C++ source-to-Rust declaration map:
//!
//! | C++ declaration | Rust API |
//! | --- | --- |
//! | `preview.h::VideoPreview` | [`VideoPreview`] |
//! | `EyePreview.h::EyePreview` | [`EyePreview`] |
//! | `ScanningPreview.h::ScanningPreview` | [`ScanningPreview`] |
//! | `SingleObjectPreview.h::SingleShapePreview` | [`SingleShapePreview`] |
//! | `MultipleObjectPreview.h::MultipleObjectPreview` | [`MultipleObjectPreview`] |
//! | `ScannedObjectPreview.h::ScannedObjectPreview` | [`ScannedObjectPreview`] |
//! | `FrameCalculationStatus::{NOT_STARTED, IN_PROGRESS, DONE}` | [`FrameCalculationStatus`] |
//! | `RectanglesQueryStatus::{NOT_REQUESTED, REQUESTED}` | [`RectanglesQueryStatus`] |
//! | `to_string(FrameCalculationStatus)` | [`to_string`] |
//! | `VideoPreview::adjust_task_graph` | `adjust_task_graph` on each preview |
//!
//! `SingleShapePreview` preserves the C++ declaration name from its differently named
//! header. Executor graphs, `OpenCV` matrix arguments, unsupported skeleton/comparison tuning,
//! `rings`, `min_area`, and `include_shadows` are omitted because Rust `Service` has no matching
//! configuration API. RGB frame bytes and service-supported session parameters replace them.

mod preview;
pub use preview::*;

uniffi::include_scaffolding!("video_sentinel_android_backend");
