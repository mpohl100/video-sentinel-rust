#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::{
    math::CoordinatedPoint2D,
    slices::{
        AnnotatedSlice, BasicParams, Rectangle, Slice, SliceLine, SliceMatrix, WrappedRgbImage,
        calculate_slices_for_tile, find_connected_slices, tile_scan_overlap,
    },
};
use num_traits::ToPrimitive;
use rayon::prelude::*;
use vs_math2d::math::Vec2D;

use super::{MosaicsPerRectangle, WrappedMosaic, WrappedRelativeMosaic};

struct SliceTile {
    core: Rectangle,
    origin_x: usize,
    origin_y: usize,
}

fn deduce_mosaics_for_tile(
    image: &WrappedRgbImage,
    params: BasicParams,
    tile: &SliceTile,
    halo: usize,
    image_width: usize,
    image_height: usize,
) -> Result<MosaicsPerRectangle, String> {
    let core_left = tile.origin_x;
    let core_top = tile.origin_y;
    let core_bottom_right = tile.core.get_bottom_right();
    let core_right = usize::try_from(core_bottom_right.x.to_u32().unwrap())
        .expect("tile edge is within image dimensions");
    let core_bottom = usize::try_from(core_bottom_right.y.to_u32().unwrap())
        .expect("tile edge is within image dimensions");
    let crop_left = core_left.saturating_sub(halo);
    let crop_top = core_top.saturating_sub(halo);
    let crop_right = core_right.saturating_add(halo).min(image_width);
    let crop_bottom = core_bottom.saturating_add(halo).min(image_height);
    let tile_image = image
        .copy_region(
            u32::try_from(crop_left).unwrap(),
            u32::try_from(crop_top).unwrap(),
            u32::try_from(crop_right - crop_left).unwrap(),
            u32::try_from(crop_bottom - crop_top).unwrap(),
        )
        .map_err(|error| format!("failed to copy tile at ({core_left}, {core_top}): {error}"))?;
    let slices =
        calculate_slices_for_tile(image, &tile_image, crop_left, crop_top, tile.core, params);
    let mut core_slices = clip_component_to_tile_core(&slices, image, tile, params);
    let tile_components = find_connected_slices(&mut core_slices);
    let mut mosaics = MosaicsPerRectangle::new(tile.core);
    for component in tile_components {
        if component.get_mass() > 0.0 {
            mosaics.insert_mosaic(WrappedMosaic::new_unexpanded(component));
        }
    }
    Ok(mosaics)
}

fn clip_component_to_tile_core(
    component: &SliceMatrix,
    image: &WrappedRgbImage,
    tile: &SliceTile,
    params: BasicParams,
) -> SliceMatrix {
    let core_top_left = tile.core.get_top_left();
    let core_bottom_right = tile.core.get_bottom_right();
    let core_left = core_top_left.x;
    let core_top = core_top_left.y;
    let core_right = core_bottom_right.x;
    let core_bottom = core_bottom_right.y;
    let mut core_component = SliceMatrix::new_with_options(
        image.clone(),
        params.num_mosaic_expansions(),
        params.include_ascii_art(),
    );

    for line in component.get_slice_lines() {
        let y = f64::from(line.get_line_number());
        if y < core_top || y >= core_bottom {
            continue;
        }

        let mut slices = Vec::new();
        for annotated_slice in line.get_slices() {
            let slice = annotated_slice.get_slice();
            let start_x = slice.get_start().get_x().max(core_left);
            let end_x = slice.get_end().get_x().min(core_right - 1.0);
            if start_x > end_x {
                continue;
            }

            let coordinate_system = slice.get_start().get_coordinate_system().clone();
            let start = CoordinatedPoint2D::new(coordinate_system.clone(), Vec2D::new(start_x, y));
            let end = CoordinatedPoint2D::new(coordinate_system, Vec2D::new(end_x, y));
            slices.push(AnnotatedSlice::new(
                Slice::new(&start, &end),
                line.get_line_number(),
            ));
        }
        if !slices.is_empty() {
            core_component.add(SliceLine::new(line.get_line_number(), slices));
        }
    }

    core_component
}

pub fn deduce_mosaics(
    slice_matrices: Vec<SliceMatrix>,
    min_area: f64,
    surrounding_rectangle: &crate::math::Rectangle2D,
) -> Vec<WrappedRelativeMosaic> {
    slice_matrices
        .into_iter()
        .filter(|slice_matrix| slice_matrix.get_mass() > min_area)
        .map(WrappedMosaic::new)
        .map(|mosaic| WrappedRelativeMosaic::new(mosaic, surrounding_rectangle.clone()))
        .collect()
}

