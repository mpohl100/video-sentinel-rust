#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::{TileParamsInput, TraceParamsInput};

#[derive(Clone, Copy)]
pub struct ObjectDetectionParamsInput {
    pub tile_params: TileParamsInput,
    pub bucket_delta: f64,
    pub trace_params: TraceParamsInput,
    pub target_similarity: f64,
    pub do_adjust_similarity: bool,
    pub show_sub_mosaics: bool,
}
