#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::{Rectangle, WrappedRelativeRectangle};
use crate::traced_mosaics::TracedRelativeMosaic;
use std::collections::BTreeMap;

use super::i64_from_f64;

#[derive(Clone)]
pub struct BucketedMosaicsPerSection {
    region: WrappedRelativeRectangle,
    bucket: BTreeMap<i64, Vec<TracedRelativeMosaic>>,
    delta: f64,
}

impl BucketedMosaicsPerSection {
    #[must_use]
    pub fn region(&self) -> &WrappedRelativeRectangle {
        &self.region
    }

    #[must_use]
    pub fn get_all_mosaics(&self) -> Vec<TracedRelativeMosaic> {
        self.bucket.values().flat_map(Clone::clone).collect()
    }

    #[must_use]
    pub fn get_overlapping_mosaics(&self, rectangle: &Rectangle) -> Vec<TracedRelativeMosaic> {
        let mut overlapping_mosaics = Vec::new();
        for mosaics in self.bucket.values() {
            for mosaic in mosaics {
                let bounding_box = Rectangle::new_from_math_rectangle(
                    &mosaic
                        .get_relative_mosaic()
                        .get_bounding_box()
                        .to_global_rectangle(),
                );
                if bounding_box.overlaps(rectangle) {
                    overlapping_mosaics.push(mosaic.clone());
                }
            }
        }
        overlapping_mosaics
    }
}

impl BucketedMosaicsPerSection {
    #[must_use]
    pub fn new(region: WrappedRelativeRectangle, delta: f64) -> Self {
        BucketedMosaicsPerSection {
            region,
            bucket: BTreeMap::new(),
            delta,
        }
    }

    pub fn add_mosaic(&mut self, traced_mosaic: TracedRelativeMosaic) {
        let bounding_box = Rectangle::new_from_math_rectangle(
            &traced_mosaic
                .get_relative_mosaic()
                .get_bounding_box()
                .to_global_rectangle(),
        );
        if self.region.overlaps(&bounding_box) {
            self.bucket
                .entry(self.get_bucket_key(&traced_mosaic))
                .or_default()
                .push(traced_mosaic);
        }
    }

    fn get_bucket_key(&self, traced_mosaic: &TracedRelativeMosaic) -> i64 {
        let mosaic = traced_mosaic.get_relative_mosaic().get_mosaic();
        let bounding_circle_area = mosaic.get_bounding_circle().get_area();
        let mosaic_area = mosaic.get_area();
        if bounding_circle_area == 0.0 {
            0
        } else {
            i64_from_f64(((mosaic_area / bounding_circle_area) / self.delta).floor())
        }
    }

    #[must_use]
    pub fn get_potentially_similar_mosaics(
        &self,
        mosaic: &TracedRelativeMosaic,
    ) -> Vec<TracedRelativeMosaic> {
        let bucket_key = self.get_bucket_key(mosaic);
        let mut similar_mosaics = Vec::new();
        for key in bucket_key - 1..=bucket_key + 1 {
            if let Some(mosaics) = self.bucket.get(&key) {
                similar_mosaics.extend(mosaics.clone());
            }
        }
        similar_mosaics
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bucketed_mosaics::TileParams;
    use crate::bucketed_mosaics::*;
    use crate::math::AnonymizedCoordinateSystem;
    use crate::math::CoordinateSystem2D;
    use crate::math::Rectangle2D as MathRectangle;
    use crate::mosaics::WrappedMosaic;
    use crate::mosaics::WrappedRelativeMosaic;
    use crate::slices::{
        AnnotatedSlice, RelativeRectangle, Slice, SliceLine, SliceMatrix, WrappedRgbImage,
    };
    use crate::slices::{Rectangle, WrappedRelativeRectangle};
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

    fn global_region(top_left: Vec2D, bottom_right: Vec2D) -> WrappedRelativeRectangle {
        WrappedRelativeRectangle::new_from_rectangles(
            Rectangle::new(
                Vec2D::new(top_left.x * 100.0, top_left.y * 100.0),
                Vec2D::new(bottom_right.x * 100.0 - 1.0, bottom_right.y * 100.0 - 1.0),
            ),
            Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(99.0, 99.0)),
        )
    }

    fn solid_image() -> WrappedRgbImage {
        WrappedRgbImage::new_with_color(64, 64, [20, 40, 60])
    }

