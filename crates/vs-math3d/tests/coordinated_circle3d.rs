mod common;

use crate::common::*;
use vs_math3d::math::*;

#[test]
fn coordinated_circle_and_circle_line_helper_cover_global_and_local_cases() {
    let translated = translated_coordinate_system();
    let circle = CoordinatedCircle3D::new(
        CoordinatedPoint3D::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0)),
        5.0,
    );
    let converted = circle.convert_to(&global_coordinate_system());
    let overlapping = CoordinatedCircle3D::new(
        CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(16.0, -2.0, 0.0)),
        2.0,
    );
    let bbox = circle.get_bounding_box();
    let line = CoordinatedLine3D::new(
        CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(6.0, -2.0, 0.0)),
        CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(18.0, -2.0, 0.0)),
    );

    assert_global_point_eq(&circle.get_center(), Vec3d::new(12.0, -2.0, 0.0));
    assert_float_eq(circle.get_radius(), 5.0);
    assert_global_point_eq(&converted.get_center(), Vec3d::new(12.0, -2.0, 0.0));
    assert!(circle.intersects(&overlapping));
    assert_vec_eq(
        bbox.to_global_rectangle().get_top_left(),
        Vec3d::new(7.0, -7.0, 0.0),
    );
    assert_vec_eq(
        bbox.to_global_rectangle().get_bottom_right(),
        Vec3d::new(17.0, 3.0, 0.0),
    );
    assert_float_eq(circle.get_area(), 78.539_816_339_744_83);
    assert!(circle.contains_point(&CoordinatedPoint3D::new(
        global_coordinate_system(),
        Vec3d::new(15.0, 2.0, 0.0),
    )));
    assert!(!circle.contains_point(&CoordinatedPoint3D::new(
        global_coordinate_system(),
        Vec3d::new(18.0, 2.0, 0.0),
    )));

    let intersection = circle.get_intersection_line(&line);

    assert!(intersection.is_some());
    let intersection = intersection.unwrap();
    assert_global_point_eq(&intersection.get_start(), Vec3d::new(7.0, -2.0, 0.0));
    assert_global_point_eq(&intersection.get_end(), Vec3d::new(17.0, -2.0, 0.0));
}
