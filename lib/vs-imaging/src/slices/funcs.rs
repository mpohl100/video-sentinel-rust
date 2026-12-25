#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::{TaggedRatio, Ratio, Tag};
use crate::math::AnonymizedCoordinateSystem;
use crate::math::CoordinateSystem2D;
use crate::math::CoordinatedPoint2D;
use num_traits::ToPrimitive;
use opencv::core::{self, Mat, Point, Size, Vec3b, Vector as CvVector};
use opencv::imgproc;
use opencv::prelude::*;
use vs_math2d::math::Vec2D;
use smallvec::SmallVec;

use super::{
    AnnotatedSlice, BasicParams, GrayPixelReader, PreliminaryAnnotatedSlice, PreliminarySlice,
    Rectangle, RgbPixelReader, Slice, SliceLine, SliceMatrix, WrappedRgbImage,
};

pub(super) fn i32_from_u32(value: u32) -> i32 {
    value
        .to_i32()
        .expect("u32 image dimension should fit within i32")
}

pub(super) fn i32_from_usize(value: usize) -> i32 {
    value.to_i32().expect("usize index should fit within i32")
}

pub(super) fn u32_from_i32(value: i32) -> u32 {
    value
        .to_u32()
        .expect("i32 coordinate should be non-negative")
}

pub(super) fn u32_from_usize(value: usize) -> u32 {
    value.to_u32().expect("usize index should fit within u32")
}

pub(super) fn usize_from_u32(value: u32) -> usize {
    value
        .to_usize()
        .expect("u32 image dimension should fit within usize")
}

pub(super) fn usize_from_f64(value: f64) -> usize {
    value
        .to_usize()
        .expect("f64 coordinate should fit within usize")
}

pub(super) fn f64_from_usize(value: usize) -> f64 {
    value
        .to_f64()
        .expect("usize value should convert losslessly for image coordinates")
}

pub(super) fn f32_from_f64(value: f64) -> f32 {
    value
        .to_f32()
        .expect("polygon coordinate should fit within f32")
}

pub(super) fn point_in_polygon(point: (f64, f64), polygon: &[(i32, i32)]) -> bool {
    if polygon.len() < 3 {
        return false;
    }

    let mut contour = CvVector::<core::Point>::new();
    for &(x, y) in polygon {
        contour.push(core::Point::new(x, y));
    }

    imgproc::point_polygon_test(
        &contour,
        core::Point2f::new(f32_from_f64(point.0), f32_from_f64(point.1)),
        false,
    )
    .is_ok_and(|distance| distance >= 0.0)
}

pub(super) fn rotate_onehundred_eighty_degrees(
    point: Vec2D,
    center: Vec2D,
    x_vec: Vec2D,
    y_vec: Vec2D,
) -> Vec2D {
    let first_mirror = mirror(point, center, x_vec);
    mirror(first_mirror, center, y_vec)
}

