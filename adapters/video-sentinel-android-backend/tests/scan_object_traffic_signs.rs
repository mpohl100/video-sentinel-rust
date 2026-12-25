use num_traits::ToPrimitive;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use video_sentinel_android_backend::{
    BasicPreviewParams, EyePreviewParams, FrameCalculationStatus, ObjectPreviewParams,
    PreviewColor, PreviewMosaicType, PreviewRectangle, ScannedObjectPreview,
};
use vs_core::math::Vec2D;
use vs_imaging::mosaics::Results;
use vs_imaging::slices::{Rectangle, WrappedRgbImage};
use vs_service::service::Service;
use vs_service::service::{
    AddObjectToBeDetectedResult, BasicParamsInput, CreateObjectSessionResult,
    ObjectDetectionParamsInput, TileParamsInput, TraceParamsInput,
};

const IMAGE_WIDTH: u32 = 1152;
const IMAGE_HEIGHT: u32 = 720;

struct SignRegion {
    name: &'static str,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
    expected_matches: usize,
    expected_sub_mosaics: usize,
}

const SIGN_REGIONS: [SignRegion; 7] = [
    SignRegion {
        name: "yield sign, left",
        left: 28.0,
        top: 38.0,
        right: 236.0,
        bottom: 222.0,
        expected_matches: 2,
        expected_sub_mosaics: 2,
    },
    SignRegion {
        name: "yield sign, right",
        left: 335.0,
        top: 42.0,
        right: 544.0,
        bottom: 228.0,
        expected_matches: 2,
        expected_sub_mosaics: 2,
    },
    SignRegion {
        name: "no-entry sign, left",
        left: 626.0,
        top: 29.0,
        right: 837.0,
        bottom: 241.0,
        expected_matches: 2,
        expected_sub_mosaics: 3,
    },
    SignRegion {
        name: "no-entry sign, right",
        left: 894.0,
        top: 31.0,
        right: 1105.0,
        bottom: 241.0,
        expected_matches: 2,
        expected_sub_mosaics: 3,
    },
    SignRegion {
        name: "no-parking sign, left",
        left: 27.0,
        top: 364.0,
        right: 241.0,
        bottom: 578.0,
        expected_matches: 2,
        expected_sub_mosaics: 5,
    },
    SignRegion {
        name: "no-parking sign, right",
        left: 337.0,
        top: 365.0,
        right: 551.0,
        bottom: 579.0,
        expected_matches: 2,
        expected_sub_mosaics: 5,
    },
    SignRegion {
        name: "H sign",
        left: 600.0,
        top: 321.0,
        right: 941.0,
        bottom: 664.0,
        expected_matches: 1,
        expected_sub_mosaics: 3,
    },
];

static REFERENCE_MOSAIC_RECTANGLES: OnceLock<Vec<Rectangle>> = OnceLock::new();
static QUARTER_TILE_REFERENCE_MOSAIC_RECTANGLES: OnceLock<Vec<Rectangle>> = OnceLock::new();
static TENTH_TILE_REFERENCE_MOSAIC_RECTANGLES: OnceLock<Vec<Rectangle>> = OnceLock::new();

fn traffic_sign_image() -> WrappedRgbImage {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../video/traffic_signs.jpg");
    let image = WrappedRgbImage::from_file(path.to_str().expect("fixture path should be UTF-8"))
        .expect("traffic-sign fixture should load");
    assert_eq!(
        (image.width(), image.height()),
        (IMAGE_WIDTH, IMAGE_HEIGHT),
        "traffic-sign fixture dimensions changed; update the scanner regions"
    );
    image
}

fn basic_params(relative_slice_tile: f64) -> BasicPreviewParams {
    BasicPreviewParams {
        do_grayscale: false,
        gradient_threshold: 15,
        blur_kernel_size: 3,
        num_mosaic_expansions: 1,
        include_ascii_art: Some(true),
        include_complete_image_ascii: Some(true),
        min_area: Some(250.0),
        relative_slice_tile_x: Some(relative_slice_tile),
        relative_slice_tile_y: Some(relative_slice_tile),
    }
}

fn eye_params() -> EyePreviewParams {
    EyePreviewParams {
        tile_x: 0.1,
        tile_y: 0.1,
        bucket_delta: 0.05,
        num_skeleton: 18,
        target_similarity: 0.8,
        do_adjust_similarity: Some(false),
    }
}

fn object_params(show_sub_mosaics: bool) -> ObjectPreviewParams {
    ObjectPreviewParams {
        tile_x: 0.1,
        tile_y: 0.1,
        bucket_delta: 0.05,
        num_skeleton: 18,
        target_similarity: 0.8,
        do_adjust_similarity: Some(false),
        show_sub_mosaics: Some(show_sub_mosaics),
    }
}

