use vs_core::math::Vec2D;
use vs_core::mosaics::Results;
use vs_core::slices::{Rectangle, WrappedRgbImage};
use vs_math3d::math::Vec3d;
use vs_service::service::{
    AddColorFilterResult, AddObjectToBeDetectedResult, BasicParamsInput, EnrichedMosaic,
    GetRectanglesResult, GetRectanglesSuccess, MosaicType, ObjectDetectionParamsInput, RgbColor,
    Service, TileParamsInput, TraceParamsInput, UpdateBasicParamsResult,
};

fn rgb(red: u8, green: u8, blue: u8) -> RgbColor {
    RgbColor { red, green, blue }
}

fn new_service() -> Service {
    new_service_with_ascii_art(true)
}

fn new_service_with_ascii_art(include_ascii_art: bool) -> Service {
    let mut service = Service::new();
    service.create_object_session(
        "object",
        BasicParamsInput {
            do_grayscale: false,
            gradient_threshold: 15,
            blur_kernel_size: 0,
            num_mosaic_expansions: 0,
            include_ascii_art,
            include_complete_image_ascii: false,
            min_area: 0.0,
            ..Default::default()
        },
        ObjectDetectionParamsInput {
            tile_params: TileParamsInput {
                tile_x: 0.2,
                tile_y: 0.2,
            },
            bucket_delta: 0.5,
            trace_params: TraceParamsInput { num_skeleton: 36 },
            target_similarity: 0.8,
            do_adjust_similarity: true,
            show_sub_mosaics: false,
        },
        Results::Absolute,
    );
    service
}

fn add_filter(service: &mut Service, color: RgbColor) {
    assert_eq!(
        service.add_color_filter("object", color, rgb(5, 5, 5)),
        AddColorFilterResult::Success
    );
}

fn shapes() -> WrappedRgbImage {
    let image = WrappedRgbImage::new_with_color(100, 50, [0, 0, 0]);
    image.fill_polygon(&[(10, 10), (30, 10), (30, 30), (10, 30)], [255, 0, 0]);
    image.fill_polygon(&[(60, 10), (80, 10), (80, 30), (60, 30)], [0, 255, 0]);
    image
}

fn full_rectangle() -> Rectangle {
    Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(100.0, 50.0))
}

fn reference_colors(service: &Service) -> Vec<Vec3d> {
    service
        .get_object_session("object")
        .unwrap()
        .objects_to_be_detected[0]
        .get_mosaics(usize::MAX)
        .iter()
        .map(|mosaic| {
            mosaic
                .get_relative_mosaic()
                .get_mosaic()
                .get_average_color()
        })
        .collect()
}

async fn rectangles(service: &Service, image: WrappedRgbImage) -> Vec<EnrichedMosaic> {
    match service.get_rectangles("object", image).await {
        GetRectanglesResult::Success(frame_result) => frame_result.mosaics,
        GetRectanglesResult::SessionNotFound => panic!("missing session"),
        GetRectanglesResult::ComputationFailed(error) => panic!("detection failed: {error}"),
    }
}

fn assert_mosaic_ascii_matches_complete_image(frame_result: &GetRectanglesSuccess) {
    let complete_image_ascii = frame_result
        .complete_image_ascii
        .as_ref()
        .expect("complete-frame ASCII should be enabled");
    let glyph_by_color = complete_image_ascii
        .color_map
        .iter()
        .map(|(glyph, color)| ([color.red, color.green, color.blue], *glyph))
        .collect::<std::collections::BTreeMap<_, _>>();
    for ascii_art in frame_result
        .mosaics
        .iter()
        .filter_map(|mosaic| mosaic.ascii_art.as_ref())
        .chain(
            frame_result
                .mosaics
                .iter()
                .flat_map(|mosaic| &mosaic.sub_mosaics)
                .filter_map(|mosaic| mosaic.ascii_art.as_ref()),
        )
    {
        for (glyph, color) in &ascii_art.color_map {
            assert_eq!(
                glyph_by_color.get(&[color.red, color.green, color.blue]),
                Some(glyph),
                "mosaic and nested sub-mosaic glyphs should match complete-frame colors"
            );
        }
    }
}

