#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::math::Rectangle2D as MathRectangle;
use vs_math2d::math::Vec2D;

#[derive(Clone, Copy)]
pub struct Rectangle {
    top_left: Vec2D,
    bottom_right: Vec2D,
}

impl Rectangle {
    pub(super) fn top_left(&self) -> Vec2D {
        self.top_left
    }

    pub(super) fn bottom_right(&self) -> Vec2D {
        self.bottom_right
    }
}

impl Rectangle {
    #[must_use]
    pub fn new(top_left: Vec2D, bottom_right: Vec2D) -> Self {
        Self {
            top_left,
            bottom_right,
        }
    }

    #[must_use]
    pub fn new_from_math_rectangle(rectangle: &MathRectangle) -> Self {
        Self {
            top_left: rectangle.get_top_left(),
            bottom_right: rectangle.get_bottom_right(),
        }
    }

    #[must_use]
    pub fn new_from_dims(top_left: Vec2D, width: f64, height: f64) -> Self {
        Self {
            top_left,
            bottom_right: Vec2D::new(top_left.x + width, top_left.y + height),
        }
    }

    #[must_use]
    pub fn get_top_left(&self) -> Vec2D {
        self.top_left
    }

    #[must_use]
    pub fn get_bottom_right(&self) -> Vec2D {
        self.bottom_right
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        let width = self.bottom_right.x - self.top_left.x + 1.0;
        let height = self.bottom_right.y - self.top_left.y + 1.0;
        width * height
    }

    #[must_use]
    pub fn overlaps(&self, other: &Rectangle) -> bool {
        !(self.bottom_right.x < other.top_left.x
            || self.top_left.x > other.bottom_right.x
            || self.bottom_right.y < other.top_left.y
            || self.top_left.y > other.bottom_right.y)
    }

    #[must_use]
    pub fn contains(&self, other: &Rectangle) -> bool {
        self.top_left.x <= other.top_left.x
            && self.top_left.y <= other.top_left.y
            && self.bottom_right.x >= other.bottom_right.x
            && self.bottom_right.y >= other.bottom_right.y
    }

    #[must_use]
    pub fn get_width(&self) -> f64 {
        self.bottom_right.x - self.top_left.x + 1.0
    }

    #[must_use]
    pub fn get_height(&self) -> f64 {
        self.bottom_right.y - self.top_left.y + 1.0
    }
}

#[cfg(test)]
mod tests {
    use super::{Rectangle, Vec2D};

    #[test]
    fn contains_interior_and_boundary_rectangles() {
        let outer = Rectangle::new(Vec2D::new(1.0, 2.0), Vec2D::new(10.0, 20.0));
        let contained = [
            Rectangle::new(Vec2D::new(3.0, 4.0), Vec2D::new(8.0, 18.0)),
            outer,
            Rectangle::new(Vec2D::new(1.0, 4.0), Vec2D::new(8.0, 18.0)),
            Rectangle::new(Vec2D::new(3.0, 2.0), Vec2D::new(8.0, 18.0)),
            Rectangle::new(Vec2D::new(3.0, 4.0), Vec2D::new(10.0, 18.0)),
            Rectangle::new(Vec2D::new(3.0, 4.0), Vec2D::new(8.0, 20.0)),
            Rectangle::new(Vec2D::new(10.0, 20.0), Vec2D::new(10.0, 20.0)),
        ];

        for rectangle in contained {
            assert!(outer.contains(&rectangle));
        }
    }

    #[test]
    fn does_not_contain_rectangles_extending_beyond_any_edge() {
        let outer = Rectangle::new(Vec2D::new(1.0, 2.0), Vec2D::new(10.0, 20.0));
        let not_contained = [
            Rectangle::new(Vec2D::new(0.0, 4.0), Vec2D::new(8.0, 18.0)),
            Rectangle::new(Vec2D::new(3.0, 1.0), Vec2D::new(8.0, 18.0)),
            Rectangle::new(Vec2D::new(3.0, 4.0), Vec2D::new(11.0, 18.0)),
            Rectangle::new(Vec2D::new(3.0, 4.0), Vec2D::new(8.0, 21.0)),
            Rectangle::new(Vec2D::new(0.0, 1.0), Vec2D::new(11.0, 21.0)),
            Rectangle::new(Vec2D::new(11.0, 21.0), Vec2D::new(12.0, 22.0)),
        ];

        for rectangle in not_contained {
            assert!(!outer.contains(&rectangle));
        }
    }
}
