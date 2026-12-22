#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::PolarSlice;

#[derive(Clone)]
pub struct RatioLine {
    slices: Vec<PolarSlice>,
}

impl RatioLine {
    #[must_use]
    pub fn new(slices: Vec<PolarSlice>) -> Self {
        Self { slices }
    }

    #[must_use]
    pub fn slices(&self) -> &Vec<PolarSlice> {
        &self.slices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::AnonymizedCoordinateSystem;
    use crate::math::CoordinateSystem2D;
    use crate::traces::funcs::combine_close_slices;
    use crate::traces::funcs::compare_lines;
    use crate::traces::funcs::get_overlaps;
    use vs_math2d::math::Vec2D;

    use crate::math::CoordinatedPoint2D;
    use crate::math::CoordinatedRegionedAngle2D;
    use crate::math::PolarCoordinates2D;

    use crate::math::RegionedAngle2D;
    use crate::mosaics::WrappedMosaic;
    use crate::slices::{AnnotatedSlice, Slice, SliceLine, SliceMatrix, WrappedRgbImage};
    use crate::traces::*;

    const EPSILON: f64 = 1e-8;
    const TRACE_PROBE_EPSILON: f64 = 1e-4;

    fn assert_float_eq(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    fn global_coordinate_system() -> AnonymizedCoordinateSystem {
        AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ))
    }

    fn point(x: f64, y: f64) -> CoordinatedPoint2D {
        CoordinatedPoint2D::new(global_coordinate_system(), Vec2D::new(x, y))
    }

    fn regioned_angle(degrees: f64) -> CoordinatedRegionedAngle2D {
        CoordinatedRegionedAngle2D::new(
            global_coordinate_system(),
            RegionedAngle2D::new(degrees, 0.0, 360.0),
        )
    }

    fn polar(radius: f64, degrees: f64) -> PolarCoordinates2D {
        PolarCoordinates2D::new(radius, regioned_angle(degrees))
    }

    fn polar_slice(start_radius: f64, end_radius: f64) -> PolarSlice {
        PolarSlice::new(polar(start_radius, 0.0), polar(end_radius, 0.0))
    }

    fn ratio_line(intervals: &[(f64, f64)]) -> RatioLine {
        RatioLine {
            slices: intervals
                .iter()
                .map(|(start, end)| polar_slice(*start, *end))
                .collect(),
        }
    }

    fn solid_image() -> WrappedRgbImage {
        WrappedRgbImage::new_with_color(64, 64, [255, 255, 255])
    }

    fn blank_image(width: u32, height: u32) -> WrappedRgbImage {
        WrappedRgbImage::new_with_color(width, height, [0, 0, 0])
    }

    fn annotated_slice(x1: f64, y: i32, x2: f64) -> AnnotatedSlice {
        AnnotatedSlice::new(
            Slice::new(&point(x1, f64::from(y)), &point(x2, f64::from(y))),
            y,
        )
    }

    fn mosaic_from_lines(lines: &[(i32, &[(f64, f64)])]) -> WrappedMosaic {
        let mut matrix = SliceMatrix::new(solid_image());
        for (line_number, ranges) in lines {
            let slices = ranges
                .iter()
                .map(|(start, end)| annotated_slice(*start, *line_number, *end))
                .collect();
            matrix.add(SliceLine::new(*line_number, slices));
        }
        WrappedMosaic::new(matrix)
    }

    fn add_horizontal_slice(
        slice_matrix: &mut SliceMatrix,
        line_number: i32,
        start_x: f64,
        end_x: f64,
    ) {
        let slice = Slice::new(
            &point(start_x, f64::from(line_number)),
            &point(end_x, f64::from(line_number)),
        );
        slice_matrix.add(SliceLine::new(
            line_number,
            vec![AnnotatedSlice::new(slice, line_number)],
        ));
    }

