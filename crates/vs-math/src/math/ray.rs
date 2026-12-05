use rs_math3d::FloatVector;
use rs_math3d::Vec3d;

pub struct Ray {
    origin: Vec3d,
    direction: Vec3d,
}

impl Ray {
    pub fn new(origin: Vec3d, direction: Vec3d) -> Self {
        assert!(
            direction.length() > 0.0,
            "Direction vector must be non-zero"
        );
        let direction = direction.normalize();
        Self { origin, direction }
    }

    pub fn get_point_on_ray(&self, t: f64) -> Vec3d {
        self.origin + self.direction * t
    }
}
