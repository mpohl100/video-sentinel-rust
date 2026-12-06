mod common;

use crate::common::*;
use vs_math3d::math::*;

#[test]
fn coordinated_rectangle_methods_cover_conversion_and_intersection_lines() {
    let top_left = CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0));
    let bottom_right =
        CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(4.0, 4.0, 0.0));
    let rectangle = CoordinatedRectangle3D::new(&top_left, &bottom_right);
    let source = Rectangle3D::new(Vec3d::new(10.0, -5.0, 0.0), Vec3d::new(14.0, -1.0, 0.0));
    let from_rectangle =
        CoordinatedRectangle3D::new_from_rectangle(&source, &translated_coordinate_system());
    let rotated = rotated_coordinate_system();
    let converted = rectangle.convert_to(&rotated);
    let overlapping = CoordinatedRectangle3D::new_from_rectangle(
        &Rectangle3D::new(Vec3d::new(2.0, 2.0, 0.0), Vec3d::new(6.0, 6.0, 0.0)),
        &translated_coordinate_system(),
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

    let intersection = rectangle.get_intersection_line(&line);

    assert!(intersection.is_some());
    let intersection = intersection.unwrap();
    assert_global_point_eq(&intersection.get_start(), Vec3d::new(0.0, 2.0, 0.0));
    assert_global_point_eq(&intersection.get_end(), Vec3d::new(4.0, 2.0, 0.0));
}