pub fn deduce_mosaics_par(
    image: &WrappedRgbImage,
    params: BasicParams,
    surrounding_rectangle: &crate::math::Rectangle2D,
) -> Result<Vec<WrappedRelativeMosaic>, String> {
    let relative_x = params.relative_slice_tile_x();
    let relative_y = params.relative_slice_tile_y();
    if !relative_x.is_finite() || !(0.0..=1.0).contains(&relative_x) || relative_x == 0.0 {
        return Err("relative_slice_tile_x must be finite and in (0, 1]".to_owned());
    }
    if !relative_y.is_finite() || !(0.0..=1.0).contains(&relative_y) || relative_y == 0.0 {
        return Err("relative_slice_tile_y must be finite and in (0, 1]".to_owned());
    }

    let image_width = usize::try_from(image.width())
        .map_err(|_| "image width does not fit tile coordinates".to_owned())?;
    let image_height = usize::try_from(image.height())
        .map_err(|_| "image height does not fit tile coordinates".to_owned())?;
    if image_width == 0 || image_height == 0 {
        return Err("cannot deduce mosaics from an empty image".to_owned());
    }

    let tile_width = (f64::from(image.width()) * relative_x)
        .ceil()
        .to_usize()
        .filter(|&width| width > 0)
        .ok_or_else(|| "relative_slice_tile_x produced an invalid tile width".to_owned())?;
    let tile_height = (f64::from(image.height()) * relative_y)
        .ceil()
        .to_usize()
        .filter(|&height| height > 0)
        .ok_or_else(|| "relative_slice_tile_y produced an invalid tile height".to_owned())?;

    let mut tiles = Vec::new();
    let mut top = 0;
    while top < image_height {
        let bottom = top.saturating_add(tile_height).min(image_height);
        let mut left = 0;
        while left < image_width {
            let right = left.saturating_add(tile_width).min(image_width);
            tiles.push(SliceTile {
                core: Rectangle::new(
                    Vec2D::new(
                        f64::from(u32::try_from(left).unwrap()),
                        f64::from(u32::try_from(top).unwrap()),
                    ),
                    Vec2D::new(
                        f64::from(u32::try_from(right).unwrap()),
                        f64::from(u32::try_from(bottom).unwrap()),
                    ),
                ),
                origin_x: left,
                origin_y: top,
            });
            left = right;
        }
        top = bottom;
    }

    let blur_radius = usize::try_from(params.blur_kernel_size() / 2).unwrap_or(usize::MAX);
    let halo = tile_scan_overlap(params.blur_kernel_size())
        .saturating_add(2)
        .saturating_add(blur_radius);
    let tile_results = tiles
        .par_iter()
        .map(|tile| deduce_mosaics_for_tile(image, params, tile, halo, image_width, image_height))
        .collect::<Vec<Result<MosaicsPerRectangle, String>>>();
    let tile_mosaics = tile_results.into_iter().collect::<Result<Vec<_>, _>>()?;

    let tiles_per_row = image_width.div_ceil(tile_width);
    let mut merged_rows = Vec::new();
    for tile_row in tile_mosaics.chunks(tiles_per_row) {
        let (first_tile, remaining_tiles) = tile_row
            .split_first()
            .expect("each image tile row should contain at least one tile");
        let mut row_mosaics = first_tile.clone();
        for tile in remaining_tiles {
            row_mosaics.append_right(tile)?;
        }
        merged_rows.push(row_mosaics);
    }

    let mut rows = merged_rows.into_iter();
    let mut merged_mosaics = rows
        .next()
        .expect("a non-empty image should have at least one tile row");
    for row in rows {
        merged_mosaics.append_down(&row)?;
    }
    // convert merged mosaics into the desired output format with Vec<WrappedRelativeMosaic>
    let wrapped_relative_mosaics = merged_mosaics
        .get_mosaics()
        .iter()
        .filter(|mosaic| mosaic.get_area() > params.min_area())
        .map(|mosaic| {
            WrappedRelativeMosaic::new(
                mosaic.clone(),
                surrounding_rectangle.clone(),
            )
        })
        .collect::<Vec<_>>();
    Ok(wrapped_relative_mosaics)
}

