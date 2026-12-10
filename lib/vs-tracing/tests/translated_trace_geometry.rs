use vs_imaging::mosaics::WrappedMosaic;
use vs_imaging::slices::{AnnotatedSlice, Slice, SliceLine, SliceMatrix, WrappedRgbImage};
use vs_math2d::math::Vec2D;
use vs_math2d::math::{
    AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D, CoordinatedRegionedAngle2D,
    PolarCoordinates2D, RegionedAngle2D,
};
use vs_tracing::ring::{Pizza, RingSector};
use vs_tracing::traces::{
    AbsoluteTrace, PolarSlice, RatioLine, Skeleton, Trace, TraceParams, WrappedTrace,
    combine_skeletons,
};

const EPS: f64 = 1e-7;

fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= EPS,
        "expected {expected}, got {actual}"
    );
}

fn global_cs() -> AnonymizedCoordinateSystem {
    AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
        Vec2D::new(0.0, 0.0),
        Vec2D::new(1.0, 0.0),
        Vec2D::new(0.0, 1.0),
    ))
}

fn coordinated_angle(degrees: f64) -> CoordinatedRegionedAngle2D {
    CoordinatedRegionedAngle2D::new(global_cs(), RegionedAngle2D::new(degrees, 0.0, 360.0))
}

fn polar(radius: f64, degrees: f64) -> PolarCoordinates2D {
    PolarCoordinates2D::new(radius, coordinated_angle(degrees))
}

fn sector(inner_radius: f64, outer_radius: f64, start: f64, end: f64) -> RingSector {
    RingSector::new_from_polar_coordinates(polar(outer_radius, start), polar(inner_radius, end))
}

fn skeleton(num_directions: usize, radius: f64, origin: Vec2D) -> Skeleton {
    let cs = AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
        origin,
        Vec2D::new(1.0, 0.0),
        Vec2D::new(0.0, 1.0),
    ));
    Skeleton::new_from_trace_params(cs, TraceParams::new(num_directions), radius)
}

fn mosaic_fixture() -> WrappedMosaic {
    let cs = global_cs();
    let mut matrix = SliceMatrix::new(WrappedRgbImage::new_with_color(16, 16, [40, 80, 120]));
    for (line_number, y) in [(2_usize, 2.0), (3, 3.0)] {
        let start = CoordinatedPoint2D::new(cs.clone(), Vec2D::new(2.0, y));
        let end = CoordinatedPoint2D::new(cs.clone(), Vec2D::new(5.0, y));
        matrix.add(SliceLine::new(
            line_number,
            vec![AnnotatedSlice::new(Slice::new(&start, &end), line_number)],
        ));
    }
    WrappedMosaic::new(matrix)
}

#[test]
fn ring_sector_area_center_distance_and_constructors() {
    let sector = sector(1.0, 2.0, 0.0, 90.0);
    close(sector.get_area(), 3.0 * std::f64::consts::PI / 4.0);
    let center = sector
        .get_center_of_mass()
        .to_global_point()
        .get_local_point();
    close(center.x, 1.5_f64 / 2.0_f64.sqrt());
    close(center.y, 1.5_f64 / 2.0_f64.sqrt());
    close(
        sector
            .get_max_distance_to_point(&CoordinatedPoint2D::new(global_cs(), Vec2D::new(0.0, 0.0))),
        2.0,
    );
    close(
        sector.get_max_distance_to_point(&CoordinatedPoint2D::new(
            global_cs(),
            Vec2D::new(-1.0, -1.0),
        )),
        2.0 + 2.0_f64.sqrt(),
    );

    let from_polar = RingSector::new_from_polar_coordinates(polar(2.0, 90.0), polar(1.0, 0.0));
    close(from_polar.get_area(), sector.get_area());
}

#[test]
fn ring_sector_intersection_and_area_adjusted_triangles_cover_boundaries() {
    let quadrant = sector(1.0, 2.0, 0.0, 90.0);
    let horizontal = quadrant
        .get_intersection_with_x_axis(&global_cs(), 3.0)
        .expect("the positive x-axis crosses the sector boundary");
    let start = horizontal.get_start().to_global_point().get_local_point();
    let end = horizontal.get_end().to_global_point().get_local_point();
    close((start.x - end.x).abs(), 1.0);
    close(start.y, 0.0);
    close(end.y, 0.0);

    let triangles = quadrant.calculate_triangles_with_adjusted_area(10.0);
    assert_eq!(triangles.len(), 2);
    let local_triangle = triangles[0].to_global().get_local_triangle();
    assert!(local_triangle.get_a().x.is_finite());
    assert!(local_triangle.get_b().y.is_finite());
    assert!(local_triangle.get_c().x.is_finite());

    let subdivided = quadrant.calculate_triangles_with_adjusted_area(0.1);
    assert!(subdivided.len() > triangles.len());
}

