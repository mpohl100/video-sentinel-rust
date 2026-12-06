use super::{Rectangle3D, Vec3d, Vec3dExt};

#[derive(Clone)]
pub struct Circle3D {
    pub(super) center: Vec3d,
    pub(super) radius: f64,
}

impl PartialEq for Circle3D {
    fn eq(&self, other: &Self) -> bool {
        let center_diff = self.center - other.center;
        (center_diff.length() < 1e-6) && (self.radius - other.radius).abs() < 1e-6
    }
}

impl Circle3D {
    #[must_use]
    pub fn new(center: Vec3d, radius: f64) -> Self {
        Self { center, radius }
    }

    #[must_use]
    pub fn intersects(&self, other: &Circle3D) -> bool {
        let center_diff = self.center - other.center;
        center_diff.length() < (self.radius + other.radius)
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> Rectangle3D {
        let top_left = Vec3d::new(
            self.center.x - self.radius,
            self.center.y - self.radius,
            0.0,
        );
        let bottom_right = Vec3d::new(
            self.center.x + self.radius,
            self.center.y + self.radius,
            0.0,
        );
        Rectangle3D::new(top_left, bottom_right)
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    #[must_use]
    pub fn get_center(&self) -> Vec3d {
        self.center
    }

    #[must_use]
    pub fn get_radius(&self) -> f64 {
        self.radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::*;

    #[test]
    fn circle_methods_cover_geometry_and_intersections() {
        let circle = Circle3D::new(Vec3d::new(2.0, -1.0, 0.0), 2.0);
        let almost_equal = Circle3D::new(Vec3d::new(2.0, -1.0, 0.0), 2.000_000_5);
        let overlapping = Circle3D::new(Vec3d::new(5.0, -1.0, 0.0), 2.0);
        let tangent = Circle3D::new(Vec3d::new(6.0, -1.0, 0.0), 2.0);
        let separate = Circle3D::new(Vec3d::new(7.0, -1.0, 0.0), 2.0);
        let bounding_box = circle.get_bounding_box();

        assert_vec_eq(circle.get_center(), Vec3d::new(2.0, -1.0, 0.0));
        assert_float_eq(circle.get_radius(), 2.0);
        assert!(circle == almost_equal);
        assert!(circle.intersects(&overlapping));
        assert!(!circle.intersects(&tangent));
        assert!(!circle.intersects(&separate));
        assert_vec_eq(bounding_box.get_top_left(), Vec3d::new(0.0, -3.0, 0.0));
        assert_vec_eq(bounding_box.get_bottom_right(), Vec3d::new(4.0, 1.0, 0.0));
        assert_float_eq(circle.get_area(), 12.566_370_614_359_172);
    }
}
