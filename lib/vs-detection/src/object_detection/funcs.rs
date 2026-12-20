#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::bucketed_mosaics::BucketedMosaics;
use crate::mosaics::AnonymizedMosaic;
use crate::mosaics::ColoredRectangle;
use crate::mosaics::Results;
use crate::slices::Color;
use crate::slices::{Rectangle, WrappedRelativeRectangle};
use crate::traces::{ComparisonParams, Trace};
use num_traits::ToPrimitive;
use vs_math2d::math::Vec2D;

use super::{ObjectDetectionParams, ReferenceObject};

#[cfg(test)]
pub(super) fn i32_from_f64(value: f64) -> i32 {
    value
        .round()
        .to_i32()
        .expect("fixture coordinate should fit within i32")
}

#[must_use]
pub fn detect_objects(
    reference_object: &ReferenceObject,
    bucketed_mosaics: &BucketedMosaics,
    object_detection_params: ObjectDetectionParams,
    surrounding_rectangle: Rectangle,
    results: Results,
) -> Vec<ColoredRectangle> {
    let comparison_params = ComparisonParams::new(
        object_detection_params.target_similarity,
        object_detection_params.do_adjust_similarity,
    );
    let comparison_mosaics = reference_object.get_mosaics_for_comparison();
    if comparison_mosaics.is_empty() {
        return Vec::new();
    }
    let traced_biggest_mosaic = comparison_mosaics[0].clone();
    let reference_area = traced_biggest_mosaic
        .get_relative_mosaic()
        .get_mosaic()
        .get_bounding_box()
        .to_global_rectangle()
        .get_area();
    let biggest_trace = traced_biggest_mosaic.get_trace();
    let biggest_candidates = bucketed_mosaics.get_all_similar_mosaics(&traced_biggest_mosaic);
    let mut candidates = biggest_candidates
        .into_iter()
        .filter(|candidate| {
            let candidate_area = candidate
                .get_relative_mosaic()
                .get_mosaic()
                .get_bounding_box()
                .to_global_rectangle()
                .get_area();
            if candidate_area < reference_area * 0.25 || candidate_area > reference_area * 4.0 {
                return false;
            }
            let candidate_trace = candidate.get_trace();
            let similarity = candidate_trace.compare_with(comparison_params, biggest_trace);
            if comparison_mosaics.len() == 1 {
                similarity >= object_detection_params.target_similarity
            } else {
                similarity > 0.0
            }
        })
        .map(|candidate| ReferenceObject::new("dummy_id".to_string(), vec![candidate]))
        .collect::<Vec<_>>();
    for i in 1..comparison_mosaics.len() {
        if candidates.is_empty() {
            break;
        }
        let current_reference_object =
            ReferenceObject::new("dummy_id".to_string(), comparison_mosaics[..=i].to_vec());
        let relative_rectangle = current_reference_object.get_relative_rectangle_to_smallest();
        let inverted_relative_rectangle = relative_rectangle.invert();
        let mut new_candidate_reference_objects = Vec::new();
        let traced_current_mosaic = current_reference_object.get_mosaics(i + 1)[i].clone();
        let mut current_reference_object_trace = {
            let current_reference_mosaics: Vec<_> = current_reference_object
                .get_mosaics(usize::MAX)
                .into_iter()
                .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
                .collect();
            Trace::new_from_mosaics(
                &current_reference_mosaics,
                object_detection_params.trace_params,
            )
        };
        let mut current_reference_object_self_trace = {
            let current_reference_mosaics: Vec<_> = current_reference_object
                .get_mosaics(usize::MAX)
                .into_iter()
                .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
                .collect();
            Trace::new_from_mosaics(
                &current_reference_mosaics,
                object_detection_params.trace_params,
            )
        };
        let reference_object_self_similarity = current_reference_object_trace
            .compare_with(comparison_params, &mut current_reference_object_self_trace);
        let progress = (i + 1)
            .to_f64()
            .expect("comparison mosaic index should fit within f64")
            / comparison_mosaics
                .len()
                .to_f64()
                .expect("comparison mosaic count should fit within f64");
        for candidate in candidates {
            let absolute_rectangle = combine_boxes(
                candidate
                    .get_mosaics(usize::MAX)
                    .iter()
                    .map(|mosaic| {
                        Rectangle::new_from_math_rectangle(
                            &mosaic
                                .get_relative_mosaic()
                                .get_mosaic()
                                .get_bounding_box()
                                .to_global_rectangle(),
                        )
                    })
                    .collect(),
            );
            let suspected_region = relative_rectangle.multiply_with_rectangle(absolute_rectangle);
            let inverted_suspected_region =
                inverted_relative_rectangle.multiply_with_rectangle(absolute_rectangle);
            let combined_regions = combine_boxes(vec![
                suspected_region,
                absolute_rectangle,
                inverted_suspected_region,
            ]);
            let relative_combined_region = WrappedRelativeRectangle::new_from_rectangles(
                combined_regions,
                surrounding_rectangle,
            );
            let next_mosaic_candidates = bucketed_mosaics.get_similar_mosaics_from_rectangle(
                &traced_current_mosaic,
                &relative_combined_region,
            );

            for real_candidate in next_mosaic_candidates {
                let mut candidate_mosaics = candidate.get_mosaics(i + 1);
                candidate_mosaics.push(real_candidate);
                let current_candidate_reference_object =
                    ReferenceObject::new("dummy_id".to_string(), candidate_mosaics);
                let current_candidate_mosaics: Vec<_> = current_candidate_reference_object
                    .get_mosaics(usize::MAX)
                    .into_iter()
                    .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
                    .collect();
                let mut current_candidate_reference_object_trace = Trace::new_from_mosaics(
                    &current_candidate_mosaics,
                    object_detection_params.trace_params,
                );
                let similarity = current_candidate_reference_object_trace
                    .compare_with(comparison_params, &mut current_reference_object_trace);
                if reference_object_self_similarity > 0.0
                    && similarity
                        >= object_detection_params.target_similarity
                            * reference_object_self_similarity
                            * progress
                {
                    new_candidate_reference_objects.push(current_candidate_reference_object);
                }
            }
        }
        candidates = new_candidate_reference_objects;
    }
    let mut detected = candidates
        .into_iter()
        .map(|candidate| {
            let bounding_box = combine_boxes(
                candidate
                    .get_mosaics(usize::MAX)
                    .iter()
                    .map(|mosaic| {
                        Rectangle::new_from_math_rectangle(&match results {
                            Results::Absolute => mosaic
                                .get_relative_mosaic()
                                .get_mosaic()
                                .get_bounding_box()
                                .to_global_rectangle(),
                            Results::Relative => mosaic
                                .get_relative_mosaic()
                                .get_bounding_box()
                                .to_global_rectangle(),
                        })
                    })
                    .collect(),
            );
            ColoredRectangle::new(
                bounding_box,
                Color::Green,
                candidate
                    .get_mosaics(usize::MAX)
                    .into_iter()
                    .map(|mosaic| {
                        AnonymizedMosaic::new(
                            results,
                            mosaic.get_relative_mosaic().get_mosaic(),
                            Some(mosaic.get_relative_mosaic()),
                        )
                    })
                    .collect(),
            )
        })
        .collect::<Vec<_>>();
    detected.sort_by(|first, second| {
        second
            .get_rectangle()
            .get_area()
            .total_cmp(&first.get_rectangle().get_area())
    });
    let mut deduplicated = Vec::<ColoredRectangle>::new();
    for candidate in detected {
        let candidate_box = candidate.get_rectangle();
        if deduplicated.iter().any(|existing| {
            let existing_box = existing.get_rectangle();
            let left = candidate_box
                .get_top_left()
                .x
                .max(existing_box.get_top_left().x);
            let top = candidate_box
                .get_top_left()
                .y
                .max(existing_box.get_top_left().y);
            let right = candidate_box
                .get_bottom_right()
                .x
                .min(existing_box.get_bottom_right().x);
            let bottom = candidate_box
                .get_bottom_right()
                .y
                .min(existing_box.get_bottom_right().y);
            let intersection_area = (right - left).max(0.0) * (bottom - top).max(0.0);
            let union_area = candidate_box.get_area() + existing_box.get_area() - intersection_area;
            union_area > 0.0 && intersection_area / union_area >= 0.9
        }) {
            continue;
        }
        deduplicated.push(candidate);
    }
    deduplicated
}

pub(super) fn combine_boxes(boxes: Vec<Rectangle>) -> Rectangle {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for bounding_box in boxes {
        min_x = min_x.min(bounding_box.get_top_left().x);
        min_y = min_y.min(bounding_box.get_top_left().y);
        max_x = max_x.max(bounding_box.get_bottom_right().x);
        max_y = max_y.max(bounding_box.get_bottom_right().y);
    }
    Rectangle::new(Vec2D::new(min_x, min_y), Vec2D::new(max_x, max_y))
}
