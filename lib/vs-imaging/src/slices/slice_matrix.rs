#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::math::AnonymizedCoordinateSystem;
use crate::math::CoordinateSystem2D;
use crate::math::CoordinatedCircle2D;
use crate::math::CoordinatedPoint2D;
use crate::math::CoordinatedRectangle2D;
use crate::math::Point2D;
use crate::math::Rectangle2D as MathRectangle;
use crate::slices::Tag;
use crate::slices::funcs::get_overlaps;
use num_traits::ToPrimitive;
use std::collections::BTreeMap;
use vs_math2d::math::Vec2D;
use vs_math3d::math::Vec3d;

use super::{
    AnnotatedSlice, CachedData, Rectangle, RgbPixelReader, Slice, SliceLine, WrappedRgbImage,
    f64_from_usize, usize_from_f64, usize_from_u32,
};

#[derive(Clone)]
pub struct SliceMatrix {
    lines: Vec<SliceLine>,
    image: WrappedRgbImage,
    num_mosaic_expansions: u32,
    include_ascii_art: bool,
}

impl SliceMatrix {
    pub(super) fn lines(&self) -> &Vec<SliceLine> {
        &self.lines
    }

    pub(super) fn image(&self) -> &WrappedRgbImage {
        &self.image
    }

    pub(crate) fn num_mosaic_expansions(&self) -> u32 {
        self.num_mosaic_expansions
    }

    #[cfg(test)]
    pub(crate) fn shares_source_image_with(&self, image: &WrappedRgbImage) -> bool {
        self.image.shares_identity_with(image)
    }

    #[must_use]
    pub fn include_ascii_art(&self) -> bool {
        self.include_ascii_art
    }

    #[must_use]
    pub fn get_mass(&self) -> f64 {
        self.lines
            .iter()
            .flat_map(SliceLine::slices)
            .map(AnnotatedSlice::get_mass)
            .sum()
    }
}

impl SliceMatrix {
    #[must_use]
    pub fn new(image: WrappedRgbImage) -> Self {
        Self::new_with_mosaic_expansions(image, 0)
    }

    #[must_use]
    pub(crate) fn new_with_mosaic_expansions(
        image: WrappedRgbImage,
        num_mosaic_expansions: u32,
    ) -> Self {
        Self::new_with_options(image, num_mosaic_expansions, false)
    }

    #[must_use]
    pub(crate) fn new_with_options(
        image: WrappedRgbImage,
        num_mosaic_expansions: u32,
        include_ascii_art: bool,
    ) -> Self {
        Self {
            lines: Vec::new(),
            image,
            num_mosaic_expansions,
            include_ascii_art,
        }
    }

    pub fn add(&mut self, line: SliceLine) {
        self.lines.push(line);
    }

    #[must_use]
    #[allow(clippy::float_cmp)]
    pub fn touching_right(&self, other: &SliceMatrix) -> bool {
        self.lines.iter().any(|line| {
            let Some(rightmost) = line
                .slices()
                .iter()
                .max_by(|a, b| a.get_end().get_x().total_cmp(&b.get_end().get_x()))
            else {
                return false;
            };
            other.lines.iter().any(|other_line| {
                if other_line.line_number() != line.line_number() {
                    return false;
                }
                other_line
                    .slices()
                    .iter()
                    .min_by(|a, b| a.get_start().get_x().total_cmp(&b.get_start().get_x()))
                    .is_some_and(|leftmost| {
                        rightmost.get_end().get_x() + 1.0 == leftmost.get_start().get_x()
                    })
            })
        })
    }

    pub fn merge_right(&mut self, other: &SliceMatrix) {
        let mut rows: BTreeMap<i32, SliceLine> = BTreeMap::new();
        for mut line in self.lines.drain(..) {
            line.maintain_slices();
            if let Some(existing) = rows.get_mut(&line.line_number()) {
                existing.add_slices(&line);
            } else {
                rows.insert(line.line_number(), line);
            }
        }
        for line in &other.lines {
            if let Some(existing) = rows.get_mut(&line.line_number()) {
                existing.merge_right(line);
            } else {
                let mut line = line.clone();
                line.maintain_slices();
                rows.insert(line.line_number(), line);
            }
        }
        self.lines = rows.into_values().collect();
    }

