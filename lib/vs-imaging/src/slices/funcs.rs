#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::math::AnonymizedCoordinateSystem;
use crate::math::CoordinateSystem2D;
use crate::math::CoordinatedPoint2D;
use num_traits::ToPrimitive;
use opencv::core::{self, Mat, Point, Size, Vec3b, Vector as CvVector};
use opencv::imgproc;
use opencv::prelude::*;
use vs_math2d::math::Vec2D;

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
            let next_line = connected_matrix.get_line(current_line);
            if let Some(line) = next_line {
                let touching_slices = slice_matrix.find_touching_slices(line, -1);
                if let Some(touching_slices) = touching_slices {
                    connected_matrix.add_slices(touching_slices.clone());
                    slice_matrix.remove_slices(&touching_slices);
                    added_something = true;
                    current_line = touching_slices.get_line_number();
                } else {
                    break;
                }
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
            let next_line = connected_matrix.get_line(current_line);
            if let Some(line) = next_line {
                let touching_slices = slice_matrix.find_touching_slices(line, 1);
                if let Some(touching_slices) = touching_slices {
                    connected_matrix.add_slices(touching_slices.clone());
                    slice_matrix.remove_slices(&touching_slices);
                    added_something = true;
                    current_line = touching_slices.get_line_number();
                } else {
                    break;
                }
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
    loop {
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
        if found_nothing_counter >= 2 {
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
        connected_matrices.push(connected_slice_matrix);
    }

    connected_matrices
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