fn assert_multi_mosaic_structure(matches: &[EnrichedMosaic]) {
    assert!(
        !matches.is_empty(),
        "the two matching shapes should form a candidate"
    );
    let multi_mosaic_object = matches
        .iter()
        .find(|mosaic| mosaic.mosaic_type == MosaicType::Object && mosaic.sub_mosaics.len() > 1)
        .expect("detected objects should preserve every constituent mosaic");
    let object_count = matches
        .iter()
        .filter(|mosaic| mosaic.mosaic_type == MosaicType::Object)
        .count();
    let nested_child_count: usize = matches
        .iter()
        .filter(|mosaic| mosaic.mosaic_type == MosaicType::Object)
        .map(|mosaic| mosaic.sub_mosaics.len())
        .sum();
    let top_level_children = matches
        .iter()
        .filter(|mosaic| mosaic.mosaic_type == MosaicType::Mosaic)
        .collect::<Vec<_>>();
    assert_eq!(top_level_children.len(), nested_child_count);
    assert_eq!(matches.len(), object_count + nested_child_count);
    assert!(
        matches
            .iter()
            .filter(|mosaic| mosaic.mosaic_type == MosaicType::Object)
            .all(|mosaic| mosaic.color == vs_core::slices::Color::Green)
    );
    assert!(
        top_level_children
            .iter()
            .all(|mosaic| mosaic.color == vs_core::slices::Color::Blue)
    );
    for parent in matches
        .iter()
        .filter(|mosaic| mosaic.mosaic_type == MosaicType::Object)
    {
        assert!(
            parent.sub_mosaics.iter().all(|child| {
                child.color == vs_core::slices::Color::Blue
                    && top_level_children
                        .iter()
                        .any(|flattened| flattened.uuid == child.uuid)
            }),
            "nested child identities should appear in the top-level output"
        );
    }
    let child_area: f64 = multi_mosaic_object
        .sub_mosaics
        .iter()
        .map(|mosaic| mosaic.area)
        .sum();
    assert!((multi_mosaic_object.area - child_area).abs() < 1e-6);
    let child_center = multi_mosaic_object
        .sub_mosaics
        .iter()
        .fold(Vec2D::new(0.0, 0.0), |sum, mosaic| {
            sum + mosaic.center_of_mass * mosaic.area
        })
        / child_area;
    assert!((multi_mosaic_object.center_of_mass - child_center).norm() < 1e-6);
    let ascii_art = multi_mosaic_object
        .ascii_art
        .as_ref()
        .expect("object ASCII art should include slice colors");
    assert!(ascii_art.color_map.len() > 1);
}

#[test]
fn reference_filters_select_alternatives_and_reject_empty_references() {
    let image = shapes();
    let mut unfiltered = new_service();
    assert!(matches!(
        unfiltered.add_object_to_be_detected_as_image(
            "object",
            "all",
            &image,
            full_rectangle(),
            None,
        ),
        AddObjectToBeDetectedResult::Success
    ));
    let unfiltered_colors = reference_colors(&unfiltered);
    assert!(unfiltered_colors.iter().any(|color| color.x > 250.0));
    assert!(unfiltered_colors.iter().any(|color| color.y > 250.0));

    let mut service = new_service();
    add_filter(&mut service, rgb(255, 0, 0));
    assert!(matches!(
        service
            .add_object_to_be_detected_as_image("object", "red", &image, full_rectangle(), None,),
        AddObjectToBeDetectedResult::Success
    ));
    let colors = reference_colors(&service);
    assert_eq!(colors.len(), 1);
    assert!(colors[0].x > 250.0 && colors[0].y < 5.0 && colors[0].z < 5.0);

    add_filter(&mut service, rgb(0, 255, 0));
    assert!(matches!(
        service.add_object_to_be_detected_as_image(
            "object",
            "both",
            &image,
            full_rectangle(),
            None,
        ),
        AddObjectToBeDetectedResult::Success
    ));
    let refs = service
        .get_object_session("object")
        .unwrap()
        .objects_to_be_detected;
    let colors = refs[1].get_mosaics(usize::MAX);
    assert_eq!(colors.len(), 2);
    assert_eq!(refs[0].get_mosaics(usize::MAX).len(), 1);

    let mut no_match = new_service();
    add_filter(&mut no_match, rgb(0, 0, 255));
    assert!(matches!(
        no_match.add_object_to_be_detected_as_image(
            "object",
            "missing",
            &image,
            full_rectangle(),
            None,
        ),
        AddObjectToBeDetectedResult::NoReferenceMosaicsDetected
    ));
    assert!(
        no_match
            .get_object_session("object")
            .unwrap()
            .objects_to_be_detected
            .is_empty()
    );
}