pub(super) fn mirror(point: Vec2D, center: Vec2D, direction: Vec2D) -> Vec2D {
    let to_center = point - center;
    let projection_length = to_center.dot(&direction);
    let projection = direction * projection_length;
    point - projection * 2.0
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn compute_smoothed_gradient(
    gray_image: &GrayPixelReader<'_>,
    x: usize,
    y: usize,
) -> i32 {
    let compute_gradient = |x_in: usize, y_in: usize| unsafe {
        let tl = gray_image.value_unchecked(x_in - 1, y_in - 1) as f32;
        let tc = gray_image.value_unchecked(x_in, y_in - 1) as f32;
        let tr = gray_image.value_unchecked(x_in + 1, y_in - 1) as f32;
        let cl = gray_image.value_unchecked(x_in - 1, y_in) as f32;
        let cr = gray_image.value_unchecked(x_in + 1, y_in) as f32;
        let bl = gray_image.value_unchecked(x_in - 1, y_in + 1) as f32;
        let bc = gray_image.value_unchecked(x_in, y_in + 1) as f32;
        let br = gray_image.value_unchecked(x_in + 1, y_in + 1) as f32;

        let sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        let grad_tl_br = br - tl;
        let grad_cl_cr = cr - cl;
        let grad_bl_tr = tr - bl;
        let grad_bc_tc = tc - bc;

        let grad_x = grad_cl_cr + grad_tl_br * sqrt2 + grad_bl_tr * sqrt2;
        let grad_y = -grad_bc_tc + grad_tl_br * sqrt2 - grad_bl_tr * sqrt2;

        (grad_x * grad_x + grad_y * grad_y).sqrt() as i32
    };

    let gradients = [
        compute_gradient(x - 1, y - 1),
        compute_gradient(x, y - 1),
        compute_gradient(x + 1, y - 1),
        compute_gradient(x - 1, y),
        compute_gradient(x, y),
        compute_gradient(x + 1, y),
        compute_gradient(x - 1, y + 1),
        compute_gradient(x, y + 1),
        compute_gradient(x + 1, y + 1),
    ];

    let sum: i32 = gradients.iter().sum();
    sum / 9
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn compute_smoothed_gradient_channel(
    image: &RgbPixelReader<'_>,
    x: usize,
    y: usize,
    channel: usize,
) -> i32 {
    let compute_gradient = |x_in: usize, y_in: usize| unsafe {
        let tl = image.channel_unchecked(x_in, y_in - 1, channel) as f32;
        let tc = image.channel_unchecked(x_in, y_in - 1, channel) as f32;
        let tr = image.channel_unchecked(x_in + 1, y_in - 1, channel) as f32;
        let cl = image.channel_unchecked(x_in - 1, y_in, channel) as f32;
        let cr = image.channel_unchecked(x_in + 1, y_in, channel) as f32;
        let bl = image.channel_unchecked(x_in - 1, y_in + 1, channel) as f32;
        let bc = image.channel_unchecked(x_in, y_in + 1, channel) as f32;
        let br = image.channel_unchecked(x_in + 1, y_in + 1, channel) as f32;

        let sqrt2 = std::f32::consts::FRAC_1_SQRT_2;
        let grad_tl_br = br - tl;
        let grad_cl_cr = cr - cl;
        let grad_bl_tr = tr - bl;
        let grad_bc_tc = tc - bc;

        let grad_x = grad_cl_cr + grad_tl_br * sqrt2 + grad_bl_tr * sqrt2;
        let grad_y = -grad_bc_tc + grad_tl_br * sqrt2 - grad_bl_tr * sqrt2;

        (grad_x * grad_x + grad_y * grad_y).sqrt() as i32
    };

    let gradients = [
        compute_gradient(x - 1, y - 1),
        compute_gradient(x, y - 1),
        compute_gradient(x + 1, y - 1),
        compute_gradient(x - 1, y),
        compute_gradient(x, y),
        compute_gradient(x + 1, y),
        compute_gradient(x - 1, y + 1),
        compute_gradient(x, y + 1),
        compute_gradient(x + 1, y + 1),
    ];

    let sum: i32 = gradients.iter().sum();
    sum / 9
}

pub(super) fn emplace_current_slice(
    current_slice: &mut Option<PreliminaryAnnotatedSlice>,
    current_line: &mut SliceLine,
) {
    if let Some(slice) = current_slice.take() {
        let annotated_slice = AnnotatedSlice::new(
            Slice::new(&slice.get_slice().get_start(), &slice.get_slice().get_end()),
            current_line.get_line_number(),
        );
        // the slices will be sorted and unique by construction here
        current_line.add_unchecked(annotated_slice);
    }
}

#[must_use]
pub fn calculate_slices(
    image: &WrappedRgbImage,
    rectangle: Rectangle,
    params: BasicParams,
) -> SliceMatrix {
    // checkt the rectangle is within the bounds of the image
    if rectangle.top_left().x < 0.0
        || rectangle.top_left().y < 0.0
        || rectangle.bottom_right().x > f64::from(image.width())
        || rectangle.bottom_right().y > f64::from(image.height())
    {
        panic!("Rectangle is out of bounds of the image");
    }

    let processed_image = if params.blur_kernel_size() == 0 {
        image.clone()
    } else {
        let kernel_size = i32::try_from(params.blur_kernel_size())
            .expect("blur kernel size should fit within OpenCV's i32 dimensions");
        let mut blurred_image = Mat::default();
        let source_image = image.get_mat();
        imgproc::blur(
            &*source_image,
            &mut blurred_image,
            Size::new(kernel_size, kernel_size),
            Point::new(-1, -1),
            core::BORDER_DEFAULT,
        )
        .expect("failed to blur RGB image");
        WrappedRgbImage::new(blurred_image)
    };

    let mut slice_matrix = SliceMatrix::new_with_options(
        image.clone(),
        params.num_mosaic_expansions(),
        params.include_ascii_art(),
    );

    if params.do_grayscale() {
        let gray_image = processed_image
            .grayscale_mat()
            .expect("failed to convert image to grayscale");
        let gray_reader =
            GrayPixelReader::new(&gray_image).expect("failed to access grayscale image");
        let mut current_slice = None;
        let global_coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));

        let gradient_threshold = i32::from(params.gradient_threshold());
        for y in usize_from_f64(rectangle.top_left().y) + 2
            ..usize_from_f64(rectangle.bottom_right().y) - 2
        {
            let line_number = i32_from_usize(y);
            let mut current_line = SliceLine::new(line_number, Vec::new());
            for x in usize_from_f64(rectangle.top_left().x) + 2
                ..usize_from_f64(rectangle.bottom_right().x) - 2
            {
                let gradient = compute_smoothed_gradient(&gray_reader, x, y);
                if gradient <= gradient_threshold {
                    if current_slice.is_none() {
                        current_slice = Some(PreliminaryAnnotatedSlice::new(
                            PreliminarySlice::new(
                                CoordinatedPoint2D::new(
                                    global_coordinate_system.clone(),
                                    Vec2D::new(f64_from_usize(x), f64_from_usize(y)),
                                ),
                                CoordinatedPoint2D::new(
                                    global_coordinate_system.clone(),
                                    Vec2D::new(f64_from_usize(x), f64_from_usize(y)),
                                ),
                            ),
                            line_number,
                        ));
                    } else if let Some(slice) = &mut current_slice {
                        *slice = PreliminaryAnnotatedSlice::new(
                            PreliminarySlice::new(
                                slice.slice().get_start(),
                                CoordinatedPoint2D::new(
                                    slice.slice().get_end().get_coordinate_system().clone(),
                                    Vec2D::new(f64_from_usize(x), f64_from_usize(y)),
                                ),
                            ),
                            slice.line_number(),
                        );
                    }
                } else {
                    emplace_current_slice(&mut current_slice, &mut current_line);
                }
            }
            emplace_current_slice(&mut current_slice, &mut current_line);
            slice_matrix.add(current_line);
        }
        slice_matrix
    } else {
        let rgb_reader = RgbPixelReader::new(&processed_image).expect("failed to access RGB image");
        let mut current_slice = None;
        let gradient_threshold = i32::from(params.gradient_threshold());
        for y in usize_from_f64(rectangle.top_left().y) + 2
            ..usize_from_f64(rectangle.bottom_right().y) - 2
        {
            let line_number = i32_from_usize(y);
            let mut current_line = SliceLine::new(line_number, Vec::new());
            for x in usize_from_f64(rectangle.top_left().x) + 2
                ..usize_from_f64(rectangle.bottom_right().x) - 2
            {
                let gradient_0 = compute_smoothed_gradient_channel(&rgb_reader, x, y, 0);
                let gradient_1 = compute_smoothed_gradient_channel(&rgb_reader, x, y, 1);
                let gradient_2 = compute_smoothed_gradient_channel(&rgb_reader, x, y, 2);

                if gradient_0 <= gradient_threshold
                    && gradient_1 <= gradient_threshold
                    && gradient_2 <= gradient_threshold
                {
                    let global_coordinate_system =
                        AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
                            Vec2D::new(0.0, 0.0),
                            Vec2D::new(1.0, 0.0),
                            Vec2D::new(0.0, 1.0),
                        ));
                    if current_slice.is_none() {
                        current_slice = Some(PreliminaryAnnotatedSlice::new(
                            PreliminarySlice::new(
                                CoordinatedPoint2D::new(
                                    global_coordinate_system.clone(),
                                    Vec2D::new(f64_from_usize(x), f64_from_usize(y)),
                                ),
                                CoordinatedPoint2D::new(
                                    global_coordinate_system.clone(),
                                    Vec2D::new(f64_from_usize(x), f64_from_usize(y)),
                                ),
                            ),
                            line_number,
                        ));
                    } else if let Some(slice) = &mut current_slice {
                        *slice = PreliminaryAnnotatedSlice::new(
                            PreliminarySlice::new(
                                slice.slice().get_start(),
                                CoordinatedPoint2D::new(
                                    global_coordinate_system.clone(),
                                    Vec2D::new(f64_from_usize(x), f64_from_usize(y)),
                                ),
                            ),
                            slice.line_number(),
                        );
                    }
                } else {
                    emplace_current_slice(&mut current_slice, &mut current_line);
                }
            }
            emplace_current_slice(&mut current_slice, &mut current_line);
            slice_matrix.add(current_line);
        }
        slice_matrix
    }
}