    fn rectangle_slice_matrix(
        width: u32,
        height: u32,
        top_left: Vec2D,
        bottom_right: Vec2D,
    ) -> SliceMatrix {
        let mut slice_matrix = SliceMatrix::new(blank_image(width, height));
        let start_x = top_left.x;
        let end_x = bottom_right.x - 1.0;

        for y in usize_from_f64(top_left.y)..usize_from_f64(bottom_right.y) {
            let line_number = i32::try_from(y).expect("image row should fit within i32");
            add_horizontal_slice(&mut slice_matrix, line_number, start_x, end_x);
        }

        slice_matrix
    }

    fn circle_slice_matrix(width: u32, height: u32, center: Vec2D, radius: f64) -> SliceMatrix {
        let mut slice_matrix = SliceMatrix::new(blank_image(width, height));
        let start_y = usize_from_f64((center.y - radius).floor().max(0.0));
        let end_y = usize_from_f64((center.y + radius).ceil().min(f64::from(height)));
        let max_x = f64::from(width.saturating_sub(1));

        for y in start_y..end_y {
            let dy = f64_from_usize(y) - center.y;
            let line_number = i32::try_from(y).expect("image row should fit within i32");
            let x_offset = (radius * radius - dy * dy).max(0.0).sqrt();
            let start_x = (center.x - x_offset).ceil().max(0.0);
            let end_x = (center.x + x_offset).floor().min(max_x);
            if start_x <= end_x {
                add_horizontal_slice(&mut slice_matrix, line_number, start_x, end_x);
            }
        }

        slice_matrix
    }

    fn trace_from_slice_matrices(slice_matrices: Vec<SliceMatrix>, params: TraceParams) -> Trace {
        let mosaics: Vec<_> = slice_matrices.into_iter().map(WrappedMosaic::new).collect();
        Trace::new_from_mosaics(&mosaics, params)
    }

