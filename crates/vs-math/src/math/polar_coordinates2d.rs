#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use rs_math3d::Vec3d;

use super::{AnonymizedCoordinateSystem, CoordinatedPoint2D, CoordinatedRegionedAngle2D};

#[derive(Clone)]
pub struct PolarCoordinates2D {
    radius: f64,
    angle: CoordinatedRegionedAngle2D,
}

impl PolarCoordinates2D {
    #[must_use]
    pub fn new(radius: f64, angle: CoordinatedRegionedAngle2D) -> Self {
        Self { radius, angle }
    }

    #[must_use]
    pub fn convert_to(&self, coordinate_system: AnonymizedCoordinateSystem) -> PolarCoordinates2D {
        let new_angle = self.angle.convert_to(coordinate_system);
        PolarCoordinates2D::new(self.radius, new_angle)
    }

    #[must_use]
    pub fn to_cartesian(&self) -> CoordinatedPoint2D {
        let angle_radians = self.angle.get_regioned_angle().radians();
        let x = self.radius * angle_radians.cos();
        let y = self.radius * angle_radians.sin();
        CoordinatedPoint2D::new(self.angle.get_coordinate_system(), Vec3d::new(x, y, 0.0))
    }

    #[must_use]
    pub fn get_radius(&self) -> f64 {
        self.radius
    }

    #[must_use]
    pub fn get_angle(&self) -> CoordinatedRegionedAngle2D {
        self.angle.clone()
    }

    #[must_use]
    pub fn get_coordinate_system(&self) -> AnonymizedCoordinateSystem {
        self.angle.get_coordinate_system()
    }
}
