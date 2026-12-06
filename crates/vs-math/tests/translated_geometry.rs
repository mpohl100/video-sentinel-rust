use rs_math3d::Vec3d;
use vs_math2d::math::{
    AnonymizedCoordinateSystem, Circle2D, CoordinateSystem2D, CoordinatedLine2D,
    CoordinatedPartialCircle2D, CoordinatedPoint2D, CoordinatedRegionedAngle2D,
    CoordinatedTriangle2D, Line2D, PartialCircle2D, Ray2D, RegionedAngle2D, Triangle2D,
    WrappedCoordinateSystem2D,
};

const EPS: f64 = 1e-8;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= EPS,
        "expected {expected}, got {actual}"
    );
}

fn vec_close(actual: Vec3d, expected: Vec3d) {
    close(actual.x, expected.x);
    close(actual.y, expected.y);
    close(actual.z, expected.z);
}

fn global_cs() -> AnonymizedCoordinateSystem {
    AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
    ))
}

fn point(cs: AnonymizedCoordinateSystem, x: f64, y: f64) -> CoordinatedPoint2D {
    CoordinatedPoint2D::new(cs, Vec3d::new(x, y, 0.0))
}

fn angle(cs: AnonymizedCoordinateSystem, degrees: f64) -> CoordinatedRegionedAngle2D {
    CoordinatedRegionedAngle2D::new(cs, RegionedAngle2D::new(degrees, 0.0, 360.0))
}

#[test]
fn ray_normalizes_direction_and_supports_negative_parameters() {
    let ray = Ray2D::new(Vec3d::new(1.0, 2.0, 3.0), Vec3d::new(3.0, 4.0, 0.0));

    vec_close(ray.get_point_on_ray(10.0), Vec3d::new(7.0, 10.0, 3.0));
    vec_close(ray.get_point_on_ray(-5.0), Vec3d::new(-2.0, -2.0, 3.0));
}

#[test]
#[should_panic(expected = "Direction vector must be non-zero")]
fn ray_rejects_zero_direction() {
    let _ = Ray2D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(0.0, 0.0, 0.0));
}

#[test]
fn triangle_preserves_vertices_and_coordinated_conversion() {
    let local_triangle = Triangle2D::new(
        Vec3d::new(1.0, 2.0, 3.0),
        Vec3d::new(4.0, 5.0, 6.0),
        Vec3d::new(7.0, 8.0, 9.0),
    );
    vec_close(*local_triangle.get_a(), Vec3d::new(1.0, 2.0, 3.0));
    vec_close(*local_triangle.get_b(), Vec3d::new(4.0, 5.0, 6.0));
    vec_close(*local_triangle.get_c(), Vec3d::new(7.0, 8.0, 9.0));

    let translated = AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
        Vec3d::new(10.0, -5.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
    ));
    let triangle = CoordinatedTriangle2D::new(
        point(translated.clone(), 1.0, 2.0),
        point(translated.clone(), 4.0, 5.0),
        point(translated, 7.0, 8.0),
    );

    let global = triangle.to_global().get_local_triangle();
    vec_close(*global.get_a(), Vec3d::new(11.0, -3.0, 0.0));
    vec_close(*global.get_b(), Vec3d::new(14.0, 0.0, 0.0));
    vec_close(*global.get_c(), Vec3d::new(17.0, 3.0, 0.0));

    let in_global = triangle.convert_to(global_cs()).get_local_triangle();
    vec_close(*in_global.get_a(), *global.get_a());
    vec_close(*in_global.get_b(), *global.get_b());
    vec_close(*in_global.get_c(), *global.get_c());
}

#[test]
fn coordinate_system_origin_accessors_cover_direct_and_wrapped_forms() {
    let origin = Vec3d::new(5.0, -7.0, 2.0);
    let direct = AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
        origin,
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
    ));
    let wrapped = WrappedCoordinateSystem2D::new(
        origin,
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
    );
    let indirect = AnonymizedCoordinateSystem::new_indirect(CoordinateSystem2D::new(
        origin,
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
    ));

    vec_close(direct.get_origin(), origin);
    vec_close(wrapped.origin(), origin);
    vec_close(indirect.get_origin(), origin);
}

