#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use rs_math3d::{FloatVector, Vec3d};

use crate::math::CoordinatedRegionedAngle2D;
use crate::math::circle2d::PartialCircle2D;

use super::{
    AnonymizedCoordinateSystem, Circle2D, CoordinateSystem2D, CoordinatedLine2D,
    CoordinatedPoint2D, CoordinatedRectangle2D, get_circle_line_intersection_points,
};

#[derive(Clone)]
pub struct CoordinatedCircle2D {
    center: CoordinatedPoint2D,
    radius: f64,
}

impl CoordinatedCircle2D {
    #[must_use]
    pub fn new(center: CoordinatedPoint2D, radius: f64) -> Self {
        Self { center, radius }
    }

    #[must_use]
    pub fn convert_to(
        &self,
        wrapped_coordinate_system: &AnonymizedCoordinateSystem,
    ) -> CoordinatedCircle2D {
        CoordinatedCircle2D {
            center: self.center.convert_to(wrapped_coordinate_system.clone()),
            radius: self.radius,
        }
    }

    #[must_use]
    pub fn to_global_circle(&self) -> Circle2D {
        let global_center = self.center.coordinate_system().to_global(&self.center);
        Circle2D::new(global_center.get_local_point(), self.radius)
    }

    #[must_use]
    pub fn intersects(&self, other: &CoordinatedCircle2D) -> bool {
        let global_circle1 = self.to_global_circle();
        let global_circle2 = other.to_global_circle();
        global_circle1.intersects(&global_circle2)
    }

    #[must_use]
    pub fn get_center(&self) -> CoordinatedPoint2D {
        self.center.clone()
    }

    #[must_use]
    pub fn get_radius(&self) -> f64 {
        self.radius
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> CoordinatedRectangle2D {
        let top_left = CoordinatedPoint2D::new(
            self.center.coordinate_system().clone(),
            Vec3d::new(
                self.center.local_coordinates().x - self.radius,
                self.center.local_coordinates().y - self.radius,
                0.0,
            ),
        );
        let bottom_right = CoordinatedPoint2D::new(
            self.center.coordinate_system().clone(),
            Vec3d::new(
                self.center.local_coordinates().x + self.radius,
                self.center.local_coordinates().y + self.radius,
                0.0,
            ),
        );
        CoordinatedRectangle2D::new(top_left, bottom_right)
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    #[must_use]
    pub fn contains_point(&self, point: &CoordinatedPoint2D) -> bool {
        let global_center = self.center.coordinate_system().to_global(&self.center);
        let global_point = point.coordinate_system().to_global(point);
        (global_center.get_local_point() - global_point.get_local_point()).length() <= self.radius
    }

    #[must_use]
    pub fn get_intersection_line(&self, line: &CoordinatedLine2D) -> Option<CoordinatedLine2D> {
        let global_circle = self.to_global_circle();
        let global_line = line.to_global_line();
        let intersection_points_raw =
            get_circle_line_intersection_points(&global_circle, &global_line);
        let global_coordinate_system =
            AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ));
        let intersection_points = intersection_points_raw
            .iter()
            .map(|p| CoordinatedPoint2D::new(global_coordinate_system.clone(), *p))
            .collect::<Vec<_>>();
        if intersection_points.len() == 2 {
            let target_coordinate_system = line.start().coordinate_system().clone();
            Some(CoordinatedLine2D::new(
                target_coordinate_system.convert_from_global(&intersection_points[0]),
                target_coordinate_system.convert_from_global(&intersection_points[1]),
            ))
        } else {
            None
        }
    }
}

#[derive(Clone)]
pub struct CoordinatedPartialCircle2D {
    circle: CoordinatedCircle2D,
    start_angle: CoordinatedRegionedAngle2D,
    end_angle: CoordinatedRegionedAngle2D,
}

impl CoordinatedPartialCircle2D {
    #[must_use]
    pub fn new(
        circle: CoordinatedCircle2D,
        start_angle: CoordinatedRegionedAngle2D,
        end_angle: CoordinatedRegionedAngle2D,
    ) -> Self {
        Self {
            circle,
            start_angle,
            end_angle,
        }
    }

    #[must_use]
    pub fn get_intersection_points(&self, line: &CoordinatedLine2D) -> Vec<CoordinatedPoint2D> {
        let global_circle = self.circle.to_global_circle();
        let global_line = line.to_global_line();
        let global_coordinate_system =
            AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ));
        let start_angle = self
            .start_angle
            .convert_to(global_coordinate_system.clone())
            .get_regioned_angle();
        let end_angle = self
            .end_angle
            .convert_to(global_coordinate_system.clone())
            .get_regioned_angle();
        let partial_circle = PartialCircle2D::new(global_circle, start_angle, end_angle);
        let intersection_points_raw = partial_circle.get_intersection_points(&global_line);
        intersection_points_raw
            .iter()
            .map(|p| {
                let point = CoordinatedPoint2D::new(global_coordinate_system.clone(), *p);
                point.convert_to(line.start().coordinate_system().clone())
            })
            .collect::<Vec<_>>()
    }

    #[must_use]
    pub fn get_max_distance_to_point(&self, point: &CoordinatedPoint2D) -> f64 {
        let global_circle = self.circle.to_global_circle();
        let global_point = point.to_global_point().get_local_point();
        let global_coordinate_system =
            AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ));
        let start_angle = self
            .start_angle
            .convert_to(global_coordinate_system.clone())
            .get_regioned_angle();
        let end_angle = self
            .end_angle
            .convert_to(global_coordinate_system.clone())
            .get_regioned_angle();
        let partial_circle = PartialCircle2D::new(global_circle, start_angle, end_angle);
        partial_circle.get_max_distance_to_point(global_point)
    }
}