    fn assert_trace_matches_expected_lines(trace: &mut Trace, expected: &[Option<(f64, f64)>]) {
        assert_eq!(trace.ratio_lines().len(), expected.len());
        let actual_trace = trace
            .ratio_lines()
            .iter()
            .map(|line| {
                line.slices
                    .iter()
                    .map(|slice| (slice.get_start().get_radius(), slice.get_end().get_radius()))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();

        for (index, expected_slice) in expected.iter().enumerate() {
            let ratio_line = &trace.ratio_lines()[index];
            match expected_slice {
                Some((start_radius, end_radius)) => {
                    assert_eq!(ratio_line.slices.len(), 1, "line {index}");
                    assert!(
                        (ratio_line.slices[0].get_start().get_radius() - start_radius).abs()
                            <= TRACE_PROBE_EPSILON,
                        "line {index}: expected start radius {start_radius}, got {}; actual trace={actual_trace:?}",
                        ratio_line.slices[0].get_start().get_radius(),
                    );
                    assert!(
                        (ratio_line.slices[0].get_end().get_radius() - end_radius).abs()
                            <= TRACE_PROBE_EPSILON,
                        "line {index}: expected end radius {end_radius}, got {}; actual trace={actual_trace:?}",
                        ratio_line.slices[0].get_end().get_radius(),
                    );
                }
                None => {
                    assert!(ratio_line.slices.is_empty(), "line {index}");
                }
            }
        }
    }

    fn square_mosaic() -> WrappedMosaic {
        mosaic_from_lines(&[
            (0, &[(0.0, 4.0)]),
            (1, &[(0.0, 4.0)]),
            (2, &[(0.0, 4.0)]),
            (3, &[(0.0, 4.0)]),
            (4, &[(0.0, 4.0)]),
        ])
    }

    fn translated_square_mosaic() -> WrappedMosaic {
        mosaic_from_lines(&[
            (10, &[(20.0, 24.0)]),
            (11, &[(20.0, 24.0)]),
            (12, &[(20.0, 24.0)]),
            (13, &[(20.0, 24.0)]),
            (14, &[(20.0, 24.0)]),
        ])
    }

    fn weighted_center_mosaics() -> Vec<WrappedMosaic> {
        vec![
            mosaic_from_lines(&[(0, &[(0.0, 0.0)])]),
            mosaic_from_lines(&[(2, &[(4.0, 6.0)])]),
        ]
    }

    #[test]
    fn polar_slice_methods_return_constructor_values() {
        let slice = PolarSlice::new(polar(0.25, 45.0), polar(0.75, 135.0));

        assert_float_eq(slice.get_start().get_radius(), 0.25);
        assert_float_eq(slice.get_end().get_radius(), 0.75);
        assert_float_eq(slice.get_start().get_angle().get_angle_degrees(), 45.0);
        assert_float_eq(slice.get_end().get_angle().get_angle_degrees(), 135.0);
    }

    #[test]
    fn ratio_related_types_can_be_constructed_with_expected_values() {
        let ratio = Ratio::new(0.1, 0.9);
        let tagged_ratio = TaggedRatio::new(ratio.clone(), Tag::Empty, Tag::Filled);
        let line = ratio_line(&[(0.1, 0.4), (0.6, 0.8)]);

        assert_float_eq(ratio.from(), 0.1);
        assert_float_eq(ratio.to(), 0.9);
        assert_float_eq(tagged_ratio.ratio().from(), 0.1);
        assert_eq!(tagged_ratio.left_tag(), Tag::Empty);
        assert_eq!(tagged_ratio.right_tag(), Tag::Filled);
        assert_eq!(line.slices.len(), 2);
    }

    #[test]
    fn trace_params_methods_return_constructor_values() {
        let params = TraceParams::new(36);

        assert_eq!(params.num_skeleton(), 36);
    }

    #[test]
    fn dump_details_includes_ratio_line_and_slice_information() {
        let mut trace = Trace::new(
            vec![ratio_line(&[(0.1, 0.4)]), ratio_line(&[(0.6, 0.8)])],
            0.0,
            0.0,
        );

        let dump = trace.dump_details();

        assert!(dump.contains("Trace { ratio_line_count: 2 }"));
        assert!(dump.contains("ratio_line[0] { slice_count: 1 }"));
        assert!(dump.contains("slice[0] { start_radius: 0.10000000"));
        assert!(dump.contains("end_radius: 0.40000000"));
    }

    #[test]
    fn get_overlaps_splits_intervals_and_marks_membership() {
        let line1 = ratio_line(&[(0.2, 0.4)]);
        let line2 = ratio_line(&[(0.3, 0.5)]);

        let overlaps = get_overlaps(&line1, &line2);

        assert_eq!(overlaps.len(), 5);
        assert_float_eq(overlaps[0].ratio().from(), 0.0);
        assert_float_eq(overlaps[0].ratio().to(), 0.2);
        assert_eq!(overlaps[0].left_tag(), Tag::Empty);
        assert_eq!(overlaps[0].right_tag(), Tag::Empty);
        assert_float_eq(overlaps[2].ratio().from(), 0.3);
        assert_float_eq(overlaps[2].ratio().to(), 0.4);
        assert_eq!(overlaps[2].left_tag(), Tag::Filled);
        assert_eq!(overlaps[2].right_tag(), Tag::Filled);
        assert_float_eq(overlaps[4].ratio().from(), 0.5);
        assert_float_eq(overlaps[4].ratio().to(), 1.0);
    }

    #[test]
    fn compare_lines_handles_empty_identical_and_partial_cases() {
        let empty = RatioLine { slices: Vec::new() };
        let identical_left = ratio_line(&[(0.2, 0.4)]);
        let identical_right = ratio_line(&[(0.2, 0.4)]);
        let partial = ratio_line(&[(0.3, 0.5)]);

        assert_float_eq(compare_lines(&empty, &empty), 1.0);
        assert_float_eq(compare_lines(&empty, &identical_left), 0.0);
        assert_float_eq(compare_lines(&identical_left, &identical_right), 1.0);
        assert_float_eq(
            compare_lines(&identical_left, &partial),
            -0.999_999_999_999_998_9,
        );
    }

    #[test]
    fn ratio_line_similarity_matches_cpp_hundred_percent_case() {
        let ratio_line_1 = ratio_line(&[(0.05, 0.45), (0.55, 0.95)]);
        let ratio_line_2 = ratio_line(&[(0.05, 0.45), (0.55, 0.95)]);

        assert_float_eq(compare_lines(&ratio_line_1, &ratio_line_2), 1.0);
    }

    #[test]
    fn ratio_line_similarity_matches_cpp_ninety_percent_case() {
        let ratio_line_1 = ratio_line(&[(0.05, 0.45), (0.6, 1.0)]);
        let ratio_line_2 = ratio_line(&[(0.05, 0.45), (0.55, 0.95)]);

        assert_float_eq(
            compare_lines(&ratio_line_1, &ratio_line_2),
            0.866_666_666_666_666_7,
        );
    }

    #[test]
    fn ratio_line_similarity_matches_cpp_eighty_percent_case() {
        let ratio_line_1 = ratio_line(&[(0.0, 0.4), (0.6, 1.0)]);
        let ratio_line_2 = ratio_line(&[(0.05, 0.45), (0.55, 0.95)]);

        assert_float_eq(
            compare_lines(&ratio_line_1, &ratio_line_2),
            0.714_285_714_285_714_3,
        );
    }

    #[test]
    fn trace_compare_with_rotates_ratio_lines_to_find_best_alignment() {
        let mut trace1 = Trace::new(
            vec![
                ratio_line(&[(0.1, 0.2)]),
                ratio_line(&[(0.3, 0.4)]),
                ratio_line(&[(0.5, 0.6)]),
            ],
            0.0,
            0.0,
        );
        let mut trace2 = Trace::new(
            vec![
                ratio_line(&[(0.3, 0.4)]),
                ratio_line(&[(0.5, 0.6)]),
                ratio_line(&[(0.1, 0.2)]),
            ],
            0.0,
            0.0,
        );

        assert_float_eq(
            trace1.compare_with(
                crate::traces::ComparisonParams::new(0.99, true),
                &mut trace2,
            ),
            0.0,
        );
    }

    #[test]
    fn trace_similarity_adjustment_controls_scores_and_rotation_early_exit() {
        use crate::traces::ComparisonParams;

        let a = || ratio_line(&[(0.1, 0.2)]);
        let b = || ratio_line(&[(0.6, 0.7)]);
        let mut left = Trace::new(vec![a(), a(), b()], 1.0, 1.0);
        let mut right = Trace::new(vec![a(), b(), a()], 0.5, 1.0);

        assert_float_eq(
            left.compare_with(ComparisonParams::new(0.3, false), &mut right),
            1.0 / 3.0,
        );
        assert_float_eq(
            left.compare_with(ComparisonParams::new(0.3, true), &mut right),
            0.5,
        );
        assert_float_eq(
            left.compare_with(ComparisonParams::new(0.75, false), &mut right),
            1.0,
        );
        assert_float_eq(
            left.compare_with(ComparisonParams::new(0.75, true), &mut right),
            0.5,
        );

        let mut zero_mass = Trace::new(vec![a()], 0.0, 0.0);
        assert_float_eq(
            zero_mass.compare_with(ComparisonParams::new(1.0, false), &mut zero_mass.clone()),
            1.0,
        );
    }

    #[test]
    fn combine_close_slices_merges_adjacent_entries_and_splits_at_none() {
        let slices = vec![
            Some(polar_slice(0.1, 0.2)),
            Some(polar_slice(0.24, 0.3)),
            None,
            Some(polar_slice(0.6, 0.7)),
        ];

        let combined = combine_close_slices(&slices);

        assert_eq!(combined.len(), 2);
        assert_float_eq(combined[0].get_start().get_radius(), 0.1);
        assert_float_eq(combined[0].get_end().get_radius(), 0.3);
        assert_float_eq(combined[1].get_start().get_radius(), 0.6);
        assert_float_eq(combined[1].get_end().get_radius(), 0.7);
    }

    #[test]
    fn calculate_center_of_mass_weights_mosaics_by_area() {
        let mosaics = weighted_center_mosaics();

        let center = calculate_center_of_mass(&mosaics);

        assert_float_eq(center.get_x(), 3.75);
        assert_float_eq(center.get_y(), 1.5);
    }

    #[test]
    fn deduce_longest_radius_returns_farthest_distance_from_center() {
        let mosaics = weighted_center_mosaics();
        let center = calculate_center_of_mass(&mosaics);

        let radius = deduce_longest_radius(&mosaics, &center);

        assert_float_eq(radius, 4.038_873_605_350_878);
    }

    #[test]
    fn calculate_total_surrounding_circle_area_uses_farthest_point_from_weighted_center() {
        let mosaics = weighted_center_mosaics();

        let area = calculate_total_surrounding_circle_area(&mosaics);

        assert_float_eq(
            area,
            std::f64::consts::PI * 4.038_873_605_350_878 * 4.038_873_605_350_878,
        );
    }

    #[test]
    fn deduce_slices_from_mosaic_produces_ordered_finite_slices() {
        let mosaic = square_mosaic();
        let coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            mosaic.get_center_of_mass().get_local_point(),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));

        let slices = deduce_slices_from_mosaic(
            std::slice::from_ref(&mosaic),
            &CoordinatedRegionedAngle2D::new(
                coordinate_system,
                RegionedAngle2D::new(45.0, 0.0, 360.0),
            ),
            mosaic.get_bounding_circle().get_radius(),
        );

        for slice in slices {
            assert!(slice.get_start().get_radius().is_finite());
            assert!(slice.get_end().get_radius() >= slice.get_start().get_radius());
            assert!(slice.get_end().get_radius().is_finite());
        }
    }

