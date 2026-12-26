#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use num_traits::ToPrimitive;
use vs_core::bucketed_mosaics::BucketedMosaics;
use vs_core::eye::TileParams;
use vs_core::math::Rectangle2D as MathRectangle;
use vs_core::math::Vec2D;
use vs_core::mosaics::{ColoredRectangle, Results, deduce_mosaics_par};
use vs_core::object_detection::{ObjectDetectionParams, ReferenceObject, detect_objects};
use vs_core::slices::{BasicParams, Color, Rectangle, WrappedRgbImage};
use vs_core::traced_mosaics::TracedRelativeMosaic;
use vs_core::traces::TraceParams;
use vs_math2d::math::Point2D;

const EPSILON: f64 = 1e-8;

#[derive(Clone)]
struct ColoredTestRectangle {
    top_left: Vec2D,
    bottom_right: Vec2D,
    color: &'static str,
    rotation_angle_degrees: f64,
}

#[derive(Clone)]
struct ColoredTestCircle {
    center: Vec2D,
    radius: f64,
    color: &'static str,
}

fn i32_from_f64(value: f64) -> i32 {
    value
        .round()
        .to_i32()
        .expect("fixture coordinate should fit within i32")
}

#[derive(Default, Clone)]
struct ShapesData {
    rectangles: Vec<ColoredTestRectangle>,
    circles: Vec<ColoredTestCircle>,
}

fn assert_float_eq(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() <= EPSILON,
        "expected {expected}, got {actual}"
    );
}

fn rgb_from_name(color: &str) -> [u8; 3] {
    match color {
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        _ => [255, 255, 255],
    }
}

fn rotated_rectangle_vertices(rectangle: &ColoredTestRectangle) -> [(i32, i32); 4] {
    let center_x = f64::midpoint(rectangle.top_left.x, rectangle.bottom_right.x);
    let center_y = f64::midpoint(rectangle.top_left.y, rectangle.bottom_right.y);
    let half_width = (rectangle.bottom_right.x - rectangle.top_left.x) / 2.0;
    let half_height = (rectangle.bottom_right.y - rectangle.top_left.y) / 2.0;
    let angle = rectangle.rotation_angle_degrees.to_radians();
    let cos_angle = angle.cos();
    let sin_angle = angle.sin();
    let corners = [
        (-half_width, -half_height),
        (half_width, -half_height),
        (half_width, half_height),
        (-half_width, half_height),
    ];

    corners.map(|(local_x, local_y)| {
        let rotated_x = center_x + local_x * cos_angle - local_y * sin_angle;
        let rotated_y = center_y + local_x * sin_angle + local_y * cos_angle;
        (i32_from_f64(rotated_x), i32_from_f64(rotated_y))
    })
}

fn fill_rotated_rectangle(image: &WrappedRgbImage, rectangle: &ColoredTestRectangle) {
    image.fill_polygon(
        &rotated_rectangle_vertices(rectangle),
        rgb_from_name(rectangle.color),
    );
}

fn fill_circle(image: &WrappedRgbImage, circle: &ColoredTestCircle) {
    image.fill_circle(
        (i32_from_f64(circle.center.x), i32_from_f64(circle.center.y)),
        i32_from_f64(circle.radius),
        rgb_from_name(circle.color),
    );
}

fn create_test_image_with_shapes(
    shapes_data: &ShapesData,
    width: u32,
    height: u32,
) -> WrappedRgbImage {
    let image = WrappedRgbImage::new_with_color(width, height, [0, 0, 0]);
    for rectangle in &shapes_data.rectangles {
        fill_rotated_rectangle(&image, rectangle);
    }
    for circle in &shapes_data.circles {
        fill_circle(&image, circle);
    }
    image
}

