#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use std::env;

use num_traits::ToPrimitive;
use vs_core::math::{
    AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D, Point2D,
    Rectangle2D as MathRectangle, Vec2D,
};
use vs_core::mosaics::{WrappedMosaic, deduce_mosaics};
use vs_core::object_detection::ReferenceObject;
use vs_core::slices::{
    AnnotatedSlice, BasicParams, Rectangle, Slice, SliceLine, SliceMatrix, WrappedRgbImage,
    calculate_slices, find_connected_slices,
};
use vs_core::traced_mosaics::TracedRelativeMosaic;
use vs_core::traces::{Trace, TraceParams, WrappedTrace, set_trace_debug};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReferenceBuildMode {
    FromImage,
    FromSliceMatrix,
}

fn i32_from_f64(value: f64) -> i32 {
    value
        .round()
        .to_i32()
        .expect("fixture coordinate should fit within i32")
}

fn usize_from_f64(value: f64) -> usize {
    value
        .to_usize()
        .expect("fixture coordinate should fit within usize")
}

fn f64_from_usize(value: usize) -> f64 {
    value.to_f64().expect("fixture index should fit within f64")
}

#[derive(Clone, Copy)]
enum SceneShapeKind {
    Square,
    Circle,
    Rectangle,
}

impl SceneShapeKind {
    fn as_str(self) -> &'static str {
        match self {
            SceneShapeKind::Square => "square",
            SceneShapeKind::Circle => "circle",
            SceneShapeKind::Rectangle => "rectangle",
        }
    }
}

#[derive(Clone, Copy)]
struct SceneShapeMarker {
    kind: SceneShapeKind,
    midpoint: Vec2D,
}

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

#[derive(Default, Clone)]
struct ShapesData {
    rectangles: Vec<ColoredTestRectangle>,
    circles: Vec<ColoredTestCircle>,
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

fn object_detection_scene_shapes() -> ShapesData {
    let mut shapes_data = ShapesData::default();
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(5.0, 5.0),
        bottom_right: Vec2D::new(25.0, 25.0),
        color: "green",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(45.0, 5.0),
        bottom_right: Vec2D::new(65.0, 25.0),
        color: "green",
        rotation_angle_degrees: 30.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(85.0, 5.0),
        bottom_right: Vec2D::new(105.0, 25.0),
        color: "green",
        rotation_angle_degrees: 60.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(125.0, 5.0),
        bottom_right: Vec2D::new(155.0, 35.0),
        color: "green",
        rotation_angle_degrees: 90.0,
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(20.0, 155.0),
        radius: 15.0,
        color: "green",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(60.0, 155.0),
        radius: 15.0,
        color: "green",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(100.0, 155.0),
        radius: 15.0,
        color: "green",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(140.0, 155.0),
        radius: 20.0,
        color: "green",
    });
    shapes_data.circles.push(ColoredTestCircle {
        center: Vec2D::new(200.0, 155.0),
        radius: 25.0,
        color: "green",
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(5.0, 385.0),
        bottom_right: Vec2D::new(15.0, 405.0),
        color: "green",
        rotation_angle_degrees: 0.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(25.0, 385.0),
        bottom_right: Vec2D::new(35.0, 405.0),
        color: "green",
        rotation_angle_degrees: 30.0,
    });
    shapes_data.rectangles.push(ColoredTestRectangle {
        top_left: Vec2D::new(55.0, 385.0),
        bottom_right: Vec2D::new(75.0, 425.0),
        color: "green",
        rotation_angle_degrees: 60.0,
    });
    shapes_data
}

fn rectangle_midpoint(rectangle: &ColoredTestRectangle) -> Vec2D {
    Vec2D::new(
        f64::midpoint(rectangle.top_left.x, rectangle.bottom_right.x),
        f64::midpoint(rectangle.top_left.y, rectangle.bottom_right.y),
    )
}

fn classify_rectangle(rectangle: &ColoredTestRectangle) -> SceneShapeKind {
    let width = (rectangle.bottom_right.x - rectangle.top_left.x).abs();
    let height = (rectangle.bottom_right.y - rectangle.top_left.y).abs();
    if (width - height).abs() < f64::EPSILON {
        SceneShapeKind::Square
    } else {
        SceneShapeKind::Rectangle
    }
}

fn scene_shape_markers(shapes_data: &ShapesData) -> Vec<SceneShapeMarker> {
    let rectangle_markers = shapes_data
        .rectangles
        .iter()
        .map(|rectangle| SceneShapeMarker {
            kind: classify_rectangle(rectangle),
            midpoint: rectangle_midpoint(rectangle),
        });
    let circle_markers = shapes_data.circles.iter().map(|circle| SceneShapeMarker {
        kind: SceneShapeKind::Circle,
        midpoint: circle.center,
    });

    rectangle_markers.chain(circle_markers).collect()
}

