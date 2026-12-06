use super::*;

#[derive(Clone, Debug)]
pub struct CoordinatedPoint3D {
    pub(super) wrapped_coordinate_system: WrappedCoordinateSystem3D,
    pub(super) local_coordinates: Vec3d,
}

impl PartialEq for CoordinatedPoint3D {
    fn eq(&self, other: &Self) -> bool {
        let global_self = self.wrapped_coordinate_system.to_global(self.clone());
        let global_other = other.wrapped_coordinate_system.to_global(other.clone());
        let diff = global_self - global_other;
        diff.length() < 1e-6
    }
}

impl CoordinatedPoint3D {
    pub fn new(
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
        local_coordinates: Vec3d,
    ) -> Self {
        Self {
            wrapped_coordinate_system,
            local_coordinates,
        }
    }

    pub fn set_y(&mut self, y: f64) {
        self.local_coordinates.y = y;
    }

    pub fn set_x(&mut self, x: f64) {
        self.local_coordinates.x = x;
    }

    pub fn set_z(&mut self, z: f64) {
        self.local_coordinates.z = z;
    }

    pub fn to_global_point(&self) -> CoordinatedPoint3D {
        self.convert_to(global_coordinate_system())
    }

    pub fn get_rotated_point_around_z_axis(
        coordinate_system: WrappedCoordinateSystem3D,
        radius: f64,
        angle: RegionedAngle3D,
    ) -> CoordinatedPoint3D {
        let cos_angle = angle.radians().cos();
        let sin_angle = angle.radians().sin();
        let rotated_x = radius * cos_angle - radius * sin_angle;
        let rotated_y = radius * sin_angle + radius * cos_angle;
        let new_local = Vec3d::new(rotated_x, rotated_y, 0.0);
        CoordinatedPoint3D::new(coordinate_system, new_local)
    }

    pub fn to_global_vector(&self) -> Vector {
        self.to_global_point().local_coordinates
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
    ) -> CoordinatedPoint3D {
        let global_point = self.wrapped_coordinate_system.to_global(self.clone());
        wrapped_coordinate_system.from_global(global_point)
    }

    pub fn plus(&self, other: Vec3d) -> CoordinatedPoint3D {
        let new_local = self.local_coordinates + other;
        CoordinatedPoint3D::new(self.wrapped_coordinate_system.clone(), new_local)
    }

    pub fn minus_point(&self, other: &CoordinatedPoint3D) -> Vector {
        self.to_global_vector() - other.to_global_vector()
    }

    pub fn rotate(&self, around: CoordinatedPoint3D, angle: RegionedAngle3D) -> CoordinatedPoint3D {
        let around_local = around.convert_to(self.wrapped_coordinate_system.clone());
        let translated_x = self.local_coordinates.x - around_local.local_coordinates.x;
        let translated_y = self.local_coordinates.y - around_local.local_coordinates.y;
        let cos_angle = angle.radians().cos();
        let sin_angle = angle.radians().sin();
        let rotated_x = translated_x * cos_angle - translated_y * sin_angle;
        let rotated_y = translated_x * sin_angle + translated_y * cos_angle;
        let new_local = Vec3d::new(
            rotated_x + around_local.local_coordinates.x,
            rotated_y + around_local.local_coordinates.y,
            0.0,
        );
        CoordinatedPoint3D::new(self.wrapped_coordinate_system.clone(), new_local)
    }

    pub fn distance_to(&self, other: CoordinatedPoint3D) -> f64 {
        let global_self = self.wrapped_coordinate_system.to_global(self.clone());
        let global_other = other.wrapped_coordinate_system.to_global(other.clone());
        (global_self - global_other).length()
    }

    pub fn get_x(&self) -> f64 {
        self.local_coordinates.x
    }

    pub fn get_y(&self) -> f64 {
        self.local_coordinates.y
    }

    pub fn get_z(&self) -> f64 {
        self.local_coordinates.z
    }

    pub fn get_local_point(&self) -> Vec3d {
        self.local_coordinates
    }

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem3D {
        self.wrapped_coordinate_system.clone()
    }
}
