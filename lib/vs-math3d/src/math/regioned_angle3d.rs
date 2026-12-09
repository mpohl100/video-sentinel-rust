use super::{Line3D, Vec3d};

#[derive(Clone, Copy)]
pub struct RegionedAngle3D {
    pub angle_degrees: f64,
    pub min_degrees: f64,
    pub max_degrees: f64,
}

impl RegionedAngle3D {
    #[must_use]
    pub fn new(degrees: f64, min_degrees: f64, max_degrees: f64) -> Self {
        let mut regioned_angle = Self {
            angle_degrees: degrees,
            min_degrees,
            max_degrees,
        };
        regioned_angle.adjust();
        regioned_angle
    }

    #[must_use]
    pub fn new_from_points(
        start: Vec3d,
        end: Vec3d,
        mid: Vec3d,
        min_degrees: f64,
        max_degrees: f64,
    ) -> Self {
        let start_to_mid_line = Line3D::new(start, mid);
        let start_to_end_line = Line3D::new(start, end);
        let angle_radians = start_to_mid_line
            .angle_between(&start_to_end_line)
            .radians();
        let angle_degrees = angle_radians.to_degrees();
        let mut regioned_angle = Self::new(angle_degrees, min_degrees, max_degrees);
        regioned_angle.adjust();
        regioned_angle
    }

    #[must_use]
    pub fn new_from_lines(
        line1: &Line3D,
        line2: &Line3D,
        min_degrees: f64,
        max_degrees: f64,
    ) -> Self {
        let angle_radians = line1.angle_between(line2).radians();
        let angle_degrees = angle_radians.to_degrees();
        let mut regioned_angle = Self::new(angle_degrees, min_degrees, max_degrees);
        regioned_angle.adjust();
        regioned_angle
    }

    #[must_use]
    pub fn radians(&self) -> f64 {
        self.angle_degrees.to_radians()
    }

    #[must_use]
    pub fn get_angle(&self) -> f64 {
        self.angle_degrees
    }

    #[must_use]
    pub fn get_min_degrees(&self) -> f64 {
        self.min_degrees
    }

    #[must_use]
    pub fn get_max_degrees(&self) -> f64 {
        self.max_degrees
    }

    #[must_use]
    pub fn add_angle(&self, other: &RegionedAngle3D) -> RegionedAngle3D {
        let new_angle_degrees = self.angle_degrees + other.angle_degrees;
        let mut result = Self::new(new_angle_degrees, self.min_degrees, self.max_degrees);
        result.adjust();
        result
    }

    fn adjust(&mut self) {
        while self.angle_degrees < self.min_degrees {
            self.angle_degrees += 360.0;
        }
        while self.angle_degrees > self.max_degrees {
            self.angle_degrees -= 360.0;
        }
    }

    #[must_use]
    pub fn inverted(&self) -> Self {
        Self::new(-self.angle_degrees, self.min_degrees, self.max_degrees)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::*;

    #[test]
    fn regioned_angle_methods_cover_adjustment_and_construction() {
        let adjusted_positive = RegionedAngle3D::new(450.0, -180.0, 180.0);
        let adjusted_negative = RegionedAngle3D::new(-270.0, -180.0, 180.0);
        let from_points = RegionedAngle3D::new_from_points(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 2.0, 0.0),
            Vec3d::new(2.0, 0.0, 0.0),
            -180.0,
            180.0,
        );
        let line1 = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 0.0, 0.0));
        let line2 = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(0.0, 2.0, 0.0));
        let from_lines = RegionedAngle3D::new_from_lines(&line1, &line2, -180.0, 180.0);
        let pi_angle = RegionedAngle3D::new(180.0, -180.0, 180.0);
        let sum = RegionedAngle3D::new(150.0, -180.0, 180.0)
            .add_angle(&RegionedAngle3D::new(60.0, -180.0, 180.0));

        assert_float_eq(adjusted_positive.angle_degrees, 90.0);
        assert_float_eq(adjusted_negative.angle_degrees, 90.0);
        assert_float_eq(from_points.angle_degrees, 90.0);
        assert_float_eq(from_lines.angle_degrees, 90.0);
        assert_float_eq(pi_angle.radians(), std::f64::consts::PI);
        assert_float_eq(pi_angle.get_min_degrees(), -180.0);
        assert_float_eq(pi_angle.get_max_degrees(), 180.0);
        assert_float_eq(sum.angle_degrees, -150.0);
    }
}
