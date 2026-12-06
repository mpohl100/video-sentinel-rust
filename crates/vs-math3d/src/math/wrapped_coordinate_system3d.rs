use super::*;

#[derive(Clone, Debug)]
pub struct WrappedCoordinateSystem3D {
    pub(super) coordinate_system: Arc<Mutex<CoordinateSystem3D>>,
}

impl WrappedCoordinateSystem3D {
    pub fn new(origin: Vec3d, x_axis: Vec3d, y_axis: Vec3d, z_axis: Vec3d) -> Self {
        let coordinate_system = CoordinateSystem3D::new(origin, x_axis, y_axis, z_axis);
        Self {
            coordinate_system: Arc::new(Mutex::new(coordinate_system)),
        }
    }

    pub fn get_axis_and_angle(&self, start_axis: Vec3d, target_axis: Vec3d) -> (Vec3d, f64) {
        let cs = self.coordinate_system.lock().unwrap();
        cs.get_axis_and_angle(start_axis, target_axis)
    }

    pub fn get_rotation_matrix(&self, axis: Vec3d, angle: f64) -> Mat3d<f64> {
        let cs = self.coordinate_system.lock().unwrap();
        cs.get_rotation_matrix(axis, angle)
    }

    pub fn apply_rotation_matrix(&self, rotation_matrix: Mat3d<f64>) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.apply_rotation_matrix(rotation_matrix);
    }

    pub fn rotate_z_axis_to(&self, target_z_axis: Vec3d) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_z_axis_to(target_z_axis);
    }

    pub fn rotate(&self, angle: RegionedAngle3D) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate(angle);
    }

    pub fn rotate_around_z_axis(&self, angle: RegionedAngle3D) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_around_z_axis(angle);
    }

    pub fn rotate_around_x_axis(&self, angle: RegionedAngle3D) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_around_x_axis(angle);
    }

    pub fn rotate_around_y_axis(&self, angle: RegionedAngle3D) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_around_y_axis(angle);
    }

    pub fn to_local(&self, point: CoordinatedPoint3D) -> CoordinatedPoint3D {
        let cs = self.coordinate_system.lock().unwrap();
        cs.to_local(point)
    }

    pub fn from_global(&self, point: Vec3d) -> CoordinatedPoint3D {
        let cs = self.coordinate_system.lock().unwrap();
        cs.convert_from_global(point)
    }

    pub fn from_x_and_z_axes(origin: Vec3d, x_axis: Vec3d, z_axis: Vec3d) -> Self {
        let coordinate_system = CoordinateSystem3D::from_x_and_z_axes(origin, x_axis, z_axis);
        Self {
            coordinate_system: Arc::new(Mutex::new(coordinate_system)),
        }
    }

    pub fn to_global(&self, point: CoordinatedPoint3D) -> Vec3d {
        let cs = self.coordinate_system.lock().unwrap();
        cs.to_global(point)
    }

    pub fn get_angle_between(&self, other: &WrappedCoordinateSystem3D) -> RegionedAngle3D {
        if Arc::ptr_eq(&self.coordinate_system, &other.coordinate_system) {
            return RegionedAngle3D::new(0.0, -180.0, 180.0);
        }

        let cs1 = self.coordinate_system.lock().unwrap();
        let cs2 = other.coordinate_system.lock().unwrap();
        let self_x_axis = cs1.x_axis;
        let other_x_axis = cs2.x_axis;
        let dot = dot(&self_x_axis, &other_x_axis);
        let cross = cross(&self_x_axis, &other_x_axis);

        RegionedAngle3D::new(cross.z.atan2(dot).to_degrees(), -180.0, 180.0)
    }

    pub fn duplicate(&self) -> Self {
        let cs = self.coordinate_system.lock().unwrap();
        WrappedCoordinateSystem3D::new(cs.origin, cs.x_axis, cs.y_axis, cs.z_axis)
    }

    pub fn align_x_axis_with(&self, other: &WrappedCoordinateSystem3D) {
        let angle_between = self.get_angle_between(other);
        let angle_to_rotate = RegionedAngle3D::new(
            -angle_between.angle_degrees,
            angle_between.min_degrees,
            angle_between.max_degrees,
        );
        self.rotate(angle_to_rotate);
    }

    pub fn get_origin(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.origin
    }

    pub fn get_x_axis(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.x_axis
    }

    pub fn get_y_axis(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.y_axis
    }

    pub fn get_z_axis(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.z_axis
    }

    pub fn to_global_vector(&self, vector: Vector) -> Vector {
        let point_begin = CoordinatedPoint3D::new(self.duplicate(), Vec3d::new(0.0, 0.0, 0.0));
        let point_end = CoordinatedPoint3D::new(self.duplicate(), vector);
        let converted_point_begin = self.to_global(point_begin);
        let converted_point_end = self.to_global(point_end);
        Vec3d::new(
            converted_point_end.x - converted_point_begin.x,
            converted_point_end.y - converted_point_begin.y,
            converted_point_end.z - converted_point_begin.z,
        )
    }

    pub fn from_global_vector(&self, vector: Vector) -> CoordinatedVector3D {
        let global_coordinate_system = global_coordinate_system();
        let point_end = CoordinatedPoint3D::new(global_coordinate_system.clone(), vector);
        let point_begin =
            CoordinatedPoint3D::new(global_coordinate_system, Vec3d::new(0.0, 0.0, 0.0));
        let converted_point_begin = self.from_global(point_begin.local_coordinates);
        let converted_point_end = self.from_global(point_end.local_coordinates);
        CoordinatedVector3D::new(
            self.duplicate(),
            Vec3d::new(
                converted_point_end.get_x() - converted_point_begin.get_x(),
                converted_point_end.get_y() - converted_point_begin.get_y(),
                converted_point_end.get_z() - converted_point_begin.get_z(),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::*;

    #[test]
    fn wrapped_coordinate_system_rotate_z_axis_to_updates_axes() {
        let coordinate_system = global_coordinate_system();

        coordinate_system.rotate_z_axis_to(Vec3d::new(3.0, 0.0, 0.0));

        assert_vec_eq(coordinate_system.get_x_axis(), Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(coordinate_system.get_y_axis(), Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(coordinate_system.get_z_axis(), Vec3d::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn wrapped_coordinate_system_methods_cover_round_trips_angles_and_alignment() {
        let translated = translated_coordinate_system();
        let point = CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0));
        let global = global_coordinate_system();
        let rotated = WrappedCoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let duplicate = global.duplicate();
        let alignable = global_coordinate_system();

        assert_vec_eq(
            translated.to_global(point.clone()),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            translated
                .from_global(Vec3d::new(12.0, -2.0, 0.0))
                .get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );
        assert_vec_eq(
            translated
                .to_local(CoordinatedPoint3D::new(
                    global.clone(),
                    Vec3d::new(12.0, -2.0, 0.0),
                ))
                .get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );
        assert_float_eq(global.get_angle_between(&rotated).angle_degrees, 90.0);
        assert_float_eq(rotated.get_angle_between(&global).angle_degrees, -90.0);

        global.rotate(RegionedAngle3D::new(90.0, -180.0, 180.0));

        assert_vec_eq(
            global.to_global(CoordinatedPoint3D::new(
                global.clone(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(0.0, 1.0, 0.0),
        );
        assert_vec_eq(
            duplicate.to_global(CoordinatedPoint3D::new(
                duplicate.clone(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(1.0, 0.0, 0.0),
        );

        alignable.align_x_axis_with(&rotated);

        assert_float_eq(alignable.get_angle_between(&rotated).angle_degrees, 180.0);
    }
}