pub(crate) fn calculate_slices_for_tile(
    source_image: &WrappedRgbImage,
    tile_image: &WrappedRgbImage,
    tile_origin_x: usize,
    tile_origin_y: usize,
    core_rectangle: Rectangle,
    params: BasicParams,
) -> SliceMatrix {
    let tile_width = usize_from_u32(tile_image.width());
    let tile_height = usize_from_u32(tile_image.height());
    let mut tile_matrix = SliceMatrix::new_with_options(
        source_image.clone(),
        params.num_mosaic_expansions(),
        params.include_ascii_art(),
    );
    if tile_width <= 4 || tile_height <= 4 {
        return tile_matrix;
    }

    let tile_rectangle = Rectangle::new(
        Vec2D::new(0.0, 0.0),
        Vec2D::new(f64_from_usize(tile_width), f64_from_usize(tile_height)),
    );
    let local_matrix = calculate_slices(tile_image, tile_rectangle, params);
    let core_top_left = core_rectangle.get_top_left();
    let core_bottom_right = core_rectangle.get_bottom_right();
    let core_left = usize_from_f64(core_top_left.x);
    let core_top = usize_from_f64(core_top_left.y);
    let core_right = usize_from_f64(core_bottom_right.x);
    let core_bottom = usize_from_f64(core_bottom_right.y);
    let image_width = usize_from_u32(source_image.width());
    let image_height = usize_from_u32(source_image.height());
    let (scan_left, scan_top, scan_right, scan_bottom) = tile_scan_bounds(
        core_left,
        core_top,
        core_right,
        core_bottom,
        image_width,
        image_height,
        tile_scan_overlap(params.blur_kernel_size()),
    );

    for local_line in local_matrix.get_slice_lines() {
        let local_y = usize::try_from(local_line.get_line_number())
            .expect("tile scan line numbers should be non-negative");
        let global_y = tile_origin_y + local_y;
        if global_y < scan_top || global_y >= scan_bottom {
            continue;
        }

        let global_line_number = i32_from_usize(global_y);
        let mut global_slices = Vec::new();
        for local_slice in local_line.get_slices() {
            let slice = local_slice.get_slice();
            let global_start_x = tile_origin_x + usize_from_f64(slice.get_start().get_x());
            let global_end_x = tile_origin_x + usize_from_f64(slice.get_end().get_x());
            let start_x = global_start_x.max(scan_left);
            let end_x = global_end_x.min(scan_right.saturating_sub(1));
            if start_x > end_x {
                continue;
            }

            let coordinate_system = slice.get_start().get_coordinate_system().clone();
            let start = CoordinatedPoint2D::new(
                coordinate_system.clone(),
                Vec2D::new(f64_from_usize(start_x), f64_from_usize(global_y)),
            );
            let end = CoordinatedPoint2D::new(
                coordinate_system,
                Vec2D::new(f64_from_usize(end_x), f64_from_usize(global_y)),
            );
            global_slices.push(AnnotatedSlice::new(
                Slice::new(&start, &end),
                global_line_number,
            ));
        }
        tile_matrix.add(SliceLine::new(global_line_number, global_slices));
    }

    tile_matrix
}

