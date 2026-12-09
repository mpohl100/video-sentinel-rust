use super::{
    CoordinatedPoint3D, Mat3d, PI, RegionedAngle3D, Vec3d, WrappedCoordinateSystem3D, cross, dot,
    global_coordinate_system,
};

#[derive(Clone, Debug)]
pub struct CoordinateSystem3D {
    pub(super) origin: Vec3d,
    pub(super) x_axis: Vec3d,
    pub(super) y_axis: Vec3d,
    pub(super) z_axis: Vec3d,
}

impl CoordinateSystem3D {
    /// Creates a coordinate system from an origin and three orthogonal axes.
    ///
    /// # Panics
    ///
    /// Panics if any pair of normalized axes is not orthogonal.
    #[must_use]
    pub fn new(origin: Vec3d, x_axis: Vec3d, y_axis: Vec3d, z_axis: Vec3d) -> Self {
        let unit_x = x_axis.normalize();
        let unit_y = y_axis.normalize();
        let unit_z = z_axis.normalize();
        // Assert the axes are orthogonal
        let dot_x_and_y = unit_x.dot(&unit_y);
        let x_axis_alignment_with_z = unit_x.dot(&unit_z);
        let y_axis_alignment_with_z = unit_y.dot(&unit_z);
        assert!(
            dot_x_and_y.abs() < 1e-6,
            "X and Y axes are not orthogonal: dot product = {dot_x_and_y}, x_axis = {unit_x:?}, y_axis = {unit_y:?}"
        );
        assert!(
            x_axis_alignment_with_z.abs() < 1e-6,
            "X and Z axes are not orthogonal: dot product = {x_axis_alignment_with_z}, x_axis = {unit_x:?}, z_axis = {unit_z:?}"
        );
        assert!(
            y_axis_alignment_with_z.abs() < 1e-6,
            "Y and Z axes are not orthogonal: dot product = {y_axis_alignment_with_z}, y_axis = {unit_y:?}, z_axis = {unit_z:?}"
        );
        Self {
            origin,
            x_axis: unit_x,
            y_axis: unit_y,
            z_axis: unit_z,
        }
    }

    /// Creates a coordinate system from its origin, X axis, and Z axis.
    ///
    /// # Panics
    ///
    /// Panics if the normalized axes are not orthogonal.
    #[must_use]
    pub fn from_x_and_z_axes(origin: Vec3d, x_axis: Vec3d, z_axis: Vec3d) -> Self {
        let unit_x = x_axis.normalize();
        let unit_z = z_axis.normalize();
        let unit_y = cross(&unit_z, &unit_x).normalize();
        // Assert the axes are orthogonal
        let dot_x_and_y = unit_x.dot(&unit_y);
        let x_axis_alignment_with_z = unit_x.dot(&unit_z);
        let y_axis_alignment_with_z = unit_y.dot(&unit_z);
        assert!(
            dot_x_and_y.abs() < 1e-6,
            "X and Y axes are not orthogonal: dot product = {dot_x_and_y}, x_axis = {unit_x:?}, y_axis = {unit_y:?}"
        );
        assert!(
            x_axis_alignment_with_z.abs() < 1e-6,
            "X and Z axes are not orthogonal: dot product = {x_axis_alignment_with_z}, x_axis = {unit_x:?}, z_axis = {unit_z:?}"
        );
        assert!(
            y_axis_alignment_with_z.abs() < 1e-6,
            "Y and Z axes are not orthogonal: dot product = {y_axis_alignment_with_z}, y_axis = {unit_y:?}, z_axis = {unit_z:?}"
        );
        Self {
            origin,
            x_axis: unit_x,
            y_axis: unit_y,
            z_axis: unit_z,
        }
    }

    pub fn rotate_z_axis_to(&mut self, target_z_axis: Vec3d) {
        let (axis, angle) = self.get_axis_and_angle(self.z_axis, target_z_axis);
        self.rotate_around_axis(axis, angle);
    }

    #[must_use]
    pub fn get_axis_and_angle(&self, start_axis: Vec3d, target_axis: Vec3d) -> (Vec3d, f64) {
        let start = start_axis.normalize();
        let target = target_axis.normalize();

        let mut axis = start.cross(&target);
        let sin_angle = axis.norm();
        let cos_angle = start.dot(&target).clamp(-1.0, 1.0);
        let angle;

        if sin_angle < 1e-10 {
            if cos_angle > 0.0 {
                return (Vec3d::new(1.0, 0.0, 0.0), 0.0);
            }
            let mut helper = Vec3d::new(1.0, 0.0, 0.0);
            if start.dot(&helper).abs() < 1e-6 {
                helper = Vec3d::new(0.0, 1.0, 0.0);
            }
            axis = start.cross(&helper).normalize();
            angle = PI;
        } else {
            axis /= sin_angle;
            angle = sin_angle.atan2(cos_angle);
        }
        (axis, angle)
    }

    pub fn rotate(&mut self, angle: RegionedAngle3D) {
        self.rotate_around_z_axis(angle);
    }

