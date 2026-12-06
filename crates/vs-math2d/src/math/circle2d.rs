#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::math::AnonymizedCoordinateSystem;
use crate::math::CoordinateSystem2D;
use crate::math::CoordinatedRegionedAngle2D;
use crate::math::PolarCoordinates2D;
use crate::math::RegionedAngle2D;
use crate::math::get_circle_line_intersection_points;
use rs_math3d::{FloatVector, Vec3d};

use super::Rectangle2D;

#[derive(Clone)]
pub struct Circle2D {
    center: Vec3d,
    radius: f64,
}

impl Circle2D {
    pub(super) fn center(&self) -> Vec3d {
        self.center
    }

    pub(super) fn radius(&self) -> f64 {
        self.radius
    }
}

impl PartialEq for Circle2D {
    fn eq(&self, other: &Self) -> bool {
        let center_diff = self.center - other.center;
        (center_diff.length() < 1e-6) && (self.radius - other.radius).abs() < 1e-6
    }
}

impl Circle2D {
    #[must_use]
    pub fn new(center: Vec3d, radius: f64) -> Self {
        Self { center, radius }
    }

    #[must_use]
    pub fn intersects(&self, other: &Circle2D) -> bool {
        let center_diff = self.center - other.center;
        center_diff.length() < (self.radius + other.radius)
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> Rectangle2D {
        let top_left = Vec3d::new(
            self.center.x - self.radius,
            self.center.y - self.radius,
            0.0,
        );
        let bottom_right = Vec3d::new(
            self.center.x + self.radius,
            self.center.y + self.radius,
            0.0,
        );
        Rectangle2D::new(top_left, bottom_right)
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    #[must_use]
    pub fn get_center(&self) -> Vec3d {
        self.center
    }

    #[must_use]
    pub fn get_radius(&self) -> f64 {
        self.radius
    }
}

#[derive(Clone)]
pub struct PartialCircle2D {
    circle: Circle2D,
    start_angle: RegionedAngle2D,
    end_angle: RegionedAngle2D,
}

impl PartialCircle2D {
    #[must_use]
    pub fn new(circle: Circle2D, start_angle: RegionedAngle2D, end_angle: RegionedAngle2D) -> Self {
        Self {
            circle,
            start_angle,
            end_angle,
        }
    }

    #[must_use]
    pub fn get_intersection_points(&self, line: &super::Line2D) -> Vec<Vec3d> {
        let intersection_points_raw = get_circle_line_intersection_points(&self.circle, line);
        let duplicate_tolerance = self.circle.radius().abs() * 1e-10 + f64::EPSILON;
        let mut intersection_points = Vec::new();
        for point in intersection_points_raw {
            if self.contains_angle(self.get_angle_of_point_on_circle(point))
                && intersection_points
                    .iter()
                    .all(|existing: &Vec3d| (*existing - point).length() > duplicate_tolerance)
            {
                intersection_points.push(point);
            }
        }
        intersection_points
    }

    #[must_use]
    pub fn get_max_distance_to_point(&self, point: Vec3d) -> f64 {
        // calculate the point behind the circle center relative to the given point
        let direction = point - self.circle.center();
        if direction.length() == 0.0 {
            return self.circle.radius();
        }
        let farthest_point = self.circle.center() - direction.normalize() * self.circle.radius();
        let regioned_angle = self.get_angle_of_point_on_circle(farthest_point);
        if self.contains_angle(regioned_angle) {
            (farthest_point - point).length()
        } else {
            let coordinate_system =
                AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
                    self.circle.center(),
                    Vec3d::new(1.0, 0.0, 0.0),
                    Vec3d::new(0.0, 1.0, 0.0),
                ));
            let start_angle =
                CoordinatedRegionedAngle2D::new(coordinate_system.duplicate(), self.start_angle);
            let start_point = PolarCoordinates2D::new(self.circle.radius(), start_angle);
            let start_point_cartesian = start_point
                .to_cartesian()
                .to_global_point()
                .get_local_point();
            let start_distance = (start_point_cartesian - point).length();
            let end_angle =
                CoordinatedRegionedAngle2D::new(coordinate_system.duplicate(), self.end_angle);
            let end_point = PolarCoordinates2D::new(self.circle.radius(), end_angle);
            let end_point_cartesian = end_point.to_cartesian().to_global_point().get_local_point();
            let end_distance = (end_point_cartesian - point).length();
            start_distance.max(end_distance)
        }
    }

    #[must_use]
    pub fn get_circle(&self) -> &Circle2D {
        &self.circle
    }

    #[must_use]
    pub fn get_start_angle(&self) -> RegionedAngle2D {
        self.start_angle
    }

    #[must_use]
    pub fn get_end_angle(&self) -> RegionedAngle2D {
        self.end_angle
    }

    fn get_angle_of_point_on_circle(&self, point: Vec3d) -> RegionedAngle2D {
        let vec = point - self.circle.center();
        let arcsin_angle_degrees =
            (vec.y / self.circle.radius()).asin() * 180.0 / std::f64::consts::PI;
        let angle = if vec.x >= 0.0 {
            arcsin_angle_degrees
        } else {
            180.0 - arcsin_angle_degrees
        };
        RegionedAngle2D::new(angle, 0.0, 360.0)
    }

    fn contains_angle(&self, angle: RegionedAngle2D) -> bool {
        let start = self.start_angle.get_angle().rem_euclid(360.0);
        let end = self.end_angle.get_angle().rem_euclid(360.0);
        let angle = angle.get_angle().rem_euclid(360.0);
        let span = (end - start).rem_euclid(360.0);
        let offset = (angle - start).rem_euclid(360.0);
        offset <= span + 1e-10
    }
}
