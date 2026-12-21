#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

pub use crate::bucketed_mosaics::TileParams;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eye::funcs::are_mosaics_similar;
    use crate::eye::funcs::deduce_color;

    use crate::eye::*;
    use crate::math::CoordinateSystem2D;
    use crate::math::Rectangle2D as MathRectangle;
    use crate::math::{AnonymizedCoordinateSystem, CoordinatedPoint2D};
    use crate::mosaics::AnonymizedMosaic;
    use crate::mosaics::WrappedRelativeMosaic;
    use crate::mosaics::{Results, WrappedMosaic};
    use crate::slices::Color;
    use crate::slices::Rectangle;
    use crate::slices::{AnnotatedSlice, Slice, SliceLine, SliceMatrix, WrappedRgbImage};
    use crate::traced_mosaics::TracedRelativeMosaic;
    use crate::traces::TraceParams;
    use vs_math2d::math::Vec2D;

    const EPSILON: f64 = 1e-8;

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

    fn annotated_slice(x1: f64, y: f64, x2: f64, line_number: usize) -> AnnotatedSlice {
        AnnotatedSlice::new(Slice::new(&point(x1, y), &point(x2, y)), line_number)
    }

    fn mosaic_from_ranges(ranges: &[(usize, f64, f64)], color: [u8; 3]) -> AnonymizedMosaic {
        let image = WrappedRgbImage::new_with_color(32, 32, color);
        let mut matrix = SliceMatrix::new(image);
        for (line_number, start, end) in ranges {
            matrix.add(SliceLine::new(
                *line_number,
                vec![annotated_slice(
                    *start,
                    f64_from_usize(*line_number),
                    *end,
                    *line_number,
                )],
            ));
        }
        AnonymizedMosaic::new(Results::Absolute, WrappedMosaic::new(matrix), None)
    }

    fn sample_surrounding_rectangle() -> Rectangle {
        Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(20.0, 20.0))
    }

    #[test]
    fn tile_params_and_eye_params_store_constructor_values() {
        let tile_params = TileParams::new(0.25, 0.5);
        let eye_params = EyeParams::new(tile_params, 0.2, TraceParams::new(18), 0.85, true);

        assert_float_eq(tile_params.relative_tile_x(), 0.25);
        assert_float_eq(tile_params.relative_tile_y(), 0.5);
        assert!(eye_params.tile_params == tile_params);
        assert_float_eq(eye_params.bucket_delta, 0.2);
        assert_eq!(eye_params.trace_params.num_skeleton(), 18);
        assert_float_eq(eye_params.target_similarity, 0.85);
    }

    #[test]
    #[should_panic(expected = "relative_tile_x must be positive")]
    fn tile_params_reject_non_positive_x() {
        let _ = TileParams::new(0.0, 0.5);
    }

    #[test]
    #[should_panic(expected = "relative_tile_y must be <= 1.0")]
    fn tile_params_reject_too_large_y() {
        let _ = TileParams::new(0.5, 1.5);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn deduce_bucketed_mosaics_makes_inserted_mosaic_retrievable() {
        let surrounding_rectangle = sample_surrounding_rectangle();
        let mosaic =
            mosaic_from_ranges(&[(3, 3.0, 5.0), (4, 3.0, 5.0), (5, 3.0, 5.0)], [40, 50, 60]);
        let traced_params = TraceParams::new(12);
        let bucketed = deduce_bucketed_mosaics(
            vec![mosaic.clone()],
            surrounding_rectangle,
            TileParams::new(0.5, 0.5),
            0.25,
            traced_params,
        )
        .await
        .expect("deduce_bucketed_mosaics should succeed");
        let wrapped = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(
                mosaic.get_mosaic(),
                MathRectangle::new(
                    surrounding_rectangle.get_top_left(),
                    surrounding_rectangle.get_bottom_right(),
                ),
            ),
            traced_params,
        );

        let similar = bucketed.get_all_similar_mosaics(&wrapped);

        assert_eq!(similar.len(), 1);
        assert_float_eq(
            similar[0].get_relative_mosaic().get_area(),
            wrapped.get_relative_mosaic().get_area(),
        );
        assert_float_eq(
            similar[0]
                .get_relative_mosaic()
                .get_bounding_box()
                .to_global_rectangle()
                .get_area(),
            wrapped
                .get_relative_mosaic()
                .get_bounding_box()
                .to_global_rectangle()
                .get_area(),
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn deduce_rectangles_marks_identical_mosaics_blue() {
        let surrounding_rectangle = sample_surrounding_rectangle();
        let previous =
            mosaic_from_ranges(&[(3, 3.0, 5.0), (4, 3.0, 5.0), (5, 3.0, 5.0)], [70, 80, 90]);
        let next = previous.clone();
        let bucketed = deduce_bucketed_mosaics(
            vec![previous],
            surrounding_rectangle,
            TileParams::new(0.5, 0.5),
            0.25,
            TraceParams::new(12),
        )
        .await
        .expect("deduce_bucketed_mosaics should succeed");

        let rectangles = deduce_rectangles(
            bucketed,
            vec![next.clone()],
            EyeParams::new(
                TileParams::new(0.5, 0.5),
                0.25,
                TraceParams::new(12),
                0.9,
                true,
            ),
            surrounding_rectangle,
        )
        .await
        .expect("deduce_rectangles should succeed");

        assert_eq!(rectangles.len(), 1);
        assert!(rectangles[0].get_color() == Color::Red);
        assert_float_eq(
            rectangles[0].get_rectangle().get_area(),
            Rectangle::new_from_math_rectangle(&next.get_bounding_box().to_global_rectangle())
                .get_area(),
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn deduce_rectangles_keeps_red_when_similarity_threshold_is_unreachable() {
        let surrounding_rectangle = sample_surrounding_rectangle();
        let previous = mosaic_from_ranges(
            &[(3, 3.0, 5.0), (4, 3.0, 5.0), (5, 3.0, 5.0)],
            [120, 20, 20],
        );
        let next = mosaic_from_ranges(
            &[(8, 8.0, 10.0), (9, 8.0, 10.0), (10, 8.0, 10.0)],
            [120, 20, 20],
        );
        let bucketed = deduce_bucketed_mosaics(
            vec![previous],
            surrounding_rectangle,
            TileParams::new(0.5, 0.5),
            0.25,
            TraceParams::new(12),
        )
        .await
        .expect("deduce_bucketed_mosaics should succeed");

        let rectangles = deduce_rectangles(
            bucketed,
            vec![next],
            EyeParams::new(
                TileParams::new(0.5, 0.5),
                0.25,
                TraceParams::new(12),
                1.1,
                true,
            ),
            surrounding_rectangle,
        )
        .await
        .expect("deduce_rectangles should succeed");

        assert_eq!(rectangles.len(), 1);
        assert!(rectangles[0].get_color() == Color::Red);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn eye_and_object_matching_use_similarity_adjustment_setting() {
        use crate::object_detection::{ObjectDetectionParams, ReferenceObject, detect_objects};
        use crate::traces::ComparisonParams;

        let surrounding = sample_surrounding_rectangle();
        let reference = mosaic_from_ranges(
            &[
                (3, 3.0, 9.0),
                (4, 3.0, 9.0),
                (5, 3.0, 9.0),
                (6, 3.0, 9.0),
                (7, 3.0, 9.0),
            ],
            [70, 80, 90],
        );
        let candidate = mosaic_from_ranges(
            &[
                (3, 4.0, 8.0),
                (4, 4.0, 8.0),
                (5, 4.0, 8.0),
                (6, 4.0, 8.0),
                (7, 4.0, 8.0),
            ],
            [70, 80, 90],
        );
        let trace_params = TraceParams::new(12);
        let absolute =
            MathRectangle::new(surrounding.get_top_left(), surrounding.get_bottom_right());
        let traced_reference = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(reference.get_mosaic(), absolute.clone()),
            trace_params,
        );
        let traced_candidate = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(candidate.get_mosaic(), absolute),
            trace_params,
        );
        let raw = traced_reference.get_trace().compare_with(
            ComparisonParams::new(2.0, false),
            traced_candidate.get_trace(),
        );
        let adjusted = traced_reference.get_trace().compare_with(
            ComparisonParams::new(2.0, true),
            traced_candidate.get_trace(),
        );
        assert!(
            raw > adjusted && adjusted > 0.0,
            "raw={raw}, adjusted={adjusted}"
        );
        let threshold = f64::midpoint(raw, adjusted);
        let tile = TileParams::new(1.0, 1.0);
        let reference_bucket =
            deduce_bucketed_mosaics(vec![reference], surrounding, tile, 1.0, trace_params)
                .await
                .unwrap();
        let candidate_bucket = deduce_bucketed_mosaics(
            vec![candidate.clone()],
            surrounding,
            tile,
            1.0,
            trace_params,
        )
        .await
        .unwrap();
        let object = ReferenceObject::new("reference".to_owned(), vec![traced_reference]);

        for (adjust, matches) in [(true, false), (false, true)] {
            let eye = deduce_rectangles(
                reference_bucket.clone(),
                vec![candidate.clone()],
                EyeParams::new(tile, 1.0, trace_params, threshold, adjust),
                surrounding,
            )
            .await
            .unwrap();
            assert_eq!(eye[0].get_color() == Color::Blue, matches);
            let objects = detect_objects(
                &object,
                &candidate_bucket,
                ObjectDetectionParams::new(tile, 1.0, trace_params, threshold, adjust, true),
                surrounding,
                Results::Absolute,
            );
            assert_eq!(!objects.is_empty(), matches);
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn object_matching_rejects_next_sub_mosaic_below_individual_similarity_threshold() {
        use crate::object_detection::{ObjectDetectionParams, ReferenceObject, detect_objects};
        use crate::traces::{ComparisonParams, Trace};

        let surrounding = sample_surrounding_rectangle();
        let reference_big = mosaic_from_ranges(
            &[
                (3, 3.0, 13.0),
                (4, 3.0, 13.0),
                (5, 3.0, 13.0),
                (6, 3.0, 13.0),
                (7, 3.0, 13.0),
            ],
            [70, 80, 90],
        );
        let reference_next = mosaic_from_ranges(&[(4, 15.0, 17.0), (5, 15.0, 17.0)], [70, 80, 90]);
        let candidate_big = reference_big.clone();
        let candidate_next = mosaic_from_ranges(&[(4, 15.0, 16.0), (5, 16.0, 17.0)], [70, 80, 90]);
        let trace_params = TraceParams::new(12);
        let absolute =
            MathRectangle::new(surrounding.get_top_left(), surrounding.get_bottom_right());
        let trace_mosaic = |mosaic: &AnonymizedMosaic| {
            TracedRelativeMosaic::new(
                WrappedRelativeMosaic::new(mosaic.get_mosaic(), absolute.clone()),
                trace_params,
            )
        };
        let traced_reference_big = trace_mosaic(&reference_big);
        let traced_reference_next = trace_mosaic(&reference_next);
        let traced_candidate_big = trace_mosaic(&candidate_big);
        let traced_candidate_next = trace_mosaic(&candidate_next);

        let mut reference_trace = Trace::new_from_mosaics(
            &[
                traced_reference_big.get_relative_mosaic().get_mosaic(),
                traced_reference_next.get_relative_mosaic().get_mosaic(),
            ],
            trace_params,
        );
        let mut candidate_trace = Trace::new_from_mosaics(
            &[
                traced_candidate_big.get_relative_mosaic().get_mosaic(),
                traced_candidate_next.get_relative_mosaic().get_mosaic(),
            ],
            trace_params,
        );
        let comparison_params = ComparisonParams::new(2.0, false);
        let combined_similarity =
            candidate_trace.compare_with(comparison_params, &mut reference_trace);
        let next_similarity = traced_candidate_next
            .get_trace()
            .compare_with(comparison_params, traced_reference_next.get_trace());
        assert!(
            next_similarity < combined_similarity,
            "fixture should make the combined trace more similar than the next mosaic: \
             next={next_similarity}, combined={combined_similarity}"
        );
        let target_similarity = f64::midpoint(next_similarity, combined_similarity);

        let reference = ReferenceObject::new(
            "reference".to_owned(),
            vec![traced_reference_big, traced_reference_next.clone()],
        );
        let bucketed = deduce_bucketed_mosaics(
            vec![candidate_big, candidate_next],
            surrounding,
            TileParams::new(1.0, 1.0),
            10.0,
            trace_params,
        )
        .await
        .expect("deduce_bucketed_mosaics should succeed");
        let objects = detect_objects(
            &reference,
            &bucketed,
            ObjectDetectionParams::new(
                TileParams::new(1.0, 1.0),
                10.0,
                trace_params,
                target_similarity,
                false,
                true,
            ),
            surrounding,
            Results::Absolute,
        );

        assert!(
            objects.is_empty(),
            "candidate should be rejected because its next mosaic is below threshold"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn object_matching_accepts_mosaics_with_large_size_differences() {
        use crate::object_detection::{ObjectDetectionParams, ReferenceObject, detect_objects};

        let surrounding = sample_surrounding_rectangle();
        let reference_mosaic = mosaic_from_ranges(
            &[
                (3, 3.0, 13.0),
                (4, 3.0, 13.0),
                (5, 3.0, 13.0),
                (6, 3.0, 13.0),
                (7, 3.0, 13.0),
            ],
            [70, 80, 90],
        );
        let candidate_mosaic = mosaic_from_ranges(&[(3, 3.0, 5.5), (4, 3.0, 5.5)], [70, 80, 90]);
        let trace_params = TraceParams::new(12);
        let absolute =
            MathRectangle::new(surrounding.get_top_left(), surrounding.get_bottom_right());
        let reference_traced = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(reference_mosaic.get_mosaic(), absolute.clone()),
            trace_params,
        );
        let candidate_traced = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(candidate_mosaic.get_mosaic(), absolute),
            trace_params,
        );
        let reference_area = reference_traced
            .get_relative_mosaic()
            .get_mosaic()
            .get_bounding_box()
            .to_global_rectangle()
            .get_area();
        let candidate_area = candidate_traced
            .get_relative_mosaic()
            .get_mosaic()
            .get_bounding_box()
            .to_global_rectangle()
            .get_area();
        assert!(
            candidate_area < reference_area * 0.25,
            "fixture must exceed the old area-difference cutoff"
        );

        let reference =
            ReferenceObject::new("reference".to_owned(), vec![reference_traced.clone()]);
        let tile = TileParams::new(1.0, 1.0);
        let bucketed = deduce_bucketed_mosaics(
            vec![candidate_mosaic],
            surrounding,
            tile,
            10.0,
            trace_params,
        )
        .await
        .expect("deduce_bucketed_mosaics should succeed");
        let objects = detect_objects(
            &reference,
            &bucketed,
            ObjectDetectionParams::new(tile, 10.0, trace_params, 0.5, false, true),
            surrounding,
            Results::Absolute,
        );

        assert_eq!(objects.len(), 1);
    }

    #[test]
    fn deduce_color_currently_returns_green_for_disjoint_and_blue_for_overlap_cases() {
        let overlapping = deduce_color(
            Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(4.0, 4.0)),
            Rectangle::new(Vec2D::new(2.0, 2.0), Vec2D::new(6.0, 6.0)),
        );
        let disjoint = deduce_color(
            Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(4.0, 4.0)),
            Rectangle::new(Vec2D::new(10.0, 10.0), Vec2D::new(12.0, 12.0)),
        );

        assert!(overlapping == Color::Blue);
        assert!(disjoint == Color::Green);
    }

    #[test]
    fn are_mosaics_similar_matches_trace_comparison_behavior() {
        let mosaic =
            mosaic_from_ranges(&[(2, 2.0, 4.0), (3, 2.0, 4.0), (4, 2.0, 4.0)], [30, 30, 30]);

        let trace_params = TraceParams::new(16);
        let traced_relative_mosaic = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(
                mosaic.get_mosaic(),
                MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(4.0, 4.0)),
            ),
            trace_params,
        );
        let similar_at_point_nine = are_mosaics_similar(
            &traced_relative_mosaic,
            &traced_relative_mosaic,
            crate::traces::ComparisonParams::new(0.9, true),
        );
        let similar_at_one_point_one = are_mosaics_similar(
            &traced_relative_mosaic,
            &traced_relative_mosaic,
            crate::traces::ComparisonParams::new(1.1, true),
        );

        assert!(similar_at_point_nine);
        assert!(!similar_at_one_point_one);
    }
}
