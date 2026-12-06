use crate::math::anonymized_coordinate_system::AnonymizedCoordinateSystem;
use crate::math::coordinate_system2d::CoordinateSystem2D;
use crate::math::coordinated_point2d::CoordinatedPoint2D;
use crate::math::triangle2d::Triangle2D;
use rs_math3d::Vec3d;

#[derive(Clone)]
pub struct CoordinatedTriangle2D {
    a: CoordinatedPoint2D,
    b: CoordinatedPoint2D,
    c: CoordinatedPoint2D,
}

impl CoordinatedTriangle2D {
    #[must_use]
    pub fn new(a: CoordinatedPoint2D, b: CoordinatedPoint2D, c: CoordinatedPoint2D) -> Self {
        Self { a, b, c }
    }

    #[must_use]
    pub fn convert_to(&self, coordinate_system: AnonymizedCoordinateSystem) -> Self {
        Self {
            a: self.a.convert_to(coordinate_system.clone()),
            b: self.b.convert_to(coordinate_system.clone()),
            c: self.c.convert_to(coordinate_system),
        }
    }

    #[must_use]
    pub fn to_global(&self) -> Self {
        self.convert_to(AnonymizedCoordinateSystem::new_direct(
            CoordinateSystem2D::new(
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ),
        ))
    }

    #[must_use]
    pub fn get_local_triangle(&self) -> Triangle2D {
        Triangle2D::new(
            self.a.get_local_point(),
            self.b.get_local_point(),
            self.c.get_local_point(),
        )
    }
}