    #[must_use]
    pub fn touching_down(&self, other: &SliceMatrix) -> bool {
        let other_first_line_number = match other.lines.first() {
            Some(line) => line.line_number(),
            None => return false,
        };
        let self_last_line_number = match self.lines.last() {
            Some(line) => line.line_number(),
            None => return false,
        };
        if other_first_line_number > self_last_line_number + 1 {
            return false;
        }
        // check that all lines do not overlap on the same line
        for line_number in other_first_line_number..=self_last_line_number {
            let self_line = self.get_line(line_number);
            let other_line = other.get_line(line_number);
            match (self_line, other_line) {
                (Some(self_line), Some(other_line)) => {
                    let overlaps = get_overlaps(self_line, other_line);
                    if overlaps.iter().any(|overlap| {
                        overlap.left_tag() == Tag::Filled && overlap.right_tag() == Tag::Filled
                    }) {
                        return false;
                    }
                }
                _ => {}
            }
        }
        // return as soon as an overlap to a previous line is found
        for line_number in other_first_line_number..=self_last_line_number + 2 {
            let self_line = self.get_line(line_number - 1);
            let other_line = other.get_line(line_number);
            match (self_line, other_line) {
                (Some(self_line), Some(other_line)) => {
                    let overlaps = get_overlaps(self_line, other_line);
                    if overlaps.iter().any(|overlap| {
                        overlap.left_tag() == Tag::Filled && overlap.right_tag() == Tag::Filled
                    }) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    pub fn merge_down(&mut self, other: &SliceMatrix) {
        if self.touching_down(other) {
            self.merge_anywhere(other);
        }
    }

    fn merge_anywhere(&mut self, other: &SliceMatrix) {
        self.lines.sort_by_key(SliceLine::line_number);
        for other_line in &other.lines {
            if other_line.slices().is_empty() {
                continue;
            }
            if let Some(existing_line) = self
                .lines
                .iter_mut()
                .find(|line| line.line_number() == other_line.line_number())
            {
                existing_line.add_slices(other_line);
                existing_line.merge_adjacent_slices();
            } else {
                let mut line = other_line.clone();
                line.maintain_slices();
                self.insert_where_needed(line);
            }
        }
    }

    pub fn merge_slice_matrix(&mut self, other: SliceMatrix) -> Result<(), String> {
        self.merge_slice_matrix_with_mode(other, false)
    }

    pub(crate) fn merge_slice_matrix_as_union(&mut self, other: SliceMatrix) -> Result<(), String> {
        self.merge_slice_matrix_with_mode(other, true)
    }

    fn merge_slice_matrix_with_mode(
        &mut self,
        other: SliceMatrix,
        as_union: bool,
    ) -> Result<(), String> {
        self.validate_compatibility(&other)?;

        self.lines.extend(other.lines);
        self.lines.sort_by_key(SliceLine::line_number);
        let mut merged_lines: Vec<SliceLine> = Vec::with_capacity(self.lines.len());
        for line in self.lines.drain(..) {
            if let Some(existing) = merged_lines
                .last_mut()
                .filter(|existing| existing.line_number() == line.line_number())
            {
                existing.slices_mut().extend(line.slices().iter().cloned());
            } else {
                merged_lines.push(line);
            }
        }
        self.lines = merged_lines;
        for line in &mut self.lines {
            line.sort_slices();
            if as_union {
                line.merge_overlapping_slices();
                line.merge_adjacent_slices();
            }
        }
        Ok(())
    }

    pub(crate) fn validate_compatibility(&self, other: &SliceMatrix) -> Result<(), String> {
        if !self.image.shares_identity_with(&other.image) {
            return Err("slice matrices must reference the same source image".to_owned());
        }
        if self.num_mosaic_expansions != other.num_mosaic_expansions
            || self.include_ascii_art != other.include_ascii_art
        {
            return Err("slice matrices must use identical options".to_owned());
        }
        Ok(())
    }

    #[must_use]
    pub fn get_average_color_for_slice(&self, slice: &AnnotatedSlice) -> Vec3d {
        let start = slice.get_start();
        let end = slice.get_end();
        let start_x = usize_from_f64(start.get_x());
        let end_x = usize_from_f64(end.get_x());
        let y = usize_from_f64(start.get_y());
        assert!(
            start_x <= end_x
                && end_x < usize_from_u32(self.image.width())
                && y < usize_from_u32(self.image.height()),
            "slice coordinates must be within the source image"
        );
        let reader = RgbPixelReader::new(&self.image).expect("failed to access RGB image");
        let mut color = Vec3d::new(0.0, 0.0, 0.0);
        for x in start_x..=end_x {
            let pixel = unsafe { reader.pixel_unchecked(x, y) };
            color += Vec3d::new(
                f64::from(pixel[0]),
                f64::from(pixel[1]),
                f64::from(pixel[2]),
            );
        }
        color / f64_from_usize(end_x - start_x + 1)
    }

    #[must_use]
    pub fn deduce_longest_distance_point(
        &self,
        point: &CoordinatedPoint2D,
    ) -> Option<CoordinatedPoint2D> {
        let mut longest_distance = 0.0;
        let mut longest_distance_point = None;
        for line in &self.lines {
            for slice in line.slices() {
                let inner_slice = slice.get_slice();
                for endpoint in [inner_slice.get_start(), inner_slice.get_end()] {
                    let distance = point.distance_to(endpoint);
                    if distance > longest_distance {
                        longest_distance = distance;
                        longest_distance_point = Some(endpoint.clone());
                    }
                }
            }
        }
        longest_distance_point
    }

    #[must_use]
    pub fn get_top_line_number(&self) -> Option<i32> {
        self.lines
            .first()
            .map(super::slice_line::SliceLine::line_number)
    }

    #[must_use]
    pub fn get_bottom_line_number(&self) -> Option<i32> {
        self.lines
            .last()
            .map(super::slice_line::SliceLine::line_number)
    }

    #[must_use]
    pub fn get_top_left_slice(&self) -> Option<SliceLine> {
        let annotated_slice = self
            .lines
            .first()
            .and_then(|line| line.slices().first().cloned());
        annotated_slice.map(|slice| SliceLine::new(slice.line_number(), vec![slice]))
    }

    pub(super) fn get_first_slice(&self) -> Option<SliceLine> {
        self.lines.iter().find_map(|line| {
            line.slices()
                .last()
                .cloned()
                .map(|slice| SliceLine::new(slice.line_number(), vec![slice]))
        })
    }

    #[must_use]
    pub fn get_line_below(&self, line_number: i32) -> Option<&SliceLine> {
        let target = line_number.checked_add(1)?;
        self.lines.iter().find(|line| line.line_number() == target)
    }

    #[must_use]
    pub fn get_line_above(&self, line_number: i32) -> Option<&SliceLine> {
        let target = line_number.checked_sub(1)?;
        self.lines.iter().find(|line| line.line_number() == target)
    }

    #[must_use]
    pub fn get_line(&self, line_number: i32) -> Option<&SliceLine> {
        self.lines
            .iter()
            .find(|line| line.line_number() == line_number)
    }

    #[must_use]
    pub fn find_touching_slices(&self, line: &SliceLine, direction: i32) -> Option<SliceLine> {
        let touching_line = if direction == -1 {
            self.get_line_below(line.line_number())
        } else {
            self.get_line_above(line.line_number())
        };
        touching_line?;
        let mut result_line = SliceLine::new(touching_line.unwrap().line_number(), Vec::new());
        for slice in line.slices() {
            for touching_slice in touching_line.unwrap().slices() {
                let does_touch = slice.touches(touching_slice);
                if does_touch {
                    result_line.add(touching_slice.clone());
                }
            }
        }
        if result_line.slices().is_empty() {
            None
        } else {
            Some(result_line)
        }
    }

    fn insert_where_needed(&mut self, line: SliceLine) {
        if let Some(pos) = self
            .lines
            .iter()
            .position(|l| l.line_number() > line.line_number())
        {
            self.lines.insert(pos, line);
        } else {
            self.lines.push(line);
        }
    }

    pub fn add_slices(&mut self, line: SliceLine) {
        if let Some(existing_line) = self
            .lines
            .iter_mut()
            .find(|l| l.line_number() == line.line_number())
        {
            existing_line.add_slices(&line);
        } else {
            self.insert_where_needed(line);
        }
    }

    pub fn remove_slices(&mut self, line: &SliceLine) {
        if let Some(existing_line) = self
            .lines
            .iter_mut()
            .find(|l| l.line_number() == line.line_number())
        {
            existing_line
                .slices_mut()
                .retain(|slice| !line.slices().contains(slice));
            if existing_line.slices().is_empty() {
                self.lines.retain(|l| l.line_number() != line.line_number());
            }
        }
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> Rectangle {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for line in &self.lines {
            for slice in line.slices() {
                min_x = min_x.min(slice.get_slice().get_start().get_x());
                max_x = max_x.max(slice.get_slice().get_end().get_x());
                min_y = min_y.min(slice.get_slice().get_start().get_y());
                max_y = max_y.max(slice.get_slice().get_end().get_y());
            }
        }

        Rectangle::new(Vec2D::new(min_x, min_y), Vec2D::new(max_x, max_y))
    }

    #[must_use]
    pub fn calculate_cached_data(&self) -> CachedData {
        let mut masses = Vec::new();
        let mut tl = Vec2D::new(f64::INFINITY, f64::INFINITY);
        let mut br = Vec2D::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut colors = Vec::new();
        let image_width = usize_from_u32(self.image.width());
        let image_height = usize_from_u32(self.image.height());
        let rgb_reader =
            RgbPixelReader::from_guard(self.image.get_mat()).expect("failed to access RGB image");
        for line in &self.lines {
            for slice in line.slices() {
                masses.push((slice.get_mass(), slice.get_midpoint()));
                let inner_slice = slice.get_slice();
                let left_point = inner_slice.get_start();
                let right_point = inner_slice.get_end();
                tl.x = tl.x.min(left_point.get_x());
                tl.y = tl.y.min(left_point.get_y());
                br.x = br.x.max(right_point.get_x());
                br.y = br.y.max(right_point.get_y());
                let start_x = usize_from_f64(left_point.get_x());
                let end_x = usize_from_f64(right_point.get_x());
                let y = usize_from_f64(left_point.get_y());
                assert!(
                    start_x <= end_x && end_x < image_width && y < image_height,
                    "slice coordinates must be within the source image"
                );
                for x in start_x..=end_x {
                    colors.push(unsafe { rgb_reader.pixel_unchecked(x, y) });
                }
            }
        }
        let global_coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));
        let tl_coordinated = CoordinatedPoint2D::new(global_coordinate_system.clone(), tl);
        let br_coordinated = CoordinatedPoint2D::new(global_coordinate_system.clone(), br);
        let bounding_box =
            CoordinatedRectangle2D::new(tl_coordinated.clone(), br_coordinated.clone());
        let center_of_mass = masses
            .iter()
            .fold(Vec2D::new(0.0, 0.0), |acc, (mass, midpoint)| {
                let deref_mass = *mass;
                acc + *midpoint * deref_mass
            })
            / masses.iter().map(|(mass, _)| *mass).sum::<f64>();
        let coordinated_center_of_mass =
            CoordinatedPoint2D::new(global_coordinate_system.clone(), center_of_mass);
        let max_radius_from_center = self
            .deduce_longest_distance_point(&coordinated_center_of_mass)
            .map_or(0.0, |point| point.distance_to(&coordinated_center_of_mass));
        let bounding_circle =
            CoordinatedCircle2D::new(coordinated_center_of_mass.clone(), max_radius_from_center);
        let area = masses.iter().map(|(mass, _)| *mass).sum::<f64>();

        let average_color_vec = colors.iter().fold(Vec3d::new(0.0, 0.0, 0.0), |acc, pixel| {
            acc + Vec3d::new(
                f64::from(pixel[0]),
                f64::from(pixel[1]),
                f64::from(pixel[2]),
            )
        }) / f64_from_usize(colors.len());
        CachedData::new(
            bounding_box,
            bounding_circle,
            coordinated_center_of_mass,
            area,
            average_color_vec,
        )
    }

    #[must_use]
    pub fn contains_point(&self, point: &CoordinatedPoint2D) -> bool {
        let global_coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));
        let global_point = point.convert_to(global_coordinate_system.clone());
        let y_coordinate = global_point.get_y().floor();
        let Some(line_number) = y_coordinate.to_i32() else {
            return false;
        };
        let Some(line) = self
            .lines
            .iter()
            .find(|line| line.line_number() == line_number)
        else {
            return false;
        };
        let point_rectangle_tl = Point2D::new(Vec2D::new(
            global_point.get_x().floor(),
            global_point.get_y().floor(),
        ));
        let point_rectangle_br = Point2D::new(Vec2D::new(
            (global_point.get_x() + 1.0).floor(),
            (global_point.get_y() + 1.0).floor(),
        ));
        let point_rectangle =
            MathRectangle::new(point_rectangle_tl.point, point_rectangle_br.point);
        for slice in line.get_slices() {
            if point_rectangle.overlaps(&slice.slice().get_global_rectangle().get_local_rectangle())
            {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn contains_global_point_fast(&self, point: &Point2D) -> bool {
        let global_x_start = point.get_x().floor();
        let global_x_end = (point.get_x() + 1.0).floor();
        let global_y = point.get_y().floor();
        let Some(line_number) = global_y.to_i32() else {
            return false;
        };
        let Some(line) = self
            .lines
            .iter()
            .find(|line| line.line_number() == line_number)
        else {
            return false;
        };
        for slice in line.get_slices() {
            let rect = slice.slice().get_global_rectangle().get_local_rectangle();
            if global_x_end >= rect.get_top_left().x && global_x_start <= rect.get_bottom_right().x
            {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn get_slice_lines(&self) -> Vec<SliceLine> {
        self.lines.clone()
    }

    pub fn expand(&mut self) {
        if self.lines.is_empty() {
            return;
        }

        for line in &mut self.lines {
            line.expand_by(1.0);
            line.merge_overlapping_slices();
        }

        let original_lines = self.lines.clone();
        let original_len = original_lines.len();
        let mut borrowed_neighbors = vec![Vec::<Vec<AnnotatedSlice>>::new(); original_len];

        for index in 0..original_len {
            let line_number = original_lines[index].line_number();
            if index > 0 {
                let mut upper = original_lines[index - 1].slices().clone();
                for slice in &mut upper {
                    let delta = f64::from(line_number) - f64::from(slice.line_number());
                    slice.set_line_number(line_number);
                    let new_start = slice.slice().get_start().plus(Vec2D::new(0.0, delta));
                    let new_end = slice.slice().get_end().plus(Vec2D::new(0.0, delta));
                    slice.set_slice(Slice::new(&new_start, &new_end));
                }
                borrowed_neighbors[index].push(upper);
            }
            if index + 1 < original_len {
                let mut lower = original_lines[index + 1].slices().clone();
                for slice in &mut lower {
                    let delta = f64::from(line_number) - f64::from(slice.line_number());
                    slice.set_line_number(line_number);
                    let new_start = slice.slice().get_start().plus(Vec2D::new(0.0, delta));
                    let new_end = slice.slice().get_end().plus(Vec2D::new(0.0, delta));
                    slice.set_slice(Slice::new(&new_start, &new_end));
                }
                borrowed_neighbors[index].push(lower);
            }
        }

        let mut inserted_top = false;
        if let Some(first_line) = original_lines.first() {
            let mut new_top_slices = first_line.slices().clone();
            for slice in &mut new_top_slices {
                slice.set_line_number(
                    slice
                        .line_number()
                        .checked_sub(1)
                        .expect("top line number should fit within i32"),
                );
            }
            let top_line_number = first_line
                .line_number()
                .checked_sub(1)
                .expect("top line number should fit within i32");
            let mut new_top_line = SliceLine::new(top_line_number, new_top_slices);
            new_top_line.merge_overlapping_slices();
            self.insert_where_needed(new_top_line);
            inserted_top = true;
        }

        if let Some(last_line) = original_lines.last() {
            let mut new_bottom_slices = last_line.slices().clone();
            for slice in &mut new_bottom_slices {
                slice.set_line_number(
                    slice
                        .line_number()
                        .checked_add(1)
                        .expect("bottom line number should fit within i32"),
                );
            }
            let mut new_bottom_line = SliceLine::new(
                last_line
                    .line_number()
                    .checked_add(1)
                    .expect("bottom line number should fit within i32"),
                new_bottom_slices,
            );
            new_bottom_line.merge_overlapping_slices();
            self.insert_where_needed(new_bottom_line);
        }

        for (index, neighbor_groups) in borrowed_neighbors.into_iter().enumerate() {
            let target_index = if inserted_top { index + 1 } else { index };
            for neighbor_group in neighbor_groups {
                self.lines[target_index].slices_mut().extend(neighbor_group);
            }
            self.lines[target_index].maintain_slices();
            self.lines[target_index].merge_overlapping_slices();
        }
    }

    pub(crate) fn clip_to_image_bounds(&mut self) {
        let width = self.image.width();
        let height = self.image.height();
        if width == 0 || height == 0 {
            self.lines.clear();
            return;
        }

        let max_x = f64::from(width - 1);
        let image_height = usize_from_u32(height);
        self.lines.retain_mut(|line| {
            let Ok(row) = usize::try_from(line.line_number()) else {
                return false;
            };
            if row >= image_height {
                return false;
            }
            line.slices_mut().retain_mut(|annotated_slice| {
                let slice = annotated_slice.get_slice();
                let start = slice.get_start();
                let end = slice.get_end();
                let clipped_start_x = start.get_x().max(0.0);
                let clipped_end_x = end.get_x().min(max_x);
                if clipped_start_x > clipped_end_x {
                    return false;
                }

                let clipped_start = start.plus(Vec2D::new(clipped_start_x - start.get_x(), 0.0));
                let clipped_end = end.plus(Vec2D::new(clipped_end_x - end.get_x(), 0.0));
                annotated_slice.set_slice(Slice::new(&clipped_start, &clipped_end));
                true
            });
            !line.slices().is_empty()
        });
    }
}