    fn annotated_slice(x1: f64, y: f64, x2: f64, line_number: usize) -> AnnotatedSlice {
        let global_coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));
        AnnotatedSlice::new(
            Slice::new(
                &crate::math::CoordinatedPoint2D::new(
                    global_coordinate_system.clone(),
                    Vec2D::new(x1, y),
                ),
                &crate::math::CoordinatedPoint2D::new(global_coordinate_system, Vec2D::new(x2, y)),
            ),
            line_number,
        )
    }

    fn mosaic_from_lines(lines: &[(usize, &[(f64, f64)])]) -> WrappedMosaic {
        let mut matrix = SliceMatrix::new(solid_image());
        for (line_number, ranges) in lines {
            let slices = ranges
                .iter()
                .map(|(start, end)| {
                    annotated_slice(*start, f64_from_usize(*line_number), *end, *line_number)
                })
                .collect();
            matrix.add(SliceLine::new(*line_number, slices));
        }
        WrappedMosaic::new(matrix)
    }

    fn relative_mosaic(lines: &[(usize, &[(f64, f64)])]) -> TracedRelativeMosaic {
        let relative_mosaic = WrappedRelativeMosaic::new(
            mosaic_from_lines(lines),
            MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 10.0)),
        );
        TracedRelativeMosaic::new(relative_mosaic, TraceParams::new(12))
    }

    fn bounding_box_signature(mosaic: &WrappedRelativeMosaic) -> (Vec2D, Vec2D) {
        let rectangle = mosaic.get_bounding_box().to_global_rectangle();
        (rectangle.get_top_left(), rectangle.get_bottom_right())
    }

    fn assert_signature(
        traced_mosaic: &TracedRelativeMosaic,
        expected_top_left: Vec2D,
        expected_bottom_right: Vec2D,
    ) {
        let (top_left, bottom_right) = bounding_box_signature(&traced_mosaic.get_relative_mosaic());
        assert_float_eq(top_left.x, expected_top_left.x);
        assert_float_eq(top_left.y, expected_top_left.y);
        assert_float_eq(bottom_right.x, expected_bottom_right.x);
        assert_float_eq(bottom_right.y, expected_bottom_right.y);
    }

    #[test]
    fn bucketed_mosaics_per_section_new_initializes_empty_bucket() {
        let region = global_region(Vec2D::new(0.0, 0.0), Vec2D::new(1.0, 1.0));
        let section = BucketedMosaicsPerSection::new(region.clone(), 0.5);

        assert!(section.bucket.is_empty());
        assert_float_eq(section.delta, 0.5);
        assert!(section.region.overlaps(&region.to_rectangle()));
    }

    #[test]
    fn bucket_key_returns_zero_for_zero_radius_and_expected_ratio_for_nonzero_radius() {
        let region = global_region(Vec2D::new(0.0, 0.0), Vec2D::new(1.0, 1.0));
        let section = BucketedMosaicsPerSection::new(region, 0.5);
        let single_point = relative_mosaic(&[(0, &[(0.0, 0.0)])]);
        let vertical_pair = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);
        let three_rows =
            relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)]), (2, &[(0.0, 0.0)])]);

        assert_eq!(section.get_bucket_key(&single_point), 0);
        assert_eq!(section.get_bucket_key(&vertical_pair), 5);
        assert_eq!(section.get_bucket_key(&three_rows), 1);
    }

    #[test]
    fn add_mosaic_only_stores_overlapping_mosaics_in_matching_bucket() {
        let region = global_region(Vec2D::new(0.0, 0.0), Vec2D::new(0.2, 0.2));
        let mut section = BucketedMosaicsPerSection::new(region, 0.5);
        let inside = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);
        let outside = WrappedRelativeMosaic::new(
            mosaic_from_lines(&[(9, &[(9.0, 9.0)]), (10, &[(9.0, 9.0)])]),
            MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 10.0)),
        );
        let traced_outside = TracedRelativeMosaic::new(outside, TraceParams::new(12));

        section.add_mosaic(inside.clone());
        section.add_mosaic(traced_outside);

        assert_eq!(section.bucket.len(), 1);
        assert_eq!(section.bucket.get(&5).unwrap().len(), 1);
        assert_signature(
            &section.bucket.get(&5).unwrap()[0],
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.181_818_181_818_181_82),
        );
    }

    #[test]
    fn get_potentially_similar_mosaics_returns_neighboring_buckets_only() {
        let region = global_region(Vec2D::new(0.0, 0.0), Vec2D::new(1.0, 1.0));
        let mut section = BucketedMosaicsPerSection::new(region, 0.5);
        let bucket_zero = relative_mosaic(&[(0, &[(0.0, 0.0)])]);
        let bucket_one =
            relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)]), (2, &[(0.0, 0.0)])]);
        let bucket_five = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);

        section.add_mosaic(bucket_zero.clone());
        section.add_mosaic(bucket_one.clone());
        section.add_mosaic(bucket_five.clone());

        let similar_to_bucket_one = section.get_potentially_similar_mosaics(&bucket_one);
        let similar_to_bucket_five = section.get_potentially_similar_mosaics(&bucket_five);

        assert_eq!(similar_to_bucket_one.len(), 2);
        assert_signature(
            &similar_to_bucket_one[0],
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.090_909_090_909_090_91),
        );
        assert_signature(
            &similar_to_bucket_one[1],
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.272_727_272_727_272_7),
        );
        assert_eq!(similar_to_bucket_five.len(), 1);
        assert_signature(
            &similar_to_bucket_five[0],
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.181_818_181_818_181_82),
        );
    }

    #[test]
    fn bucket_key_does_not_depend_on_the_reference_viewport_aspect_ratio() {
        let mosaic = mosaic_from_lines(&[
            (20, &[(10.0, 30.0)]),
            (21, &[(10.0, 30.0)]),
            (22, &[(10.0, 30.0)]),
        ]);
        let reference = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(
                mosaic.clone(),
                MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(40.0, 40.0)),
            ),
            TraceParams::new(12),
        );
        let candidate = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(
                mosaic,
                MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(400.0, 40.0)),
            ),
            TraceParams::new(12),
        );
        let region = global_region(Vec2D::new(0.0, 0.0), Vec2D::new(1.0, 1.0));
        let mut section = BucketedMosaicsPerSection::new(region, 0.25);
        section.add_mosaic(candidate);

        assert_eq!(
            section.get_potentially_similar_mosaics(&reference).len(),
            1,
            "identical mosaic geometry should remain a bucket candidate across viewport shapes"
        );
    }

    #[test]
    fn bucketed_mosaics_new_creates_one_section_per_region() {
        let bucketed = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);

        assert_eq!(bucketed.sections().len(), 4);
    }

    #[test]
    fn bucketed_mosaics_new_covers_full_image_when_tiles_do_not_evenly_divide_unit_square() {
        let bucketed = BucketedMosaics::new(TileParams::new(0.15, 0.35), 0.5);

        assert_eq!(bucketed.sections().len(), 21);
        assert!(bucketed.sections().iter().any(|section| {
            section.region.overlaps(&Rectangle::new(
                Vec2D::new(0.95, 0.95),
                Vec2D::new(1.0, 1.0),
            ))
        }));
    }

    #[test]
    fn add_mosaic_places_one_mosaic_into_each_overlapping_section() {
        let mosaic = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);
        let mut bucketed = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);

        bucketed.add_mosaic(&mosaic);

        assert_eq!(bucketed.sections()[0].bucket.get(&5).unwrap().len(), 1);
        assert!(bucketed.sections()[1].bucket.is_empty());
        assert!(bucketed.sections()[2].bucket.is_empty());
    }

    #[test]
    fn get_potentially_similar_mosaics_reads_only_overlapping_sections() {
        let query = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);
        let far = relative_mosaic(&[(8, &[(8.0, 8.0)]), (9, &[(8.0, 8.0)])]);
        let mut bucketed = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);

        bucketed.add_mosaic(&query);
        bucketed.add_mosaic(&far);

        let similar = bucketed.get_potentially_similar_mosaics(&query);

        assert_eq!(similar.len(), 1);
        assert_signature(
            &similar[0],
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.181_818_181_818_181_82),
        );
    }

    #[test]
    fn get_all_similar_mosaics_deduplicates_results_across_overlapping_sections() {
        let query = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);
        let mut bucketed = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);

        bucketed.add_mosaic(&query);

        let similar = bucketed.get_all_similar_mosaics(&query);

        assert_eq!(similar.len(), 1);
        assert_signature(
            &similar[0],
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.181_818_181_818_181_82),
        );
    }

    #[test]
    fn similar_mosaics_with_the_same_center_keep_distinct_identities() {
        let first = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(
                mosaic_from_lines(&[(5, &[(2.0, 4.0), (6.0, 8.0)])]),
                MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 10.0)),
            ),
            TraceParams::new(12),
        );
        let second = TracedRelativeMosaic::new(
            WrappedRelativeMosaic::new(
                mosaic_from_lines(&[(4, &[(4.0, 6.0)]), (6, &[(4.0, 6.0)])]),
                MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 10.0)),
            ),
            TraceParams::new(12),
        );
        let mut bucketed = BucketedMosaics::new(TileParams::new(1.0, 1.0), 1.0);
        bucketed.add_mosaic(&first);
        bucketed.add_mosaic(&second);

        assert_eq!(
            bucketed.get_all_similar_mosaics(&first).len(),
            2,
            "different mosaics at the same center of mass must not overwrite each other"
        );
    }

    #[test]
    fn get_similar_mosaics_from_rectangle_filters_sections_by_requested_region() {
        let query = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);
        let far = relative_mosaic(&[(8, &[(8.0, 8.0)]), (9, &[(8.0, 8.0)])]);
        let mut bucketed = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);

        bucketed.add_mosaic(&query);
        bucketed.add_mosaic(&far);

        let near_only = bucketed.get_similar_mosaics_from_rectangle(
            &query,
            &global_region(Vec2D::new(0.0, 0.0), Vec2D::new(0.2, 0.2)),
        );
        let far_only = bucketed.get_similar_mosaics_from_rectangle(
            &query,
            &global_region(Vec2D::new(0.7, 0.7), Vec2D::new(1.0, 1.0)),
        );

        assert_eq!(near_only.len(), 1);
        assert_eq!(far_only.len(), 1);
        assert_signature(
            &near_only[0],
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.181_818_181_818_181_82),
        );
        assert_signature(
            &far_only[0],
            Vec2D::new(0.727_272_727_272_727_3, 0.727_272_727_272_727_3),
            Vec2D::new(0.818_181_818_181_818_2, 0.909_090_909_090_909_1),
        );
    }

    #[test]
    fn get_overlapping_sections_returns_only_regions_that_overlap_bounding_box() {
        let bucketed = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);
        let query_box = Rectangle::new(Vec2D::new(0.5, 0.0), Vec2D::new(2.5, 0.15));

        let overlapping_sections = bucketed.get_overlapping_sections(query_box);

        assert_eq!(overlapping_sections.len(), 2);
        assert!(
            overlapping_sections[0]
                .region
                .overlaps(&Rectangle::new(Vec2D::new(0.5, 0.0), Vec2D::new(2.5, 0.15)))
        );
        assert!(
            overlapping_sections[1]
                .region
                .overlaps(&Rectangle::new(Vec2D::new(0.5, 0.0), Vec2D::new(2.5, 0.15)))
        );
    }

    #[test]
    fn bucketed_mosaic_tests_cover_relative_mosaic_assumptions_used_by_bucketing() {
        let mosaic = relative_mosaic(&[(0, &[(0.0, 0.0)]), (1, &[(0.0, 0.0)])]);
        let bounding_circle = mosaic.get_relative_mosaic().get_bounding_circle();

        assert_signature(
            &mosaic,
            Vec2D::new(0.0, 0.0),
            Vec2D::new(0.090_909_090_909_090_91, 0.181_818_181_818_181_82),
        );
        assert_float_eq(mosaic.get_relative_mosaic().get_area(), 0.02);
        assert_float_eq(bounding_circle.get_center().get_x(), 0.0);
        assert_float_eq(bounding_circle.get_center().get_y(), 0.05);
        assert_float_eq(bounding_circle.get_radius(), 0.05);
        assert_float_eq(bounding_circle.get_area(), 0.007_853_981_633_974_483);
        assert_float_eq(
            mosaic
                .get_relative_mosaic()
                .get_absolute_rectangle()
                .get_area(),
            100.0,
        );
        assert_float_eq(mosaic.get_relative_mosaic().get_mosaic().get_area(), 2.0);
    }

    #[test]
    fn constructing_regions_through_relative_rectangles_preserves_requested_bounds() {
        let region = global_region(Vec2D::new(0.25, 0.5), Vec2D::new(0.75, 0.9));
        let direct = WrappedRelativeRectangle::new_from_rectangles(
            Rectangle::new(Vec2D::new(25.0, 50.0), Vec2D::new(74.0, 89.0)),
            Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(99.0, 99.0)),
        );
        let manual = WrappedRelativeRectangle::new(RelativeRectangle::new_from_rectangles(
            Rectangle::new(Vec2D::new(25.0, 50.0), Vec2D::new(74.0, 89.0)),
            Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(99.0, 99.0)),
        ));

        assert_float_eq(region.to_rectangle().get_top_left().x, 0.25);
        assert_float_eq(region.to_rectangle().get_bottom_right().y, 0.9);
        assert_float_eq(direct.to_rectangle().get_top_left().x, 0.25);
        assert_float_eq(manual.to_rectangle().get_bottom_right().x, 0.75);
    }
}