    #[test]
    fn trace_from_slice_matrix_square_matches_probe_slice_counts_and_radii() {
        let mut trace = trace_from_slice_matrices(
            vec![rectangle_slice_matrix(
                50,
                50,
                Vec2D::new(15.0, 15.0),
                Vec2D::new(35.0, 35.0),
            )],
            TraceParams::new(36),
        );

        let expected = [
            Some((0.0, 0.781_539_07)),
            Some((0.0, 0.793_595_57)),
            Some((0.0, 0.831_696_51)),
            Some((0.0, 0.902_443_59)),
            Some((0.0, 1.020_226_80)),
            Some((0.0, 1.020_226_80)),
            Some((0.0, 0.902_443_59)),
            Some((0.0, 0.831_696_51)),
            Some((0.0, 0.793_595_57)),
            Some((0.0, 0.781_539_07)),
            Some((0.0, 0.793_595_57)),
            Some((0.0, 0.831_696_51)),
            Some((0.0, 0.902_443_59)),
            Some((0.0, 1.020_226_80)),
            Some((0.0, 1.020_226_80)),
            Some((0.0, 0.902_443_59)),
            Some((0.0, 0.831_696_51)),
            Some((0.0, 0.793_595_57)),
            Some((0.0, 0.781_539_07)),
            Some((0.0, 0.793_595_57)),
            Some((0.0, 0.831_696_51)),
            Some((0.0, 0.902_443_59)),
            Some((0.0, 1.020_226_80)),
            Some((0.0, 0.923_062_35)),
            Some((0.0, 0.816_496_58)),
            Some((0.0, 0.752_487_32)),
            Some((0.0, 0.718_015_04)),
            Some((0.0, std::f64::consts::FRAC_1_SQRT_2)),
            Some((0.0, 0.718_015_04)),
            Some((0.0, 0.752_487_32)),
            Some((0.0, 0.816_496_58)),
            Some((0.0, 0.923_062_35)),
            Some((0.0, 1.020_226_80)),
            Some((0.0, 0.902_443_59)),
            Some((0.0, 0.831_696_51)),
            Some((0.0, 0.793_595_57)),
        ];

        assert_trace_matches_expected_lines(&mut trace, &expected);
    }

