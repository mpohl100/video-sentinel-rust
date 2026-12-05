use crate::math::anonymized_coordinate_system::AnonymizedCoordinateSystem;
use crate::math::coordinate_system::CoordinateSystem;
use crate::math::coordinated_point::CoordinatedPoint;
use crate::math::triangle::Triangle;
use rs_math3d::Vec3d;

#[derive(Clone)]
pub struct CoordinatedTriangle {
    first_point: CoordinatedPoint,
    second_point: CoordinatedPoint,
    third_point: CoordinatedPoint,
}

impl CoordinatedTriangle {
    pub fn new(
        first_point: CoordinatedPoint,
        second_point: CoordinatedPoint,
        third_point: CoordinatedPoint,
    ) -> Self {
        Self {
            first_point,
            second_point,
            third_point,
        }
    }

    pub fn convert_to(&self, coordinate_system: AnonymizedCoordinateSystem) -> Self {
        Self {
            first_point: self.first_point.convert_to(coordinate_system.clone()),
            second_point: self.second_point.convert_to(coordinate_system.clone()),
            third_point: self.third_point.convert_to(coordinate_system),
        }
    }

    pub fn to_global(&self) -> Self {
        self.convert_to(AnonymizedCoordinateSystem::new_direct(
            CoordinateSystem::new(
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ),
        ))
    }

    pub fn get_local_triangle(&self) -> Triangle {
        Triangle::new(
            self.first_point.get_local_point(),
            self.second_point.get_local_point(),
            self.third_point.get_local_point(),
        )
    }
}
