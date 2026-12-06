mod anonymized_coordinate_system3d;
mod circle3d;
mod coordinate_system3d;
mod coordinated_circle3d;
mod coordinated_line3d;
mod coordinated_point3d;
mod coordinated_rectangle3d;
mod coordinated_regioned_angle3d;
mod coordinated_vector3d;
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

pub fn expand_rectangle(rectangle: &Rectangle3D, expansion: f64) -> Rectangle3D {
    let top_left = rectangle.get_top_left();
    let bottom_right = rectangle.get_bottom_right();
    let expanded_top_left = Vec3d::new(top_left.x - expansion, top_left.y - expansion, 0.0);
    let expanded_bottom_right =
        Vec3d::new(bottom_right.x + expansion, bottom_right.y + expansion, 0.0);
    Rectangle3D::new(expanded_top_left, expanded_bottom_right)
}

pub fn global_coordinate_system() -> WrappedCoordinateSystem3D {
    WrappedCoordinateSystem3D::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
        Vec3d::new(0.0, 0.0, 1.0),
    )
}

pub fn point(x: f64, y: f64, z: f64) -> CoordinatedPoint3D {
    CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(x, y, z))
}

pub fn point_from_tuple(values: (f64, f64, f64)) -> CoordinatedPoint3D {
    point(values.0, values.1, values.2)
}

pub fn point_from_vector(vector: Vector) -> CoordinatedPoint3D {
    CoordinatedPoint3D::new(global_coordinate_system(), vector)
}

pub fn vector(x: f64, y: f64, z: f64) -> Vector {
    Vec3d::new(x, y, z)
}

pub fn vector_from_tuple(values: (f64, f64, f64)) -> Vector {
    vector(values.0, values.1, values.2)
}

