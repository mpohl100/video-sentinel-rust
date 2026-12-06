#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::Rectangle;
use async_graphql::InputObject;
use vs_core::math::Vec2D;

use super::Vec3InputGql;

#[derive(InputObject, Clone)]
pub struct RectangleInputGql {
    top_left: Vec3InputGql,
    bottom_right: Vec3InputGql,
}

impl From<RectangleInputGql> for Rectangle {
    fn from(value: RectangleInputGql) -> Self {
        Self::new(
            Vec2D::new(value.top_left.x(), value.top_left.y()),
            Vec2D::new(value.bottom_right.x(), value.bottom_right.y()),
        )
    }
}