fn distance_squared(left: Vec2D, right: Vec2D) -> f64 {
    let dx = left.x - right.x;
    let dy = left.y - right.y;
    dx * dx + dy * dy
}

fn classify_scene_mosaic(
    mosaic: &WrappedMosaic,
    scene_markers: &[SceneShapeMarker],
) -> Option<SceneShapeMarker> {
    let center = mosaic.get_center_of_mass();
    let center = Vec2D::new(center.get_x(), center.get_y());
    scene_markers.iter().copied().min_by(|left, right| {
        distance_squared(center, left.midpoint)
            .partial_cmp(&distance_squared(center, right.midpoint))
            .unwrap()
    })
}

fn basic_params() -> BasicParams {
    BasicParams::new(false, 15, 0)
}

fn global_coordinate_system() -> AnonymizedCoordinateSystem {
    AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
        Vec2D::new(0.0, 0.0),
        Vec2D::new(1.0, 0.0),
        Vec2D::new(0.0, 1.0),
    ))
}

fn coordinated_point(x: f64, y: f64) -> CoordinatedPoint2D {
    CoordinatedPoint2D::new(global_coordinate_system(), Vec2D::new(x, y))
}

fn blank_image(width: u32, height: u32) -> WrappedRgbImage {
    WrappedRgbImage::new_with_color(width, height, [0, 0, 0])
}

fn add_horizontal_slice(
    slice_matrix: &mut SliceMatrix,
    line_number: usize,
    start_x: f64,
    end_x: f64,
) {
    let line_number = i32::try_from(line_number).expect("image row should fit within i32");
    let slice = Slice::new(
        &coordinated_point(start_x, f64::from(line_number)),
        &coordinated_point(end_x, f64::from(line_number)),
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
        add_horizontal_slice(&mut slice_matrix, y, start_x, end_x);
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
        let x_offset = (radius * radius - dy * dy).max(0.0).sqrt();
        let start_x = (center.x - x_offset).ceil().max(0.0);
        let end_x = (center.x + x_offset).floor().min(max_x);
        if start_x <= end_x {
            add_horizontal_slice(&mut slice_matrix, y, start_x, end_x);
        }
    }

    slice_matrix
}

fn surrounding_rectangle(image: &WrappedRgbImage) -> Rectangle {
    let width = f64::from(image.width());
    let height = f64::from(image.height());
    Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(width, height))
}

fn deduce_all_mosaics(image: &WrappedRgbImage) -> Vec<TracedRelativeMosaic> {
    let rectangle = surrounding_rectangle(image);
    let slices = calculate_slices(image, rectangle, basic_params());
    let connected_slices = find_connected_slices(&mut slices.clone());
    let surrounding_rectangle = surrounding_rectangle(image);
    let math_rectangle = MathRectangle::new(
        surrounding_rectangle.get_top_left(),
        surrounding_rectangle.get_bottom_right(),
    );
    let trace_params = TraceParams::new(36);
    deduce_mosaics(connected_slices, 0.0, &math_rectangle)
        .into_iter()
        .map(|mosaic| TracedRelativeMosaic::new(mosaic, trace_params))
        .collect()
}

fn deduce_mosaic_at_position(
    image: &WrappedRgbImage,
    position: Vec2D,
) -> Option<TracedRelativeMosaic> {
    deduce_all_mosaics(image)
        .into_iter()
        .find(|traced_relative| {
            traced_relative
                .get_relative_mosaic()
                .get_mosaic()
                .contains_global_point_fast(&Point2D::new(position))
        })
}

fn reference_object_from_slice_matrices(
    id: &str,
    slice_matrices: Vec<SliceMatrix>,
    trace_params: TraceParams,
    math_rectangle: &MathRectangle,
) -> ReferenceObject {
    ReferenceObject::new(
        id.to_string(),
        deduce_mosaics(slice_matrices, 0.0, math_rectangle)
            .into_iter()
            .map(|mosaic| TracedRelativeMosaic::new(mosaic, trace_params))
            .collect(),
    )
}

fn single_reference_object_from_image(
    image: &WrappedRgbImage,
    position: Vec2D,
    id: &str,
) -> ReferenceObject {
    ReferenceObject::new(
        id.to_string(),
        vec![deduce_mosaic_at_position(image, position).unwrap()],
    )
}