pub(crate) fn tile_scan_overlap(blur_kernel_size: u32) -> usize {
    usize::try_from(blur_kernel_size / 2)
        .unwrap_or(usize::MAX)
        .max(2)
}

fn tile_scan_bounds(
    core_left: usize,
    core_top: usize,
    core_right: usize,
    core_bottom: usize,
    image_width: usize,
    image_height: usize,
    overlap: usize,
) -> (usize, usize, usize, usize) {
    (
        core_left.saturating_sub(overlap).max(2),
        core_top.saturating_sub(overlap).max(2),
        core_right
            .saturating_add(overlap)
            .min(image_width.saturating_sub(2)),
        core_bottom
            .saturating_add(overlap)
            .min(image_height.saturating_sub(2)),
    )
}

fn append_mask_run(
    line: &mut SliceLine,
    coordinate_system: &AnonymizedCoordinateSystem,
    start_x: usize,
    end_x: usize,
    y: usize,
    line_number: i32,
) {
    line.add(AnnotatedSlice::new(
        Slice::new(
            &CoordinatedPoint2D::new(
                coordinate_system.clone(),
                Vec2D::new(f64_from_usize(start_x), f64_from_usize(y)),
            ),
            &CoordinatedPoint2D::new(
                coordinate_system.clone(),
                Vec2D::new(f64_from_usize(end_x), f64_from_usize(y)),
            ),
        ),
        line_number,
    ));
}

