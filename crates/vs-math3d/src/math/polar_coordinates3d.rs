use super::*;

#[derive(Clone)]
pub struct PolarCoordinates3D {
    pub(super) radius: f64,
    pub(super) angle: CoordinatedRegionedAngle3D,
}

impl PolarCoordinates3D {
    pub fn new(radius: f64, angle: CoordinatedRegionedAngle3D) -> Self {
        Self { radius, angle }
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
    ) -> PolarCoordinates3D {
        let new_angle = self.angle.convert_to(wrapped_coordinate_system);
        PolarCoordinates3D::new(self.radius, new_angle)
    }

    pub fn to_cartesian(&self) -> CoordinatedPoint3D {
        let angle_radians = self.angle.get_regioned_angle().radians();
        let x = self.radius * angle_radians.cos();
        let y = self.radius * angle_radians.sin();
        CoordinatedPoint3D::new(self.angle.get_coordinate_system(), Vec3d::new(x, y, 0.0))
    }

    pub fn get_radius(&self) -> f64 {
        self.radius
    }

    pub fn get_angle(&self) -> CoordinatedRegionedAngle3D {
        self.angle.clone()
    }

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem3D {
        self.angle.get_coordinate_system()
    }
}