    pub fn rotate_around_z_axis(&mut self, angle: RegionedAngle3D) {
        let radians = angle.radians();
        let cosine = radians.cos();
        let sine = radians.sin();
        let vec = Vec3d::new(1.0, 0.0, 0.0);
        let rotation_matrix_around_z =
            Mat3d::new(cosine, -sine, 0.0, sine, cosine, 0.0, 0.0, 0.0, 1.0);
        let rotated_vec = rotation_matrix_around_z * vec;
        let global_coordinate_system = global_coordinate_system();
        let coordinated_rotated_point = CoordinatedPoint3D::new(
            WrappedCoordinateSystem3D::new(self.origin, self.x_axis, self.y_axis, self.z_axis),
            rotated_vec,
        );
        let converted_rotated_point =
            coordinated_rotated_point.convert_to(&global_coordinate_system);
        let rotated_x_axis = (converted_rotated_point.local_coordinates - self.origin).normalize();
        let fixed_z_axis = self.z_axis;
        let derived_y_axis = fixed_z_axis.cross(&rotated_x_axis).normalize();

        self.x_axis = rotated_x_axis;
        self.y_axis = derived_y_axis;
        self.z_axis = fixed_z_axis;
    }

    pub fn rotate_around_y_axis(&mut self, angle: RegionedAngle3D) {
        let radians = angle.radians();
        let cosine = radians.cos();
        let sine = radians.sin();
        let vec = Vec3d::new(1.0, 0.0, 0.0);
        let rotation_matrix_around_y =
            Mat3d::new(cosine, 0.0, sine, 0.0, 1.0, 0.0, -sine, 0.0, cosine);
        let rotated_vec = rotation_matrix_around_y * vec;
        let global_coordinate_system = global_coordinate_system();
        let coordinated_rotated_point = CoordinatedPoint3D::new(
            WrappedCoordinateSystem3D::new(self.origin, self.x_axis, self.y_axis, self.z_axis),
            rotated_vec,
        );
        let converted_rotated_point =
            coordinated_rotated_point.convert_to(&global_coordinate_system);
        let rotated_x_axis = (converted_rotated_point.local_coordinates - self.origin).normalize();
        let fixed_y_axis = self.y_axis;
        let derived_z_axis = rotated_x_axis.cross(&fixed_y_axis).normalize();

        self.x_axis = rotated_x_axis;
        self.y_axis = fixed_y_axis;
        self.z_axis = derived_z_axis;
    }

    pub fn rotate_around_x_axis(&mut self, angle: RegionedAngle3D) {
        let radians = angle.radians();
        let cosine = radians.cos();
        let sine = radians.sin();
        let vec = Vec3d::new(0.0, 1.0, 0.0);
        let rotation_matrix_around_x =
            Mat3d::new(1.0, 0.0, 0.0, 0.0, cosine, -sine, 0.0, sine, cosine);
        let rotated_vec = rotation_matrix_around_x * vec;
        let global_coordinate_system = global_coordinate_system();
        let coordinated_rotated_point = CoordinatedPoint3D::new(
            WrappedCoordinateSystem3D::new(self.origin, self.x_axis, self.y_axis, self.z_axis),
            rotated_vec,
        );
        let converted_rotated_point =
            coordinated_rotated_point.convert_to(&global_coordinate_system);
        let rotated_y_axis = (converted_rotated_point.local_coordinates - self.origin).normalize();
        let fixed_x_axis = self.x_axis;
        let derived_z_axis = fixed_x_axis.cross(&rotated_y_axis).normalize();

        self.x_axis = fixed_x_axis;
        self.y_axis = rotated_y_axis;
        self.z_axis = derived_z_axis;
    }

    fn rotate_around_axis(&mut self, axis: Vec3d, angle: f64) {
        let norm = axis.norm();
        assert!(norm != 0.0, "Axis vector cannot be zero");
        let normalized_axis = axis.normalize();
        let rotation_matrix = self.get_rotation_matrix(normalized_axis, angle);
        self.apply_rotation_matrix(rotation_matrix);
    }

    #[must_use]
    pub fn get_rotation_matrix(&self, axis: Vec3d, angle: f64) -> Mat3d<f64> {
        let (axis_x, axis_y, axis_z) = (axis.x, axis.y, axis.z);

        let c = angle.cos();
        let s = angle.sin();
        let t = 1.0 - c;

        Mat3d::new(
            t * axis_x * axis_x + c,
            t * axis_x * axis_y - s * axis_z,
            t * axis_x * axis_z + s * axis_y,
            t * axis_x * axis_y + s * axis_z,
            t * axis_y * axis_y + c,
            t * axis_y * axis_z - s * axis_x,
            t * axis_x * axis_z - s * axis_y,
            t * axis_y * axis_z + s * axis_x,
            t * axis_z * axis_z + c,
        )
    }