/// Extracts horizontal runs of pure-white mask pixels within a clipped rectangle.
///
/// The returned matrix retains `source_image`, so mosaic colors are sampled from the original
/// image rather than from `mask`. Rectangle right and bottom edges are exclusive.
/// Returns an error for mismatched dimensions, non-RGB images, non-finite coordinates, or failed
/// mask pixel reads.
#[must_use = "the calculated slice matrix should be used"]
pub fn calculate_slices_from_mask(
    source_image: &WrappedRgbImage,
    mask: &WrappedRgbImage,
    rectangle: Rectangle,
) -> Result<SliceMatrix, String> {
    let (source_rows, source_cols, source_type) = {
        let source = source_image.get_mat();
        (source.rows(), source.cols(), source.typ())
    };
    let mask_image = mask.get_mat();
    if source_rows != mask_image.rows() || source_cols != mask_image.cols() {
        return Err("source image and mask dimensions must match".to_owned());
    }
    if source_type != core::CV_8UC3 {
        return Err("source image must be an 8-bit RGB image".to_owned());
    }
    if mask_image.typ() != core::CV_8UC3 {
        return Err("mask must be an 8-bit RGB image".to_owned());
    }

    let width = usize::try_from(mask_image.cols())
        .map_err(|_| "mask width must be non-negative".to_owned())?;
    let height = usize::try_from(mask_image.rows())
        .map_err(|_| "mask height must be non-negative".to_owned())?;
    let top_left = rectangle.get_top_left();
    let bottom_right = rectangle.get_bottom_right();
    if ![top_left.x, top_left.y, bottom_right.x, bottom_right.y]
        .into_iter()
        .all(f64::is_finite)
    {
        return Err("rectangle coordinates must be finite".to_owned());
    }
    let clamp_coordinate = |coordinate: f64, bound: usize| {
        coordinate
            .clamp(0.0, f64_from_usize(bound))
            .to_usize()
            .ok_or_else(|| "clamped rectangle coordinate is out of range".to_owned())
    };
    let x_start = clamp_coordinate(top_left.x, width)?;
    let y_start = clamp_coordinate(top_left.y, height)?;
    let x_end = clamp_coordinate(bottom_right.x, width)?;
    let y_end = clamp_coordinate(bottom_right.y, height)?;

    let coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
        Vec2D::new(0.0, 0.0),
        Vec2D::new(1.0, 0.0),
        Vec2D::new(0.0, 1.0),
    ));
    let mut slice_matrix = SliceMatrix::new(source_image.clone());
    for y in y_start..y_end {
        let line_number = i32::try_from(y)
            .map_err(|_| "mask row does not fit in slice coordinates".to_owned())?;
        let mut line = SliceLine::new(line_number, Vec::new());
        let mut current_run: Option<(usize, usize)> = None;
        for x in x_start..x_end {
            let pixel = mask_image
                .at_2d::<Vec3b>(
                    i32::try_from(y)
                        .map_err(|_| "mask row does not fit OpenCV coordinates".to_owned())?,
                    i32::try_from(x)
                        .map_err(|_| "mask column does not fit OpenCV coordinates".to_owned())?,
                )
                .map_err(|error| format!("failed to read mask pixel ({x}, {y}): {error}"))?;
            if pixel[0] == 255 && pixel[1] == 255 && pixel[2] == 255 {
                current_run = Some(current_run.map_or((x, x), |(start, _)| (start, x)));
            } else if let Some((start, end)) = current_run.take() {
                append_mask_run(&mut line, &coordinate_system, start, end, y, line_number);
            }
        }
        if let Some((start, end)) = current_run {
            append_mask_run(&mut line, &coordinate_system, start, end, y, line_number);
        }
        slice_matrix.add(line);
    }

    Ok(slice_matrix)
}

fn connected_slice_trace_enabled() -> bool {
    std::env::var_os("VS_TRACE_CONNECTED_SLICES").is_some()
}

fn connected_slice_summary(slice_matrix: &SliceMatrix) -> Vec<(i32, Vec<(f64, f64)>)> {
    slice_matrix
        .get_slice_lines()
        .iter()
        .map(|line| {
            (
                line.get_line_number(),
                line.get_slices()
                    .iter()
                    .map(|slice| (slice.get_start().get_x(), slice.get_end().get_x()))
                    .collect(),
            )
        })
        .collect()
}

fn trace_connected_slice_step(
    direction: i32,
    current_line: i32,
    touching_line: Option<&SliceLine>,
) {
    if connected_slice_trace_enabled() {
        let direction_name = if direction == -1 { "down" } else { "up" };
        let target_line = if direction == -1 {
            current_line.saturating_add(1)
        } else {
            current_line.saturating_sub(1)
        };
        let touching_summary = touching_line.map(|line| {
            (
                line.get_line_number(),
                line.get_slices()
                    .iter()
                    .map(|slice| (slice.get_start().get_x(), slice.get_end().get_x()))
                    .collect::<Vec<_>>(),
            )
        });
        eprintln!(
            "[find_connected_slices] {direction_name} from row {current_line} to row {target_line}: {touching_summary:?}"
        );
    }
}

fn trace_connected_slice_state(
    stage: &str,
    connected_matrix: &SliceMatrix,
    remaining_matrix: &SliceMatrix,
) {
    if connected_slice_trace_enabled() {
        eprintln!(
            "[find_connected_slices] {stage}; connected={:?}; remaining={:?}",
            connected_slice_summary(connected_matrix),
            connected_slice_summary(remaining_matrix),
        );
    }
}