#[test]
fn coordinated_regioned_angle_adds_and_wraps_in_its_region() {
    let original = angle(global_cs(), 350.0);
    let result = original.add_angle(RegionedAngle2D::new(25.0, 0.0, 360.0));

    close(original.get_angle_degrees(), 350.0);
    close(result.get_angle_degrees(), 15.0);
    close(result.get_min_degrees(), 0.0);
    close(result.get_max_degrees(), 360.0);
}

#[test]
fn partial_circle_filters_line_intersections_to_inclusive_arc() {
    let circle = Circle2D::new(Vec3d::new(0.0, 0.0, 0.0), 2.0);
    let arc = PartialCircle2D::new(
        circle,
        RegionedAngle2D::new(0.0, 0.0, 360.0),
        RegionedAngle2D::new(90.0, 0.0, 360.0),
    );
    let horizontal = Line2D::new(Vec3d::new(-3.0, 0.0, 0.0), Vec3d::new(3.0, 0.0, 0.0));
    let diagonal = Line2D::new(Vec3d::new(-3.0, -3.0, 0.0), Vec3d::new(3.0, 3.0, 0.0));
    let tangent = Line2D::new(Vec3d::new(-3.0, 2.0, 0.0), Vec3d::new(3.0, 2.0, 0.0));
    let miss = Line2D::new(Vec3d::new(-3.0, 3.0, 0.0), Vec3d::new(3.0, 3.0, 0.0));

    let horizontal_hits = arc.get_intersection_points(&horizontal);
    assert_eq!(horizontal_hits.len(), 1);
    vec_close(horizontal_hits[0], Vec3d::new(2.0, 0.0, 0.0));
    assert_eq!(arc.get_intersection_points(&diagonal).len(), 1);
    assert!(arc.get_intersection_points(&miss).is_empty());
    let tangent_hits = arc.get_intersection_points(&tangent);
    assert_eq!(tangent_hits.len(), 1);
    vec_close(tangent_hits[0], Vec3d::new(0.0, 2.0, 0.0));
}

#[test]
fn partial_circle_farthest_distance_uses_arc_endpoint_when_opposite_point_is_outside() {
    let arc = PartialCircle2D::new(
        Circle2D::new(Vec3d::new(0.0, 0.0, 0.0), 2.0),
        RegionedAngle2D::new(0.0, 0.0, 360.0),
        RegionedAngle2D::new(90.0, 0.0, 360.0),
    );

    // The opposite point (180 degrees) is outside the arc; the 90-degree endpoint is farthest.
    close(
        arc.get_max_distance_to_point(Vec3d::new(0.0, 0.0, 0.0)),
        2.0,
    );
    close(
        arc.get_max_distance_to_point(Vec3d::new(-3.0, 0.0, 0.0)),
        5.0,
    );
    close(
        arc.get_max_distance_to_point(Vec3d::new(-1.0, -1.0, 0.0)),
        2.0 + 2.0_f64.sqrt(),
    );
    close(arc.get_circle().get_radius(), 2.0);
    close(arc.get_start_angle().get_angle(), 0.0);
    close(arc.get_end_angle().get_angle(), 90.0);
}

#[test]
fn coordinated_partial_circle_converts_hits_and_distance_across_frames() {
    let translated = AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
        Vec3d::new(10.0, 0.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
    ));
    let circle =
        vs_math2d::math::CoordinatedCircle2D::new(point(translated.clone(), 0.0, 0.0), 2.0);
    let partial = CoordinatedPartialCircle2D::new(
        circle,
        angle(translated.clone(), 0.0),
        angle(translated.clone(), 90.0),
    );
    let line = CoordinatedLine2D::new(point(global_cs(), 7.0, 0.0), point(global_cs(), 13.0, 0.0));
    let intersections = partial.get_intersection_points(&line);

    assert_eq!(intersections.len(), 1);
    vec_close(
        intersections[0].to_global_point().get_local_point(),
        Vec3d::new(12.0, 0.0, 0.0),
    );
    close(
        partial.get_max_distance_to_point(&point(global_cs(), 0.0, 0.0)),
        12.0,
    );
}
