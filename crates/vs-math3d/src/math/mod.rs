mod anonymized_coordinate_system3d;
mod circle3d;
mod coordinate_system3d;
mod coordinated_circle3d;
mod coordinated_line3d;
mod coordinated_point3d;
mod coordinated_rectangle3d;
mod coordinated_regioned_angle3d;
mod coordinated_vector3d;
mod funcs;
mod line3d;
mod polar_coordinates3d;
mod rectangle3d;
mod regioned_angle3d;
mod wrapped_coordinate_system3d;

pub use anonymized_coordinate_system3d::AnonymizedCoordinateSystem3D;
pub use circle3d::Circle3D;
pub use coordinate_system3d::CoordinateSystem3D;
pub use coordinated_circle3d::CoordinatedCircle3D;
pub use coordinated_line3d::CoordinatedLine3D;
pub use coordinated_point3d::CoordinatedPoint3D;
pub use coordinated_rectangle3d::CoordinatedRectangle3D;
pub use coordinated_regioned_angle3d::CoordinatedRegionedAngle3D;
pub use coordinated_vector3d::CoordinatedVector3D;
use funcs::get_circle_line_intersection_points;
pub use funcs::{
    expand_rectangle, global_coordinate_system, point, point_from_tuple, point_from_vector, vector,
    vector_from_tuple,
};
pub use line3d::Line3D;
pub use polar_coordinates3d::PolarCoordinates3D;
pub use rectangle3d::Rectangle3D;
pub use regioned_angle3d::RegionedAngle3D;
pub use wrapped_coordinate_system3d::WrappedCoordinateSystem3D;

use nalgebra::Matrix3 as Mat3d;
use nalgebra::Vector3 as NalgebraVector3;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex};

pub type Vector = NalgebraVector3<f64>;
pub type Vec3d = NalgebraVector3<f64>;

trait Vec3dExt {
    fn length(&self) -> f64;
}

impl Vec3dExt for Vec3d {
    fn length(&self) -> f64 {
        self.norm()
    }
}

fn cross(left: &Vec3d, right: &Vec3d) -> Vec3d {
    left.cross(right)
}

fn dot(left: &Vec3d, right: &Vec3d) -> f64 {
    left.dot(right)
}

#[cfg(test)]
pub(crate) mod test_utils;