/// Returns one bounding rectangle per nonempty mosaic, padded by five pixels on every side.
///
/// Exact per-slice geometry remains available from each mosaic's slice matrix.
#[must_use]
pub fn deduce_rectangles(mosaics: &[WrappedMosaic]) -> Vec<Rectangle> {
    mosaics
        .iter()
        .filter_map(|mosaic| {
            let slice_matrix = mosaic.get_slice_matrix();
            if slice_matrix.get_mass() <= 0.0 {
                return None;
            }
            let bounds = slice_matrix.get_bounding_box();
            let top_left = bounds.get_top_left();
            let bottom_right = bounds.get_bottom_right();
            Some(Rectangle::new(
                Vec2D::new(top_left.x - 5.0, top_left.y - 5.0),
                Vec2D::new(bottom_right.x + 5.0, bottom_right.y + 5.0),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        calculate_slices_for_tile, deduce_mosaics_for_tile, deduce_mosaics_par,
        deduce_rectangles, tile_scan_overlap, SliceTile,
    };
    use crate::math::{AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D};
    use crate::mosaics::{WrappedMosaic, WrappedRelativeMosaic};
    use crate::slices::{
        AnnotatedSlice, BasicParams, Rectangle, Slice, SliceLine, SliceMatrix, WrappedRgbImage,
        calculate_slices, find_connected_slices,
    };
    use num_traits::ToPrimitive;
    use opencv::{prelude::*, videoio};
    use std::collections::BTreeMap;
    use std::path::Path;
    use vs_math2d::math::Vec2D;

    #[derive(Debug, PartialEq)]
    struct MosaicSnapshot {
        absolute_bounds: [f64; 4],
        absolute_circle: [f64; 3],
        absolute_center: [f64; 2],
        absolute_area: f64,
        absolute_average_color: [f64; 3],
        relative_bounds: [f64; 4],
        relative_circle: [f64; 3],
        relative_center: [f64; 2],
        relative_area: f64,
        relative_average_color: [f64; 3],
        absolute_rectangle: [f64; 4],
        image_dimensions: (u32, u32),
        expansion_count: u32,
        include_ascii_art: bool,
        slices: Vec<(i32, f64, f64, f64, f64, f64)>,
    }

    fn rectangle_values(rectangle: &crate::math::CoordinatedRectangle2D) -> [f64; 4] {
        let rectangle = rectangle.to_global_rectangle();
        let top_left = rectangle.get_top_left();
        let bottom_right = rectangle.get_bottom_right();
        [top_left.x, top_left.y, bottom_right.x, bottom_right.y]
    }

    fn circle_values(circle: &crate::math::CoordinatedCircle2D) -> [f64; 3] {
        let center = circle.get_center().to_global_point().get_local_point();
        [center.x, center.y, circle.get_radius()]
    }

    fn point_values(point: &crate::math::CoordinatedPoint2D) -> [f64; 2] {
        let point = point.to_global_point().get_local_point();
        [point.x, point.y]
    }

    fn same_float(left: f64, right: f64) -> bool {
        left.to_bits() == right.to_bits()
    }

    fn same_float_array<const LENGTH: usize>(left: &[f64; LENGTH], right: &[f64; LENGTH]) -> bool {
        left.iter()
            .zip(right)
            .all(|(left, right)| same_float(*left, *right))
    }

    fn snapshot_mosaics(
        mosaics: &[WrappedRelativeMosaic],
        source_image: &WrappedRgbImage,
    ) -> Vec<MosaicSnapshot> {
        let mut snapshots = mosaics
            .iter()
            .map(|relative_mosaic| {
                let mosaic = relative_mosaic.get_mosaic();
                let matrix = mosaic.get_slice_matrix();
                assert!(matrix.shares_source_image_with(source_image));
                let absolute_color = mosaic.get_average_color();
                let relative_color = relative_mosaic.get_average_color();
                let absolute_rectangle = relative_mosaic.get_absolute_rectangle();
                let top_left = absolute_rectangle.get_top_left();
                let bottom_right = absolute_rectangle.get_bottom_right();
                let mut slices = Vec::new();
                for line in matrix.get_slice_lines() {
                    for slice in line.get_slices() {
                        let start = slice.get_start().to_global_point().get_local_point();
                        let end = slice.get_end().to_global_point().get_local_point();
                        slices.push((
                            line.get_line_number(),
                            start.x,
                            start.y,
                            end.x,
                            end.y,
                            slice.get_mass(),
                        ));
                    }
                }
                slices.sort_by(|left, right| {
                    left.0
                        .cmp(&right.0)
                        .then(left.1.total_cmp(&right.1))
                        .then(left.2.total_cmp(&right.2))
                        .then(left.3.total_cmp(&right.3))
                        .then(left.4.total_cmp(&right.4))
                        .then(left.5.total_cmp(&right.5))
                });

                MosaicSnapshot {
                    absolute_bounds: rectangle_values(&mosaic.get_bounding_box()),
                    absolute_circle: circle_values(&mosaic.get_bounding_circle()),
                    absolute_center: point_values(&mosaic.get_center_of_mass()),
                    absolute_area: mosaic.get_area(),
                    absolute_average_color: [absolute_color.x, absolute_color.y, absolute_color.z],
                    relative_bounds: rectangle_values(&relative_mosaic.get_bounding_box()),
                    relative_circle: circle_values(&relative_mosaic.get_bounding_circle()),
                    relative_center: point_values(&relative_mosaic.get_center_of_mass()),
                    relative_area: relative_mosaic.get_area(),
                    relative_average_color: [relative_color.x, relative_color.y, relative_color.z],
                    absolute_rectangle: [top_left.x, top_left.y, bottom_right.x, bottom_right.y],
                    image_dimensions: (source_image.width(), source_image.height()),
                    expansion_count: matrix.num_mosaic_expansions(),
                    include_ascii_art: matrix.include_ascii_art(),
                    slices,
                }
            })
            .collect::<Vec<_>>();
        snapshots.sort_by(|left, right| {
            for (left_slice, right_slice) in left.slices.iter().zip(&right.slices) {
                let order = left_slice
                    .0
                    .cmp(&right_slice.0)
                    .then(left_slice.1.total_cmp(&right_slice.1))
                    .then(left_slice.2.total_cmp(&right_slice.2))
                    .then(left_slice.3.total_cmp(&right_slice.3))
                    .then(left_slice.4.total_cmp(&right_slice.4))
                    .then(left_slice.5.total_cmp(&right_slice.5));
                if !order.is_eq() {
                    return order;
                }
            }
            left.slices.len().cmp(&right.slices.len())
        });
        snapshots
    }

    fn mosaic_snapshots_touch(left: &MosaicSnapshot, right: &MosaicSnapshot) -> bool {
        left.slices.iter().any(|left_slice| {
            right.slices.iter().any(|right_slice| {
                left_slice.0.abs_diff(right_slice.0) == 1
                    && left_slice.1 <= right_slice.3
                    && right_slice.1 <= left_slice.3
            })
        })
    }

    fn black_white_mosaic_mask(
        mosaics: &[&MosaicSnapshot],
        padding: i32,
    ) -> WrappedRgbImage {
        let min_x = mosaics
            .iter()
            .flat_map(|mosaic| {
                mosaic
                    .slices
                    .iter()
                    .map(|slice| slice.1.ceil().to_i32().expect("slice x should fit i32"))
            })
            .min()
            .expect("mask should contain slices");
        let max_x = mosaics
            .iter()
            .flat_map(|mosaic| {
                mosaic
                    .slices
                    .iter()
                    .map(|slice| slice.3.floor().to_i32().expect("slice x should fit i32"))
            })
            .max()
            .expect("mask should contain slices");
        let min_y = mosaics
            .iter()
            .flat_map(|mosaic| mosaic.slices.iter().map(|slice| slice.0))
            .min()
            .expect("mask should contain slices");
        let max_y = mosaics
            .iter()
            .flat_map(|mosaic| mosaic.slices.iter().map(|slice| slice.0))
            .max()
            .expect("mask should contain slices");
        let origin_x = min_x - padding;
        let origin_y = min_y - padding;
        let width = u32::try_from(max_x - min_x + 1 + 2 * padding)
            .expect("mask width should be positive");
        let height = u32::try_from(max_y - min_y + 1 + 2 * padding)
            .expect("mask height should be positive");
        let image = WrappedRgbImage::new_with_color(width, height, [255, 255, 255]);

        for mosaic in mosaics {
            for &(row, start_x, _, end_x, _, _) in &mosaic.slices {
                let y = u32::try_from(row - origin_y).expect("mask row should be non-negative");
                let start_x = start_x
                    .ceil()
                    .to_i32()
                    .expect("slice start should fit i32")
                    - origin_x;
                let end_x = end_x
                    .floor()
                    .to_i32()
                    .expect("slice end should fit i32")
                    - origin_x;
                for x in start_x..=end_x {
                    image.set_pixel(
                        u32::try_from(x).expect("mask column should be non-negative"),
                        y,
                        [0, 0, 0],
                    );
                }
            }
        }

        image
    }

    fn assert_snapshot_sets_equal(
        expected: &[MosaicSnapshot],
        actual: &[MosaicSnapshot],
        tile_fraction: f64,
    ) {
        if expected.len() != actual.len() {
            let summarize = |snapshots: &[MosaicSnapshot], others: &[MosaicSnapshot]| {
                snapshots
                    .iter()
                    .filter(|snapshot| !others.iter().any(|other| other.slices == snapshot.slices))
                    .take(12)
                    .map(|snapshot| {
                        (
                            snapshot.absolute_bounds,
                            snapshot.absolute_area,
                            snapshot.slices.len(),
                            snapshot.slices.first().copied(),
                            snapshot.slices.last().copied(),
                        )
                    })
                    .collect::<Vec<_>>()
            };
            panic!(
                "mosaic count differs at tile fraction {tile_fraction}: expected {}, actual {}; missing={:?}; extra={:?}",
                expected.len(),
                actual.len(),
                summarize(expected, actual),
                summarize(actual, expected),
            );
        }
        for (index, (expected, actual)) in expected.iter().zip(actual).enumerate() {
            if expected != actual {
                let mut differing_fields = Vec::new();
                if !same_float_array(&expected.absolute_bounds, &actual.absolute_bounds) {
                    differing_fields.push("absolute_bounds");
                }
                if !same_float_array(&expected.absolute_circle, &actual.absolute_circle) {
                    differing_fields.push("absolute_circle");
                }
                if !same_float_array(&expected.absolute_center, &actual.absolute_center) {
                    differing_fields.push("absolute_center");
                }
                if !same_float(expected.absolute_area, actual.absolute_area) {
                    differing_fields.push("absolute_area");
                }
                if !same_float_array(
                    &expected.absolute_average_color,
                    &actual.absolute_average_color,
                ) {
                    differing_fields.push("absolute_average_color");
                }
                if !same_float_array(&expected.relative_bounds, &actual.relative_bounds) {
                    differing_fields.push("relative_bounds");
                }
                if !same_float_array(&expected.relative_circle, &actual.relative_circle) {
                    differing_fields.push("relative_circle");
                }
                if !same_float_array(&expected.relative_center, &actual.relative_center) {
                    differing_fields.push("relative_center");
                }
                if !same_float(expected.relative_area, actual.relative_area) {
                    differing_fields.push("relative_area");
                }
                if !same_float_array(
                    &expected.relative_average_color,
                    &actual.relative_average_color,
                ) {
                    differing_fields.push("relative_average_color");
                }
                if !same_float_array(&expected.absolute_rectangle, &actual.absolute_rectangle) {
                    differing_fields.push("absolute_rectangle");
                }
                if expected.image_dimensions != actual.image_dimensions {
                    differing_fields.push("image_dimensions");
                }
                if expected.expansion_count != actual.expansion_count {
                    differing_fields.push("expansion_count");
                }
                if expected.include_ascii_art != actual.include_ascii_art {
                    differing_fields.push("include_ascii_art");
                }
                if expected.slices != actual.slices {
                    differing_fields.push("slices");
                }
                panic!(
                    "Mosaic {index} differs at tile fraction {tile_fraction}; fields {differing_fields:?}; expected slice count {}, actual slice count {}",
                    expected.slices.len(),
                    actual.slices.len(),
                );
            }
        }
    }

    fn isolate_mosaic_snapshot(
        snapshot: &MosaicSnapshot,
        padding: i32,
    ) -> (WrappedRgbImage, SliceMatrix) {
        let min_x = snapshot
            .slices
            .iter()
            .map(|slice| slice.1.floor().to_i32().expect("slice x should fit i32"))
            .min()
            .expect("mosaic should contain slices");
        let max_x = snapshot
            .slices
            .iter()
            .map(|slice| slice.3.floor().to_i32().expect("slice x should fit i32"))
            .max()
            .expect("mosaic should contain slices");
        let min_y = snapshot
            .slices
            .iter()
            .map(|slice| slice.0)
            .min()
            .expect("mosaic should contain slices");
        let max_y = snapshot
            .slices
            .iter()
            .map(|slice| slice.0)
            .max()
            .expect("mosaic should contain slices");
        let origin_x = min_x - padding;
        let origin_y = min_y - padding;
        let width = u32::try_from(max_x - min_x + 1 + 2 * padding)
            .expect("isolated mosaic image width should be positive");
        let height = u32::try_from(max_y - min_y + 1 + 2 * padding)
            .expect("isolated mosaic image height should be positive");
        let image = WrappedRgbImage::new_with_color(width, height, [255, 255, 255]);
        let coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));
        let mut slices_by_row = BTreeMap::<i32, Vec<AnnotatedSlice>>::new();
        for &(row, start_x, _, end_x, _, _) in &snapshot.slices {
            let local_row = row - origin_y;
            let local_start_x =
                start_x.ceil().to_i32().expect("slice start should fit i32") - origin_x;
            let local_end_x = end_x.floor().to_i32().expect("slice end should fit i32") - origin_x;
            let y = u32::try_from(local_row).expect("local slice row should be non-negative");
            for x in local_start_x..=local_end_x {
                image.set_pixel(
                    u32::try_from(x).expect("local slice x should be non-negative"),
                    y,
                    [0, 0, 0],
                );
            }

            let start = CoordinatedPoint2D::new(
                coordinate_system.clone(),
                Vec2D::new(f64::from(local_start_x), f64::from(local_row)),
            );
            let end = CoordinatedPoint2D::new(
                coordinate_system.clone(),
                Vec2D::new(f64::from(local_end_x), f64::from(local_row)),
            );
            slices_by_row
                .entry(local_row)
                .or_default()
                .push(AnnotatedSlice::new(Slice::new(&start, &end), local_row));
        }

        let mut slice_matrix = SliceMatrix::new(image.clone());
        for (row, slices) in slices_by_row {
            slice_matrix.add(SliceLine::new(row, slices));
        }
        (image, slice_matrix)
    }

    fn canonical_pixel_union(snapshots: &[MosaicSnapshot]) -> Vec<(i32, f64, f64)> {
        let mut rows = BTreeMap::<i32, Vec<(f64, f64)>>::new();
        for snapshot in snapshots {
            for &(row, start_x, _, end_x, _, _) in &snapshot.slices {
                rows.entry(row).or_default().push((start_x, end_x));
            }
        }

        let mut union = Vec::new();
        for (row, mut runs) in rows {
            runs.sort_by(|left, right| left.0.total_cmp(&right.0));
            let mut merged_runs = Vec::<(f64, f64)>::new();
            for (start, end) in runs {
                if let Some(previous) = merged_runs.last_mut()
                    && start <= previous.1 + 1.0
                {
                    previous.1 = previous.1.max(end);
                } else {
                    merged_runs.push((start, end));
                }
            }
            union.extend(
                merged_runs
                    .into_iter()
                    .map(|(start, end)| (row, start, end)),
            );
        }
        union
    }

    fn complete_slice_matrix(snapshots: &[MosaicSnapshot]) -> Vec<(i32, f64, f64, f64, f64, f64)> {
        // Preserve every slice record instead of merging spans as the pixel-union comparison does.
        let mut slices = snapshots
            .iter()
            .flat_map(|snapshot| snapshot.slices.iter().copied())
            .collect::<Vec<_>>();
        slices.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then(left.1.total_cmp(&right.1))
                .then(left.2.total_cmp(&right.2))
                .then(left.3.total_cmp(&right.3))
                .then(left.4.total_cmp(&right.4))
                .then(left.5.total_cmp(&right.5))
        });
        slices
    }

    fn matrix_pixel_union(matrices: &[SliceMatrix]) -> Vec<(i32, f64, f64)> {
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

        let mut union = Vec::new();
        for (row, mut runs) in rows {
            runs.sort_by(|left, right| left.0.total_cmp(&right.0));
            let mut merged_runs = Vec::<(f64, f64)>::new();
            for (start, end) in runs {
                if let Some(previous) = merged_runs.last_mut()
                    && start <= previous.1 + 1.0
                {
                    previous.1 = previous.1.max(end);
                } else {
                    merged_runs.push((start, end));
                }
            }
            union.extend(
                merged_runs
                    .into_iter()
                    .map(|(start, end)| (row, start, end)),
            );
        }
        union
    }

    fn scan_raw_tiles(
        image: &WrappedRgbImage,
        params: BasicParams,
        tile_fraction: f64,
    ) -> Vec<SliceMatrix> {
        let image_width = usize::try_from(image.width()).unwrap();
        let image_height = usize::try_from(image.height()).unwrap();
        let tile_width = (f64::from(image.width()) * tile_fraction)
            .ceil()
            .to_usize()
            .expect("positive tile fraction should produce a valid tile width");
        let tile_height = (f64::from(image.height()) * tile_fraction)
            .ceil()
            .to_usize()
            .expect("positive tile fraction should produce a valid tile height");
        let halo = tile_scan_overlap(params.blur_kernel_size())
            .saturating_add(2)
            .saturating_add(usize::try_from(params.blur_kernel_size() / 2).unwrap_or(usize::MAX));
        let mut matrices = Vec::new();
        for core_top in (0..image_height).step_by(tile_height) {
            let core_bottom = (core_top + tile_height).min(image_height);
            for core_left in (0..image_width).step_by(tile_width) {
                let core_right = (core_left + tile_width).min(image_width);
                let crop_left = core_left.saturating_sub(halo);
                let crop_top = core_top.saturating_sub(halo);
                let crop_right = (core_right + halo).min(image_width);
                let crop_bottom = (core_bottom + halo).min(image_height);
                let tile_image = image
                    .copy_region(
                        u32::try_from(crop_left).unwrap(),
                        u32::try_from(crop_top).unwrap(),
                        u32::try_from(crop_right - crop_left).unwrap(),
                        u32::try_from(crop_bottom - crop_top).unwrap(),
                    )
                    .unwrap();
                matrices.push(calculate_slices_for_tile(
                    image,
                    &tile_image,
                    crop_left,
                    crop_top,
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
        matrices
    }

    fn billard_takeoff_first_frame() -> WrappedRgbImage {
        let video_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../video/BillardTakeoff.mp4");
        let mut capture = videoio::VideoCapture::from_file(
            video_path
                .to_str()
                .expect("video fixture path should be UTF-8"),
            videoio::CAP_ANY,
        )
        .expect("BillardTakeoff video should open");
        assert!(
            capture
                .is_opened()
                .expect("video open state should be readable")
        );

        let mut bgr_frame = opencv::core::Mat::default();
        assert!(
            capture
                .read(&mut bgr_frame)
                .expect("first video frame should decode")
        );
        let mut rgb_frame = opencv::core::Mat::default();
        crate::slices::cvt_color(&bgr_frame, &mut rgb_frame, opencv::imgproc::COLOR_BGR2RGB)
            .expect("first frame should convert to RGB");
        WrappedRgbImage::new(rgb_frame)
    }

    fn point(x: f64, y: f64) -> CoordinatedPoint2D {
        CoordinatedPoint2D::new(
            AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
                Vec2D::new(0.0, 0.0),
                Vec2D::new(1.0, 0.0),
                Vec2D::new(0.0, 1.0),
            )),
            Vec2D::new(x, y),
        )
    }

    fn canonical_geometry(mosaics: &[WrappedRelativeMosaic]) -> Vec<Vec<(i32, f64, f64)>> {
        let mut geometries = Vec::new();
        for mosaic in mosaics {
            let matrix = mosaic.get_mosaic().get_slice_matrix();
            let mut rows = BTreeMap::<i32, Vec<(f64, f64)>>::new();
            for line in matrix.get_slice_lines() {
                for slice in line.get_slices() {
                    rows.entry(line.get_line_number())
                        .or_default()
                        .push((slice.get_start().get_x(), slice.get_end().get_x()));
                }
            }
            let mut geometry = Vec::new();
            for (row, mut runs) in rows {
                runs.sort_by(|left, right| left.0.total_cmp(&right.0));
                let mut merged_runs = Vec::<(f64, f64)>::new();
                for (start, end) in runs {
                    if let Some(previous) = merged_runs.last_mut()
                        && start <= previous.1 + 1.0
                    {
                        previous.1 = previous.1.max(end);
                    } else {
                        merged_runs.push((start, end));
                    }
                }
                geometry.extend(
                    merged_runs
                        .into_iter()
                        .map(|(start, end)| (row, start, end)),
                );
            }
            geometries.push(geometry);
        }
        geometries.sort_by(|left, right| {
            for (left_item, right_item) in left.iter().zip(right) {
                let order = left_item
                    .0
                    .cmp(&right_item.0)
                    .then(left_item.1.total_cmp(&right_item.1))
                    .then(left_item.2.total_cmp(&right_item.2));
                if !order.is_eq() {
                    return order;
                }
            }
            left.len().cmp(&right.len())
        });
        geometries
    }

    fn four_tile_crossing_image() -> WrappedRgbImage {
        let image = WrappedRgbImage::new_with_color(32, 24, [0, 0, 0]);
        for y in 3..21 {
            for x in 3..29 {
                image.set_pixel(x, y, [200, 150, 100]);
            }
        }
        image
    }

    #[test]
    fn parallel_deduction_merges_four_tile_components_before_expansion() {
        let image = four_tile_crossing_image();
        let rectangle = crate::math::Rectangle2D::new(Vec2D::new(0.0, 0.0), Vec2D::new(32.0, 24.0));

        for expansions in [0, 1] {
            let make_params = |tile_x, tile_y| {
                BasicParams::new_with_min_area(false, 15, expansions, false, 0.0, 0)
                    .with_relative_slice_tiles(tile_x, tile_y)
            };
            let single_tile =
                deduce_mosaics_par(&image, make_params(1.0, 1.0), &rectangle).unwrap();
            let four_by_four =
                deduce_mosaics_par(&image, make_params(0.25, 0.25), &rectangle).unwrap();
            let ten_by_ten = deduce_mosaics_par(&image, make_params(0.1, 0.1), &rectangle).unwrap();

            assert_eq!(four_by_four.len(), single_tile.len());
            assert_eq!(
                canonical_geometry(&four_by_four),
                canonical_geometry(&single_tile)
            );
            assert_eq!(ten_by_ten.len(), single_tile.len());
            assert_eq!(
                canonical_geometry(&ten_by_ten),
                canonical_geometry(&single_tile)
            );
        }
    }

    #[test]
    fn billard_takeoff_merged_mosaic_is_connected_when_isolated() {
        let image = billard_takeoff_first_frame();
        let surrounding_rectangle = crate::math::Rectangle2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(f64::from(image.width()), f64::from(image.height())),
        );
        let params = BasicParams::new(false, 15, 0).with_relative_slice_tiles(0.5, 0.5);
        let mosaics = deduce_mosaics_par(&image, params, &surrounding_rectangle)
            .expect("0.5x0.5 mosaic deduction should succeed");
        let snapshots = snapshot_mosaics(&mosaics, &image);
        let two_pixel_slice = (165, 950.0, 165.0, 951.0, 165.0, 2.0);
        let merged_mosaic = snapshots
            .iter()
            .find(|mosaic| mosaic.slices.len() > 1 && mosaic.slices.contains(&two_pixel_slice))
            .expect("0.5x0.5 mosaic should contain the two-pixel slice");
        assert_eq!(merged_mosaic.absolute_bounds, [174.0, 163.0, 1017.0, 203.0]);

        let (isolated_image, mut isolated_matrix) = isolate_mosaic_snapshot(merged_mosaic, 10);
        let diagnostic_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../video/billard_first_frame_0p5_merged_mosaic_isolated.png");
        isolated_image
            .save_to_file(
                diagnostic_path
                    .to_str()
                    .expect("isolated mosaic path should be UTF-8"),
            )
            .expect("isolated mosaic diagnostic image should be saved");

        let connected_mosaics = find_connected_slices(&mut isolated_matrix);
        assert_eq!(
            connected_mosaics.len(),
            1,
            "the isolated 0.5x0.5 mosaic should form one connected component"
        );
    }

    #[test]
    fn billard_black_mosaic_hardcoded_slice_matrix_is_one_connected_component() {
        let row_spans: &[(i32, &[(u32, u32)])] = &[
            (10, &[(842, 842)]),
            (11, &[(821, 853)]),
            (12, &[(786, 787), (819, 851)]),
            (13, &[(772, 850)]),
            (14, &[(766, 849)]),
            (15, &[(675, 848)]),
            (16, &[(661, 847)]),
            (17, &[(649, 846)]),
            (18, &[(603, 845)]),
            (19, &[(495, 668), (675, 845)]),
            (20, &[(483, 664), (678, 844)]),
            (21, &[(482, 663), (679, 844)]),
            (22, &[(481, 663), (680, 843)]),
            (23, &[(459, 662), (680, 843)]),
            (24, &[(447, 662), (680, 842)]),
            (25, &[(449, 662), (680, 842)]),
            (26, &[(449, 662), (681, 843)]),
            (27, &[(450, 663), (681, 843)]),
            (28, &[(450, 664), (680, 843)]),
            (29, &[(450, 666), (680, 840)]),
            (30, &[(451, 666), (677, 816)]),
            (31, &[(450, 668), (673, 776)]),
            (32, &[(450, 694), (697, 755)]),
            (33, &[(450, 700), (703, 715)]),
            (34, &[(449, 649), (652, 668), (676, 692)]),
            (35, &[(447, 629), (639, 641), (687, 691)]),
            (36, &[(442, 577), (640, 642)]),
            (37, &[(209, 527), (539, 544)]),
            (38, &[(208, 486), (490, 493), (508, 510)]),
            (39, &[(207, 448)]),
            (40, &[(206, 342), (345, 347), (363, 420)]),
            (41, &[(10, 333), (365, 365)]),
            (42, &[(13, 342)]),
            (43, &[(15, 313), (318, 326), (341, 341)]),
            (44, &[(17, 274), (320, 322)]),
            (45, &[(18, 232), (236, 256)]),
            (46, &[(20, 202), (204, 209), (219, 220), (237, 248)]),
            (47, &[(20, 22), (25, 198), (200, 201)]),
            (48, &[(27, 120), (131, 135), (165, 178)]),
            (
                49,
                &[
                    (29, 45),
                    (49, 50),
                    (55, 78),
                    (87, 98),
                    (110, 110),
                    (116, 120),
                ],
            ),
            (50, &[(30, 38), (49, 49), (75, 78), (110, 110)]),
        ];
        let image = WrappedRgbImage::new_with_color(864, 52, [255, 255, 255]);
        let mut slice_lines = Vec::new();

        for &(row, spans) in row_spans {
            let slices = spans
                .iter()
                .map(|&(start_x, end_x)| {
                    for x in start_x..=end_x {
                        image.set_pixel(x, u32::try_from(row).unwrap(), [0, 0, 0]);
                    }
                    AnnotatedSlice::new(
                        Slice::new(
                            &point(f64::from(start_x), f64::from(row)),
                            &point(f64::from(end_x), f64::from(row)),
                        ),
                        row,
                    )
                })
                .collect();
            slice_lines.push(SliceLine::new(row, slices));
        }

        let diagnostic_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../video");
        for extension in ["png", "jpg"] {
            let diagnostic_path = diagnostic_directory.join(format!(
                "billard_first_frame_0p5_hardcoded_mosaic_mask.{extension}"
            ));
            image
                .save_to_file(
                    diagnostic_path
                        .to_str()
                        .expect("hardcoded mosaic mask path should be UTF-8"),
                )
                .expect("hardcoded mosaic mask should be saved");
        }

        let mut slice_matrix = SliceMatrix::new(image);
        for line in slice_lines {
            slice_matrix.add(line);
        }

        let connected_mosaics = find_connected_slices(&mut slice_matrix);
        assert_eq!(connected_mosaics.len(), 1);
    }

    #[test]
    fn billard_left_half_height_tiles_merge_touching_boundary_mosaics() {
        let image = billard_takeoff_first_frame();
        let tile_width = image.width() / 2;
        let tile_height = image.height() / 2;
        let tile_height_usize = usize::try_from(tile_height).unwrap();
        let image_width = usize::try_from(image.width()).unwrap();
        let image_height = usize::try_from(image.height()).unwrap();
        let params = BasicParams::new(false, 15, 0).with_relative_slice_tiles(0.5, 0.5);
        let halo = tile_scan_overlap(params.blur_kernel_size())
            .saturating_add(2)
            .saturating_add(usize::try_from(params.blur_kernel_size() / 2).unwrap_or(usize::MAX));
        let upper_tile = SliceTile {
            core: Rectangle::new(
                Vec2D::new(0.0, 0.0),
                Vec2D::new(f64::from(tile_width), f64::from(tile_height)),
            ),
            origin_x: 0,
            origin_y: 0,
        };
        let lower_tile = SliceTile {
            core: Rectangle::new(
                Vec2D::new(0.0, f64::from(tile_height)),
                Vec2D::new(f64::from(tile_width), f64::from(image.height())),
            ),
            origin_x: 0,
            origin_y: tile_height_usize,
        };
        let mut upper = deduce_mosaics_for_tile(
            &image,
            params,
            &upper_tile,
            halo,
            image_width,
            image_height,
        )
        .expect("upper-left tile mosaic deduction should succeed");
        let lower = deduce_mosaics_for_tile(
            &image,
            params,
            &lower_tile,
            halo,
            image_width,
            image_height,
        )
        .expect("lower-left tile mosaic deduction should succeed");

        let contains_pixels = |mosaic: &WrappedMosaic, pixels: &[(i32, f64)]| {
            let matrix = mosaic.get_slice_matrix();
            pixels.iter().all(|&(row, x)| {
                matrix.get_line(row).is_some_and(|line| {
                    line.get_slices().iter().any(|slice| {
                        slice.get_start().get_x() <= x && x <= slice.get_end().get_x()
                    })
                })
            })
        };
        let upper_pixel = [(539, 35.0)];
        let lower_pixels = [(540, 34.0), (540, 35.0), (541, 34.0)];
        assert!(upper
            .get_mosaics_touching_down()
            .iter()
            .any(|mosaic| contains_pixels(mosaic, &upper_pixel)));
        assert!(lower
            .get_mosaics_touching_up()
            .iter()
            .any(|mosaic| contains_pixels(mosaic, &lower_pixels)));

        upper
            .append_down(&lower)
            .expect("left 0.5x0.5 tile containers should append vertically");

        let merged_pixels = [(539, 35.0), (540, 34.0), (540, 35.0), (541, 34.0)];
        let merged_mosaics = upper
            .get_mosaics()
            .iter()
            .filter(|mosaic| contains_pixels(mosaic, &merged_pixels))
            .collect::<Vec<_>>();
        assert_eq!(
            merged_mosaics.len(),
            1,
            "the touching upper and lower left-tile mosaics should merge into one mosaic"
        );
        assert_eq!(merged_mosaics[0].get_area(), 4.0);
    }

    #[test]
    fn billard_one_pixel_mosaic_touches_and_merges_with_bottom_three_pixels() {
        let image = billard_takeoff_first_frame();
        let make_matrix = |rows: &[(i32, &[(u32, u32)])]| {
            let mut matrix = SliceMatrix::new(image.clone());
            for &(row, spans) in rows {
                let slices = spans
                    .iter()
                    .map(|&(start_x, end_x)| {
                        AnnotatedSlice::new(
                            Slice::new(
                                &point(f64::from(start_x), f64::from(row)),
                                &point(f64::from(end_x), f64::from(row)),
                            ),
                            row,
                        )
                    })
                    .collect();
                matrix.add(SliceLine::new(row, slices));
            }
            matrix
        };
        let upper = WrappedMosaic::new(make_matrix(&[(539, &[(35, 35)])]));
        let lower = WrappedMosaic::new(make_matrix(&[
            (540, &[(34, 35)]),
            (541, &[(34, 34)]),
        ]));

        assert_eq!(upper.touching_down(&lower), Ok(true));
        assert_eq!(upper.try_merge_down(&lower), Ok(true));
        assert_eq!(upper.get_area(), 4.0);

        let merged_matrix = upper.get_slice_matrix();
        let merged_slices = merged_matrix
            .get_slice_lines()
            .iter()
            .flat_map(|line| {
                line.get_slices().iter().map(move |slice| {
                    (
                        line.get_line_number(),
                        slice.get_start().get_x(),
                        slice.get_end().get_x(),
                    )
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(
            merged_slices,
            vec![
                (539, 35.0, 35.0),
                (540, 34.0, 35.0),
                (541, 34.0, 34.0),
            ]
        );
    }

    #[test]
    fn billard_takeoff_first_frame_is_identical_for_parallel_tile_sizes() {
        let image = billard_takeoff_first_frame();
        let surrounding_rectangle = crate::math::Rectangle2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(f64::from(image.width()), f64::from(image.height())),
        );
        let params = BasicParams::new(false, 15, 0);
        let full_scan = calculate_slices(
            &image,
            crate::slices::Rectangle::new(
                Vec2D::new(0.0, 0.0),
                Vec2D::new(f64::from(image.width()), f64::from(image.height())),
            ),
            params,
        );
        for tile_fraction in [0.5, 0.25, 0.1] {
            let tiled_scans = scan_raw_tiles(&image, params, tile_fraction);
            assert_eq!(
                matrix_pixel_union(std::slice::from_ref(&full_scan)),
                matrix_pixel_union(&tiled_scans),
                "raw tiled scan differs at fraction {tile_fraction}"
            );
        }

        let tile_configurations = [
            (1.0, 1.0, "1x1"),
            (0.5, 0.5, "0p5x0p5"),
            (0.25, 0.25, "0p25x0p25"),
            (0.1, 0.1, "0p1x0p1"),
        ];
        let snapshots = tile_configurations.map(|(tile_x, tile_y, _)| {
            let params = BasicParams::new(false, 15, 0).with_relative_slice_tiles(tile_x, tile_y);
            let mosaics = deduce_mosaics_par(&image, params, &surrounding_rectangle)
                .expect("mosaic deduction should succeed");
            snapshot_mosaics(&mosaics, &image)
        });

        let additional_mosaic = snapshots[1]
            .iter()
            .filter(|mosaic| {
                !snapshots[0]
                    .iter()
                    .any(|baseline_mosaic| baseline_mosaic.slices == mosaic.slices)
            })
            .min_by(|left, right| left.absolute_area.total_cmp(&right.absolute_area))
            .expect("0.5x0.5 should contain an additional mosaic");
        let touching_mosaic = snapshots[1]
            .iter()
            .filter(|mosaic| {
                mosaic.slices != additional_mosaic.slices
                    && mosaic.absolute_area > additional_mosaic.absolute_area
                    && !snapshots[0]
                        .iter()
                        .any(|baseline_mosaic| baseline_mosaic.slices == mosaic.slices)
                    && mosaic_snapshots_touch(additional_mosaic, mosaic)
            })
            .max_by(|left, right| left.absolute_area.total_cmp(&right.absolute_area))
            .expect("a larger 0.5x0.5-only mosaic should touch the additional mosaic");
        let diagnostic_image = black_white_mosaic_mask(&[additional_mosaic, touching_mosaic], 8);
        let diagnostic_directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../video");
        let diagnostic_path =
            diagnostic_directory.join("billard_first_frame_0p5_touching_mosaics_mask.png");
        diagnostic_image
            .save_to_file(
                diagnostic_path
                    .to_str()
                    .expect("mosaic diagnostic path should be UTF-8"),
            )
            .expect("mosaic diagnostic mask should be saved");

        // Mosaic UUIDs are intentionally fresh for every deduction; all other result fields are captured.
        let baseline_pixels = canonical_pixel_union(&snapshots[0]);
        for (tile_fraction, tiled_snapshots) in [
            (0.5, &snapshots[1]),
            (0.25, &snapshots[2]),
            (0.1, &snapshots[3]),
        ] {
            let tiled_pixels = canonical_pixel_union(tiled_snapshots);
            let missing = baseline_pixels
                .iter()
                .filter(|pixel| !tiled_pixels.contains(pixel))
                .take(8)
                .copied()
                .collect::<Vec<_>>();
            let extra = tiled_pixels
                .iter()
                .filter(|pixel| !baseline_pixels.contains(pixel))
                .take(8)
                .copied()
                .collect::<Vec<_>>();
            assert!(
                baseline_pixels == tiled_pixels,
                "tiled pixel union mismatch at {tile_fraction}: baseline {}, tiled {}, missing {missing:?}, extra {extra:?}",
                baseline_pixels.len(),
                tiled_pixels.len(),
            );
        }
        assert_snapshot_sets_equal(&snapshots[0], &snapshots[1], 0.5);
        assert_snapshot_sets_equal(&snapshots[0], &snapshots[2], 0.25);
        assert_snapshot_sets_equal(&snapshots[0], &snapshots[3], 0.1);
    }

    #[test]
    fn billard_takeoff_first_frame_complete_slice_matrices_match_for_all_tile_sizes() {
        let image = billard_takeoff_first_frame();
        let surrounding_rectangle = crate::math::Rectangle2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(f64::from(image.width()), f64::from(image.height())),
        );
        let collect_complete_slice_matrix = |tile_fraction| {
            let params = BasicParams::new(false, 15, 0)
                .with_relative_slice_tiles(tile_fraction, tile_fraction);
            let mosaics = deduce_mosaics_par(&image, params, &surrounding_rectangle)
                .expect("mosaic deduction should succeed");
            complete_slice_matrix(&snapshot_mosaics(&mosaics, &image))
        };
        let baseline = collect_complete_slice_matrix(1.0);

        for tile_fraction in [0.5, 0.25, 0.1] {
            let tiled = collect_complete_slice_matrix(tile_fraction);
            let first_difference = baseline
                .iter()
                .zip(&tiled)
                .position(|(baseline_slice, tiled_slice)| baseline_slice != tiled_slice);
            assert!(
                baseline == tiled,
                "complete slice matrix differs at tile fraction {tile_fraction}: baseline {} slices, tiled {} slices, first differing index {first_difference:?}",
                baseline.len(),
                tiled.len(),
            );
        }
    }

    #[test]
    fn parallel_deduction_applies_min_area_after_merging_tile_fragments() {
        let image = WrappedRgbImage::new_with_color(32, 24, [255, 255, 255]);
        let rectangle = crate::math::Rectangle2D::new(Vec2D::new(0.0, 0.0), Vec2D::new(32.0, 24.0));
        let make_params = |tile_x, tile_y| {
            BasicParams::new_with_min_area(false, 0, 0, false, 500.0, 0)
                .with_relative_slice_tiles(tile_x, tile_y)
        };

        let single_tile = deduce_mosaics_par(&image, make_params(1.0, 1.0), &rectangle).unwrap();
        let quarter_tiles =
            deduce_mosaics_par(&image, make_params(0.25, 0.25), &rectangle).unwrap();
        let tenth_tiles = deduce_mosaics_par(&image, make_params(0.1, 0.1), &rectangle).unwrap();

        assert_eq!(single_tile.len(), 1);
        assert_eq!(quarter_tiles.len(), 1);
        assert_eq!(tenth_tiles.len(), 1);
        assert_eq!(
            canonical_geometry(&quarter_tiles),
            canonical_geometry(&single_tile)
        );
        assert_eq!(
            canonical_geometry(&tenth_tiles),
            canonical_geometry(&single_tile)
        );
    }

    #[test]
    fn parallel_deduction_rejects_invalid_tile_fractions() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let rectangle = crate::math::Rectangle2D::new(Vec2D::new(0.0, 0.0), Vec2D::new(8.0, 8.0));

        for invalid in [0.0, -0.25, 1.01, f64::NAN, f64::INFINITY] {
            let params = BasicParams::new(false, 15, 0).with_relative_slice_tiles(invalid, 1.0);
            assert!(deduce_mosaics_par(&image, params, &rectangle).is_err());

            let params = BasicParams::new(false, 15, 0).with_relative_slice_tiles(1.0, invalid);
            assert!(deduce_mosaics_par(&image, params, &rectangle).is_err());
        }
    }

    #[test]
    fn pads_nonempty_mosaic_bounds_and_skips_empty_mosaics() {
        let image = WrappedRgbImage::new_with_color(10, 10, [0, 0, 0]);
        let mut matrix = SliceMatrix::new(image.clone());
        matrix.add(SliceLine::new(
            4,
            vec![AnnotatedSlice::new(
                Slice::new(&point(2.0, 4.0), &point(5.0, 4.0)),
                4,
            )],
        ));
        matrix.add(SliceLine::new(
            7,
            vec![AnnotatedSlice::new(
                Slice::new(&point(3.0, 7.0), &point(6.0, 7.0)),
                7,
            )],
        ));

        let mosaics = [
            WrappedMosaic::new(matrix),
            WrappedMosaic::new(SliceMatrix::new(image)),
        ];
        let rectangles = deduce_rectangles(&mosaics);

        assert_eq!(rectangles.len(), 1);
        assert_eq!(rectangles[0].get_top_left().x, -3.0);
        assert_eq!(rectangles[0].get_top_left().y, -1.0);
        assert_eq!(rectangles[0].get_bottom_right().x, 11.0);
        assert_eq!(rectangles[0].get_bottom_right().y, 12.0);
        let empty = WrappedMosaic::new(SliceMatrix::new(WrappedRgbImage::new_with_color(
            1,
            1,
            [0, 0, 0],
        )));
        assert!(deduce_rectangles(&[empty]).is_empty());
    }
}