fn generate_shape_data() -> ShapesData {
    let mut shapes_data = ShapesData::default();
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(5.0, 5.0),
        bottom_right: Vec2D::new(25.0, 25.0),
        color: "green",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(35.0, 5.0),
        bottom_right: Vec2D::new(55.0, 25.0),
        color: "green",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(65.0, 5.0),
        bottom_right: Vec2D::new(85.0, 25.0),
        color: "green",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(95.0, 5.0),
        bottom_right: Vec2D::new(125.0, 35.0),
        color: "green",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(20.0, 55.0),
        radius: 15.0,
        color: "red",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(60.0, 55.0),
        radius: 15.0,
        color: "red",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(100.0, 55.0),
        radius: 15.0,
        color: "red",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(140.0, 55.0),
        radius: 20.0,
        color: "red",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(200.0, 55.0),
        radius: 25.0,
        color: "red",
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(5.0, 85.0),
        bottom_right: Vec2D::new(15.0, 105.0),
        color: "blue",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(25.0, 85.0),
        bottom_right: Vec2D::new(35.0, 105.0),
        color: "blue",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(55.0, 85.0),
        bottom_right: Vec2D::new(75.0, 125.0),
        color: "blue",
        rotation_angle_degrees: 60.0,
    });
    shapes_data
}

fn surrounding_rectangle(image: &WrappedRgbImage) -> Rectangle {
    let width = f64::from(image.width());
    let height = f64::from(image.height());
    Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(width, height))
}

fn deduce_all_mosaics(
    image: &WrappedRgbImage,
    do_grayscale: bool,
    relative_slice_tile: f64,
) -> Vec<TracedRelativeMosaic> {
    let trace_params = TraceParams::new(12);
    let rectangle = surrounding_rectangle(image);
    let math_rectangle = MathRectangle::new(rectangle.get_top_left(), rectangle.get_bottom_right());
    let params = BasicParams::new(do_grayscale, 15, 0)
        .with_relative_slice_tiles(relative_slice_tile, relative_slice_tile);
    deduce_mosaics_par(image, params, &math_rectangle)
        .expect("mosaic deduction should succeed")
        .into_iter()
        .map(|mosaic| TracedRelativeMosaic::new(mosaic, trace_params))
        .collect()
}

fn deduce_mosaic_at_position(
    image: &WrappedRgbImage,
    position: Vec2D,
    do_grayscale: bool,
    relative_slice_tile: f64,
) -> Option<TracedRelativeMosaic> {
    deduce_all_mosaics(image, do_grayscale, relative_slice_tile)
        .into_iter()
        .find(|mosaic| {
            mosaic
                .get_relative_mosaic()
                .get_mosaic()
                .contains_global_point_fast(&Point2D::new(position))
        })
}

fn build_bucketed_mosaics(
    image: &WrappedRgbImage,
    tile_params: TileParams,
    bucket_delta: f64,
    do_grayscale: bool,
) -> BucketedMosaics {
    let mut bucketed = BucketedMosaics::new(tile_params, bucket_delta);
    for mosaic in deduce_all_mosaics(image, do_grayscale, 1.0) {
        bucketed.add_mosaic(&mosaic);
    }
    bucketed
}

fn extract_center_y(rectangle: &Rectangle) -> f64 {
    f64::midpoint(rectangle.get_top_left().y, rectangle.get_bottom_right().y)
}

fn assert_all_green(results: &[ColoredRectangle]) {
    assert!(!results.is_empty());
    for result in results {
        assert!(result.get_color() == Color::Green);
        assert!(!result.get_mosaics().is_empty());
    }
}

fn standard_detection_params(target_similarity: f64) -> ObjectDetectionParams {
    ObjectDetectionParams::new(
        TileParams::new(0.2, 0.2),
        0.1,
        TraceParams::new(36),
        target_similarity,
        true,
        true,
    )
}

fn single_reference_object_from_image(
    image: &WrappedRgbImage,
    position: Vec2D,
    id: &str,
    do_grayscale: bool,
    relative_slice_tile: f64,
) -> ReferenceObject {
    ReferenceObject::new(
        id.to_string(),
        vec![
            deduce_mosaic_at_position(image, position, do_grayscale, relative_slice_tile).unwrap(),
        ],
    )
}

fn trace_cpp_square_reference_object(
    do_grayscale: bool,
    relative_slice_tile: f64,
) -> ReferenceObject {
    let reference_image = create_test_image_with_shapes(
        &ShapesData {
            rectangles: vec![ColoredTestRectangle {
                top_left: Vec2D::new(15.0, 15.0),
                bottom_right: Vec2D::new(35.0, 35.0),
                color: "red",
                rotation_angle_degrees: 0.0,
            }],
            circles: Vec::new(),
        },
        50,
        50,
    );

    single_reference_object_from_image(
        &reference_image,
        Vec2D::new(20.0, 20.0),
        "square",
        do_grayscale,
        relative_slice_tile,
    )
}

