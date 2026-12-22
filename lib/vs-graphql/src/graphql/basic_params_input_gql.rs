#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::service::BasicParamsInput;
use async_graphql::InputObject;

#[derive(InputObject, Clone)]
pub struct BasicParamsInputGql {
    do_grayscale: bool,
    gradient_threshold: u8,
    #[graphql(default = 0)]
    blur_kernel_size: u32,
    #[graphql(default = 1)]
    num_mosaic_expansions: u32,
    #[graphql(default = true)]
    include_ascii_art: bool,
    #[graphql(default = true)]
    include_complete_image_ascii: bool,
    #[graphql(default = 0.0)]
    min_area: f64,
    #[graphql(default = 1.0)]
    relative_slice_tile_x: f64,
    #[graphql(default = 1.0)]
    relative_slice_tile_y: f64,
}

impl From<BasicParamsInputGql> for BasicParamsInput {
    fn from(value: BasicParamsInputGql) -> Self {
        Self {
            do_grayscale: value.do_grayscale,
            gradient_threshold: value.gradient_threshold,
            blur_kernel_size: value.blur_kernel_size,
            num_mosaic_expansions: value.num_mosaic_expansions,
            include_ascii_art: value.include_ascii_art,
            include_complete_image_ascii: value.include_complete_image_ascii,
            min_area: value.min_area,
            relative_slice_tile_x: value.relative_slice_tile_x,
            relative_slice_tile_y: value.relative_slice_tile_y,
        }
    }
}
