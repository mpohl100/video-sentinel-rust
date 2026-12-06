#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::Rectangle;
use serde::Deserialize;
use vs_core::math::Vec2D;

use super::Point2Yaml;

#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct RectangleYaml {
    top_left: Point2Yaml,
    bottom_right: Point2Yaml,
}

impl RectangleYaml {
    pub(super) fn into_rectangle(self) -> Rectangle {
        Rectangle::new(
            Vec2D::new(self.top_left.x(), self.top_left.y()),
            Vec2D::new(self.bottom_right.x(), self.bottom_right.y()),
        )
    }
}
