#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

#[derive(Clone, Copy)]
pub struct BasicParamsInput {
    pub do_grayscale: bool,
    pub gradient_threshold: u8,
    pub blur_kernel_size: u32,
    pub num_mosaic_expansions: u32,
    pub include_ascii_art: bool,
    pub include_complete_image_ascii: bool,
    pub min_area: f64,
    pub relative_slice_tile_x: f64,
    pub relative_slice_tile_y: f64,
}

impl Default for BasicParamsInput {
    fn default() -> Self {
        Self {
            do_grayscale: true,
            gradient_threshold: 15,
            blur_kernel_size: 0,
            num_mosaic_expansions: 1,
            include_ascii_art: true,
            include_complete_image_ascii: true,
            min_area: 0.0,
            relative_slice_tile_x: 1.0,
            relative_slice_tile_y: 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mosaics::Results;

    use crate::service::*;

    use crate::slices::BasicParams;
    use crate::slices::Color;
    use crate::slices::Rectangle;
    use crate::slices::WrappedRgbImage;

    use vs_core::math::Vec2D;

    const EPSILON: f64 = 1e-8;

    fn assert_float_eq(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    fn basic_params_input() -> BasicParamsInput {
        BasicParamsInput {
            do_grayscale: false,
            gradient_threshold: 15,
            blur_kernel_size: 0,
            num_mosaic_expansions: 1,
            include_ascii_art: true,
            include_complete_image_ascii: false,
            min_area: 0.0,
            ..Default::default()
        }
    }

    fn tile_params_input() -> TileParamsInput {
        TileParamsInput {
            tile_x: 0.5,
            tile_y: 0.5,
        }
    }

    fn trace_params_input() -> TraceParamsInput {
        TraceParamsInput { num_skeleton: 12 }
    }

    fn eye_params_input() -> EyeParamsInput {
        EyeParamsInput {
            tile_params: tile_params_input(),
            bucket_delta: 0.25,
            trace_params: trace_params_input(),
            target_similarity: 0.9,
            do_adjust_similarity: true,
        }
    }

    fn object_detection_params_input() -> ObjectDetectionParamsInput {
        ObjectDetectionParamsInput {
            tile_params: tile_params_input(),
            bucket_delta: 0.25,
            trace_params: trace_params_input(),
            target_similarity: 0.9,
            do_adjust_similarity: true,
            show_sub_mosaics: true,
        }
    }

    fn solid_image(color: [u8; 3]) -> WrappedRgbImage {
        WrappedRgbImage::new_with_color(4, 4, color)
    }

    fn larger_solid_image(color: [u8; 3]) -> WrappedRgbImage {
        WrappedRgbImage::new_with_color(16, 16, color)
    }

    fn object_ascii_art() -> String {
        [
            "#######", "#######", "#######", "#######", "#######", "#######", "#######",
        ]
        .join("\n")
    }

    fn empty_object_ascii_art() -> String {
        ["##", "##"].join("\n")
    }

    fn object_image_rectangle() -> Rectangle {
        Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(7.0, 7.0))
    }

    fn object_image() -> WrappedRgbImage {
        WrappedRgbImage::new_from_ascii_art(object_ascii_art().as_str())
    }

    #[test]
    fn service_creates_sessions_and_exposes_typed_getters() {
        let mut service = Service::new();

        assert!(matches!(
            service.create_ordinary_session("ordinary", basic_params_input(), Results::Absolute),
            CreateOrdinarySessionResult::Success
        ));
        assert!(matches!(
            service.create_eye_session(
                "eye",
                basic_params_input(),
                eye_params_input(),
                Results::Relative
            ),
            CreateEyeSessionResult::Success
        ));
        assert!(matches!(
            service.create_object_session(
                "object",
                basic_params_input(),
                object_detection_params_input(),
                Results::Absolute,
            ),
            CreateObjectSessionResult::Success
        ));

        assert!(service.get_ordinary_session("ordinary").is_some());
        assert!(service.get_eye_session("eye").is_some());
        assert!(service.get_object_session("object").is_some());
        assert!(matches!(
            service.create_ordinary_session("ordinary", basic_params_input(), Results::Absolute),
            CreateOrdinarySessionResult::SessionAlreadyExists
        ));
        assert!(matches!(
            service.create_eye_session(
                "eye",
                basic_params_input(),
                eye_params_input(),
                Results::Relative
            ),
            CreateEyeSessionResult::SessionAlreadyExists
        ));
        assert!(matches!(
            service.create_object_session(
                "object",
                basic_params_input(),
                object_detection_params_input(),
                Results::Absolute,
            ),
            CreateObjectSessionResult::SessionAlreadyExists
        ));
    }

    #[test]
    fn service_preserves_relative_slice_tile_settings_on_create_and_update() {
        let mut service = Service::new();
        let input = BasicParamsInput {
            relative_slice_tile_x: 0.25,
            relative_slice_tile_y: 0.5,
            ..basic_params_input()
        };

        assert!(matches!(
            service.create_ordinary_session("tiled", input, Results::Absolute),
            CreateOrdinarySessionResult::Success
        ));
        let params = service.get_basic_params("tiled").unwrap();
        assert_eq!(params.relative_slice_tile_x(), 0.25);
        assert_eq!(params.relative_slice_tile_y(), 0.5);

        let updated = BasicParamsInput {
            relative_slice_tile_x: 0.75,
            relative_slice_tile_y: 0.25,
            ..basic_params_input()
        };
        assert!(matches!(
            service.update_basic_params("tiled", updated),
            UpdateBasicParamsResult::Success
        ));
        let params = service.get_basic_params("tiled").unwrap();
        assert_eq!(params.relative_slice_tile_x(), 0.75);
        assert_eq!(params.relative_slice_tile_y(), 0.25);
    }

    #[test]
    fn similarity_adjustment_survives_session_creation_and_individual_updates() {
        let mut service = Service::new();
        let mut eye = eye_params_input();
        let mut object = object_detection_params_input();
        eye.do_adjust_similarity = false;
        object.do_adjust_similarity = false;
        service.create_eye_session("eye", basic_params_input(), eye, Results::Absolute);
        service.create_object_session("object", basic_params_input(), object, Results::Absolute);
        assert!(matches!(
            service.update_target_similarity("eye", 0.8),
            TargetSimilarityUpdateResult::Success
        ));
        assert!(matches!(
            service.update_target_similarity("object", 0.8),
            TargetSimilarityUpdateResult::Success
        ));
        assert!(
            !service
                .get_eye_session("eye")
                .unwrap()
                .eye_params
                .do_adjust_similarity
        );
        assert!(
            !service
                .get_object_session("object")
                .unwrap()
                .object_detection_params
                .do_adjust_similarity
        );
    }

    #[test]
    fn service_updates_supported_sessions_and_rejects_wrong_types() {
        let mut service = Service::new();
        service.create_ordinary_session("ordinary", basic_params_input(), Results::Absolute);
        service.create_eye_session(
            "eye",
            basic_params_input(),
            eye_params_input(),
            Results::Relative,
        );
        service.create_object_session(
            "object",
            basic_params_input(),
            object_detection_params_input(),
            Results::Absolute,
        );

        assert!(matches!(
            service.update_basic_params(
                "ordinary",
                BasicParamsInput {
                    do_grayscale: true,
                    gradient_threshold: 7,
                    blur_kernel_size: 5,
                    num_mosaic_expansions: 3,
                    include_ascii_art: false,
                    include_complete_image_ascii: true,
                    min_area: 4.5,
                    ..Default::default()
                },
            ),
            UpdateBasicParamsResult::Success
        ));
        assert!(service.get_basic_params("ordinary").unwrap().do_grayscale());
        assert_eq!(
            service
                .get_basic_params("ordinary")
                .unwrap()
                .gradient_threshold(),
            7
        );
        assert_eq!(
            service
                .get_basic_params("ordinary")
                .unwrap()
                .num_mosaic_expansions(),
            3
        );
        assert_eq!(
            service
                .get_basic_params("ordinary")
                .unwrap()
                .blur_kernel_size(),
            5
        );
        assert!(
            !service
                .get_basic_params("ordinary")
                .unwrap()
                .include_ascii_art()
        );
        assert!(
            service
                .get_basic_params("ordinary")
                .unwrap()
                .include_complete_image_ascii()
        );
        assert_eq!(
            service.get_basic_params("ordinary").unwrap().min_area(),
            4.5
        );
        for session_id in ["eye", "object"] {
            assert!(matches!(
                service.update_basic_params(
                    session_id,
                    BasicParamsInput {
                        do_grayscale: true,
                        gradient_threshold: 7,
                        blur_kernel_size: 0,
                        num_mosaic_expansions: 1,
                        include_ascii_art: false,
                        include_complete_image_ascii: false,
                        min_area: 4.5,
                        ..Default::default()
                    },
                ),
                UpdateBasicParamsResult::Success
            ));
            assert_eq!(
                service.get_basic_params(session_id).unwrap().min_area(),
                4.5
            );
        }

        assert!(matches!(
            service.update_tile_params(
                "eye",
                TileParamsInput {
                    tile_x: 0.25,
                    tile_y: 0.75,
                },
            ),
            TileParamsUpdateResult::Success
        ));
        assert_float_eq(
            service.get_tile_params("eye").unwrap().relative_tile_x(),
            0.25,
        );
        assert_float_eq(
            service.get_tile_params("eye").unwrap().relative_tile_y(),
            0.75,
        );
        assert!(matches!(
            service.update_tile_params("ordinary", tile_params_input()),
            TileParamsUpdateResult::SessionTypeDoesNotSupportTileParams
        ));

        assert!(matches!(
            service.update_trace_params("object", TraceParamsInput { num_skeleton: 24 },),
            TraceParamsUpdateResult::Success
        ));
        assert_eq!(
            service.get_trace_params("object").unwrap().num_skeleton(),
            24
        );
        assert!(matches!(
            service.update_trace_params("ordinary", trace_params_input()),
            TraceParamsUpdateResult::SessionTypeDoesNotSupportTraceParams
        ));

        assert!(matches!(
            service.update_bucket_delta("eye", 0.6),
            BucketDeltaUpdateResult::Success
        ));
        assert_float_eq(service.get_bucket_delta("eye").unwrap(), 0.6);
        assert!(matches!(
            service.update_bucket_delta("ordinary", 0.6),
            BucketDeltaUpdateResult::SessionTypeDoesNotSupportBucketDelta
        ));

        assert!(matches!(
            service.update_target_similarity("object", 0.82),
            TargetSimilarityUpdateResult::Success
        ));
        assert_float_eq(service.get_target_similarity("object").unwrap(), 0.82);
        assert!(matches!(
            service.update_target_similarity("ordinary", 0.82),
            TargetSimilarityUpdateResult::SessionTypeDoesNotSupportTargetSimilarity
        ));

        assert!(matches!(
            service.update_eye_params(
                "eye",
                EyeParamsInput {
                    tile_params: TileParamsInput {
                        tile_x: 0.2,
                        tile_y: 0.4,
                    },
                    bucket_delta: 0.3,
                    trace_params: TraceParamsInput { num_skeleton: 30 },
                    target_similarity: 0.88,
                    do_adjust_similarity: false,
                },
            ),
            EyeParamsUpdateResult::Success
        ));
        assert_float_eq(service.get_bucket_delta("eye").unwrap(), 0.3);
        assert_eq!(service.get_trace_params("eye").unwrap().num_skeleton(), 30);
        assert_float_eq(service.get_target_similarity("eye").unwrap(), 0.88);
        assert!(
            !service
                .get_eye_session("eye")
                .unwrap()
                .eye_params
                .do_adjust_similarity
        );
        assert!(matches!(
            service.update_eye_params("ordinary", eye_params_input()),
            EyeParamsUpdateResult::SessionTypeDoesNotSupportEyeParams
        ));

        assert!(matches!(
            service.update_object_detection_params(
                "object",
                ObjectDetectionParamsInput {
                    tile_params: TileParamsInput {
                        tile_x: 0.4,
                        tile_y: 0.4,
                    },
                    bucket_delta: 0.5,
                    trace_params: TraceParamsInput { num_skeleton: 20 },
                    target_similarity: 0.91,
                    do_adjust_similarity: false,
                    show_sub_mosaics: true,
                },
            ),
            ObjectDetectionParamsUpdateResult::Success
        ));
        assert_float_eq(
            service.get_tile_params("object").unwrap().relative_tile_x(),
            0.4,
        );
        assert_float_eq(service.get_bucket_delta("object").unwrap(), 0.5);
        assert_eq!(
            service.get_trace_params("object").unwrap().num_skeleton(),
            20
        );
        assert_float_eq(service.get_target_similarity("object").unwrap(), 0.91);
        assert!(
            !service
                .get_object_session("object")
                .unwrap()
                .object_detection_params
                .do_adjust_similarity
        );
        assert!(matches!(
            service.update_object_detection_params("eye", object_detection_params_input()),
            ObjectDetectionParamsUpdateResult::SessionTypeDoesNotSupportObjectDetectionParams
        ));
    }

    #[test]
    fn service_adds_and_deletes_reference_objects_and_sessions() {
        let mut service = Service::new();
        service.create_object_session(
            "object",
            basic_params_input(),
            object_detection_params_input(),
            Results::Absolute,
        );
        service.create_ordinary_session("ordinary", basic_params_input(), Results::Absolute);

        assert!(matches!(
            service.add_object_to_be_detected_as_image(
                "object",
                "ref-0",
                &object_image(),
                object_image_rectangle(),
                None,
            ),
            AddObjectToBeDetectedResult::Success
        ));

        assert!(matches!(
            service.add_object_to_be_detected_as_ascii_art(
                "object",
                "ref-1",
                &object_ascii_art(),
                None,
            ),
            AddObjectToBeDetectedResult::Success
        ));
        assert_eq!(
            service
                .get_object_session("object")
                .unwrap()
                .objects_to_be_detected
                .len(),
            2
        );
        let reference_object = service
            .get_reference_object("object", "ref-0")
            .expect("reference object should be found in its object session");
        assert_eq!(reference_object.get_id(), "ref-0");
        assert!(
            !reference_object.get_mosaics(usize::MAX).is_empty(),
            "reference lookup should return all mosaics"
        );
        assert!(service.get_reference_object("object", "missing").is_none());
        assert!(service.get_reference_object("ordinary", "ref-0").is_none());
        assert!(
            service
                .get_reference_object("missing-session", "ref-0")
                .is_none()
        );

        assert!(matches!(
            service.add_object_to_be_detected_as_ascii_art(
                "object",
                "empty-ref",
                &empty_object_ascii_art(),
                None,
            ),
            AddObjectToBeDetectedResult::NoReferenceMosaicsDetected
        ));
        assert!(matches!(
            service.add_object_to_be_detected_as_ascii_art(
                "ordinary",
                "ref-2",
                &object_ascii_art(),
                None,
            ),
            AddObjectToBeDetectedResult::SessionTypeDoesNotSupportAddingObjectToBeDetected
        ));
        assert!(matches!(
            service.delete_reference_object("ordinary", "ref-1"),
            DeleteReferenceObjectResult::SessionTypeDoesNotSupportDeletingReferenceObject
        ));
        assert!(matches!(
            service.delete_reference_object("object", "missing"),
            DeleteReferenceObjectResult::ReferenceObjectNotFound
        ));
        assert!(matches!(
            service.delete_reference_object("object", "ref-0"),
            DeleteReferenceObjectResult::Success
        ));
        assert!(matches!(
            service.delete_reference_object("object", "ref-1"),
            DeleteReferenceObjectResult::Success
        ));
        assert_eq!(
            service
                .get_object_session("object")
                .unwrap()
                .objects_to_be_detected
                .len(),
            0
        );
        assert!(matches!(
            service.delete_session("object"),
            DeleteSessionResult::Success
        ));
        assert!(matches!(
            service.delete_session("object"),
            DeleteSessionResult::SessionNotFound
        ));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn service_rectangles_and_enrichment_helpers_return_expected_shapes() {
        let mut service = Service::new();
        service.create_ordinary_session("ordinary", basic_params_input(), Results::Absolute);
        service.create_eye_session(
            "eye",
            basic_params_input(),
            eye_params_input(),
            Results::Relative,
        );

        assert!(matches!(
            service
                .get_rectangles("missing", solid_image([255, 255, 255]))
                .await,
            GetRectanglesResult::SessionNotFound
        ));
        let first_eye_rectangles = match service
            .get_rectangles("eye", larger_solid_image([255, 255, 255]))
            .await
        {
            GetRectanglesResult::Success(frame_result) => frame_result.mosaics,
            other => panic!(
                "expected eye rectangles success, got unexpected result: {:?}",
                std::mem::discriminant(&other)
            ),
        };
        assert!(!first_eye_rectangles.is_empty());
        assert!(
            first_eye_rectangles
                .iter()
                .all(|mosaic| mosaic.color == Color::Red)
        );

        let mosaics = calculate_ordinary_mosaics(
            BasicParams::new(false, 15, 0),
            Results::Absolute,
            &larger_solid_image([255, 255, 255]),
        )
        .unwrap();
        assert!(!mosaics.is_empty());

        let relative_mosaics = calculate_ordinary_mosaics(
            BasicParams::new(false, 15, 0),
            Results::Relative,
            &larger_solid_image([255, 255, 255]),
        )
        .unwrap();
        assert!(!relative_mosaics.is_empty());

        let enriched_absolute =
            deduce_enriched_mosaic(&mosaics[0], Color::Green, None, Results::Absolute);
        let enriched_relative =
            deduce_enriched_mosaic(&relative_mosaics[0], Color::Blue, None, Results::Relative);

        assert!(matches!(
            service
                .get_rectangles("ordinary", larger_solid_image([255, 255, 255]),)
                .await,
            GetRectanglesResult::Success(_)
        ));
        assert!(enriched_absolute.color == Color::Green);
        assert!(enriched_absolute.label.is_none());
        assert!(enriched_relative.color == Color::Blue);
        assert!(enriched_relative.label.is_none());
        assert!(enriched_absolute.area > 0.0);
        assert!(enriched_relative.area > 0.0);
        assert!(!enriched_absolute.slice_matrix.is_empty());
        assert_eq!(enriched_absolute.average_color.red, 255);
        assert_eq!(enriched_absolute.average_color.green, 255);
        assert_eq!(enriched_absolute.average_color.blue, 255);
        assert!(enriched_relative.center_of_mass.x >= 0.0);
        assert!(enriched_relative.center_of_mass.x <= 1.0);
        assert!(enriched_relative.center_of_mass.y >= 0.0);
        assert!(enriched_relative.center_of_mass.y <= 1.0);
    }

    #[tokio::test]
    async fn service_applies_configured_expansion_count_to_mosaic_matrices() {
        let mut service = Service::new();
        service.create_ordinary_session(
            "expanded",
            BasicParamsInput {
                do_grayscale: true,
                gradient_threshold: 0,
                blur_kernel_size: 0,
                num_mosaic_expansions: 2,
                include_ascii_art: true,
                include_complete_image_ascii: false,
                min_area: 0.0,
                ..Default::default()
            },
            Results::Absolute,
        );

        let frame_result = match service
            .get_rectangles(
                "expanded",
                WrappedRgbImage::new_with_color(16, 16, [255, 255, 255]),
            )
            .await
        {
            GetRectanglesResult::Success(frame_result) => frame_result,
            GetRectanglesResult::SessionNotFound => panic!("configured session should exist"),
            GetRectanglesResult::ComputationFailed(error) => {
                panic!("expanded mosaic calculation should succeed: {error}")
            }
        };
        let mosaics = frame_result.mosaics;

        assert_eq!(mosaics.len(), 1);
        assert_eq!(mosaics[0].slice_matrix.len(), 16);
        assert_eq!(mosaics[0].slice_matrix.first().unwrap().line_number, 0);
        assert_eq!(mosaics[0].slice_matrix.last().unwrap().line_number, 15);
        assert_eq!(mosaics[0].slice_matrix[0].slices[0].start.x, 0.0);
        assert_eq!(mosaics[0].slice_matrix[0].slices[0].end.x, 15.0);
        let ascii_art = mosaics[0]
            .ascii_art
            .as_ref()
            .expect("ASCII art should be enabled");
        assert_eq!(ascii_art.ascii_str.lines().count(), 16);
        assert!(
            ascii_art
                .ascii_str
                .lines()
                .all(|row| row == "aaaaaaaaaaaaaaaa")
        );
        assert_eq!(
            ascii_art.color_map.get(&'a'),
            Some(&crate::service::RgbColor {
                red: 255,
                green: 255,
                blue: 255,
            })
        );
    }

    #[tokio::test]
    async fn complete_image_ascii_covers_the_frame_and_shares_mosaic_glyphs() {
        let mut service = Service::new();
        let mut params = basic_params_input();
        params.include_complete_image_ascii = true;
        service.create_ordinary_session("whole-frame", params, Results::Absolute);

        let frame_result = match service
            .get_rectangles(
                "whole-frame",
                WrappedRgbImage::new_with_color(8, 4, [20, 40, 60]),
            )
            .await
        {
            GetRectanglesResult::Success(frame_result) => frame_result,
            GetRectanglesResult::SessionNotFound => panic!("configured session should exist"),
            GetRectanglesResult::ComputationFailed(error) => {
                panic!("complete-frame ASCII calculation should succeed: {error}")
            }
        };
        let complete_image_ascii = frame_result
            .complete_image_ascii
            .expect("complete-frame ASCII should be enabled");
        assert_eq!(complete_image_ascii.ascii_str.lines().count(), 4);
        assert!(
            complete_image_ascii
                .ascii_str
                .lines()
                .all(|row| row.chars().count() == 8)
        );
        assert_eq!(
            complete_image_ascii.color_map.get(&'a'),
            Some(&crate::service::RgbColor {
                red: 20,
                green: 40,
                blue: 60,
            })
        );

        for mosaic in &frame_result.mosaics {
            let Some(ascii_art) = &mosaic.ascii_art else {
                continue;
            };
            for (glyph, color) in &ascii_art.color_map {
                assert_eq!(
                    complete_image_ascii.color_map.get(glyph),
                    Some(color),
                    "mosaic glyph {glyph:?} should use the frame color mapping"
                );
            }
        }
    }

    #[tokio::test]
    async fn complete_image_ascii_is_returned_when_filters_remove_every_mosaic() {
        let mut service = Service::new();
        let mut params = basic_params_input();
        params.include_complete_image_ascii = true;
        service.create_ordinary_session("empty-frame", params, Results::Absolute);
        let black = crate::service::RgbColor {
            red: 0,
            green: 0,
            blue: 0,
        };
        assert_eq!(
            service.add_color_filter("empty-frame", black, black),
            crate::service::AddColorFilterResult::Success
        );

        let frame_result = match service
            .get_rectangles(
                "empty-frame",
                WrappedRgbImage::new_with_color(3, 2, [200, 150, 100]),
            )
            .await
        {
            GetRectanglesResult::Success(frame_result) => frame_result,
            GetRectanglesResult::SessionNotFound => panic!("configured session should exist"),
            GetRectanglesResult::ComputationFailed(error) => {
                panic!("filtered frame calculation should succeed: {error}")
            }
        };
        assert!(frame_result.mosaics.is_empty());
        assert_eq!(
            frame_result
                .complete_image_ascii
                .expect("full-frame ASCII should not depend on detected mosaics")
                .ascii_str
                .lines()
                .count(),
            2
        );
    }

    #[tokio::test]
    async fn min_area_filters_frame_and_reference_mosaics() {
        let mut service = Service::new();
        let mut params = basic_params_input();
        params.min_area = 10_000.0;
        service.create_object_session(
            "filtered",
            params,
            object_detection_params_input(),
            Results::Absolute,
        );
        let image = WrappedRgbImage::new_with_color(16, 16, [255, 255, 255]);
        assert!(matches!(
            service.add_object_to_be_detected_as_image(
                "filtered",
                "reference",
                &image,
                Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(16.0, 16.0)),
                None,
            ),
            AddObjectToBeDetectedResult::NoReferenceMosaicsDetected
        ));
        assert!(matches!(
            service.add_object_to_be_detected_as_ascii_art(
                "filtered",
                "ascii-reference",
                "#####\n#####\n#####\n#####\n#####",
                None,
            ),
            AddObjectToBeDetectedResult::NoReferenceMosaicsDetected
        ));
        let output = service.get_rectangles("filtered", image).await;
        assert!(matches!(
            output,
            GetRectanglesResult::Success(frame_result) if frame_result.mosaics.is_empty()
        ));
    }

    #[tokio::test]
    async fn service_omits_ascii_art_when_disabled() {
        let mut service = Service::new();
        service.create_ordinary_session(
            "ascii-disabled",
            BasicParamsInput {
                do_grayscale: true,
                gradient_threshold: 0,
                blur_kernel_size: 0,
                num_mosaic_expansions: 1,
                include_ascii_art: false,
                include_complete_image_ascii: true,
                min_area: 0.0,
                ..Default::default()
            },
            Results::Absolute,
        );

        let frame_result = match service
            .get_rectangles(
                "ascii-disabled",
                WrappedRgbImage::new_with_color(8, 8, [255, 255, 255]),
            )
            .await
        {
            GetRectanglesResult::Success(frame_result) => frame_result,
            GetRectanglesResult::SessionNotFound => panic!("configured session should exist"),
            GetRectanglesResult::ComputationFailed(error) => {
                panic!("disabled ASCII-art calculation should succeed: {error}")
            }
        };

        assert_eq!(frame_result.mosaics.len(), 1);
        assert!(frame_result.complete_image_ascii.is_none());
        assert!(frame_result.mosaics[0].ascii_art.is_none());
    }
}
