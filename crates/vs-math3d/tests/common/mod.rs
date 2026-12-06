#![allow(dead_code)]

use vs_math3d::math::{
    CoordinatedPoint3D, Vec3d, WrappedCoordinateSystem3D, global_coordinate_system,
};

const EPSILON: f64 = 1e-8;

pub(crate) fn assert_float_eq(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= EPSILON,
        "expected {expected}, got {actual}"
    );
}

pub(crate) fn assert_vec_eq(actual: Vec3d, expected: Vec3d) {
    assert_float_eq(actual.x, expected.x);
    assert_float_eq(actual.y, expected.y);
    assert_float_eq(actual.z, expected.z);
}

pub(crate) fn translated_coordinate_system() -> WrappedCoordinateSystem3D {
    WrappedCoordinateSystem3D::new(
        Vec3d::new(10.0, -5.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
        Vec3d::new(0.0, 0.0, 1.0),
    )
}

pub(crate) fn rotated_coordinate_system() -> WrappedCoordinateSystem3D {
    WrappedCoordinateSystem3D::new(
        Vec3d::new(1.0, 2.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
        Vec3d::new(-1.0, 0.0, 0.0),
        Vec3d::new(0.0, 0.0, 1.0),
    )
}

pub(crate) fn assert_global_point_eq(point: &CoordinatedPoint3D, expected: Vec3d) {
    let global_point = point.convert_to(&global_coordinate_system());
    assert_vec_eq(global_point.get_local_point(), expected);
}