#[test]
fn radiuses_and_angles_constructor_preserves_a_queryable_increasing_arc() {
    let quadrant = RingSector::new_from_radiuses_and_angles(
        (1.0, 2.0),
        &(coordinated_angle(0.0), coordinated_angle(90.0)),
    );
    assert!(
        quadrant
            .get_intersection_with_x_axis(&global_cs(), 3.0)
            .is_some()
    );
}

#[test]
fn ring_sector_and_pizza_return_no_intersection_for_disjoint_ray() {
    let second_quadrant = sector(1.0, 2.0, 90.0, 180.0);
    assert!(
        second_quadrant
            .get_intersection_with_x_axis(&global_cs(), 3.0)
            .is_none()
    );

    let pizza = Pizza::new(vec![second_quadrant]);
    assert!(
        pizza
            .get_contained_lines(&coordinated_angle(0.0), 3.0)
            .is_empty()
    );
}

#[test]
fn pizza_aggregates_sectors_builds_skeleton_and_triangulates() {
    let first = sector(0.0, 2.0, 0.0, 90.0);
    let second = sector(0.0, 2.0, 90.0, 180.0);
    let mut pizza = Pizza::new(vec![first.clone()]);
    pizza.add_ring_sector(second.clone());

    assert_eq!(pizza.get_ring_sectors().len(), 2);
    close(pizza.get_area(), first.get_area() + second.get_area());
    assert_eq!(pizza.calculate_triangles(10.0).len(), 4);

    let surrounding = pizza.calculate_smallest_possible_surrounding_skeleton(8);
    assert_eq!(surrounding.num_skeleton(), 8);
    assert!(surrounding.get_radius() > 0.0);
    assert!(surrounding.get_area() > pizza.get_area() / 2.0);

    let lines = pizza.get_contained_lines(&coordinated_angle(0.0), 3.0);
    assert!(!lines.is_empty());
}

#[test]
#[should_panic(expected = "pizza must contain at least one ring sector")]
fn empty_pizza_cannot_define_a_surrounding_skeleton() {
    let _ = Pizza::new(Vec::new()).calculate_smallest_possible_surrounding_skeleton(4);
}

#[test]
fn absolute_trace_deduction_returns_the_radial_interval_on_a_boundary_ray() {
    let pizza = Pizza::new(vec![sector(1.0, 2.0, 0.0, 90.0)]);
    let trace = AbsoluteTrace::new_from_pizza(&skeleton(4, 3.0, Vec2D::new(0.0, 0.0)), &pizza);
    let slices = trace.ratio_lines()[0].slices();

    assert_eq!(slices.len(), 1);
    close(slices[0].get_start().get_radius(), 1.0);
    close(slices[0].get_end().get_radius(), 2.0);
}

#[test]
fn skeleton_getters_and_combination_cover_touching_and_separated_centers() {
    let left = skeleton(8, 2.0, Vec2D::new(0.0, 0.0));
    let right = skeleton(4, 3.0, Vec2D::new(5.0, 0.0));
    assert_eq!(left.num_skeleton(), 8);
    close(left.get_radius(), 2.0);
    close(left.get_area(), 4.0 * std::f64::consts::PI);
    close(left.get_delta_angle_degrees(), 45.0);
    close(left.get_coordinate_system().get_origin().x, 0.0);

    let combined = left.combine_with(&right);
    close(combined.get_coordinate_system().get_origin().x, 3.0);
    close(combined.get_radius(), 5.0);
    assert_eq!(combined.num_skeleton(), 8);
    close(combined.get_delta_angle_degrees(), 45.0);
    assert!(combine_skeletons(&[]).is_none());
    let one = combine_skeletons(std::slice::from_ref(&left)).unwrap();
    close(one.get_radius(), left.get_radius());
    let pair = combine_skeletons(&[left, right]).unwrap();
    close(pair.get_coordinate_system().get_origin().x, 3.0);
    close(pair.get_radius(), 5.0);
}

#[test]
fn combining_concentric_skeletons_uses_the_larger_radius() {
    let smaller = skeleton(4, 2.0, Vec2D::new(3.0, -2.0));
    let larger = skeleton(8, 5.0, Vec2D::new(3.0, -2.0));

    let combined = smaller.combine_with(&larger);

    close(combined.get_coordinate_system().get_origin().x, 3.0);
    close(combined.get_coordinate_system().get_origin().y, -2.0);
    close(combined.get_radius(), 5.0);
}

