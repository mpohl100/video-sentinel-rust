use super::{
    CoordinateSystem3D, CoordinatedPoint3D, CoordinatedVector3D, Mat3d, RegionedAngle3D, Vec3d,
    Vector, WrappedCoordinateSystem3D, cross, dot, global_coordinate_system,
};

#[derive(Clone)]
pub enum AnonymizedCoordinateSystem3D {
    Direct(CoordinateSystem3D),
    Indirect(WrappedCoordinateSystem3D),
}

impl AnonymizedCoordinateSystem3D {
    #[must_use]
    pub fn new_direct(coordinate_system: CoordinateSystem3D) -> Self {
        Self::Direct(coordinate_system)
    }

    #[must_use]
    pub fn new_indirect(coordinate_system: &CoordinateSystem3D) -> Self {
        Self::Indirect(WrappedCoordinateSystem3D::new(
            coordinate_system.origin,
            coordinate_system.x_axis,
            coordinate_system.y_axis,
            coordinate_system.z_axis,
        ))
    }

    #[must_use]
    pub fn from_x_and_z_axes(origin: Vec3d, x_axis: Vec3d, z_axis: Vec3d) -> Self {
        Self::Direct(CoordinateSystem3D::from_x_and_z_axes(
            origin, x_axis, z_axis,
        ))
    }