fn scanner_rectangle(region: &SignRegion) -> PreviewRectangle {
    PreviewRectangle {
        x: region.left / f64::from(IMAGE_WIDTH),
        y: region.top / f64::from(IMAGE_HEIGHT),
        width: (region.right - region.left) / f64::from(IMAGE_WIDTH),
        height: (region.bottom - region.top) / f64::from(IMAGE_HEIGHT),
        label: "scanner".to_owned(),
        color: PreviewColor::Red,
        mosaic_type: None,
        uuid: None,
        average_color: None,
        ascii_art: None,
    }
}

fn reference_mosaic_rectangles(
    image: &WrappedRgbImage,
    region: &SignRegion,
    relative_slice_tile: f64,
) -> Vec<Rectangle> {
    let mut service = Service::new();
    assert!(matches!(
        service.create_object_session(
            "reference-session",
            BasicParamsInput {
                do_grayscale: false,
                gradient_threshold: 15,
                blur_kernel_size: 3,
                num_mosaic_expansions: 1,
                include_ascii_art: true,
                include_complete_image_ascii: true,
                min_area: 250.0,
                relative_slice_tile_x: relative_slice_tile,
                relative_slice_tile_y: relative_slice_tile,
            },
            ObjectDetectionParamsInput {
                tile_params: TileParamsInput {
                    tile_x: 0.1,
                    tile_y: 0.1,
                },
                bucket_delta: 0.05,
                trace_params: TraceParamsInput { num_skeleton: 18 },
                target_similarity: 0.8,
                do_adjust_similarity: false,
                show_sub_mosaics: true,
            },
            Results::Absolute,
        ),
        CreateObjectSessionResult::Success
    ));

    let surrounding_rectangle = Rectangle::new(
        Vec2D::new(region.left, region.top),
        Vec2D::new(region.right, region.bottom),
    );
    assert!(matches!(
        service.add_object_to_be_detected_as_image(
            "reference-session",
            "scanned-target",
            image,
            surrounding_rectangle,
            Some(5),
        ),
        AddObjectToBeDetectedResult::Success
    ));

    service
        .get_reference_object("reference-session", "scanned-target")
        .expect("reference object getter should find the scanned target")
        .get_mosaics(usize::MAX)
        .into_iter()
        .map(|mosaic| {
            let bounding_box = mosaic
                .get_relative_mosaic()
                .get_mosaic()
                .get_bounding_box()
                .to_global_rectangle();
            Rectangle::new_from_math_rectangle(&bounding_box)
        })
        .collect()
}

fn all_reference_mosaic_rectangles(
    image: &WrappedRgbImage,
    relative_slice_tile: f64,
) -> &'static [Rectangle] {
    let cache = if relative_slice_tile.to_bits() == 0.25_f64.to_bits() {
        &QUARTER_TILE_REFERENCE_MOSAIC_RECTANGLES
    } else if relative_slice_tile.to_bits() == 0.1_f64.to_bits() {
        &TENTH_TILE_REFERENCE_MOSAIC_RECTANGLES
    } else {
        &REFERENCE_MOSAIC_RECTANGLES
    };
    cache
        .get_or_init(|| {
            SIGN_REGIONS
                .iter()
                .flat_map(|region| reference_mosaic_rectangles(image, region, relative_slice_tile))
                .collect()
        })
        .as_slice()
}

fn save_annotated_scanner_regions(
    show_sub_mosaics: bool,
    relative_slice_tile: f64,
    blue_rectangles: &[Rectangle],
) {
    let image = traffic_sign_image();
    for region in &SIGN_REGIONS {
        image.draw_rectangle_outline(
            (
                rounded_coordinate(region.left),
                rounded_coordinate(region.top),
            ),
            (
                rounded_coordinate(region.right),
                rounded_coordinate(region.bottom),
            ),
            [255, 0, 0],
        );
    }
    for rectangle in blue_rectangles {
        image.draw_rectangle_outline(
            (
                rounded_coordinate(rectangle.get_top_left().x),
                rounded_coordinate(rectangle.get_top_left().y),
            ),
            (
                rounded_coordinate(rectangle.get_bottom_right().x),
                rounded_coordinate(rectangle.get_bottom_right().y),
            ),
            [0, 0, 255],
        );
    }

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../video")
        .join(format!(
            "traffic_signs_scan_regions_sub_mosaics_{show_sub_mosaics}_slice_tiles_{relative_slice_tile}.jpg"
        ));
    image
        .save_to_file(path.to_str().expect("annotation path should be UTF-8"))
        .expect("annotated traffic-sign regions should be saved");
}