fn trace_cpp_square_reference_object(mode: ReferenceBuildMode) -> ReferenceObject {
    match mode {
        ReferenceBuildMode::FromImage => {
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

            single_reference_object_from_image(&reference_image, Vec2D::new(20.0, 20.0), "square")
        }
        ReferenceBuildMode::FromSliceMatrix => reference_object_from_slice_matrices(
            "square",
            vec![rectangle_slice_matrix(
                50,
                50,
                Vec2D::new(15.0, 15.0),
                Vec2D::new(35.0, 35.0),
            )],
            TraceParams::new(36),
            &MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(50.0, 50.0)),
        ),
    }
}

fn trace_cpp_circle_reference_object(mode: ReferenceBuildMode) -> ReferenceObject {
    match mode {
        ReferenceBuildMode::FromImage => {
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

            single_reference_object_from_image(&reference_image, Vec2D::new(25.0, 25.0), "circle")
        }
        ReferenceBuildMode::FromSliceMatrix => reference_object_from_slice_matrices(
            "circle",
            vec![circle_slice_matrix(50, 50, Vec2D::new(25.0, 25.0), 25.0)],
            TraceParams::new(36),
            &MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(50.0, 50.0)),
        ),
    }
}

fn trace_cpp_rectangle_reference_object(mode: ReferenceBuildMode) -> ReferenceObject {
    match mode {
        ReferenceBuildMode::FromImage => {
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
            )
        }
        ReferenceBuildMode::FromSliceMatrix => reference_object_from_slice_matrices(
            "rectangle",
            vec![rectangle_slice_matrix(
                50,
                50,
                Vec2D::new(15.0, 15.0),
                Vec2D::new(25.0, 35.0),
            )],
            TraceParams::new(36),
            &MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(50.0, 50.0)),
        ),
    }
}