#[test]
fn reference_limit_keeps_all_mosaics_but_caps_the_comparison_view() {
    let image = shapes();
    let mut service = new_service();
    assert!(matches!(
        service.add_object_to_be_detected_as_image(
            "object",
            "limited",
            &image,
            full_rectangle(),
            Some(1),
        ),
        AddObjectToBeDetectedResult::Success
    ));

    let reference = &service
        .get_object_session("object")
        .unwrap()
        .objects_to_be_detected[0];
    let all_mosaics = reference.get_mosaics(usize::MAX);
    assert!(all_mosaics.len() > 1);
    assert_eq!(reference.get_mosaics_for_comparison().len(), 1);

    let mut unlimited_service = new_service();
    assert!(matches!(
        unlimited_service.add_object_to_be_detected_as_image(
            "object",
            "unlimited",
            &image,
            full_rectangle(),
            Some(0),
        ),
        AddObjectToBeDetectedResult::Success
    ));
    let unlimited_reference = &unlimited_service
        .get_object_session("object")
        .unwrap()
        .objects_to_be_detected[0];
    assert_eq!(
        unlimited_reference.get_mosaics_for_comparison().len(),
        unlimited_reference.get_mosaics(usize::MAX).len()
    );
}

#[tokio::test]
async fn every_mosaic_in_a_multi_mosaic_candidate_must_match() {
    let mut service = new_service();
    assert!(matches!(
        service.update_basic_params(
            "object",
            BasicParamsInput {
                do_grayscale: false,
                gradient_threshold: 15,
                blur_kernel_size: 0,
                num_mosaic_expansions: 0,
                include_ascii_art: true,
                include_complete_image_ascii: true,
                min_area: 0.0,
                ..Default::default()
            },
        ),
        UpdateBasicParamsResult::Success
    ));
    service.update_object_detection_params(
        "object",
        ObjectDetectionParamsInput {
            tile_params: TileParamsInput {
                tile_x: 0.25,
                tile_y: 0.25,
            },
            bucket_delta: 0.5,
            trace_params: TraceParamsInput { num_skeleton: 24 },
            target_similarity: 0.8,
            do_adjust_similarity: true,
            show_sub_mosaics: true,
        },
    );
    add_filter(&mut service, rgb(255, 0, 0));
    add_filter(&mut service, rgb(0, 255, 0));
    let reference = WrappedRgbImage::new_with_color(80, 50, [0, 0, 0]);
    reference.fill_polygon(&[(10, 10), (30, 10), (30, 30), (10, 30)], [255, 0, 0]);
    reference.fill_polygon(&[(50, 10), (70, 10), (70, 30), (50, 30)], [0, 255, 0]);
    assert!(matches!(
        service.add_object_to_be_detected_as_image(
            "object",
            "pair",
            &reference,
            Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(80.0, 50.0)),
            None,
        ),
        AddObjectToBeDetectedResult::Success
    ));
    let scene = |second_color| {
        let image = WrappedRgbImage::new_with_color(180, 100, [0, 0, 0]);
        for (x, y, size, color) in [
            (10, 10, 20, [255, 0, 0]),
            (50, 10, 20, second_color),
            (100, 10, 20, [255, 0, 0]),
            (140, 10, 20, second_color),
            (100, 50, 16, [255, 0, 0]),
        ] {
            image.fill_polygon(
                &[(x, y), (x + size, y), (x + size, y + size), (x, y + size)],
                color,
            );
        }
        image
    };
    let frame_result = match service.get_rectangles("object", scene([0, 255, 0])).await {
        GetRectanglesResult::Success(frame_result) => frame_result,
        GetRectanglesResult::SessionNotFound => panic!("missing session"),
        GetRectanglesResult::ComputationFailed(error) => panic!("detection failed: {error}"),
    };
    assert_mosaic_ascii_matches_complete_image(&frame_result);
    assert_multi_mosaic_structure(&frame_result.mosaics);
    assert!(rectangles(&service, scene([0, 0, 255])).await.is_empty());
    add_filter(&mut service, rgb(0, 0, 255));
    assert!(!rectangles(&service, scene([0, 0, 255])).await.is_empty());
}

#[tokio::test]
async fn object_candidates_are_filtered_before_detection() {
    let image = shapes();
    let mut service = new_service();
    add_filter(&mut service, rgb(255, 0, 0));
    assert!(matches!(
        service.add_object_to_be_detected_as_image(
            "object",
            "square",
            &image,
            full_rectangle(),
            None,
        ),
        AddObjectToBeDetectedResult::Success
    ));
    let red = rectangles(&service, image.clone()).await;
    assert_eq!(red.len(), 1);
    assert!(
        red.iter()
            .all(|mosaic| mosaic.mosaic_type == MosaicType::Object)
    );
    assert_eq!(red[0].average_color, rgb(255, 0, 0));
    assert!(!red[0].sub_mosaics.is_empty());

    add_filter(&mut service, rgb(0, 255, 0));
    let both = rectangles(&service, image).await;
    assert_eq!(both.len(), 2);
    assert!(
        both.iter()
            .all(|mosaic| mosaic.mosaic_type == MosaicType::Object)
    );
    assert!(
        both.iter()
            .any(|mosaic| mosaic.average_color == rgb(255, 0, 0))
    );
    assert!(
        both.iter()
            .any(|mosaic| mosaic.average_color == rgb(0, 255, 0))
    );
}