pub(super) fn go_direction(
    slice_matrix: &mut SliceMatrix,
    connected_matrix: &mut SliceMatrix,
    direction: i32,
) -> bool {
    if direction == -1 {
        let mut top_line_number = connected_matrix.get_top_line_number();
        if top_line_number.is_none() {
            let tl_slice = slice_matrix.get_first_slice();
            if let Some(tl_slice) = tl_slice {
                connected_matrix.add_slices(tl_slice.clone());
                slice_matrix.remove_slices(&tl_slice);
            } else {
                return false;
            }
            top_line_number = connected_matrix.get_top_line_number();
        }
        let mut added_something = false;
        let mut current_line = top_line_number.expect("Did not find a top line number");
        loop {
            let Some(line) = connected_matrix.get_line(current_line) else {
                break;
            };
            let touching_slices = slice_matrix.find_touching_slices(line, -1);
            trace_connected_slice_step(-1, current_line, touching_slices.as_ref());
            if let Some(touching_slices) = touching_slices {
                connected_matrix.add_slices(touching_slices.clone());
                slice_matrix.remove_slices(&touching_slices);
                added_something = true;
            }
            let next_line = connected_matrix
                .get_slice_lines()
                .iter()
                .map(SliceLine::get_line_number)
                .find(|&line_number| line_number > current_line);
            if let Some(next_line) = next_line {
                current_line = next_line;
            } else {
                break;
            }
        }
        return added_something;
    } else if direction == 1 {
        let mut bottom_line_number = connected_matrix.get_bottom_line_number();
        if bottom_line_number.is_none() {
            let tl_slice = slice_matrix.get_first_slice();
            if let Some(tl_slice) = tl_slice {
                connected_matrix.add_slices(tl_slice.clone());
                slice_matrix.remove_slices(&tl_slice);
            } else {
                return false;
            }
            bottom_line_number = connected_matrix.get_bottom_line_number();
        }
        let mut added_something = false;
        let mut current_line = bottom_line_number.expect("Did not find a bottom line number");
        loop {
            let Some(line) = connected_matrix.get_line(current_line) else {
                break;
            };
            let touching_slices = slice_matrix.find_touching_slices(line, 1);
            trace_connected_slice_step(1, current_line, touching_slices.as_ref());
            if let Some(touching_slices) = touching_slices {
                connected_matrix.add_slices(touching_slices.clone());
                slice_matrix.remove_slices(&touching_slices);
                added_something = true;
            }
            let next_line = connected_matrix
                .get_slice_lines()
                .iter()
                .rev()
                .map(SliceLine::get_line_number)
                .find(|&line_number| line_number < current_line);
            if let Some(next_line) = next_line {
                current_line = next_line;
            } else {
                break;
            }
        }
        return added_something;
    }
    false
}

pub(super) fn find_next_connected_slice_matrix(
    slice_matrix: &mut SliceMatrix,
) -> Option<SliceMatrix> {
    let mut connected_matrix = SliceMatrix::new_with_options(
        slice_matrix.image().clone(),
        slice_matrix.num_mosaic_expansions(),
        slice_matrix.include_ascii_art(),
    );
    let mut direction = -1; // -1 = go top to bottom, 1 = go bottom to top
    let mut found_nothing_counter = 0;
    let mut pass_number = 0;
    loop {
        pass_number += 1;
        let direction_name = if direction == -1 { "down" } else { "up" };
        trace_connected_slice_state(
            &format!("before pass {pass_number} ({direction_name})"),
            &connected_matrix,
            slice_matrix,
        );
        let added_something = go_direction(slice_matrix, &mut connected_matrix, direction);
        if direction == -1 {
            direction = 1;
        } else {
            direction = -1;
        }
        if added_something {
            found_nothing_counter = 0;
        } else {
            found_nothing_counter += 1;
        }
        trace_connected_slice_state(
            &format!(
                "after pass {pass_number} ({direction_name}, added={added_something}, empty_passes={found_nothing_counter})"
            ),
            &connected_matrix,
            slice_matrix,
        );
        if found_nothing_counter >= 2 {
            if connected_slice_trace_enabled() {
                eprintln!(
                    "[find_connected_slices] stopping after {found_nothing_counter} consecutive empty passes"
                );
            }
            break;
        }
    }
    if connected_matrix.lines().is_empty() {
        None
    } else {
        Some(connected_matrix)
    }
}

pub fn find_connected_slices(slice_matrix: &mut SliceMatrix) -> Vec<SliceMatrix> {
    let mut connected_matrices = Vec::new();

    while let Some(connected_slice_matrix) = find_next_connected_slice_matrix(slice_matrix) {
        if connected_slice_trace_enabled() {
            eprintln!(
                "[find_connected_slices] completed component {}: {:?}",
                connected_matrices.len() + 1,
                connected_slice_summary(&connected_slice_matrix),
            );
        }
        connected_matrices.push(connected_slice_matrix);
    }

    if connected_slice_trace_enabled() {
        eprintln!(
            "[find_connected_slices] returning {} component(s)",
            connected_matrices.len()
        );
    }

    connected_matrices
}

