#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::Vec2D;

#[derive(Clone, Copy)]
pub struct Point2D {
    pub point: Vec2D,
}

impl PartialEq for Point2D {
    fn eq(&self, other: &Self) -> bool {
        let epsilon = 1e-6;
        (self.point.x - other.point.x).abs() < epsilon
            && (self.point.y - other.point.y).abs() < epsilon
    }
}

impl Point2D {
    #[must_use]
    pub fn new(point: Vec2D) -> Self {
        Self { point }
    }

    #[must_use]
    pub fn get_x(&self) -> f64 {
        self.point.x
    }

    #[must_use]
    pub fn get_y(&self) -> f64 {
        self.point.y
    }
}