fn trace_cpp_circle_reference_object(
    do_grayscale: bool,
    relative_slice_tile: f64,
) -> ReferenceObject {
    let reference_image = create_test_image_with_shapes(
        &ShapesData {
            rectangles: Vec::new(),
            circles: vec![ColoredTestCircle {
                center: Vec2D::new(25.0, 25.0),
                radius: 25.0,
                color: "red",
            }],
        },
        50,
        50,
    );

    single_reference_object_from_image(
        &reference_image,
        Vec2D::new(25.0, 25.0),
        "circle",
        do_grayscale,
        relative_slice_tile,
    )
}

fn trace_cpp_rectangle_reference_object(
    do_grayscale: bool,
    relative_slice_tile: f64,
) -> ReferenceObject {
    let reference_image = create_test_image_with_shapes(
        &ShapesData {
            rectangles: vec![ColoredTestRectangle {
                top_left: Vec2D::new(15.0, 15.0),
                bottom_right: Vec2D::new(25.0, 35.0),
                color: "red",
                rotation_angle_degrees: 0.0,
            }],
            circles: Vec::new(),
        },
        50,
        50,
    );

    single_reference_object_from_image(
        &reference_image,
        Vec2D::new(20.0, 20.0),
        "rectangle",
        do_grayscale,
        relative_slice_tile,
    )
}

fn assert_detect_objects_finds_square_results_from_trace_cpp_scene(
    do_grayscale: bool,
    relative_slice_tile: f64,
) {
    let scene = create_test_image_with_shapes(&generate_shape_data(), 300, 300);
    let reference = trace_cpp_square_reference_object(do_grayscale, relative_slice_tile);
    let bucketed = build_bucketed_mosaics(&scene, TileParams::new(0.2, 0.2), 0.5, do_grayscale);
    let results = detect_objects(
        &reference,
        &bucketed,
        standard_detection_params(0.8),
        surrounding_rectangle(&scene),
        Results::Absolute,
    );

    assert_eq!(results.len(), 4);
    assert_all_green(&results);
    for result in &results {
        let center_y = extract_center_y(&result.get_rectangle());
        assert!((5.0..=35.0).contains(&center_y));
    }
}

fn assert_detect_objects_finds_circle_results_from_trace_cpp_scene(
    do_grayscale: bool,
    relative_slice_tile: f64,
) {
    let scene = create_test_image_with_shapes(&generate_shape_data(), 300, 300);
    let reference = trace_cpp_circle_reference_object(do_grayscale, relative_slice_tile);
    let bucketed = build_bucketed_mosaics(&scene, TileParams::new(0.2, 0.2), 0.5, do_grayscale);
    let results = detect_objects(
        &reference,
        &bucketed,
        standard_detection_params(0.7),
        surrounding_rectangle(&scene),
        Results::Absolute,
    );

    assert_eq!(results.len(), 5);
    assert_all_green(&results);
    for result in &results {
        let center_y = extract_center_y(&result.get_rectangle());
        assert!((45.0..=85.0).contains(&center_y));
    }
}

fn assert_detect_objects_finds_rectangle_results_from_trace_cpp_scene(
    do_grayscale: bool,
    relative_slice_tile: f64,
) {
    let scene = create_test_image_with_shapes(&generate_shape_data(), 300, 300);
    let reference = trace_cpp_rectangle_reference_object(do_grayscale, relative_slice_tile);
    let bucketed = build_bucketed_mosaics(&scene, TileParams::new(0.2, 0.2), 0.5, do_grayscale);
    let results = detect_objects(
        &reference,
        &bucketed,
        standard_detection_params(0.8),
        surrounding_rectangle(&scene),
        Results::Absolute,
    );

    assert_eq!(results.len(), 3);
    assert_all_green(&results);
    for result in &results {
        let center_y = extract_center_y(&result.get_rectangle());
        assert!((85.0..=115.0).contains(&center_y));
    }
}

