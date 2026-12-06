use super::{
    RegionedAngle3D, Vec3d, Vec3dExt, Vector, WrappedCoordinateSystem3D, global_coordinate_system,
};

#[derive(Clone, Debug)]
pub struct CoordinatedPoint3D {
    pub(super) wrapped_coordinate_system: WrappedCoordinateSystem3D,
    pub(super) local_coordinates: Vec3d,
}

impl PartialEq for CoordinatedPoint3D {
    fn eq(&self, other: &Self) -> bool {
        let global_self = self.wrapped_coordinate_system.to_global(self);
        let global_other = other.wrapped_coordinate_system.to_global(other);
        let diff = global_self - global_other;
        diff.length() < 1e-6
    }
}

impl CoordinatedPoint3D {
    #[must_use]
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

    #[must_use]
    pub fn to_global_point(&self) -> CoordinatedPoint3D {
        self.convert_to(&global_coordinate_system())
    }

    #[must_use]
    pub fn get_rotated_point_around_z_axis(
        coordinate_system: &WrappedCoordinateSystem3D,
        radius: f64,
        angle: RegionedAngle3D,
    ) -> CoordinatedPoint3D {
        let cos_angle = angle.radians().cos();
        let sin_angle = angle.radians().sin();
        let rotated_x = radius * cos_angle - radius * sin_angle;
        let rotated_y = radius * sin_angle + radius * cos_angle;
        let new_local = Vec3d::new(rotated_x, rotated_y, 0.0);
        CoordinatedPoint3D::new(coordinate_system.clone(), new_local)
    }

    #[must_use]
    pub fn to_global_vector(&self) -> Vector {
        self.to_global_point().local_coordinates
    }

    #[must_use]
    pub fn convert_to(
        &self,
        wrapped_coordinate_system: &WrappedCoordinateSystem3D,
    ) -> CoordinatedPoint3D {
        let global_point = self.wrapped_coordinate_system.to_global(self);
        wrapped_coordinate_system.from_global(global_point)
    }

    #[must_use]
    pub fn plus(&self, other: Vec3d) -> CoordinatedPoint3D {
        let new_local = self.local_coordinates + other;
        CoordinatedPoint3D::new(self.wrapped_coordinate_system.clone(), new_local)
    }

    #[must_use]
    pub fn minus_point(&self, other: &CoordinatedPoint3D) -> Vector {
        self.to_global_vector() - other.to_global_vector()
    }

    #[must_use]
    pub fn rotate(
        &self,
        around: &CoordinatedPoint3D,
        angle: RegionedAngle3D,
    ) -> CoordinatedPoint3D {
        let around_local = around.convert_to(&self.wrapped_coordinate_system);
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

    #[must_use]
    pub fn distance_to(&self, other: &CoordinatedPoint3D) -> f64 {
        let global_self = self.wrapped_coordinate_system.to_global(self);
        let global_other = other.wrapped_coordinate_system.to_global(other);
        (global_self - global_other).length()
    }

    #[must_use]
    pub fn get_x(&self) -> f64 {
        self.local_coordinates.x
    }

    #[must_use]
    pub fn get_y(&self) -> f64 {
        self.local_coordinates.y
    }

    #[must_use]
    pub fn get_z(&self) -> f64 {
        self.local_coordinates.z
    }

    #[must_use]
    pub fn get_local_point(&self) -> Vec3d {
        self.local_coordinates
    }

    #[must_use]
    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem3D {
        self.wrapped_coordinate_system.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::*;

    #[test]
    fn coordinated_point_methods_cover_conversion_rotation_and_distance() {
        let translated = translated_coordinate_system();
        let rotated = rotated_coordinate_system();
        let point = CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0));
        let same_global =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 0.0));
        let plus_result = point.plus(Vec3d::new(1.0, -2.0, 0.0));
        let rotated_point =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(2.0, 0.0, 0.0)).rotate(
                &CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
                RegionedAngle3D::new(90.0, -180.0, 180.0),
            );

        assert_eq!(point, same_global);
        assert_vec_eq(
            point
                .convert_to(&global_coordinate_system())
                .get_local_point(),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            point.convert_to(&rotated).get_local_point(),
            Vec3d::new(-4.0, -11.0, 0.0),
        );
        assert_vec_eq(plus_result.get_local_point(), Vec3d::new(3.0, 1.0, 0.0));
        assert_global_point_eq(&rotated_point, Vec3d::new(0.0, 2.0, 0.0));
        assert_float_eq(
            point.distance_to(&CoordinatedPoint3D::new(
                global_coordinate_system(),
                Vec3d::new(15.0, 2.0, 0.0),
            )),
            5.0,
        );
        assert_float_eq(point.get_x(), 2.0);
        assert_float_eq(point.get_y(), 3.0);
        assert_float_eq(point.get_z(), 0.0);
        assert_vec_eq(point.get_local_point(), Vec3d::new(2.0, 3.0, 0.0));
    }
}
