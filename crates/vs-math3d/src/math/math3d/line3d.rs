use super::*;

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
    pub fn new(start: Vec3d, end: Vec3d) -> Self {
        Self { start, end }
    }

    pub fn direction(&self) -> Vec3d {
        self.end - self.start
    }

    pub fn intersects(&self, other: &Line3D) -> bool {
        let p = self.start;
        let r = self.end - self.start;
        let q = other.start;
        let s = other.end - other.start;

        let r_cross_s = cross(&r, &s);
        let q_minus_p = q - p;

        if r_cross_s.length() < 1e-6 {
            // Lines are parallel
            return false;
        }

        let t = cross(&q_minus_p, &s).z / r_cross_s.z;
        let u = cross(&q_minus_p, &r).z / r_cross_s.z;

        (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
    }

    pub fn get_intersection_point(&self, other: &Line3D) -> Vec3d {
        let p = self.start;
        let r = self.end - self.start;
        let q = other.start;
        let s = other.end - other.start;

        let r_cross_s = cross(&r, &s);
        let q_minus_p = q - p;

        if r_cross_s.length() < 1e-6 {
            // Lines are parallel, return the midpoint of the overlapping segment as the intersection point
            return (self.start + self.end) / 2.0;
        }

        let t = cross(&q_minus_p, &s).z / r_cross_s.z;
        p + r * t
    }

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
