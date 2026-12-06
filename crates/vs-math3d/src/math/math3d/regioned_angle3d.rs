use super::*;

#[derive(Clone)]
pub struct RegionedAngle3D {
    pub angle_degrees: f64,
    pub min_degrees: f64,
    pub max_degrees: f64,
}

impl RegionedAngle3D {
    pub fn new(degrees: f64, min_degrees: f64, max_degrees: f64) -> Self {
        let mut regioned_angle = Self {
            angle_degrees: degrees,
            min_degrees,
            max_degrees,
        };
        regioned_angle.adjust();
        regioned_angle
    }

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

    pub fn new_from_lines(
        line1: Line3D,
        line2: Line3D,
        min_degrees: f64,
        max_degrees: f64,
    ) -> Self {
        let angle_radians = line1.angle_between(&line2).radians();
        let angle_degrees = angle_radians.to_degrees();
        let mut regioned_angle = Self::new(angle_degrees, min_degrees, max_degrees);
        regioned_angle.adjust();
        regioned_angle
    }

    pub fn radians(&self) -> f64 {
        self.angle_degrees.to_radians()
    }

    pub fn get_angle(&self) -> f64 {
        self.angle_degrees
    }

    pub fn get_min_degrees(&self) -> f64 {
        self.min_degrees
    }

    pub fn get_max_degrees(&self) -> f64 {
        self.max_degrees
    }

    pub fn add_angle(&self, other: RegionedAngle3D) -> RegionedAngle3D {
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

    pub fn inverted(&self) -> Self {
        Self::new(-self.angle_degrees, self.min_degrees, self.max_degrees)
    }
}