    #[test]
    fn trace_from_slice_matrix_circle_matches_probe_slice_counts_and_radii() {
        let mut trace = trace_from_slice_matrices(
            vec![circle_slice_matrix(50, 50, Vec2D::new(25.0, 25.0), 25.0)],
            TraceParams::new(36),
        );

        let expected = [
            Some((0.0, 0.999_795_95)),
            Some((0.0, 1.015_219_42)),
            Some((0.0, 1.021_423_92)),
            Some((0.0, 1.015_999_82)),
            Some((0.0, 1.044_245_92)),
            Some((0.0, 1.044_245_92)),
            Some((0.0, 1.015_999_82)),
            Some((0.0, 1.021_423_92)),
            Some((0.0, 1.015_219_42)),
            Some((0.0, 0.999_795_95)),
            Some((0.0, 1.015_219_42)),
            Some((0.0, 1.021_423_92)),
            Some((0.0, 1.015_999_82)),
            Some((0.0, 1.044_245_92)),
            Some((0.0, 1.042_914_14)),
            Some((0.0, 1.014_821_79)),
            Some((0.0, 1.020_338_25)),
            Some((0.0, 1.014_183_48)),
            Some((0.0, 0.998_775_75)),
            Some((0.0, 1.014_183_48)),
            Some((0.0, 1.020_338_25)),
            Some((0.0, 1.014_821_79)),
            Some((0.0, 0.990_735_14)),
            Some((0.0, 0.990_735_14)),
            Some((0.0, 0.968_666_76)),
            Some((0.0, 0.977_801_53)),
            Some((0.0, 0.973_595_42)),
            Some((0.0, 0.998_775_75)),
            Some((0.0, 0.973_595_42)),
            Some((0.0, 0.977_801_53)),
            Some((0.0, 0.960_334_62)),
            Some((0.0, 0.990_735_14)),
            Some((0.0, 0.992_066_92)),
            Some((0.0, 1.015_999_82)),
            Some((0.0, 1.021_423_92)),
            Some((0.0, 1.015_219_42)),
        ];

        assert_trace_matches_expected_lines(&mut trace, &expected);
    }