#[tokio::test]
async fn object_color_filters_use_rgb_with_grayscale_segmentation_and_relative_results() {
    let mut service = Service::new();
    service.create_object_session(
        "object",
        BasicParamsInput {
            do_grayscale: true,
            gradient_threshold: 15,
            blur_kernel_size: 0,
            num_mosaic_expansions: 0,
            include_ascii_art: false,
            include_complete_image_ascii: false,
            min_area: 0.0,
            ..Default::default()
        },
        ObjectDetectionParamsInput {
            tile_params: TileParamsInput {
                tile_x: 0.2,
                tile_y: 0.2,
            },
            bucket_delta: 0.5,
            trace_params: TraceParamsInput { num_skeleton: 36 },
            target_similarity: 0.8,
            do_adjust_similarity: true,
            show_sub_mosaics: false,
        },
        Results::Relative,
    );
    add_filter(&mut service, rgb(255, 0, 0));
    let image = shapes();
    assert!(matches!(
        service
            .add_object_to_be_detected_as_image("object", "red", &image, full_rectangle(), None,),
        AddObjectToBeDetectedResult::Success
    ));
    let detected = rectangles(&service, image).await;
    assert_eq!(detected.len(), 1);
    assert_eq!(detected[0].average_color, rgb(255, 0, 0));
    assert!(!detected[0].sub_mosaics.is_empty());
    let child_area: f64 = detected[0]
        .sub_mosaics
        .iter()
        .map(|mosaic| mosaic.area)
        .sum();
    assert!((detected[0].area - child_area).abs() < 1e-6);
}

#[tokio::test]
async fn slice_colors_are_calculated_only_for_ascii_art_or_object_detection() {
    let image = shapes();
    let mut ordinary = Service::new();
    ordinary.create_ordinary_session(
        "ordinary",
        BasicParamsInput {
            do_grayscale: false,
            gradient_threshold: 15,
            blur_kernel_size: 0,
            num_mosaic_expansions: 0,
            include_ascii_art: false,
            include_complete_image_ascii: false,
            min_area: 0.0,
            ..Default::default()
        },
        Results::Absolute,
    );
    let ordinary_mosaics = match ordinary.get_rectangles("ordinary", image.clone()).await {
        GetRectanglesResult::Success(frame_result) => frame_result.mosaics,
        GetRectanglesResult::SessionNotFound => panic!("missing ordinary session"),
        GetRectanglesResult::ComputationFailed(error) => panic!("detection failed: {error}"),
    };
    assert!(!ordinary_mosaics.is_empty());
    assert!(
        ordinary_mosaics
            .iter()
            .all(|mosaic| mosaic.mosaic_type == MosaicType::Mosaic)
    );
    let ordinary_uuids = ordinary_mosaics
        .iter()
        .map(|mosaic| mosaic.uuid)
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(ordinary_uuids.len(), ordinary_mosaics.len());
    assert!(ordinary_mosaics.iter().all(|mosaic| {
        mosaic.ascii_art.is_none()
            && mosaic
                .slice_matrix
                .iter()
                .flat_map(|line| &line.slices)
                .all(|slice| slice.average_color.is_none())
    }));

    let mut object = new_service_with_ascii_art(false);
    add_filter(&mut object, rgb(255, 0, 0));
    assert!(matches!(
        object.add_object_to_be_detected_as_image("object", "red", &image, full_rectangle(), None,),
        AddObjectToBeDetectedResult::Success
    ));
    let object_mosaics = rectangles(&object, image).await;
    assert!(!object_mosaics.is_empty());
    assert!(object_mosaics.iter().all(|mosaic| {
        mosaic.ascii_art.is_none()
            && mosaic
                .slice_matrix
                .iter()
                .flat_map(|line| &line.slices)
                .all(|slice| slice.average_color.is_some())
            && mosaic.sub_mosaics.iter().all(|child| {
                child
                    .slice_matrix
                    .iter()
                    .flat_map(|line| &line.slices)
                    .all(|slice| slice.average_color.is_some())
            })
    }));
}
