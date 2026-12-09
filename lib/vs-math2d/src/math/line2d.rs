#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::Vec2D;

use super::{Point2D, RegionedAngle2D};

#[derive(Clone, Copy)]
pub struct Line2D {
    start: Vec2D,
    end: Vec2D,
}

impl Line2D {
    pub(super) fn start(&self) -> Vec2D {
        self.start
    }

    pub(super) fn end(&self) -> Vec2D {
        self.end
    }
}

impl PartialEq for Line2D {
    fn eq(&self, other: &Self) -> bool {
        let start_diff = self.start - other.start;
        let end_diff = self.end - other.end;
        start_diff.norm() < 1e-6 && end_diff.norm() < 1e-6
    }
}

impl Line2D {
    #[must_use]
    pub fn new(start: Vec2D, end: Vec2D) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub fn intersects(&self, other: &Line2D) -> bool {
        let self_start = self.start;
        let self_delta = self.end - self.start;
        let other_start = other.start;
        let other_delta = other.end - other.start;

        let self_cross_other = self_delta.perp(&other_delta);
        let start_delta = other_start - self_start;

        if self_cross_other.abs() < 1e-6 {
            // Lines are parallel
            return false;
        }

        let self_ratio = start_delta.perp(&other_delta) / self_cross_other;
        let other_ratio = start_delta.perp(&self_delta) / self_cross_other;

        (0.0..=1.0).contains(&self_ratio) && (0.0..=1.0).contains(&other_ratio)
    }

    #[must_use]
    pub fn get_intersection_point(&self, other: &Line2D) -> Point2D {
        let self_start = self.start;
        let self_delta = self.end - self.start;
        let other_start = other.start;
        let other_delta = other.end - other.start;

        let self_cross_other = self_delta.perp(&other_delta);
        let start_delta = other_start - self_start;

        if self_cross_other.abs() < 1e-6 {
            // Lines are parallel, return the midpoint of the overlapping segment as the intersection point
            return Point2D::new((self.start + self.end) / 2.0);
        }

        let self_ratio = start_delta.perp(&other_delta) / self_cross_other;
        Point2D::new(self_start + self_delta * self_ratio)
    }

    #[must_use]
    pub fn angle_between(&self, other: &Line2D) -> RegionedAngle2D {
        let v1 = self.end - self.start;
        let v2 = other.end - other.start;
        // calculate the angle between v1 and v2 using the dot product
        let dot_product = v1.dot(&v2);
        let v1_length = v1.norm();
        let v2_length = v2.norm();
        if v1_length < 1e-6 || v2_length < 1e-6 {
            return RegionedAngle2D {
                angle_degrees: 0.0,
                min_degrees: -180.0,
                max_degrees: 180.0,
            }; // avoid division by zero, treat zero-length vectors as having zero angle between them
        }
        let cos_angle = dot_product / (v1_length * v2_length);
        RegionedAngle2D {
            angle_degrees: cos_angle.acos().to_degrees(),
            min_degrees: -180.0,
            max_degrees: 180.0,
        }
    }

    #[must_use]
    pub fn get_start(&self) -> Point2D {
        Point2D::new(self.start)
    }

    #[must_use]
    pub fn get_end(&self) -> Point2D {
        Point2D::new(self.end)
    }
}
