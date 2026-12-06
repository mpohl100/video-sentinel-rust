use super::{RegionedAngle3D, Vec3d, Vec3dExt, cross, dot};

#[derive(Clone, Debug)]
pub struct Line3D {
    pub(super) start: Vec3d,
    pub(super) end: Vec3d,
}

impl PartialEq for Line3D {
    fn eq(&self, other: &Self) -> bool {
        let start_diff = self.start - other.start;
        let end_diff = self.end - other.end;
        start_diff.length() < 1e-6 && end_diff.length() < 1e-6
    }
}

impl Line3D {
    #[must_use]
    pub fn new(start: Vec3d, end: Vec3d) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub fn direction(&self) -> Vec3d {
        self.end - self.start
    }

    #[must_use]
    pub fn intersects(&self, other: &Line3D) -> bool {
        let self_start = self.start;
        let self_direction = self.end - self.start;
        let other_start = other.start;
        let other_direction = other.end - other.start;

        let direction_cross = cross(&self_direction, &other_direction);
        let start_offset = other_start - self_start;

        if direction_cross.length() < 1e-6 {
            // Lines are parallel
            return false;
        }

        let self_parameter = cross(&start_offset, &other_direction).z / direction_cross.z;
        let other_parameter = cross(&start_offset, &self_direction).z / direction_cross.z;

        (0.0..=1.0).contains(&self_parameter) && (0.0..=1.0).contains(&other_parameter)
    }

    #[must_use]
    pub fn get_intersection_point(&self, other: &Line3D) -> Vec3d {
        let self_start = self.start;
        let self_direction = self.end - self.start;
        let other_start = other.start;
        let other_direction = other.end - other.start;

        let direction_cross = cross(&self_direction, &other_direction);
        let start_offset = other_start - self_start;

        if direction_cross.length() < 1e-6 {
            // Lines are parallel, return the midpoint of the overlapping segment as the intersection point
            return (self.start + self.end) / 2.0;
        }

        let self_parameter = cross(&start_offset, &other_direction).z / direction_cross.z;
        self_start + self_direction * self_parameter
    }

    #[must_use]
    pub fn angle_between(&self, other: &Line3D) -> RegionedAngle3D {
        let v1 = self.end - self.start;
        let v2 = other.end - other.start;
        // calculate the angle between v1 and v2 using the dot product
        let dot_product = dot(&v1, &v2);
        let v1_length = v1.length();
        let v2_length = v2.length();
        if v1_length < 1e-6 || v2_length < 1e-6 {
            return RegionedAngle3D {
                angle_degrees: 0.0,
                min_degrees: -180.0,
                max_degrees: 180.0,
            }; // avoid division by zero, treat zero-length vectors as having zero angle between them
        }
        let cos_angle = (dot_product / (v1_length * v2_length)).clamp(-1.0, 1.0);
        RegionedAngle3D {
            angle_degrees: cos_angle.acos().to_degrees(),
            min_degrees: -180.0,
            max_degrees: 180.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::*;

    #[test]
    fn line_methods_cover_equality_intersections_and_angles() {
        let line = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.0, 0.0));
        let almost_equal =
            Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.000_000_5, 0.0));
        let different = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.01, 0.0));
        let crossing = Line3D::new(Vec3d::new(0.0, 2.0, 0.0), Vec3d::new(2.0, 0.0, 0.0));
        let parallel = Line3D::new(Vec3d::new(0.0, 1.0, 0.0), Vec3d::new(2.0, 1.0, 0.0));
        let horizontal = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 0.0, 0.0));
        let vertical = Line3D::new(Vec3d::new(1.0, -1.0, 0.0), Vec3d::new(1.0, 1.0, 0.0));
        let disjoint = Line3D::new(Vec3d::new(3.0, 0.0, 0.0), Vec3d::new(4.0, 0.0, 0.0));
        let zero_length = Line3D::new(Vec3d::new(1.0, 1.0, 0.0), Vec3d::new(1.0, 1.0, 0.0));

        assert_vec_eq(line.start, Vec3d::new(0.0, 0.0, 0.0));
        assert_vec_eq(line.end, Vec3d::new(2.0, 2.0, 0.0));
        assert_eq!(line, almost_equal);
        assert_ne!(line, different);
        assert!(line.intersects(&crossing));
        assert!(horizontal.intersects(&vertical));
        assert!(!horizontal.intersects(&parallel));
        assert!(!horizontal.intersects(&disjoint));
        assert_vec_eq(
            line.get_intersection_point(&crossing),
            Vec3d::new(1.0, 1.0, 0.0),
        );
        assert_vec_eq(
            horizontal.get_intersection_point(&parallel),
            Vec3d::new(1.0, 0.0, 0.0),
        );
        assert_float_eq(horizontal.angle_between(&vertical).angle_degrees, 90.0);
        assert_float_eq(zero_length.angle_between(&horizontal).angle_degrees, 0.0);
    }
}