pub fn get_overlaps(line1: &SliceLine, line2: &SliceLine) -> SmallVec<[TaggedRatio; 16]> {
    // convert the following code to rust
    let mut overlaps: SmallVec<[TaggedRatio; 16]> = SmallVec::with_capacity(16);
    let mut interesting_points: SmallVec<[f64; 16]> = SmallVec::with_capacity(16);
    interesting_points.push(0.0);
    interesting_points.push(20000.0);
    for slice in line1.slices() {
        interesting_points.push(slice.get_start().get_x());
        interesting_points.push(slice.get_end().get_x() + 1.0);
    }
    for slice in line2.slices() {
        interesting_points.push(slice.get_start().get_x());
        interesting_points.push(slice.get_end().get_x() + 1.0);
    }
    interesting_points.sort_by(|a, b| a.partial_cmp(b).unwrap());
    for i in 0..interesting_points.len() - 1 {
        let from = interesting_points[i];
        let to = interesting_points[i + 1];
        if (from - to).abs() < f64::EPSILON {
            continue; // skip zero-length intervals
        }
        let current_midpoint = f64::midpoint(from, to);
        let pred = |slice: &AnnotatedSlice| {
            slice.get_start().get_x() <= current_midpoint
                && (slice.get_end().get_x() + 1.0) >= current_midpoint
        };
        let lit = line1.slices().iter().find(|&slice| pred(slice));
        let rit = line2.slices().iter().find(|&slice| pred(slice));
        let mut left_tag = Tag::Empty;
        let mut right_tag = Tag::Empty;
        if lit.is_some() {
            left_tag = Tag::Filled;
        }
        if rit.is_some() {
            right_tag = Tag::Filled;
        }
        overlaps.push(TaggedRatio::new(Ratio::new(from, to), left_tag, right_tag));
    }
    overlaps
}


#[cfg(test)]
mod tile_tests {
    use super::{calculate_slices, calculate_slices_for_tile, tile_scan_bounds, tile_scan_overlap};
    use crate::slices::{BasicParams, Rectangle, SliceMatrix, WrappedRgbImage};
    use std::collections::BTreeMap;
    use vs_math2d::math::Vec2D;

    #[test]
    fn tile_scan_windows_overlap_by_kernel_dependent_margin() {
        for (kernel_size, expected_per_side) in [(0, 2), (7, 3), (9, 4)] {
            let overlap = tile_scan_overlap(kernel_size);
            assert_eq!(overlap, expected_per_side);

            let left = tile_scan_bounds(0, 0, 50, 100, 100, 100, overlap);
            let right = tile_scan_bounds(50, 0, 100, 100, 100, 100, overlap);
            assert_eq!(left.2 - right.0, expected_per_side * 2);
            assert_eq!(left.2, 50 + expected_per_side);
            assert_eq!(right.0, 50 - expected_per_side);

            let top = tile_scan_bounds(0, 0, 100, 50, 100, 100, overlap);
            let bottom = tile_scan_bounds(0, 50, 100, 100, 100, 100, overlap);
            assert_eq!(top.3 - bottom.1, expected_per_side * 2);
            assert_eq!(top.3, 50 + expected_per_side);
            assert_eq!(bottom.1, 50 - expected_per_side);
        }
    }

    fn normalized_runs(matrices: &[SliceMatrix]) -> Vec<(i32, f64, f64)> {
        let mut rows = BTreeMap::<i32, Vec<(f64, f64)>>::new();
        for matrix in matrices {
            for line in matrix.get_slice_lines() {
                for slice in line.get_slices() {
                    rows.entry(line.get_line_number())
                        .or_default()
                        .push((slice.get_start().get_x(), slice.get_end().get_x()));
                }
            }
        }

        let mut merged = Vec::new();
        for (row, mut runs) in rows {
            runs.sort_by(|left, right| left.0.total_cmp(&right.0));
            let mut row_runs = Vec::<(f64, f64)>::new();
            for (start, end) in runs {
                if let Some(previous) = row_runs.last_mut()
                    && start <= previous.1 + 1.0
                {
                    previous.1 = previous.1.max(end);
                } else {
                    row_runs.push((start, end));
                }
            }
            merged.extend(row_runs.into_iter().map(|(start, end)| (row, start, end)));
        }
        merged
    }

