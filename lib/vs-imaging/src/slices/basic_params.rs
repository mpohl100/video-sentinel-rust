#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

#[derive(Clone, Copy)]
pub struct BasicParams {
    do_grayscale: bool,
    gradient_threshold: u8,
    blur_kernel_size: u32,
    num_mosaic_expansions: u32,
    include_ascii_art: bool,
    include_complete_image_ascii: bool,
    min_area: f64,
}

impl BasicParams {
    #[must_use]
    pub fn new(do_grayscale: bool, gradient_threshold: u8, blur_kernel_size: u32) -> Self {
        Self::new_with_mosaic_expansions(do_grayscale, gradient_threshold, 0, blur_kernel_size)
    }

    #[must_use]
    pub fn new_with_mosaic_expansions(
        do_grayscale: bool,
        gradient_threshold: u8,
        num_mosaic_expansions: u32,
        blur_kernel_size: u32,
    ) -> Self {
        Self::new_with_options(
            do_grayscale,
            gradient_threshold,
            num_mosaic_expansions,
            false,
            blur_kernel_size,
        )
    }

    #[must_use]
    pub fn new_with_options(
        do_grayscale: bool,
        gradient_threshold: u8,
        num_mosaic_expansions: u32,
        include_ascii_art: bool,
        blur_kernel_size: u32,
    ) -> Self {
        Self::new_with_min_area(
            do_grayscale,
            gradient_threshold,
            num_mosaic_expansions,
            include_ascii_art,
            0.0,
            blur_kernel_size,
        )
    }

    #[must_use]
    pub fn new_with_min_area(
        do_grayscale: bool,
        gradient_threshold: u8,
        num_mosaic_expansions: u32,
        include_ascii_art: bool,
        min_area: f64,
        blur_kernel_size: u32,
    ) -> Self {
        Self::new_with_complete_image_ascii(
            do_grayscale,
            gradient_threshold,
            num_mosaic_expansions,
            include_ascii_art,
            min_area,
            true,
            blur_kernel_size,
        )
    }

    #[must_use]
    pub fn new_with_complete_image_ascii(
        do_grayscale: bool,
        gradient_threshold: u8,
        num_mosaic_expansions: u32,
        include_ascii_art: bool,
        min_area: f64,
        include_complete_image_ascii: bool,
        blur_kernel_size: u32,
    ) -> Self {
        Self {
            do_grayscale,
            gradient_threshold,
            blur_kernel_size,
            num_mosaic_expansions,
            include_ascii_art,
            include_complete_image_ascii,
            min_area,
        }
    }

    #[must_use]
    pub fn do_grayscale(&self) -> bool {
        self.do_grayscale
    }

    #[must_use]
    pub fn gradient_threshold(&self) -> u8 {
        self.gradient_threshold
    }

    #[must_use]
    pub fn blur_kernel_size(&self) -> u32 {
        self.blur_kernel_size
    }

    #[must_use]
    pub fn num_mosaic_expansions(&self) -> u32 {
        self.num_mosaic_expansions
    }

    #[must_use]
    pub fn include_ascii_art(&self) -> bool {
        self.include_ascii_art
    }

    #[must_use]
    pub fn include_complete_image_ascii(&self) -> bool {
        self.include_complete_image_ascii
    }

    #[must_use]
    pub fn min_area(&self) -> f64 {
        self.min_area
    }
}