    #[test]
    fn trace_from_slice_matrix_rectangle_matches_probe_slice_counts_and_radii() {
        let mut trace = trace_from_slice_matrices(
            vec![rectangle_slice_matrix(
                50,
                50,
                Vec2D::new(15.0, 15.0),
                Vec2D::new(25.0, 35.0),
            )],
            TraceParams::new(36),
        );

        let expected = [
            Some((0.0, 0.523_216_64)),
            Some((0.0, 0.531_288_10)),
            Some((0.0, 0.556_795_52)),
            Some((0.0, 0.604_158_54)),
            Some((0.0, 0.665_984_13)),
            Some((0.0, 0.807_194_61)),
            Some((0.0, 1.043_546_57)),
            Some((0.0, 1.062_973_27)),
            Some((0.0, 1.014_277_29)),
            Some((0.0, 0.998_868_14)),
            Some((0.0, 1.014_277_29)),
            Some((0.0, 1.062_973_27)),
            Some((0.0, 1.043_546_57)),
            Some((0.0, 0.807_194_61)),
            Some((0.0, 0.665_984_13)),
            Some((0.0, 0.604_158_54)),
            Some((0.0, 0.556_795_52)),
            Some((0.0, 0.531_288_10)),
            Some((0.0, 0.523_216_64)),
            Some((0.0, 0.531_288_10)),
            Some((0.0, 0.556_795_52)),
            Some((0.0, 0.604_158_54)),
            Some((0.0, 0.665_984_13)),
            Some((0.0, 0.807_194_61)),
            Some((0.0, 1.043_546_57)),
            Some((0.0, 0.961_737_72)),
            Some((0.0, 0.917_679_45)),
            Some((0.0, 0.903_737_84)),
            Some((0.0, 0.917_679_45)),
            Some((0.0, 0.961_737_72)),
            Some((0.0, 1.043_546_57)),
            Some((0.0, 0.807_194_61)),
            Some((0.0, 0.665_984_13)),
            Some((0.0, 0.604_158_54)),
            Some((0.0, 0.556_795_52)),
            Some((0.0, 0.531_288_10)),
        ];

        assert_trace_matches_expected_lines(&mut trace, &expected);
    }

