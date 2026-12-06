#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::math::CoordinatedPoint2D;

#[derive(Clone)]
pub(super) struct PreliminarySlice {
    start: CoordinatedPoint2D,
    end: CoordinatedPoint2D,
}

impl PreliminarySlice {
    pub fn new(start: CoordinatedPoint2D, end: CoordinatedPoint2D) -> Self {
        Self { start, end }
    }

    pub fn get_start(&self) -> CoordinatedPoint2D {
        self.start.clone()
    }

    pub fn get_end(&self) -> CoordinatedPoint2D {
        self.end.clone()
    }
}
