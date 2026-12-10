#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::{AsciiArt, EnrichedMosaic};

#[derive(Clone)]
pub struct GetRectanglesSuccess {
    pub mosaics: Vec<EnrichedMosaic>,
    pub complete_image_ascii: Option<AsciiArt>,
}

#[derive(Clone)]
pub enum GetRectanglesResult {
    Success(GetRectanglesSuccess),
    SessionNotFound,
    ComputationFailed(String),
}
