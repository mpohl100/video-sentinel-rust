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
    num_mosaic_expansions: u32,
    include_ascii_art: bool,
}

impl BasicParams {
    #[must_use]
    pub fn new(do_grayscale: bool, gradient_threshold: u8) -> Self {
        Self::new_with_mosaic_expansions(do_grayscale, gradient_threshold, 0)
    }

    #[must_use]
    pub fn new_with_mosaic_expansions(
        do_grayscale: bool,
        gradient_threshold: u8,
        num_mosaic_expansions: u32,
    ) -> Self {
        Self::new_with_options(
            do_grayscale,
            gradient_threshold,
            num_mosaic_expansions,
            false,
        )
    }

    #[must_use]
    pub fn new_with_options(
        do_grayscale: bool,
        gradient_threshold: u8,
        num_mosaic_expansions: u32,
        include_ascii_art: bool,
    ) -> Self {
        Self {
            do_grayscale,
            gradient_threshold,
            num_mosaic_expansions,
            include_ascii_art,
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
    pub fn num_mosaic_expansions(&self) -> u32 {
        self.num_mosaic_expansions
    }

    #[must_use]
    pub fn include_ascii_art(&self) -> bool {
        self.include_ascii_art
    }
}