    #[test]
    fn trace_from_slice_matrix_pair_matches_probe_slice_counts_and_radii() {
        let mut trace = trace_from_slice_matrices(
            vec![
                rectangle_slice_matrix(80, 50, Vec2D::new(10.0, 10.0), Vec2D::new(30.0, 30.0)),
                rectangle_slice_matrix(80, 50, Vec2D::new(50.0, 10.0), Vec2D::new(70.0, 30.0)),
            ],
            TraceParams::new(24),
        );

        let expected = [
            Some((0.306_531_37, 0.984_127_02)),
            Some((0.317_344_62, 1.018_843_26)),
            Some((0.354_931_06, 0.677_595_65)),
            Some((0.433_500_82, 0.479_132_48)),
            None,
            None,
            None,
            None,
            None,
            Some((0.433_500_82, 0.479_132_48)),
            Some((0.354_931_06, 0.677_595_65)),
            Some((0.317_344_62, 1.018_843_26)),
            Some((0.306_531_37, 0.984_127_02)),
            Some((0.317_344_62, 1.018_843_26)),
            Some((0.354_931_06, 0.613_062_73)),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            Some((0.354_931_06, 0.613_062_73)),
            Some((0.317_344_62, 1.018_843_26)),
        ];

        assert_trace_matches_expected_lines(&mut trace, &expected);
    }

    #[test]
    fn trace_new_from_mosaic_builds_requested_number_of_ratio_lines() {
        let mut trace = Trace::new_from_mosaic(&square_mosaic(), TraceParams::new(18));
        assert!(!trace.ratio_lines_populated());
        let self_similarity = trace.compare_with(
            crate::traces::ComparisonParams::new(0.0, true),
            &mut trace.clone(),
        );
        assert!(trace.ratio_lines_populated());

        assert_eq!(trace.ratio_lines().len(), 18);
        assert!(
            trace
                .ratio_lines()
                .iter()
                .any(|line| !line.slices.is_empty())
        );
        assert!((self_similarity - 17.0 / 18.0).abs() <= EPSILON);
    }

    #[test]
    fn trace_compare_with_returns_best_score_when_target_similarity_is_unreachable() {
        let mut trace = Trace::new_from_mosaic(&square_mosaic(), TraceParams::new(18));
        let self_similarity = trace.compare_with(
            crate::traces::ComparisonParams::new(0.0, true),
            &mut trace.clone(),
        );
        let unreachable_similarity = trace.compare_with(
            crate::traces::ComparisonParams::new(self_similarity + EPSILON, true),
            &mut trace.clone(),
        );

        assert_float_eq(unreachable_similarity, self_similarity);
    }

    #[test]
    fn trace_new_from_mosaics_combines_multiple_mosaics_and_self_matches() {
        let combined_mosaics = vec![square_mosaic(), translated_square_mosaic()];
        let mut combined = Trace::new_from_mosaics(&combined_mosaics, TraceParams::new(18));
        let same_family_mosaics = vec![translated_square_mosaic(), square_mosaic()];
        let mut same_family = Trace::new_from_mosaics(&same_family_mosaics, TraceParams::new(18));
        let similarity = combined.compare_with(
            crate::traces::ComparisonParams::new(0.0, true),
            &mut same_family,
        );
        let unreachable_similarity = combined.compare_with(
            crate::traces::ComparisonParams::new(similarity + EPSILON, true),
            &mut same_family,
        );

        assert_eq!(combined.ratio_lines().len(), 18);
        assert!(similarity >= 1.0);
        assert_float_eq(unreachable_similarity, 1.0);
    }
}
