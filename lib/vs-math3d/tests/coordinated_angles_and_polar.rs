mod common;

use crate::common::*;
use vs_math3d::math::*;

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
    let angle =
        CoordinatedRegionedAngle3D::new(global.clone(), RegionedAngle3D::new(30.0, -180.0, 180.0));
    let converted_angle = angle.convert_to(rotated.clone());
    let polar = PolarCoordinates3D::new(2.0, converted_angle.clone());
    let converted_polar = PolarCoordinates3D::new(
        2.0,
        CoordinatedRegionedAngle3D::new(global.clone(), RegionedAngle3D::new(45.0, -180.0, 180.0)),
    )
    .convert_to(rotated.clone());
    let cartesian = polar.to_cartesian();
    let converted_cartesian = converted_polar.to_cartesian();
    let fallback_vec = line1.direction().cross(&line2.direction()).normalize();
    let from_lines =
        CoordinatedRegionedAngle3D::new_from_lines(&line1, &line2, -180.0, 180.0, fallback_vec);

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
        Vec3d::new(1.0, -1.732_050_807_568_877_2, 0.0),
    );
    assert_global_point_eq(&cartesian, Vec3d::new(1.732_050_807_568_877_2, 1.0, 0.0));
    assert_float_eq(converted_polar.get_angle().get_angle_degrees(), -45.0);
    assert_vec_eq(
        converted_cartesian.get_local_point(),
        Vec3d::new(std::f64::consts::SQRT_2, -std::f64::consts::SQRT_2, 0.0),
    );
    assert_global_point_eq(
        &converted_cartesian,
        Vec3d::new(std::f64::consts::SQRT_2, std::f64::consts::SQRT_2, 0.0),
    );
}