fn assert_detect_objects_with_two_reference_mosaics_respects_relative_layout(
    do_grayscale: bool,
    relative_slice_tile: f64,
) {
    let reference_image = create_test_image_with_shapes(
        &ShapesData {
            rectangles: vec![
                ColoredTestRectangle {
                    top_left: Vec2D::new(10.0, 10.0),
                    bottom_right: Vec2D::new(30.0, 30.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
                ColoredTestRectangle {
                    top_left: Vec2D::new(50.0, 10.0),
                    bottom_right: Vec2D::new(70.0, 30.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
            ],
            circles: Vec::new(),
        },
        80,
        50,
    );
    let reference = ReferenceObject::new(
        "pair".to_string(),
        vec![
            deduce_mosaic_at_position(
                &reference_image,
                Vec2D::new(20.0, 20.0),
                do_grayscale,
                relative_slice_tile,
            )
            .unwrap(),
            deduce_mosaic_at_position(
                &reference_image,
                Vec2D::new(60.0, 20.0),
                do_grayscale,
                relative_slice_tile,
            )
            .unwrap(),
        ],
    );
    let scene = create_test_image_with_shapes(
        &ShapesData {
            rectangles: vec![
                ColoredTestRectangle {
                    top_left: Vec2D::new(10.0, 10.0),
                    bottom_right: Vec2D::new(30.0, 30.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
                ColoredTestRectangle {
                    top_left: Vec2D::new(50.0, 10.0),
                    bottom_right: Vec2D::new(70.0, 30.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
                ColoredTestRectangle {
                    top_left: Vec2D::new(100.0, 10.0),
                    bottom_right: Vec2D::new(120.0, 30.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
                ColoredTestRectangle {
                    top_left: Vec2D::new(140.0, 10.0),
                    bottom_right: Vec2D::new(160.0, 30.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
                ColoredTestRectangle {
                    top_left: Vec2D::new(100.0, 50.0),
                    bottom_right: Vec2D::new(116.0, 66.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
            ],
            circles: Vec::new(),
        },
        180,
        100,
    );
    let bucketed = build_bucketed_mosaics(&scene, TileParams::new(0.25, 0.25), 0.5, do_grayscale);
    let results = detect_objects(
        &reference,
        &bucketed,
        ObjectDetectionParams::new(
            TileParams::new(0.25, 0.25),
            0.5,
            TraceParams::new(24),
            0.8,
            true,
            true,
        ),
        surrounding_rectangle(&scene),
        Results::Absolute,
    );

    assert_eq!(results.len(), 4);
    assert_all_green(&results);
    let mut centers: Vec<f64> = results
        .iter()
        .map(|result| extract_center_y(&result.get_rectangle()))
        .collect();
    centers.sort_by(|left, right| left.partial_cmp(right).unwrap());
    assert_float_eq(centers[0], 20.0);
    assert_float_eq(centers[centers.len() - 1], 20.0);
}

macro_rules! grayscale_theory {
    ($test_name:ident, $assertion:ident, $do_grayscale:expr) => {
        #[test]
        fn $test_name() {
            $assertion($do_grayscale, 1.0);
        }
    };
}

macro_rules! quarter_slice_tiles_theory {
    ($test_name:ident, $assertion:ident, $do_grayscale:expr) => {
        #[test]
        fn $test_name() {
            $assertion($do_grayscale, 0.25);
        }
    };
}

macro_rules! tenth_slice_tiles_theory {
    ($test_name:ident, $assertion:ident, $do_grayscale:expr) => {
        #[test]
        fn $test_name() {
            $assertion($do_grayscale, 0.1);
        }
    };
}

grayscale_theory!(
    detect_objects_finds_square_results_from_trace_cpp_scene_without_grayscale,
    assert_detect_objects_finds_square_results_from_trace_cpp_scene,
    false
);
grayscale_theory!(
    detect_objects_finds_square_results_from_trace_cpp_scene_with_grayscale,
    assert_detect_objects_finds_square_results_from_trace_cpp_scene,
    true
);
grayscale_theory!(
    detect_objects_finds_circle_results_from_trace_cpp_scene_without_grayscale,
    assert_detect_objects_finds_circle_results_from_trace_cpp_scene,
    false
);
grayscale_theory!(
    detect_objects_finds_circle_results_from_trace_cpp_scene_with_grayscale,
    assert_detect_objects_finds_circle_results_from_trace_cpp_scene,
    true
);
grayscale_theory!(
    detect_objects_finds_rectangle_results_from_trace_cpp_scene_without_grayscale,
    assert_detect_objects_finds_rectangle_results_from_trace_cpp_scene,
    false
);
grayscale_theory!(
    detect_objects_finds_rectangle_results_from_trace_cpp_scene_with_grayscale,
    assert_detect_objects_finds_rectangle_results_from_trace_cpp_scene,
    true
);
grayscale_theory!(
    detect_objects_with_two_reference_mosaics_respects_relative_layout_without_grayscale,
    assert_detect_objects_with_two_reference_mosaics_respects_relative_layout,
    false
);
grayscale_theory!(
    detect_objects_with_two_reference_mosaics_respects_relative_layout_with_grayscale,
    assert_detect_objects_with_two_reference_mosaics_respects_relative_layout,
    true
);

quarter_slice_tiles_theory!(
    detect_objects_finds_square_results_from_trace_cpp_scene_without_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_finds_square_results_from_trace_cpp_scene,
    false
);
quarter_slice_tiles_theory!(
    detect_objects_finds_square_results_from_trace_cpp_scene_with_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_finds_square_results_from_trace_cpp_scene,
    true
);
quarter_slice_tiles_theory!(
    detect_objects_finds_circle_results_from_trace_cpp_scene_without_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_finds_circle_results_from_trace_cpp_scene,
    false
);
quarter_slice_tiles_theory!(
    detect_objects_finds_circle_results_from_trace_cpp_scene_with_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_finds_circle_results_from_trace_cpp_scene,
    true
);
quarter_slice_tiles_theory!(
    detect_objects_finds_rectangle_results_from_trace_cpp_scene_without_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_finds_rectangle_results_from_trace_cpp_scene,
    false
);
quarter_slice_tiles_theory!(
    detect_objects_finds_rectangle_results_from_trace_cpp_scene_with_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_finds_rectangle_results_from_trace_cpp_scene,
    true
);
quarter_slice_tiles_theory!(
    detect_objects_with_two_reference_mosaics_respects_relative_layout_without_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_with_two_reference_mosaics_respects_relative_layout,
    false
);
quarter_slice_tiles_theory!(
    detect_objects_with_two_reference_mosaics_respects_relative_layout_with_grayscale_with_quarter_slice_tiles,
    assert_detect_objects_with_two_reference_mosaics_respects_relative_layout,
    true
);

tenth_slice_tiles_theory!(
    detect_objects_finds_square_results_from_trace_cpp_scene_without_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_finds_square_results_from_trace_cpp_scene,
    false
);
tenth_slice_tiles_theory!(
    detect_objects_finds_square_results_from_trace_cpp_scene_with_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_finds_square_results_from_trace_cpp_scene,
    true
);
tenth_slice_tiles_theory!(
    detect_objects_finds_circle_results_from_trace_cpp_scene_without_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_finds_circle_results_from_trace_cpp_scene,
    false
);
tenth_slice_tiles_theory!(
    detect_objects_finds_circle_results_from_trace_cpp_scene_with_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_finds_circle_results_from_trace_cpp_scene,
    true
);
tenth_slice_tiles_theory!(
    detect_objects_finds_rectangle_results_from_trace_cpp_scene_without_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_finds_rectangle_results_from_trace_cpp_scene,
    false
);
tenth_slice_tiles_theory!(
    detect_objects_finds_rectangle_results_from_trace_cpp_scene_with_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_finds_rectangle_results_from_trace_cpp_scene,
    true
);
tenth_slice_tiles_theory!(
    detect_objects_with_two_reference_mosaics_respects_relative_layout_without_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_with_two_reference_mosaics_respects_relative_layout,
    false
);
tenth_slice_tiles_theory!(
    detect_objects_with_two_reference_mosaics_respects_relative_layout_with_grayscale_with_tenth_slice_tiles,
    assert_detect_objects_with_two_reference_mosaics_respects_relative_layout,
    true
);