    pub fn apply_rotation_matrix(&mut self, rotation_matrix: Mat3d<f64>) {
        self.x_axis = rotation_matrix * self.x_axis;
        self.y_axis = rotation_matrix * self.y_axis;
        self.z_axis = rotation_matrix * self.z_axis;
    }

    #[must_use]
    pub fn to_local(&self, point: &CoordinatedPoint3D) -> CoordinatedPoint3D {
        let global_point = point.wrapped_coordinate_system.to_global(point);
        let local_coordinates = self.to_local_coordinates(global_point);
        CoordinatedPoint3D::new(
            WrappedCoordinateSystem3D::new(self.origin, self.x_axis, self.y_axis, self.z_axis),
            local_coordinates,
        )
    }

    #[must_use]
    pub fn convert_from_global(&self, point: Vec3d) -> CoordinatedPoint3D {
        let local_coordinates = self.to_local_coordinates(point);
        CoordinatedPoint3D::new(
            WrappedCoordinateSystem3D::new(self.origin, self.x_axis, self.y_axis, self.z_axis),
            local_coordinates,
        )
    }

    #[must_use]
    pub fn to_global(&self, point: &CoordinatedPoint3D) -> Vec3d {
        let local = point.local_coordinates;
        self.origin + self.x_axis * local.x + self.y_axis * local.y + self.z_axis * local.z
    }

    pub(super) fn to_local_coordinates(&self, global: Vec3d) -> Vec3d {
        let relative = global - self.origin;
        let x = dot(&relative, &self.x_axis) / dot(&self.x_axis, &self.x_axis);
        let y = dot(&relative, &self.y_axis) / dot(&self.y_axis, &self.y_axis);
        let z = dot(&relative, &self.z_axis) / dot(&self.z_axis, &self.z_axis);
        Vec3d::new(x, y, z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::*;

    #[test]
    fn coordinate_system_rotate_z_axis_to_rotates_to_perpendicular_targets() {
        let mut target_y = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut target_x = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        target_y.rotate_z_axis_to(Vec3d::new(0.0, 2.0, 0.0));
        target_x.rotate_z_axis_to(Vec3d::new(3.0, 0.0, 0.0));

        assert_vec_eq(target_y.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(target_y.y_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(target_y.z_axis, Vec3d::new(0.0, 1.0, 0.0));

        assert_vec_eq(target_x.x_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(target_x.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(target_x.z_axis, Vec3d::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn coordinate_system_methods_cover_rotation_and_coordinate_conversion() {
        let translated = CoordinateSystem3D::new(
            Vec3d::new(10.0, -5.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let rotated = CoordinateSystem3D::new(
            Vec3d::new(1.0, 2.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let local_point = translated.convert_from_global(Vec3d::new(12.0, -2.0, 0.0));
        let point_in_global =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 0.0));
        let mut standard = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        assert_vec_eq(translated.origin, Vec3d::new(10.0, -5.0, 0.0));
        assert_vec_eq(translated.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(translated.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(local_point.get_local_point(), Vec3d::new(2.0, 3.0, 0.0));
        assert_vec_eq(
            translated.to_global(&CoordinatedPoint3D::new(
                translated_coordinate_system(),
                Vec3d::new(2.0, 3.0, 0.0),
            )),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            rotated.to_local_coordinates(Vec3d::new(4.0, 5.0, 0.0)),
            Vec3d::new(3.0, -3.0, 0.0),
        );
        assert_vec_eq(
            translated.to_local(&point_in_global).get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );

        standard.rotate(RegionedAngle3D::new(90.0, -180.0, 180.0));

        assert_vec_eq(standard.x_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(standard.y_axis, Vec3d::new(-1.0, 0.0, 0.0));
        assert_vec_eq(standard.z_axis, Vec3d::new(0.0, 0.0, 1.0));
        assert_vec_eq(
            standard.to_global(&CoordinatedPoint3D::new(
                global_coordinate_system(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(0.0, 1.0, 0.0),
        );
    }

    #[test]
    fn coordinate_system_axis_specific_rotations_keep_expected_axes() {
        let mut around_z = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut around_y = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut around_x = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        around_z.rotate_around_z_axis(RegionedAngle3D::new(90.0, -180.0, 180.0));
        around_y.rotate_around_y_axis(RegionedAngle3D::new(90.0, -180.0, 180.0));
        around_x.rotate_around_x_axis(RegionedAngle3D::new(90.0, -180.0, 180.0));

        assert_vec_eq(around_z.x_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(around_z.y_axis, Vec3d::new(-1.0, 0.0, 0.0));
        assert_vec_eq(around_z.z_axis, Vec3d::new(0.0, 0.0, 1.0));

        assert_vec_eq(around_y.x_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(around_y.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(around_y.z_axis, Vec3d::new(1.0, 0.0, 0.0));

        assert_vec_eq(around_x.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(around_x.y_axis, Vec3d::new(0.0, 0.0, 1.0));
        assert_vec_eq(around_x.z_axis, Vec3d::new(0.0, -1.0, 0.0));
    }
}
