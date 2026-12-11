#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

#[derive(async_graphql::SimpleObject, Clone)]
pub struct BasicParamsGql {
    do_grayscale: bool,
    gradient_threshold: u8,
    blur_kernel_size: u32,
    num_mosaic_expansions: u32,
    include_ascii_art: bool,
    include_complete_image_ascii: bool,
    min_area: f64,
}

impl From<crate::slices::BasicParams> for BasicParamsGql {
    fn from(value: crate::slices::BasicParams) -> Self {
        Self {
            do_grayscale: value.do_grayscale(),
            gradient_threshold: value.gradient_threshold(),
            blur_kernel_size: value.blur_kernel_size(),
            num_mosaic_expansions: value.num_mosaic_expansions(),
            include_ascii_art: value.include_ascii_art(),
            include_complete_image_ascii: value.include_complete_image_ascii(),
            min_area: value.min_area(),
        }
    }
}
