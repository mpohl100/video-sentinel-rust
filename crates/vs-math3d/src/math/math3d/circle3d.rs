use super::*;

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
    pub fn new(center: Vec3d, radius: f64) -> Self {
        Self { center, radius }
    }

    pub fn intersects(&self, other: &Circle3D) -> bool {
        let center_diff = self.center - other.center;
        center_diff.length() < (self.radius + other.radius)
    }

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

    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    pub fn get_center(&self) -> Vec3d {
        self.center
    }

    pub fn get_radius(&self) -> f64 {
        self.radius
    }
}
