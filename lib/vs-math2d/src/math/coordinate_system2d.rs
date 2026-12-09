#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::Vec2D;

use super::{AnonymizedCoordinateSystem, CoordinatedPoint2D, RegionedAngle2D};

#[derive(Clone, Copy)]
pub struct CoordinateSystem2D {
    origin: Vec2D,
    x_axis: Vec2D,
    y_axis: Vec2D,
}

impl CoordinateSystem2D {
    pub(super) fn origin(&self) -> Vec2D {
        self.origin
    }

    pub(super) fn x_axis(&self) -> Vec2D {
        self.x_axis
    }

    pub(super) fn y_axis(&self) -> Vec2D {
        self.y_axis
    }
}

impl CoordinateSystem2D {
    #[must_use]
    pub fn new(origin: Vec2D, x_axis: Vec2D, y_axis: Vec2D) -> Self {
        Self {
            origin,
            x_axis,
            y_axis,
        }
    }

    pub fn rotate(&mut self, angle: RegionedAngle2D) {
        let angle_radians = angle.radians();
        let cos_angle = angle_radians.cos();
        let sin_angle = angle_radians.sin();
        let rotated_primary_axis = Vec2D::new(
            self.x_axis.x * cos_angle - self.y_axis.x * sin_angle,
            self.x_axis.y * cos_angle - self.y_axis.y * sin_angle,
        );
        let rotated_secondary_axis = Vec2D::new(
            self.x_axis.x * sin_angle + self.y_axis.x * cos_angle,
            self.x_axis.y * sin_angle + self.y_axis.y * cos_angle,
        );
        self.x_axis = rotated_primary_axis;
        self.y_axis = rotated_secondary_axis;
    }

    #[must_use]
    pub fn to_local(self, point: &CoordinatedPoint2D) -> CoordinatedPoint2D {
        let global_point = point.coordinate_system().to_global(point);
        let local_coordinates = self.to_local_coordinates(global_point.get_local_point());
        CoordinatedPoint2D::new(AnonymizedCoordinateSystem::Direct(self), local_coordinates)
    }

    #[must_use]
    pub fn convert_from_global(&self, point: Vec2D) -> CoordinatedPoint2D {
        let local_coordinates = self.to_local_coordinates(point);
        CoordinatedPoint2D::new(AnonymizedCoordinateSystem::Direct(*self), local_coordinates)
    }

    #[must_use]
    pub fn to_global(self, point: &CoordinatedPoint2D) -> Vec2D {
        let local = point.local_coordinates();
        self.origin + self.x_axis * local.x + self.y_axis * local.y
    }

    pub(super) fn to_local_coordinates(self, global: Vec2D) -> Vec2D {
        let relative = global - self.origin;
        let x = relative.dot(&self.x_axis) / self.x_axis.dot(&self.x_axis);
        let y = relative.dot(&self.y_axis) / self.y_axis.dot(&self.y_axis);
        Vec2D::new(x, y)
    }

    #[must_use]
    pub fn get_angle_between(&self, other: &AnonymizedCoordinateSystem) -> RegionedAngle2D {
        let self_x_axis = self.x_axis;
        let other_x_axis = match other {
            AnonymizedCoordinateSystem::Direct(cs) => cs.x_axis,
            AnonymizedCoordinateSystem::Indirect(wrapped_cs) => {
                wrapped_cs.coordinate_system().lock().unwrap().x_axis
            }
        };
        let dot = self_x_axis.dot(&other_x_axis);
        let cross = self_x_axis.perp(&other_x_axis);

        RegionedAngle2D::new(cross.atan2(dot).to_degrees(), -180.0, 180.0)
    }

    pub fn align_x_axis_with(&mut self, other: &AnonymizedCoordinateSystem) {
        let angle_between = self.get_angle_between(other);
        let angle_to_rotate = RegionedAngle2D::new(
            -angle_between.angle_degrees,
            angle_between.min_degrees,
            angle_between.max_degrees,
        );
        self.rotate(angle_to_rotate);
    }
}