fn get_circle_line_intersection_points(circle: &Circle3D, line: &Line3D) -> Vec<Vec3d> {
    let d = line.end - line.start;
    let f = line.start - circle.center;

    let a = dot(&d, &d);
    let b = 2.0 * dot(&f, &d);
    let c = dot(&f, &f) - circle.radius * circle.radius;

    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        vec![] // No intersection
    } else {
        let sqrt_discriminant = discriminant.sqrt();
        let t1 = (-b - sqrt_discriminant) / (2.0 * a);
        let t2 = (-b + sqrt_discriminant) / (2.0 * a);
        let mut points = Vec::new();
        if (0.0..=1.0).contains(&t1) {
            points.push(line.start + d * t1);
        }
        if (0.0..=1.0).contains(&t2) {
            points.push(line.start + d * t2);
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f64 = 1e-8;

    fn assert_float_eq(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    fn assert_vec_eq(actual: Vec3d, expected: Vec3d) {
        assert_float_eq(actual.x, expected.x);
        assert_float_eq(actual.y, expected.y);
        assert_float_eq(actual.z, expected.z);
    }

    fn global_coordinate_system() -> WrappedCoordinateSystem3D {
        WrappedCoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        )
    }

    fn translated_coordinate_system() -> WrappedCoordinateSystem3D {
        WrappedCoordinateSystem3D::new(
            Vec3d::new(10.0, -5.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        )
    }

    fn rotated_coordinate_system() -> WrappedCoordinateSystem3D {
        WrappedCoordinateSystem3D::new(
            Vec3d::new(1.0, 2.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        )
    }

    fn assert_global_point_eq(point: CoordinatedPoint3D, expected: Vec3d) {
        let global_point = point.convert_to(global_coordinate_system());
        assert_vec_eq(global_point.get_local_point(), expected);
    }

    #[test]
    fn line_methods_cover_equality_intersections_and_angles() {
        let line = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.0, 0.0));
        let almost_equal = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.0000005, 0.0));
        let different = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.01, 0.0));
        let crossing = Line3D::new(Vec3d::new(0.0, 2.0, 0.0), Vec3d::new(2.0, 0.0, 0.0));
        let parallel = Line3D::new(Vec3d::new(0.0, 1.0, 0.0), Vec3d::new(2.0, 1.0, 0.0));
        let horizontal = Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 0.0, 0.0));
        let vertical = Line3D::new(Vec3d::new(1.0, -1.0, 0.0), Vec3d::new(1.0, 1.0, 0.0));
        let disjoint = Line3D::new(Vec3d::new(3.0, 0.0, 0.0), Vec3d::new(4.0, 0.0, 0.0));
        let zero_length = Line3D::new(Vec3d::new(1.0, 1.0, 0.0), Vec3d::new(1.0, 1.0, 0.0));

        assert_vec_eq(line.start, Vec3d::new(0.0, 0.0, 0.0));
        assert_vec_eq(line.end, Vec3d::new(2.0, 2.0, 0.0));
        assert!(line == almost_equal);
        assert!(line != different);
        assert!(line.intersects(&crossing));
        assert!(horizontal.intersects(&vertical));
        assert!(!horizontal.intersects(&parallel));
        assert!(!horizontal.intersects(&disjoint));
        assert_vec_eq(
            line.get_intersection_point(&crossing),
            Vec3d::new(1.0, 1.0, 0.0),
        );
        assert_vec_eq(
            horizontal.get_intersection_point(&parallel),
            Vec3d::new(1.0, 0.0, 0.0),
        );
        assert_float_eq(horizontal.angle_between(&vertical).angle_degrees, 90.0);
        assert_float_eq(zero_length.angle_between(&horizontal).angle_degrees, 0.0);
    }

    #[test]
    fn regioned_angle_methods_cover_adjustment_and_construction() {
        let adjusted_positive = RegionedAngle3D::new(450.0, -180.0, 180.0);
        let adjusted_negative = RegionedAngle3D::new(-270.0, -180.0, 180.0);
        let from_points = RegionedAngle3D::new_from_points(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 2.0, 0.0),
            Vec3d::new(2.0, 0.0, 0.0),
            -180.0,
            180.0,
        );
        let from_lines = RegionedAngle3D::new_from_lines(
            Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 0.0, 0.0)),
            Line3D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(0.0, 2.0, 0.0)),
            -180.0,
            180.0,
        );
        let pi_angle = RegionedAngle3D::new(180.0, -180.0, 180.0);
        let sum = RegionedAngle3D::new(150.0, -180.0, 180.0)
            .add_angle(RegionedAngle3D::new(60.0, -180.0, 180.0));

        assert_float_eq(adjusted_positive.angle_degrees, 90.0);
        assert_float_eq(adjusted_negative.angle_degrees, 90.0);
        assert_float_eq(from_points.angle_degrees, 90.0);
        assert_float_eq(from_lines.angle_degrees, 90.0);
        assert_float_eq(pi_angle.radians(), 3.141592653589793);
        assert_float_eq(pi_angle.get_min_degrees(), -180.0);
        assert_float_eq(pi_angle.get_max_degrees(), 180.0);
        assert_float_eq(sum.angle_degrees, -150.0);
    }

    #[test]
    fn rectangle_and_expansion_methods_cover_dimensions_and_intersections() {
        let rectangle = Rectangle3D::new(Vec3d::new(1.0, 2.0, 0.0), Vec3d::new(5.0, 8.0, 0.0));
        let from_lines = Rectangle3D::new_from_lines(rectangle.lines.clone());
        let overlapping = Rectangle3D::new(Vec3d::new(4.0, 4.0, 0.0), Vec3d::new(7.0, 10.0, 0.0));
        let disjoint = Rectangle3D::new(Vec3d::new(6.0, 9.0, 0.0), Vec3d::new(8.0, 12.0, 0.0));
        let expanded = expand_rectangle(&rectangle, 1.5);

        assert_eq!(rectangle.lines.len(), 4);
        assert!(from_lines == rectangle);
        assert_float_eq(rectangle.get_area(), 24.0);
        assert_vec_eq(rectangle.get_center(), Vec3d::new(3.0, 5.0, 0.0));
        assert_vec_eq(rectangle.get_top_left(), Vec3d::new(1.0, 2.0, 0.0));
        assert_vec_eq(rectangle.get_bottom_right(), Vec3d::new(5.0, 8.0, 0.0));
        assert_float_eq(rectangle.get_width(), 4.0);
        assert_float_eq(rectangle.get_height(), 6.0);
        assert!(rectangle.intersects(&overlapping));
        assert!(!rectangle.intersects(&disjoint));
        assert_vec_eq(expanded.get_top_left(), Vec3d::new(-0.5, 0.5, 0.0));
        assert_vec_eq(expanded.get_bottom_right(), Vec3d::new(6.5, 9.5, 0.0));
    }

    #[test]
    fn circle_methods_cover_geometry_and_intersections() {
        let circle = Circle3D::new(Vec3d::new(2.0, -1.0, 0.0), 2.0);
        let almost_equal = Circle3D::new(Vec3d::new(2.0, -1.0, 0.0), 2.0000005);
        let overlapping = Circle3D::new(Vec3d::new(5.0, -1.0, 0.0), 2.0);
        let tangent = Circle3D::new(Vec3d::new(6.0, -1.0, 0.0), 2.0);
        let separate = Circle3D::new(Vec3d::new(7.0, -1.0, 0.0), 2.0);
        let bounding_box = circle.get_bounding_box();

        assert_vec_eq(circle.get_center(), Vec3d::new(2.0, -1.0, 0.0));
        assert_float_eq(circle.get_radius(), 2.0);
        assert!(circle == almost_equal);
        assert!(circle.intersects(&overlapping));
        assert!(!circle.intersects(&tangent));
        assert!(!circle.intersects(&separate));
        assert_vec_eq(bounding_box.get_top_left(), Vec3d::new(0.0, -3.0, 0.0));
        assert_vec_eq(bounding_box.get_bottom_right(), Vec3d::new(4.0, 1.0, 0.0));
        assert_float_eq(circle.get_area(), 12.566370614359172);
    }

    #[test]
    fn coordinate_system_methods_cover_rotation_and_coordinate_conversion() {
        let translated = CoordinateSystem3D::new(
            Vec3d::new(10.0, -5.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let rotated = CoordinateSystem3D::new(
            Vec3d::new(1.0, 2.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let local_point = translated.convert_from_global(Vec3d::new(12.0, -2.0, 0.0));
        let point_in_global =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 0.0));
        let mut standard = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        assert_vec_eq(translated.origin, Vec3d::new(10.0, -5.0, 0.0));
        assert_vec_eq(translated.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(translated.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(local_point.get_local_point(), Vec3d::new(2.0, 3.0, 0.0));
        assert_vec_eq(
            translated.to_global(CoordinatedPoint3D::new(
                translated_coordinate_system(),
                Vec3d::new(2.0, 3.0, 0.0),
            )),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            rotated.to_local_coordinates(Vec3d::new(4.0, 5.0, 0.0)),
            Vec3d::new(3.0, -3.0, 0.0),
        );
        assert_vec_eq(
            translated.to_local(point_in_global).get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );

        standard.rotate(RegionedAngle3D::new(90.0, -180.0, 180.0));

        assert_vec_eq(standard.x_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(standard.y_axis, Vec3d::new(-1.0, 0.0, 0.0));
        assert_vec_eq(standard.z_axis, Vec3d::new(0.0, 0.0, 1.0));
        assert_vec_eq(
            standard.to_global(CoordinatedPoint3D::new(
                global_coordinate_system(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(0.0, 1.0, 0.0),
        );
    }

    #[test]
    fn coordinate_system_axis_specific_rotations_keep_expected_axes() {
        let mut around_z = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut around_y = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut around_x = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        around_z.rotate_around_z_axis(RegionedAngle3D::new(90.0, -180.0, 180.0));
        around_y.rotate_around_y_axis(RegionedAngle3D::new(90.0, -180.0, 180.0));
        around_x.rotate_around_x_axis(RegionedAngle3D::new(90.0, -180.0, 180.0));

        assert_vec_eq(around_z.x_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(around_z.y_axis, Vec3d::new(-1.0, 0.0, 0.0));
        assert_vec_eq(around_z.z_axis, Vec3d::new(0.0, 0.0, 1.0));

        assert_vec_eq(around_y.x_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(around_y.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(around_y.z_axis, Vec3d::new(1.0, 0.0, 0.0));

        assert_vec_eq(around_x.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(around_x.y_axis, Vec3d::new(0.0, 0.0, 1.0));
        assert_vec_eq(around_x.z_axis, Vec3d::new(0.0, -1.0, 0.0));
    }

    #[test]
    fn coordinate_system_rotate_z_axis_to_rotates_to_perpendicular_targets() {
        let mut target_y = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut target_x = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        target_y.rotate_z_axis_to(Vec3d::new(0.0, 2.0, 0.0));
        target_x.rotate_z_axis_to(Vec3d::new(3.0, 0.0, 0.0));

        assert_vec_eq(target_y.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(target_y.y_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(target_y.z_axis, Vec3d::new(0.0, 1.0, 0.0));

        assert_vec_eq(target_x.x_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(target_x.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(target_x.z_axis, Vec3d::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn wrapped_coordinate_system_rotate_z_axis_to_updates_axes() {
        let coordinate_system = global_coordinate_system();

        coordinate_system.rotate_z_axis_to(Vec3d::new(3.0, 0.0, 0.0));

        assert_vec_eq(coordinate_system.get_x_axis(), Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(coordinate_system.get_y_axis(), Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(coordinate_system.get_z_axis(), Vec3d::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn wrapped_coordinate_system_methods_cover_round_trips_angles_and_alignment() {
        let translated = translated_coordinate_system();
        let point = CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0));
        let global = global_coordinate_system();
        let rotated = WrappedCoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let duplicate = global.duplicate();
        let alignable = global_coordinate_system();

        assert_vec_eq(
            translated.to_global(point.clone()),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            translated
                .from_global(Vec3d::new(12.0, -2.0, 0.0))
                .get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );
        assert_vec_eq(
            translated
                .to_local(CoordinatedPoint3D::new(
                    global.clone(),
                    Vec3d::new(12.0, -2.0, 0.0),
                ))
                .get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );
        assert_float_eq(global.get_angle_between(&rotated).angle_degrees, 90.0);
        assert_float_eq(rotated.get_angle_between(&global).angle_degrees, -90.0);

        global.rotate(RegionedAngle3D::new(90.0, -180.0, 180.0));

        assert_vec_eq(
            global.to_global(CoordinatedPoint3D::new(
                global.clone(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(0.0, 1.0, 0.0),
        );
        assert_vec_eq(
            duplicate.to_global(CoordinatedPoint3D::new(
                duplicate.clone(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(1.0, 0.0, 0.0),
        );

        alignable.align_x_axis_with(&rotated);

        assert_float_eq(alignable.get_angle_between(&rotated).angle_degrees, 180.0);
    }

    #[test]
    fn coordinated_point_methods_cover_conversion_rotation_and_distance() {
        let translated = translated_coordinate_system();
        let rotated = rotated_coordinate_system();
        let point = CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0));
        let same_global =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 0.0));
        let plus_result = point.plus(Vec3d::new(1.0, -2.0, 0.0));
        let rotated_point =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(2.0, 0.0, 0.0)).rotate(
                CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
                RegionedAngle3D::new(90.0, -180.0, 180.0),
            );

        assert!(point == same_global);
        assert_vec_eq(
            point
                .convert_to(global_coordinate_system())
                .get_local_point(),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            point.convert_to(rotated).get_local_point(),
            Vec3d::new(-4.0, -11.0, 0.0),
        );
        assert_vec_eq(plus_result.get_local_point(), Vec3d::new(3.0, 1.0, 0.0));
        assert_global_point_eq(rotated_point, Vec3d::new(0.0, 2.0, 0.0));
        assert_float_eq(
            point.distance_to(CoordinatedPoint3D::new(
                global_coordinate_system(),
                Vec3d::new(15.0, 2.0, 0.0),
            )),
            5.0,
        );
        assert_float_eq(point.get_x(), 2.0);
        assert_float_eq(point.get_y(), 3.0);
        assert_float_eq(point.get_z(), 0.0);
        assert_vec_eq(point.get_local_point(), Vec3d::new(2.0, 3.0, 0.0));
    }

    #[test]
    fn coordinated_line_methods_cover_length_conversion_and_intersection() {
        let translated = translated_coordinate_system();
        let line = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0)),
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(5.0, 7.0, 0.0)),
        );
        let converted = line.convert_to(global_coordinate_system());
        let diagonal = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(4.0, 4.0, 0.0)),
        );
        let cross_system = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(-10.0, 9.0, 0.0)),
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(-6.0, 5.0, 0.0)),
        );
        let separate = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(5.0, 0.0, 0.0)),
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(6.0, 0.0, 0.0)),
        );

        assert_float_eq(line.length(), 5.0);
        assert_vec_eq(
            converted.get_start().get_local_point(),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            converted.get_end().get_local_point(),
            Vec3d::new(15.0, 2.0, 0.0),
        );
        assert_vec_eq(line.to_global_line().start, Vec3d::new(12.0, -2.0, 0.0));
        assert_vec_eq(line.to_global_line().end, Vec3d::new(15.0, 2.0, 0.0));
        assert!(diagonal.intersects(cross_system.clone()));
        assert!(!diagonal.intersects(separate));

        let intersection = diagonal.get_intersection_point(cross_system);

        assert!(intersection.is_some());
        assert_global_point_eq(intersection.unwrap(), Vec3d::new(2.0, 2.0, 0.0));
        assert_global_point_eq(line.get_start(), Vec3d::new(12.0, -2.0, 0.0));
        assert_global_point_eq(line.get_end(), Vec3d::new(15.0, 2.0, 0.0));
    }

    #[test]
    fn coordinated_rectangle_methods_cover_conversion_and_intersection_lines() {
        let rectangle = CoordinatedRectangle3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(4.0, 4.0, 0.0)),
        );
        let source = Rectangle3D::new(Vec3d::new(10.0, -5.0, 0.0), Vec3d::new(14.0, -1.0, 0.0));
        let from_rectangle = CoordinatedRectangle3D::new_from_rectangle(
            source.clone(),
            translated_coordinate_system(),
        );
        let converted = rectangle.convert_to(rotated_coordinate_system());
        let overlapping = CoordinatedRectangle3D::new_from_rectangle(
            Rectangle3D::new(Vec3d::new(2.0, 2.0, 0.0), Vec3d::new(6.0, 6.0, 0.0)),
            translated_coordinate_system(),
        );
        let line = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(-1.0, 2.0, 0.0)),
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(5.0, 2.0, 0.0)),
        );

        assert_vec_eq(
            rectangle.to_global_rectangle().get_top_left(),
            Vec3d::new(0.0, 0.0, 0.0),
        );
        assert_vec_eq(
            rectangle.to_global_rectangle().get_bottom_right(),
            Vec3d::new(4.0, 4.0, 0.0),
        );
        assert!(from_rectangle.to_global_rectangle() == source);
        assert!(converted.to_global_rectangle() == rectangle.to_global_rectangle());
        assert!(rectangle.intersects(&overlapping));

        let intersection = rectangle.get_intersection_line(line);

        assert!(intersection.is_some());
        let intersection = intersection.unwrap();
        assert_global_point_eq(intersection.get_start(), Vec3d::new(0.0, 2.0, 0.0));
        assert_global_point_eq(intersection.get_end(), Vec3d::new(4.0, 2.0, 0.0));
    }

    #[test]
    fn coordinated_circle_and_circle_line_helper_cover_global_and_local_cases() {
        let translated = translated_coordinate_system();
        let circle = CoordinatedCircle3D::new(
            CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0)),
            5.0,
        );
        let converted = circle.convert_to(global_coordinate_system());
        let overlapping = CoordinatedCircle3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(16.0, -2.0, 0.0)),
            2.0,
        );
        let bbox = circle.get_bounding_box();
        let secant_points = get_circle_line_intersection_points(
            &Circle3D::new(Vec3d::new(0.0, 0.0, 0.0), 2.0),
            &Line3D::new(Vec3d::new(-3.0, 0.0, 0.0), Vec3d::new(3.0, 0.0, 0.0)),
        );
        let tangent_points = get_circle_line_intersection_points(
            &Circle3D::new(Vec3d::new(0.0, 0.0, 0.0), 2.0),
            &Line3D::new(Vec3d::new(2.0, -3.0, 0.0), Vec3d::new(2.0, 3.0, 0.0)),
        );
        let no_points = get_circle_line_intersection_points(
            &Circle3D::new(Vec3d::new(0.0, 0.0, 0.0), 2.0),
            &Line3D::new(Vec3d::new(3.0, 3.0, 0.0), Vec3d::new(5.0, 5.0, 0.0)),
        );
        let line = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(6.0, -2.0, 0.0)),
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(18.0, -2.0, 0.0)),
        );

        assert_global_point_eq(circle.get_center(), Vec3d::new(12.0, -2.0, 0.0));
        assert_float_eq(circle.get_radius(), 5.0);
        assert_global_point_eq(converted.get_center(), Vec3d::new(12.0, -2.0, 0.0));
        assert!(circle.intersects(&overlapping));
        assert_vec_eq(
            bbox.to_global_rectangle().get_top_left(),
            Vec3d::new(7.0, -7.0, 0.0),
        );
        assert_vec_eq(
            bbox.to_global_rectangle().get_bottom_right(),
            Vec3d::new(17.0, 3.0, 0.0),
        );
        assert_float_eq(circle.get_area(), 78.53981633974483);
        assert!(circle.contains_point(CoordinatedPoint3D::new(
            global_coordinate_system(),
            Vec3d::new(15.0, 2.0, 0.0),
        )));
        assert!(!circle.contains_point(CoordinatedPoint3D::new(
            global_coordinate_system(),
            Vec3d::new(18.0, 2.0, 0.0),
        )));

        let intersection = circle.get_intersection_line(line);

        assert!(intersection.is_some());
        let intersection = intersection.unwrap();
        assert_global_point_eq(intersection.get_start(), Vec3d::new(7.0, -2.0, 0.0));
        assert_global_point_eq(intersection.get_end(), Vec3d::new(17.0, -2.0, 0.0));
        assert_eq!(secant_points.len(), 2);
        assert_vec_eq(secant_points[0], Vec3d::new(-2.0, 0.0, 0.0));
        assert_vec_eq(secant_points[1], Vec3d::new(2.0, 0.0, 0.0));
        assert_eq!(tangent_points.len(), 2);
        assert_vec_eq(tangent_points[0], Vec3d::new(2.0, 0.0, 0.0));
        assert_vec_eq(tangent_points[1], Vec3d::new(2.0, 0.0, 0.0));
        assert!(no_points.is_empty());
    }

    #[test]
    fn coordinated_regioned_angle_and_polar_coordinates_cover_signed_conversion() {
        let global = global_coordinate_system();
        let rotated = WrappedCoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let line1 = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global.clone(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint3D::new(global.clone(), Vec3d::new(2.0, 0.0, 0.0)),
        );
        let line2 = CoordinatedLine3D::new(
            CoordinatedPoint3D::new(global.clone(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint3D::new(global.clone(), Vec3d::new(0.0, 2.0, 0.0)),
        );
        let angle = CoordinatedRegionedAngle3D::new(
            global.clone(),
            RegionedAngle3D::new(30.0, -180.0, 180.0),
        );
        let converted_angle = angle.convert_to(rotated.clone());
        let polar = PolarCoordinates3D::new(2.0, converted_angle.clone());
        let converted_polar = PolarCoordinates3D::new(
            2.0,
            CoordinatedRegionedAngle3D::new(
                global.clone(),
                RegionedAngle3D::new(45.0, -180.0, 180.0),
            ),
        )
        .convert_to(rotated.clone());
        let cartesian = polar.to_cartesian();
        let converted_cartesian = converted_polar.to_cartesian();
        let fallback_vec = line1.direction().cross(&line2.direction()).normalize();
        let from_lines =
            CoordinatedRegionedAngle3D::new_from_lines(line1, line2, -180.0, 180.0, fallback_vec);

        assert_float_eq(from_lines.get_angle_degrees(), 90.0);
        assert_float_eq(converted_angle.get_angle_degrees(), -60.0);
        assert_float_eq(converted_angle.get_min_degrees(), -180.0);
        assert_float_eq(converted_angle.get_max_degrees(), 180.0);
        assert_float_eq(
            converted_angle
                .get_coordinate_system()
                .get_angle_between(&rotated)
                .angle_degrees,
            0.0,
        );
        assert_float_eq(polar.get_radius(), 2.0);
        assert_float_eq(polar.get_angle().get_angle_degrees(), -60.0);
        assert_float_eq(
            polar
                .get_coordinate_system()
                .get_angle_between(&rotated)
                .angle_degrees,
            0.0,
        );
        assert_vec_eq(
            cartesian.get_local_point(),
            Vec3d::new(1.0, -1.7320508075688772, 0.0),
        );
        assert_global_point_eq(cartesian, Vec3d::new(1.7320508075688772, 1.0, 0.0));
        assert_float_eq(converted_polar.get_angle().get_angle_degrees(), -45.0);
        assert_vec_eq(
            converted_cartesian.get_local_point(),
            Vec3d::new(1.4142135623730951, -1.414213562373095, 0.0),
        );
        assert_global_point_eq(
            converted_cartesian,
            Vec3d::new(1.414213562373095, 1.4142135623730951, 0.0),
        );
    }

    #[test]
    fn anonymized_coordinate_system3d_converts_points_and_vectors_in_both_modes() {
        let coordinate_system = CoordinateSystem3D::new(
            Vec3d::new(10.0, -5.0, 2.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let direct = AnonymizedCoordinateSystem3D::new_direct(coordinate_system.clone());
        let indirect = AnonymizedCoordinateSystem3D::new_indirect(coordinate_system);
        let global_point =
            CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 5.0));

        for coordinate_system in [&direct, &indirect] {
            assert_vec_eq(coordinate_system.get_origin(), Vec3d::new(10.0, -5.0, 2.0));
            let local_point = coordinate_system.convert_from_global(&global_point);
            assert_vec_eq(local_point.get_local_point(), Vec3d::new(2.0, 3.0, 3.0));
            assert_global_point_eq(
                coordinate_system.to_global(&local_point),
                Vec3d::new(12.0, -2.0, 5.0),
            );

            let local_vector = coordinate_system.from_global_vector(Vec3d::new(2.0, 3.0, 4.0));
            assert_vec_eq(local_vector.get_local_vector(), Vec3d::new(2.0, 3.0, 4.0));
            assert_vec_eq(
                coordinate_system.to_global_vector(local_vector.get_local_vector()),
                Vec3d::new(2.0, 3.0, 4.0),
            );
        }
    }

    #[test]
    fn anonymized_coordinate_system3d_forwards_axis_and_rotation_operations() {
        let coordinate_system = CoordinateSystem3D::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut direct = AnonymizedCoordinateSystem3D::new_direct(coordinate_system.clone());
        let mut indirect = AnonymizedCoordinateSystem3D::new_indirect(coordinate_system);
        let angle = RegionedAngle3D::new(30.0, -180.0, 180.0);

        assert_float_eq(direct.get_angle_between(&indirect).get_angle(), 0.0);
        let (direct_axis, direct_angle) =
            direct.get_axis_and_angle(Vec3d::new(1.0, 0.0, 0.0), Vec3d::new(0.0, 1.0, 0.0));
        let (indirect_axis, indirect_angle) =
            indirect.get_axis_and_angle(Vec3d::new(1.0, 0.0, 0.0), Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(direct_axis, indirect_axis);
        assert_float_eq(direct_angle, indirect_angle);
        assert_eq!(
            direct.get_rotation_matrix(Vec3d::new(0.0, 0.0, 1.0), 0.5),
            indirect.get_rotation_matrix(Vec3d::new(0.0, 0.0, 1.0), 0.5)
        );

        direct.rotate(angle.clone());
        indirect.rotate(angle.clone());
        direct.rotate_around_x_axis(angle.clone());
        indirect.rotate_around_x_axis(angle.clone());
        direct.rotate_around_y_axis(angle.clone());
        indirect.rotate_around_y_axis(angle.clone());
        direct.rotate_around_z_axis(angle.clone());
        indirect.rotate_around_z_axis(angle);
        let rotation_matrix = direct.get_rotation_matrix(Vec3d::new(0.0, 0.0, 1.0), 0.25);
        direct.apply_rotation_matrix(rotation_matrix);
        indirect.apply_rotation_matrix(rotation_matrix);
        direct.rotate_z_axis_to(Vec3d::new(0.0, 0.0, 1.0));
        indirect.rotate_z_axis_to(Vec3d::new(0.0, 0.0, 1.0));
        direct.align_x_axis_with(&direct.duplicate());
        indirect.align_x_axis_with(&indirect.duplicate());

        assert_vec_eq(direct.get_origin(), indirect.get_origin());
        assert_vec_eq(direct.get_x_axis(), indirect.get_x_axis());
        assert_vec_eq(direct.get_y_axis(), indirect.get_y_axis());
        assert_vec_eq(direct.get_z_axis(), indirect.get_z_axis());
        assert_vec_eq(direct.duplicate().get_x_axis(), direct.get_x_axis());
        assert_vec_eq(indirect.duplicate().get_x_axis(), indirect.get_x_axis());
    }
}