#[test]
fn polar_slice_orders_radii_and_exposes_sector_conversion() {
    let slice = PolarSlice::new(polar(2.0, 45.0), polar(1.0, 45.0));

    close(slice.get_start().get_radius(), 1.0);
    close(slice.get_end().get_radius(), 2.0);
    close(slice.get_start().get_angle().get_angle_degrees(), 45.0);
    close(slice.get_end().get_angle().get_angle_degrees(), 45.0);
    let ring = slice.get_ring_sector(&coordinated_angle(90.0));
    close(ring.get_area(), 3.0 * std::f64::consts::PI / 4.0);
    assert_eq!(RatioLine::new(vec![slice]).slices().len(), 1);
}

fn full_disc_pizza(radius: f64) -> Pizza {
    Pizza::new(
        (0..4)
            .map(|index| {
                sector(
                    0.0,
                    radius,
                    f64::from(index) * 90.0,
                    f64::from(index + 1) * 90.0,
                )
            })
            .collect(),
    )
}

#[test]
fn absolute_trace_exposes_metadata_roundtrips_and_combines_sets() {
    let frame = skeleton(4, 3.0, Vec2D::new(0.0, 0.0));
    let pizza = full_disc_pizza(2.0);
    let mut trace = AbsoluteTrace::new_from_pizza(&frame, &pizza);

    assert_eq!(trace.params().num_skeleton(), 4);
    assert_eq!(trace.skeleton().num_skeleton(), 4);
    assert_eq!(trace.ratio_lines().len(), 4);
    close(trace.total_mass(), pizza.get_area());
    close(trace.total_surrounding_circle_area(), frame.get_area());
    assert!(trace.dump_details().contains("ratio_line_count: 4"));
}

#[test]
fn absolute_trace_roundtrip_preserves_pizza_area() {
    let frame = skeleton(4, 3.0, Vec2D::new(0.0, 0.0));
    let pizza = full_disc_pizza(2.0);
    let trace = AbsoluteTrace::new_from_pizza(&frame, &pizza);

    close(trace.to_pizza().get_area(), pizza.get_area());
}

#[test]
fn absolute_trace_set_operations_handle_identical_inputs() {
    let frame = skeleton(4, 3.0, Vec2D::new(0.0, 0.0));
    let trace = AbsoluteTrace::new_from_pizza(&frame, &full_disc_pizza(2.0));
    let area = trace.to_pizza().get_area();
    let mut added = trace.clone();
    added.add_trace(&trace);
    close(added.to_pizza().get_area(), area);
    let mut intersected = trace.clone();
    intersected.intersect_trace(&trace);
    close(intersected.to_pizza().get_area(), area);
    let mut subtracted = trace.clone();
    subtracted.subtract_trace(&trace);
    close(subtracted.to_pizza().get_area(), 0.0);
}

#[test]
fn relative_and_wrapped_traces_retain_skeleton_and_produce_pizza() {
    let frame = skeleton(4, 3.0, Vec2D::new(0.0, 0.0));
    let absolute = AbsoluteTrace::new_from_pizza(&frame, &full_disc_pizza(2.0));
    let relative = Trace::new_from_absolute_trace(&absolute);

    assert_eq!(relative.get_skeleton().num_skeleton(), 4);
    assert!(relative.to_pizza().get_area() > 0.0);
    let wrapped = WrappedTrace::new(relative);
    assert_eq!(wrapped.get_skeleton().num_skeleton(), 4);
    assert!(wrapped.to_pizza().get_area() > 0.0);
    close(
        wrapped.compare_with(
            vs_tracing::traces::ComparisonParams::new(1.0, true),
            &wrapped,
        ),
        1.0,
    );
}

#[test]
fn trace_comparison_populates_lazy_single_and_multiple_mosaic_sources() {
    let mosaic = mosaic_fixture();
    let mut single = Trace::new_from_mosaic(&mosaic, TraceParams::new(4));
    let mut multiple = Trace::new_from_mosaics(std::slice::from_ref(&mosaic), TraceParams::new(4));

    let similarity = single.compare_with(
        vs_tracing::traces::ComparisonParams::new(1.0, true),
        &mut multiple,
    );
    assert!(similarity > 0.0 && similarity < 1.0);
    assert_eq!(single.get_skeleton().num_skeleton(), 4);
    assert_eq!(multiple.get_skeleton().num_skeleton(), 4);
    assert!(single.to_pizza().get_area() > 0.0);
}

#[test]
fn trace_skeleton_getter_and_pizza_conversion_materialize_lazy_source() {
    let mosaic = mosaic_fixture();
    let trace = Trace::new_from_mosaic(&mosaic, TraceParams::new(4));

    assert_eq!(trace.get_skeleton().num_skeleton(), 4);
}

#[test]
fn trace_pizza_conversion_materializes_lazy_source() {
    let mosaic = mosaic_fixture();
    let trace = Trace::new_from_mosaic(&mosaic, TraceParams::new(4));

    assert!(trace.to_pizza().get_area() > 0.0);
}
