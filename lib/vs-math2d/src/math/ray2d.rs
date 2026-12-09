use super::Vec2D;

pub struct Ray2D {
    origin: Vec2D,
    direction: Vec2D,
}

impl Ray2D {
    /// Creates a ray from an origin and a non-zero direction vector.
    ///
    /// # Panics
    ///
    /// Panics if `direction` has zero length.
    #[must_use]
    pub fn new(origin: Vec2D, direction: Vec2D) -> Self {
        assert!(direction.norm() > 0.0, "Direction vector must be non-zero");
        let direction = direction.normalize();
        Self { origin, direction }
    }

    #[must_use]
    pub fn get_point_on_ray(&self, t: f64) -> Vec2D {
        self.origin + self.direction * t
    }
}
