use super::{
    Circle3D, CoordinatedLine3D, CoordinatedPoint3D, CoordinatedRectangle3D, Vec3d, Vec3dExt,
    WrappedCoordinateSystem3D, get_circle_line_intersection_points,
};

#[derive(Clone)]
pub struct CoordinatedCircle3D {
    pub(super) center: CoordinatedPoint3D,
    pub(super) radius: f64,
}

impl CoordinatedCircle3D {
    #[must_use]
    pub fn new(center: CoordinatedPoint3D, radius: f64) -> Self {
        Self { center, radius }
    }

    #[must_use]
    pub fn convert_to(
        &self,
        wrapped_coordinate_system: &WrappedCoordinateSystem3D,
    ) -> CoordinatedCircle3D {
        CoordinatedCircle3D {
            center: self.center.convert_to(wrapped_coordinate_system),
            radius: self.radius,
        }
    }

    #[must_use]
    pub fn to_global_circle(&self) -> Circle3D {
        let global_center = self
            .center
            .wrapped_coordinate_system
            .to_global(&self.center);
        Circle3D::new(global_center, self.radius)
    }

    #[must_use]
    pub fn intersects(&self, other: &CoordinatedCircle3D) -> bool {
        let global_circle1 = self.to_global_circle();
        let global_circle2 = other.to_global_circle();
        global_circle1.intersects(&global_circle2)
    }

    #[must_use]
    pub fn get_center(&self) -> CoordinatedPoint3D {
        self.center.clone()
    }

    #[must_use]
    pub fn get_radius(&self) -> f64 {
        self.radius
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> CoordinatedRectangle3D {
        let top_left = CoordinatedPoint3D::new(
            self.center.wrapped_coordinate_system.clone(),
            Vec3d::new(
                self.center.local_coordinates.x - self.radius,
                self.center.local_coordinates.y - self.radius,
                0.0,
            ),
        );
        let bottom_right = CoordinatedPoint3D::new(
            self.center.wrapped_coordinate_system.clone(),
            Vec3d::new(
                self.center.local_coordinates.x + self.radius,
                self.center.local_coordinates.y + self.radius,
                0.0,
            ),
        );
        CoordinatedRectangle3D::new(&top_left, &bottom_right)
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    #[must_use]
    pub fn contains_point(&self, point: &CoordinatedPoint3D) -> bool {
        let global_center = self
            .center
            .wrapped_coordinate_system
            .to_global(&self.center);
        let global_point = point.wrapped_coordinate_system.to_global(point);
        (global_center - global_point).length() <= self.radius
    }

    #[must_use]
    pub fn get_intersection_line(&self, line: &CoordinatedLine3D) -> Option<CoordinatedLine3D> {
        let global_circle = self.to_global_circle();
        let global_line = line.to_global_line();
        let intersection_points = get_circle_line_intersection_points(&global_circle, &global_line);
        if intersection_points.len() == 2 {
            let target_coordinate_system = line.start.wrapped_coordinate_system.clone();
            Some(CoordinatedLine3D::new(
                target_coordinate_system.from_global(intersection_points[0]),
                target_coordinate_system.from_global(intersection_points[1]),
            ))
        } else {
            None
        }
    }
}
