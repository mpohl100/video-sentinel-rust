use vs_math2d::math::CoordinateSystem2D;

use crate::math::AnonymizedCoordinateSystem;
use crate::traces::funcs::f64_from_usize;
use crate::traces::trace_params::TraceParams;
use rs_math3d::FloatVector;
use rs_math3d::Vec3d;

#[derive(Clone)]
pub struct Skeleton {
    coordinate_system: AnonymizedCoordinateSystem,
    delta_angle: f64,
    radius: f64,
    num_directions: usize,
}

impl Default for Skeleton {
    fn default() -> Self {
        Self {
            coordinate_system: AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            )),
            delta_angle: 0.0,
            radius: 0.0,
            num_directions: 0,
        }
    }
}

impl Skeleton {
    #[must_use]
    pub fn new_from_trace_params(
        coordinate_system: AnonymizedCoordinateSystem,
        trace_params: TraceParams,
        radius: f64,
    ) -> Self {
        let delta_angle = 360.0 / f64_from_usize(trace_params.num_skeleton());
        Self {
            coordinate_system,
            delta_angle,
            radius,
            num_directions: trace_params.num_skeleton(),
        }
    }

    #[must_use]
    pub fn num_skeleton(&self) -> usize {
        self.num_directions
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius.powi(2)
    }

    #[must_use]
    pub fn get_coordinate_system(&self) -> AnonymizedCoordinateSystem {
        self.coordinate_system.duplicate()
    }

    #[must_use]
    pub fn get_radius(&self) -> f64 {
        self.radius
    }

    #[must_use]
    pub fn get_delta_angle_degrees(&self) -> f64 {
        self.delta_angle
    }

    #[must_use]
    pub fn combine_with(&self, other: &Skeleton) -> Skeleton {
        let this_skeleton_midpoint = self.coordinate_system.get_origin();
        let other_skeleton_midpoint = other.coordinate_system.get_origin();
        let direction_vec = other_skeleton_midpoint - this_skeleton_midpoint;
        let distance = direction_vec.length();
        let this_radius = self.get_radius();
        let other_radius = other.get_radius();
        let (midpoint, combined_radius) = if distance + this_radius <= other_radius {
            (other_skeleton_midpoint, other_radius)
        } else if distance + other_radius <= this_radius {
            (this_skeleton_midpoint, this_radius)
        } else if distance == 0.0 {
            (this_skeleton_midpoint, this_radius.max(other_radius))
        } else {
            let combined_radius = (distance + this_radius + other_radius) * 0.5;
            let midpoint =
                this_skeleton_midpoint + direction_vec / distance * (combined_radius - this_radius);
            (midpoint, combined_radius)
        };

        let combined_coordinate_system =
            AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
                midpoint,
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ));
        Skeleton {
            coordinate_system: combined_coordinate_system,
            delta_angle: self.delta_angle,
            radius: combined_radius,
            num_directions: self.num_directions,
        }
    }
}
