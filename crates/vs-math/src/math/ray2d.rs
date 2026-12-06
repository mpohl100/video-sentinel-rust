use rs_math3d::FloatVector;
use rs_math3d::Vec3d;

pub struct Ray2D {
    origin: Vec3d,
    direction: Vec3d,
}

impl Ray2D {
    /// Creates a ray from an origin and a non-zero direction vector.
    ///
    /// # Panics
    ///
    /// Panics if `direction` has zero length.
    #[must_use]
    pub fn new(origin: Vec3d, direction: Vec3d) -> Self {
        assert!(
            direction.length() > 0.0,
            "Direction vector must be non-zero"
        );
        let direction = direction.normalize();
        Self { origin, direction }
    }

    #[must_use]
    pub fn get_point_on_ray(&self, t: f64) -> Vec3d {
        self.origin + self.direction * t
    }
}