fn reference_object_methods_reference_object() -> ReferenceObject {
    let image = create_test_image_with_shapes(
        &ShapesData {
            rectangles: vec![
                ColoredTestRectangle {
                    top_left: Vec2D::new(5.0, 5.0),
                    bottom_right: Vec2D::new(25.0, 25.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
                ColoredTestRectangle {
                    top_left: Vec2D::new(35.0, 10.0),
                    bottom_right: Vec2D::new(45.0, 20.0),
                    color: "white",
                    rotation_angle_degrees: 0.0,
                },
            ],
            circles: Vec::new(),
        },
        60,
        40,
    );
    let large = deduce_mosaic_at_position(&image, Vec2D::new(15.0, 15.0)).unwrap();
    let small = deduce_mosaic_at_position(&image, Vec2D::new(40.0, 15.0)).unwrap();
    ReferenceObject::new("ref-id".to_string(), vec![small, large])
}

fn pair_reference_object(mode: ReferenceBuildMode) -> ReferenceObject {
    match mode {
        ReferenceBuildMode::FromImage => {
            let reference_image = create_test_image_with_shapes(
                &ShapesData {
                    rectangles: vec![
                        ColoredTestRectangle {
                            top_left: Vec2D::new(10.0, 10.0),
                            bottom_right: Vec2D::new(30.0, 30.0),
                            color: "green",
                            rotation_angle_degrees: 0.0,
                        },
                        ColoredTestRectangle {
                            top_left: Vec2D::new(50.0, 10.0),
                            bottom_right: Vec2D::new(70.0, 30.0),
                            color: "green",
                            rotation_angle_degrees: 0.0,
                        },
                    ],
                    circles: Vec::new(),
                },
                1000,
                1000,
            );

            ReferenceObject::new(
                "pair".to_string(),
                vec![
                    deduce_mosaic_at_position(&reference_image, Vec2D::new(20.0, 20.0)).unwrap(),
                    deduce_mosaic_at_position(&reference_image, Vec2D::new(60.0, 20.0)).unwrap(),
                ],
            )
        }
        ReferenceBuildMode::FromSliceMatrix => reference_object_from_slice_matrices(
            "pair",
            vec![
                rectangle_slice_matrix(1000, 1000, Vec2D::new(10.0, 10.0), Vec2D::new(30.0, 30.0)),
                rectangle_slice_matrix(1000, 1000, Vec2D::new(50.0, 10.0), Vec2D::new(70.0, 30.0)),
            ],
            TraceParams::new(36),
            &MathRectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(1000.0, 1000.0)),
        ),
    }
}

fn print_reference_object_trace(
    name: &str,
    shape_description: &str,
    reference_object: &ReferenceObject,
    params: TraceParams,
) {
    println!("=== {name} ===");
    println!("reference id: {}", reference_object.get_id());
    println!("reference shape: {shape_description}");
    println!(
        "mosaic count: {}",
        reference_object.get_mosaics(usize::MAX).len()
    );

    for (index, mosaic) in reference_object
        .get_mosaics(usize::MAX)
        .iter()
        .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
        .enumerate()
    {
        let bounding_box = mosaic.get_bounding_box().to_global_rectangle();
        let center = mosaic.get_center_of_mass();
        println!(
            "mosaic[{index}] area={:.8} bbox=(({:.8}, {:.8}), ({:.8}, {:.8})) center=({:.8}, {:.8})",
            mosaic.get_area(),
            bounding_box.get_top_left().x,
            bounding_box.get_top_left().y,
            bounding_box.get_bottom_right().x,
            bounding_box.get_bottom_right().y,
            center.get_x(),
            center.get_y(),
        );
    }

    let mosaics: Vec<_> = reference_object
        .get_mosaics(usize::MAX)
        .into_iter()
        .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
        .collect();
    let mut trace = Trace::new_from_mosaics(&mosaics, params);
    println!("{}", trace.dump_details());
}

fn print_reference_object_image_similarities(build_mode: ReferenceBuildMode) {
    let shapes_data = object_detection_scene_shapes();
    let scene_markers = scene_shape_markers(&shapes_data);
    let image = create_test_image_with_shapes(&shapes_data, 1000, 1000);
    let scene_mosaics = deduce_all_mosaics(&image);
    let reference_methods_object = reference_object_methods_reference_object();
    let square_object = trace_cpp_square_reference_object(build_mode);
    let circle_object = trace_cpp_circle_reference_object(build_mode);
    let rectangle_object = trace_cpp_rectangle_reference_object(build_mode);
    let pair_object = pair_reference_object(build_mode);
    let reference_cases = vec![
        (
            "reference_object_methods_return_id_surrounding_box_and_relative_rectangle",
            "Square(10, 10) with Square(20, 20)",
            &reference_methods_object,
            TraceParams::new(36),
        ),
        (
            "detect_objects_finds_square_results_from_trace_cpp_scene",
            "Square(20, 20)",
            &square_object,
            TraceParams::new(36),
        ),
        (
            "detect_objects_finds_circle_results_from_trace_cpp_scene",
            "Circle(radius=25)",
            &circle_object,
            TraceParams::new(36),
        ),
        (
            "detect_objects_finds_rectangle_results_from_trace_cpp_scene",
            "Rectangle(10, 20)",
            &rectangle_object,
            TraceParams::new(36),
        ),
        (
            "detect_objects_with_two_reference_mosaics_respects_relative_layout",
            "Square(20, 20) with Square(20, 20)",
            &pair_object,
            TraceParams::new(24),
        ),
    ];

    println!("=== compare-to-image ===");
    println!("scene mosaic count: {}", scene_mosaics.len());

    for (reference_name, shape_description, reference_object, params) in reference_cases {
        println!("reference: {reference_name}");
        println!("reference shape: {shape_description}");

        let reference_mosaics: Vec<_> = reference_object
            .get_mosaics(usize::MAX)
            .into_iter()
            .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
            .collect();
        let reference_trace =
            WrappedTrace::new(Trace::new_from_mosaics(&reference_mosaics, params));

        for (mosaic_index, mosaic) in scene_mosaics.iter().enumerate() {
            let mosaic_trace = mosaic.get_trace();
            let similarity = reference_trace.compare_with(
                vs_core::traces::ComparisonParams::new(0.85, true),
                mosaic_trace,
            );
            let bounding_box = mosaic
                .get_relative_mosaic()
                .get_mosaic()
                .get_bounding_box()
                .to_global_rectangle();
            let center = mosaic
                .get_relative_mosaic()
                .get_mosaic()
                .get_center_of_mass();
            let scene_shape =
                classify_scene_mosaic(&mosaic.get_relative_mosaic().get_mosaic(), &scene_markers)
                    .unwrap();
            println!(
                "  scene_mosaic[{mosaic_index}] similarity={similarity:.8} shape={} midpoint=({:.8}, {:.8}) area={:.8} bbox=(({:.8}, {:.8}), ({:.8}, {:.8}))",
                scene_shape.kind.as_str(),
                center.get_x(),
                center.get_y(),
                mosaic.get_relative_mosaic().get_mosaic().get_area(),
                bounding_box.get_top_left().x,
                bounding_box.get_top_left().y,
                bounding_box.get_bottom_right().x,
                bounding_box.get_bottom_right().y,
            );
        }
    }
}

fn reference_cases(
    build_mode: ReferenceBuildMode,
) -> Vec<(&'static str, &'static str, ReferenceObject, TraceParams)> {
    vec![
        (
            "reference_object_methods_return_id_surrounding_box_and_relative_rectangle",
            "Square(10, 10) with Square(20, 20)",
            reference_object_methods_reference_object(),
            TraceParams::new(36),
        ),
        (
            "detect_objects_finds_square_results_from_trace_cpp_scene",
            "Square(20, 20)",
            trace_cpp_square_reference_object(build_mode),
            TraceParams::new(36),
        ),
        (
            "detect_objects_finds_circle_results_from_trace_cpp_scene",
            "Circle(radius=25)",
            trace_cpp_circle_reference_object(build_mode),
            TraceParams::new(36),
        ),
        (
            "detect_objects_finds_rectangle_results_from_trace_cpp_scene",
            "Rectangle(10, 20)",
            trace_cpp_rectangle_reference_object(build_mode),
            TraceParams::new(36),
        ),
        (
            "detect_objects_with_two_reference_mosaics_respects_relative_layout",
            "Square(20, 20) with Square(20, 20)",
            pair_reference_object(build_mode),
            TraceParams::new(24),
        ),
    ]
}

fn print_reference_object_cross_similarities(build_mode: ReferenceBuildMode) {
    let reference_cases = reference_cases(build_mode);
    let comparison_params = TraceParams::new(36);

    println!("=== compare-reference-objects ===");
    println!("reference count: {}", reference_cases.len());

    for (left_index, (left_name, left_shape, left_reference_object, _)) in
        reference_cases.iter().enumerate()
    {
        println!(
            "left_reference[{left_index}]: {left_name} shape={left_shape} mosaic_count={}",
            left_reference_object.get_mosaics(usize::MAX).len(),
        );
        let left_mosaics: Vec<_> = left_reference_object
            .get_mosaics(usize::MAX)
            .into_iter()
            .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
            .collect();
        let mut left_trace = Trace::new_from_mosaics(&left_mosaics, comparison_params);

        for (right_index, (right_name, right_shape, right_reference_object, _)) in
            reference_cases.iter().enumerate()
        {
            let right_mosaics: Vec<_> = right_reference_object
                .get_mosaics(usize::MAX)
                .into_iter()
                .map(|mosaic| mosaic.get_relative_mosaic().get_mosaic())
                .collect();
            let mut right_trace = Trace::new_from_mosaics(&right_mosaics, comparison_params);
            println!(
                "compare reference[{left_index}]={left_name} ({left_shape}) with reference[{right_index}]={right_name} ({right_shape})",
            );
            let similarity = left_trace.compare_with(
                vs_core::traces::ComparisonParams::new(0.85, true),
                &mut right_trace,
            );
            println!("  similarity={similarity:.8}");
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let build_mode = if args.iter().any(|arg| arg == "--deduce-from-slice-matrix") {
        ReferenceBuildMode::FromSliceMatrix
    } else {
        ReferenceBuildMode::FromImage
    };
    let compare_to_image = args.iter().any(|arg| arg == "--compare-to-image");
    let compare_reference_objects = args.iter().any(|arg| arg == "--compare-reference-objects");

    set_trace_debug(compare_reference_objects);

    print_reference_object_trace(
        "reference_object_methods_return_id_surrounding_box_and_relative_rectangle",
        "Square(10, 10) with Square(20, 20)",
        &reference_object_methods_reference_object(),
        TraceParams::new(36),
    );
    print_reference_object_trace(
        "detect_objects_finds_square_results_from_trace_cpp_scene",
        "Square(20, 20)",
        &trace_cpp_square_reference_object(build_mode),
        TraceParams::new(36),
    );
    print_reference_object_trace(
        "detect_objects_finds_circle_results_from_trace_cpp_scene",
        "Circle(radius=25)",
        &trace_cpp_circle_reference_object(build_mode),
        TraceParams::new(36),
    );
    print_reference_object_trace(
        "detect_objects_finds_rectangle_results_from_trace_cpp_scene",
        "Rectangle(10, 20)",
        &trace_cpp_rectangle_reference_object(build_mode),
        TraceParams::new(36),
    );
    print_reference_object_trace(
        "detect_objects_with_two_reference_mosaics_respects_relative_layout",
        "Square(20, 20) with Square(20, 20)",
        &pair_reference_object(build_mode),
        TraceParams::new(24),
    );

    if compare_to_image {
        print_reference_object_image_similarities(build_mode);
    }

    if compare_reference_objects {
        print_reference_object_cross_similarities(build_mode);
    }
}