    pub fn rotate(&mut self, angle: RegionedAngle3D) {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.rotate(angle),
            Self::Indirect(coordinate_system) => coordinate_system.rotate(angle),
        }
    }

    pub fn rotate_around_x_axis(&mut self, angle: RegionedAngle3D) {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.rotate_around_x_axis(angle),
            Self::Indirect(coordinate_system) => coordinate_system.rotate_around_x_axis(angle),
        }
    }

    pub fn rotate_around_y_axis(&mut self, angle: RegionedAngle3D) {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.rotate_around_y_axis(angle),
            Self::Indirect(coordinate_system) => coordinate_system.rotate_around_y_axis(angle),
        }
    }

    pub fn rotate_around_z_axis(&mut self, angle: RegionedAngle3D) {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.rotate_around_z_axis(angle),
            Self::Indirect(coordinate_system) => coordinate_system.rotate_around_z_axis(angle),
        }
    }

    pub fn rotate_z_axis_to(&mut self, target_z_axis: Vec3d) {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.rotate_z_axis_to(target_z_axis),
            Self::Indirect(coordinate_system) => coordinate_system.rotate_z_axis_to(target_z_axis),
        }
    }

    #[must_use]
    pub fn duplicate(&self) -> Self {
        match self {
            Self::Direct(coordinate_system) => Self::Direct(coordinate_system.clone()),
            Self::Indirect(coordinate_system) => Self::Indirect(coordinate_system.duplicate()),
        }
    }

    #[must_use]
    pub fn get_axis_and_angle(&self, start_axis: Vec3d, target_axis: Vec3d) -> (Vec3d, f64) {
        match self {
            Self::Direct(coordinate_system) => {
                coordinate_system.get_axis_and_angle(start_axis, target_axis)
            }
            Self::Indirect(coordinate_system) => {
                coordinate_system.get_axis_and_angle(start_axis, target_axis)
            }
        }
    }

    #[must_use]
    pub fn get_rotation_matrix(&self, axis: Vec3d, angle: f64) -> Mat3d<f64> {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.get_rotation_matrix(axis, angle),
            Self::Indirect(coordinate_system) => coordinate_system.get_rotation_matrix(axis, angle),
        }
    }

    pub fn apply_rotation_matrix(&mut self, rotation_matrix: Mat3d<f64>) {
        match self {
            Self::Direct(coordinate_system) => {
                coordinate_system.apply_rotation_matrix(rotation_matrix);
            }
            Self::Indirect(coordinate_system) => {
                coordinate_system.apply_rotation_matrix(rotation_matrix);
            }
        }
    }

    #[must_use]
    pub fn to_local(&self, point: &CoordinatedPoint3D) -> CoordinatedPoint3D {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.to_local(point),
            Self::Indirect(coordinate_system) => coordinate_system.to_local(point),
        }
    }

    #[must_use]
    pub fn convert_from_global(&self, global_point: &CoordinatedPoint3D) -> CoordinatedPoint3D {
        let global_coordinates = global_point.get_local_point();
        match self {
            Self::Direct(coordinate_system) => {
                coordinate_system.convert_from_global(global_coordinates)
            }
            Self::Indirect(coordinate_system) => coordinate_system.from_global(global_coordinates),
        }
    }

    #[must_use]
    pub fn from_global(&self, global_point: Vec3d) -> CoordinatedPoint3D {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.convert_from_global(global_point),
            Self::Indirect(coordinate_system) => coordinate_system.from_global(global_point),
        }
    }

    #[must_use]
    pub fn to_global(&self, point: &CoordinatedPoint3D) -> CoordinatedPoint3D {
        let global_coordinates = match self {
            Self::Direct(coordinate_system) => coordinate_system.to_global(point),
            Self::Indirect(coordinate_system) => coordinate_system.to_global(point),
        };
        CoordinatedPoint3D::new(global_coordinate_system(), global_coordinates)
    }

    #[must_use]
    pub fn get_angle_between(&self, other: &Self) -> RegionedAngle3D {
        let self_x_axis = self.get_x_axis();
        let other_x_axis = other.get_x_axis();
        let dot_product = dot(&self_x_axis, &other_x_axis);
        let cross_product = cross(&self_x_axis, &other_x_axis);
        RegionedAngle3D::new(
            cross_product.z.atan2(dot_product).to_degrees(),
            -180.0,
            180.0,
        )
    }

    pub fn align_x_axis_with(&mut self, other: &Self) {
        let angle_between = self.get_angle_between(other);
        self.rotate(RegionedAngle3D::new(
            -angle_between.angle_degrees,
            angle_between.min_degrees,
            angle_between.max_degrees,
        ));
    }

    #[must_use]
    pub fn get_origin(&self) -> Vec3d {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.origin,
            Self::Indirect(coordinate_system) => coordinate_system.get_origin(),
        }
    }

    #[must_use]
    pub fn get_x_axis(&self) -> Vec3d {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.x_axis,
            Self::Indirect(coordinate_system) => coordinate_system.get_x_axis(),
        }
    }

    #[must_use]
    pub fn get_y_axis(&self) -> Vec3d {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.y_axis,
            Self::Indirect(coordinate_system) => coordinate_system.get_y_axis(),
        }
    }

    #[must_use]
    pub fn get_z_axis(&self) -> Vec3d {
        match self {
            Self::Direct(coordinate_system) => coordinate_system.z_axis,
            Self::Indirect(coordinate_system) => coordinate_system.get_z_axis(),
        }
    }

    #[must_use]
    pub fn to_global_vector(&self, vector: Vector) -> Vector {
        self.as_wrapped_coordinate_system().to_global_vector(vector)
    }

    #[must_use]
    pub fn from_global_vector(&self, vector: Vector) -> CoordinatedVector3D {
        self.as_wrapped_coordinate_system()
            .from_global_vector(vector)
    }

    fn as_wrapped_coordinate_system(&self) -> WrappedCoordinateSystem3D {
        match self {
            Self::Direct(coordinate_system) => WrappedCoordinateSystem3D::new(
                coordinate_system.origin,
                coordinate_system.x_axis,
                coordinate_system.y_axis,
                coordinate_system.z_axis,
            ),
            Self::Indirect(coordinate_system) => coordinate_system.duplicate(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::*;

    #[test]
    fn anonymized_coordinate_system3d_converts_points_and_vectors_in_both_modes() {
        let coordinate_system = CoordinateSystem3D::new(
            Vec3d::new(10.0, -5.0, 2.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let direct = AnonymizedCoordinateSystem3D::new_direct(coordinate_system.clone());
        let indirect = AnonymizedCoordinateSystem3D::new_indirect(&coordinate_system);
        let global_point =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 5.0));

        for coordinate_system in [&direct, &indirect] {
            assert_vec_eq(coordinate_system.get_origin(), Vec3d::new(10.0, -5.0, 2.0));
            let local_point = coordinate_system.convert_from_global(&global_point);
            assert_vec_eq(local_point.get_local_point(), Vec3d::new(2.0, 3.0, 3.0));
            assert_global_point_eq(
                &coordinate_system.to_global(&local_point),
                Vec3d::new(12.0, -2.0, 5.0),
            );

            let local_vector = coordinate_system.from_global_vector(Vec3d::new(2.0, 3.0, 4.0));
            assert_vec_eq(local_vector.get_local_vector(), Vec3d::new(2.0, 3.0, 4.0));
            assert_vec_eq(
                coordinate_system.to_global_vector(local_vector.get_local_vector()),
                Vec3d::new(2.0, 3.0, 4.0),
            );
        }
    }

    #[test]
    fn anonymized_coordinate_system3d_forwards_axis_and_rotation_operations() {
        let coordinate_system = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut direct = AnonymizedCoordinateSystem3D::new_direct(coordinate_system.clone());
        let mut indirect = AnonymizedCoordinateSystem3D::new_indirect(&coordinate_system);
        let angle = RegionedAngle3D::new(30.0, -180.0, 180.0);

        assert_float_eq(direct.get_angle_between(&indirect).get_angle(), 0.0);
        let (direct_axis, direct_angle) =
            direct.get_axis_and_angle(Vec3d::new(1.0, 0.0, 0.0), Vec3d::new(0.0, 1.0, 0.0));
        let (indirect_axis, indirect_angle) =
            indirect.get_axis_and_angle(Vec3d::new(1.0, 0.0, 0.0), Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(direct_axis, indirect_axis);
        assert_float_eq(direct_angle, indirect_angle);
        assert_eq!(
            direct.get_rotation_matrix(Vec3d::new(0.0, 0.0, 1.0), 0.5),
            indirect.get_rotation_matrix(Vec3d::new(0.0, 0.0, 1.0), 0.5)
        );

        direct.rotate(angle);
        indirect.rotate(angle);
        direct.rotate_around_x_axis(angle);
        indirect.rotate_around_x_axis(angle);
        direct.rotate_around_y_axis(angle);
        indirect.rotate_around_y_axis(angle);
        direct.rotate_around_z_axis(angle);
        indirect.rotate_around_z_axis(angle);
        let rotation_matrix = direct.get_rotation_matrix(Vec3d::new(0.0, 0.0, 1.0), 0.25);
        direct.apply_rotation_matrix(rotation_matrix);
        indirect.apply_rotation_matrix(rotation_matrix);
        direct.rotate_z_axis_to(Vec3d::new(0.0, 0.0, 1.0));
        indirect.rotate_z_axis_to(Vec3d::new(0.0, 0.0, 1.0));
        direct.align_x_axis_with(&direct.duplicate());
        indirect.align_x_axis_with(&indirect.duplicate());

        assert_vec_eq(direct.get_origin(), indirect.get_origin());
        assert_vec_eq(direct.get_x_axis(), indirect.get_x_axis());
        assert_vec_eq(direct.get_y_axis(), indirect.get_y_axis());
        assert_vec_eq(direct.get_z_axis(), indirect.get_z_axis());
        assert_vec_eq(direct.duplicate().get_x_axis(), direct.get_x_axis());
        assert_vec_eq(indirect.duplicate().get_x_axis(), indirect.get_x_axis());
    }
}
