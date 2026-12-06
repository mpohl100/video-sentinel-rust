use super::{CoordinatedPoint3D, Line3D, Vec3d, WrappedCoordinateSystem3D};

#[derive(Clone, Debug)]
pub struct CoordinatedLine3D {
    pub(super) start: CoordinatedPoint3D,
    pub(super) end: CoordinatedPoint3D,
}

impl CoordinatedLine3D {
    #[must_use]
    pub fn new(start: CoordinatedPoint3D, end: CoordinatedPoint3D) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        self.start.distance_to(&self.end)
    }

    #[must_use]
    pub fn direction(&self) -> Vec3d {
        self.end.to_global_point().get_local_point()
            - self.start.to_global_point().get_local_point()
    }

    #[must_use]
    pub fn convert_to(
        &self,
        wrapped_coordinate_system: &WrappedCoordinateSystem3D,
    ) -> CoordinatedLine3D {
        CoordinatedLine3D {
            start: self.start.convert_to(wrapped_coordinate_system),
            end: self.end.convert_to(wrapped_coordinate_system),
        }
    }

    #[must_use]
    pub fn is_line(&self) -> bool {
        !((self.start.get_x() - self.end.get_x()).abs() < f64::EPSILON
            && (self.start.get_y() - self.end.get_y()).abs() < f64::EPSILON
            && (self.start.get_z() - self.end.get_z()).abs() < f64::EPSILON)
    }

    #[must_use]
    pub fn to_global_line(&self) -> Line3D {
        let global_start = self.start.wrapped_coordinate_system.to_global(&self.start);
        let global_end = self.end.wrapped_coordinate_system.to_global(&self.end);
        Line3D::new(global_start, global_end)
    }

    #[must_use]
    pub fn get_intersection_point(&self, other: &CoordinatedLine3D) -> Option<CoordinatedPoint3D> {
        let global_line1 = self.to_global_line();
        let global_line2 = other.to_global_line();
        if global_line1.intersects(&global_line2) {
            // For simplicity, we will return the midpoint of the intersection as the intersection point
            let global_intersection_point = global_line1.get_intersection_point(&global_line2);
            let target_coordinate_system = self.start.wrapped_coordinate_system.clone();
            let intersection_point =
                target_coordinate_system.from_global(global_intersection_point);
            Some(intersection_point)
        } else {
            None
        }
    }

    #[must_use]
    pub fn intersects(&self, other: &CoordinatedLine3D) -> bool {
        let global_line1 = self.to_global_line();
        let global_line2 = other.to_global_line();
        global_line1.intersects(&global_line2)
    }

    #[must_use]
    pub fn get_start(&self) -> CoordinatedPoint3D {
        self.start.clone()
    }

    #[must_use]
    pub fn get_end(&self) -> CoordinatedPoint3D {
        self.end.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::global_coordinate_system;
    use crate::math::test_utils::*;

    #[test]
    fn coordinated_line_methods_cover_length_conversion_and_intersection() {
        let translated = translated_coordinate_system();
        let line = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0)),
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(5.0, 7.0, 0.0)),
        );
        let converted = line.convert_to(&global_coordinate_system());
        let diagonal = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(4.0, 4.0, 0.0)),
        );
        let cross_system = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(-10.0, 9.0, 0.0)),
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(-6.0, 5.0, 0.0)),
        );
        let separate = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(5.0, 0.0, 0.0)),
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(6.0, 0.0, 0.0)),
        );

        assert_float_eq(line.length(), 5.0);
        assert_vec_eq(
            converted.get_start().get_local_point(),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            converted.get_end().get_local_point(),
            Vec3d::new(15.0, 2.0, 0.0),
        );
        assert_vec_eq(line.to_global_line().start, Vec3d::new(12.0, -2.0, 0.0));
        assert_vec_eq(line.to_global_line().end, Vec3d::new(15.0, 2.0, 0.0));
        assert!(diagonal.intersects(&cross_system));
        assert!(!diagonal.intersects(&separate));

        let intersection = diagonal.get_intersection_point(&cross_system);

        assert!(intersection.is_some());
        assert_global_point_eq(&intersection.unwrap(), Vec3d::new(2.0, 2.0, 0.0));
        assert_global_point_eq(&line.get_start(), Vec3d::new(12.0, -2.0, 0.0));
        assert_global_point_eq(&line.get_end(), Vec3d::new(15.0, 2.0, 0.0));
    }
}