    #[test]
    fn tiled_slice_scans_match_full_image_with_blur_and_global_coordinates() {
        let image = WrappedRgbImage::new_with_color(17, 15, [0, 0, 0]);
        for y in 2..13 {
            for x in 2..15 {
                if (x + 2 * y) % 5 < 3 {
                    image.set_pixel(x, y, [190, 130, 70]);
                }
            }
        }

        let x_edges = [0_usize, 8, 17];
        let y_edges = [0_usize, 7, 15];
        for grayscale in [false, true] {
            let params = BasicParams::new(grayscale, 18, 3);
            let halo = tile_scan_overlap(params.blur_kernel_size())
                + 2
                + usize::try_from(params.blur_kernel_size() / 2).unwrap();
            let full = calculate_slices(
                &image,
                Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(17.0, 15.0)),
                params,
            );
            let mut tiles = Vec::new();
            for y_index in 0..2 {
                for x_index in 0..2 {
                    let core_left = x_edges[x_index];
                    let core_right = x_edges[x_index + 1];
                    let core_top = y_edges[y_index];
                    let core_bottom = y_edges[y_index + 1];
                    let tile_left = core_left.saturating_sub(halo);
                    let tile_top = core_top.saturating_sub(halo);
                    let tile_right = (core_right + halo).min(17);
                    let tile_bottom = (core_bottom + halo).min(15);
                    let tile_image = image
                        .copy_region(
                            u32::try_from(tile_left).unwrap(),
                            u32::try_from(tile_top).unwrap(),
                            u32::try_from(tile_right - tile_left).unwrap(),
                            u32::try_from(tile_bottom - tile_top).unwrap(),
                        )
                        .unwrap();
                    tiles.push(calculate_slices_for_tile(
                        &image,
                        &tile_image,
                        tile_left,
                        tile_top,
                        Rectangle::new(
                            Vec2D::new(
                                f64::from(u32::try_from(core_left).unwrap()),
                                f64::from(u32::try_from(core_top).unwrap()),
                            ),
                            Vec2D::new(
                                f64::from(u32::try_from(core_right).unwrap()),
                                f64::from(u32::try_from(core_bottom).unwrap()),
                            ),
                        ),
                        params,
                    ));
                }
            }

            assert_eq!(normalized_runs(&tiles), normalized_runs(&[full]));
            assert!(
                tiles
                    .iter()
                    .all(|tile| tile.image().shares_identity_with(&image))
            );
        }
    }
}

#[cfg(test)]
mod mask_tests {
    use super::calculate_slices_from_mask;
    use crate::slices::{Rectangle, WrappedRgbImage};
    use vs_math2d::math::Vec2D;
    use vs_math3d::math::Vec3d;

    #[test]
    fn extracts_clipped_white_runs_and_preserves_empty_rows_and_source_image() {
        let source = WrappedRgbImage::new_with_color(6, 4, [12, 34, 56]);
        let mask = WrappedRgbImage::new_with_color(6, 4, [0, 0, 0]);
        for (x, y) in [
            (0, 0),
            (1, 0),
            (3, 0),
            (1, 2),
            (2, 2),
            (3, 2),
            (4, 3),
            (5, 3),
        ] {
            mask.set_pixel(x, y, [255, 255, 255]);
        }
        mask.set_pixel(2, 0, [255, 255, 254]);

        let matrix = calculate_slices_from_mask(
            &source,
            &mask,
            Rectangle::new(Vec2D::new(-2.0, -1.0), Vec2D::new(5.0, 4.0)),
        )
        .unwrap();

        let runs = |row| {
            matrix
                .get_line(row)
                .unwrap()
                .get_slices()
                .iter()
                .map(|slice| (slice.get_start().get_x(), slice.get_end().get_x()))
                .collect::<Vec<_>>()
        };
        assert_eq!(matrix.get_top_line_number(), Some(0));
        assert_eq!(matrix.get_bottom_line_number(), Some(3));
        assert_eq!(runs(0), vec![(0.0, 1.0), (3.0, 3.0)]);
        assert_eq!(runs(1), Vec::<(f64, f64)>::new());
        assert_eq!(runs(2), vec![(1.0, 3.0)]);
        assert_eq!(runs(3), vec![(4.0, 4.0)]);

        let oversized_roi = calculate_slices_from_mask(
            &source,
            &mask,
            Rectangle::new(Vec2D::new(-3.0, -3.0), Vec2D::new(99.0, 99.0)),
        )
        .unwrap();
        assert_eq!(oversized_roi.get_top_line_number(), Some(0));
        assert_eq!(oversized_roi.get_bottom_line_number(), Some(3));
        assert_eq!(
            oversized_roi.get_line(3).unwrap().get_slices()[0]
                .get_end()
                .get_x(),
            5.0
        );
        assert_eq!(
            matrix.get_average_color_for_slice(&matrix.get_line(0).unwrap().get_slices()[0]),
            Vec3d::new(12.0, 34.0, 56.0)
        );
    }

    #[test]
    fn rejects_source_and_mask_with_different_dimensions() {
        let source = WrappedRgbImage::new_with_color(1, 1, [0, 0, 0]);
        let mask = WrappedRgbImage::new_with_color(2, 1, [0, 0, 0]);

        let error = calculate_slices_from_mask(
            &source,
            &mask,
            Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(1.0, 1.0)),
        )
        .err()
        .unwrap();

        assert_eq!(error, "source image and mask dimensions must match");
    }
}