fn rounded_coordinate(coordinate: f64) -> i32 {
    coordinate
        .round()
        .to_i32()
        .expect("traffic-sign coordinate should fit within i32")
}

fn scan_sign(
    image: &WrappedRgbImage,
    region: &SignRegion,
    show_sub_mosaics: bool,
    relative_slice_tile: f64,
) -> Vec<PreviewRectangle> {
    let preview = ScannedObjectPreview::new(
        Arc::new(Mutex::new(Service::new())),
        basic_params(relative_slice_tile),
        eye_params(),
        object_params(show_sub_mosaics),
        scanner_rectangle(region),
        Some(5),
    )
    .expect("ScanObject preview should configure");
    let frame = image
        .rgb_data()
        .expect("fixture RGB bytes should be available");

    preview
        .set_mat(image.width(), image.height(), frame.clone())
        .expect("scanner should accept the fixture");
    preview
        .toggle_view()
        .expect("scanner region should become the object reference");
    preview
        .set_mat(image.width(), image.height(), frame)
        .expect("object scanner should accept the same fixture");

    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        match preview
            .get_frame_calculation_status()
            .expect("ScanObject status should be available")
        {
            FrameCalculationStatus::Done => break,
            FrameCalculationStatus::NotStarted => {
                panic!("ScanObject frame calculation unexpectedly did not start")
            }
            FrameCalculationStatus::InProgress if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10));
            }
            FrameCalculationStatus::InProgress => {
                panic!("ScanObject frame calculation timed out for {}", region.name)
            }
        }
    }

    preview
        .get_all_rectangles()
        .expect("ScanObject rectangles should be available")
}

fn assert_sign_detection_results(show_sub_mosaics: bool, relative_slice_tile: f64) {
    let image = traffic_sign_image();
    let reference_mosaic_rectangles = all_reference_mosaic_rectangles(&image, relative_slice_tile);
    save_annotated_scanner_regions(
        show_sub_mosaics,
        relative_slice_tile,
        reference_mosaic_rectangles,
    );
    let mut actual_green_counts = Vec::with_capacity(SIGN_REGIONS.len());
    let mut actual_blue_counts = Vec::with_capacity(SIGN_REGIONS.len());

    for region in &SIGN_REGIONS {
        let rectangles = scan_sign(&image, region, show_sub_mosaics, relative_slice_tile);
        actual_green_counts.push(
            rectangles
                .iter()
                .filter(|rectangle| {
                    rectangle.color == PreviewColor::Green
                        && rectangle.mosaic_type == Some(PreviewMosaicType::Object)
                })
                .count(),
        );
        actual_blue_counts.push(
            rectangles
                .iter()
                .filter(|rectangle| rectangle.color == PreviewColor::Blue)
                .count(),
        );
    }

    let expected_green_counts = SIGN_REGIONS.map(|region| region.expected_matches);
    let expected_blue_counts = SIGN_REGIONS.map(|region| {
        if show_sub_mosaics {
            region.expected_sub_mosaics * region.expected_matches
        } else {
            0
        }
    });
    assert_eq!(
        actual_green_counts, expected_green_counts,
        "green object detections with show_sub_mosaics={show_sub_mosaics}"
    );
    assert_eq!(
        actual_blue_counts, expected_blue_counts,
        "blue sub-mosaic rectangles with show_sub_mosaics={show_sub_mosaics}"
    );
    assert_eq!(
        actual_green_counts.iter().sum::<usize>(),
        13,
        "aggregate green object detections"
    );
    assert_eq!(
        actual_blue_counts.iter().sum::<usize>(),
        if show_sub_mosaics { 45 } else { 0 },
        "aggregate blue sub-mosaic rectangles"
    );
}

#[test]
fn scan_object_finds_all_traffic_signs_without_top_level_sub_mosaics() {
    assert_sign_detection_results(false, 1.0);
}

#[test]
fn scan_object_finds_all_traffic_signs_with_top_level_sub_mosaics() {
    assert_sign_detection_results(true, 1.0);
}

#[test]
fn scan_object_finds_all_traffic_signs_without_top_level_sub_mosaics_with_quarter_slice_tiles() {
    assert_sign_detection_results(false, 0.25);
}

#[test]
fn scan_object_finds_all_traffic_signs_with_top_level_sub_mosaics_with_quarter_slice_tiles() {
    assert_sign_detection_results(true, 0.25);
}

#[test]
fn scan_object_finds_all_traffic_signs_without_top_level_sub_mosaics_with_tenth_slice_tiles() {
    assert_sign_detection_results(false, 0.1);
}

#[test]
fn scan_object_finds_all_traffic_signs_with_top_level_sub_mosaics_with_tenth_slice_tiles() {
    assert_sign_detection_results(true, 0.1);
}
