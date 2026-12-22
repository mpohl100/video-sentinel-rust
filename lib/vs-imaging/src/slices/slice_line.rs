#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::math::CoordinatedPoint2D;
use vs_math2d::math::Vec2D;

use super::{AnnotatedSlice, Slice};

#[derive(Clone)]
pub struct SliceLine {
    line_number: i32,
    slices: Vec<AnnotatedSlice>,
}

impl SliceLine {
    pub(super) fn slices_mut(&mut self) -> &mut Vec<AnnotatedSlice> {
        &mut self.slices
    }

    pub(super) fn line_number(&self) -> i32 {
        self.line_number
    }

    pub(super) fn slices(&self) -> &Vec<AnnotatedSlice> {
        &self.slices
    }
}

impl SliceLine {
    #[must_use]
    pub fn new(line_number: i32, slices: Vec<AnnotatedSlice>) -> Self {
        Self {
            line_number,
            slices,
        }
    }

    pub fn maintain_slices(&mut self) {
        // remove duplicates of the same slice
        self.sort_slices();
        self.slices.dedup();
    }

    pub(super) fn sort_slices(&mut self) {
        self.slices.sort_by(|a, b| {
            let a_start_x = a.slice().get_start().get_x();
            let a_end_x = a.slice().get_end().get_x();
            let b_start_x = b.slice().get_start().get_x();
            let b_end_x = b.slice().get_end().get_x();
            a_start_x
                .partial_cmp(&b_start_x)
                .unwrap()
                .then(a_end_x.partial_cmp(&b_end_x).unwrap())
        });
    }

    pub(super) fn merge_overlapping_slices(&mut self) {
        if self.slices.len() < 2 {
            return;
        }

        let mut merged = vec![self.slices[0].clone()];
        for slice in self.slices.iter().skip(1) {
            let previous = merged.last_mut().unwrap();
            let previous_end = previous.slice().get_end().get_x();
            let current_start = slice.slice().get_start().get_x();
            if previous_end >= current_start {
                let new_end = previous_end.max(slice.slice().get_end().get_x());
                *previous = AnnotatedSlice::new(
                    Slice::new(
                        previous.slice().get_start(),
                        &CoordinatedPoint2D::new(
                            previous.slice().get_end().get_coordinate_system().clone(),
                            Vec2D::new(new_end, previous.slice().get_end().get_y()),
                        ),
                    ),
                    previous.line_number(),
                );
            } else {
                merged.push(slice.clone());
            }
        }
        self.slices = merged;
    }

    #[allow(clippy::float_cmp)]
    pub(super) fn merge_adjacent_slices(&mut self) {
        self.maintain_slices();
        if self.slices.len() < 2 {
            return;
        }

        let mut merged = vec![self.slices[0].clone()];
        for slice in self.slices.iter().skip(1) {
            let previous = merged.last_mut().expect("merged line is non-empty");
            let previous_end = previous.slice().get_end().get_x();
            let current_start = slice.slice().get_start().get_x();
            if previous_end + 1.0 == current_start {
                *previous = AnnotatedSlice::new(
                    Slice::new(previous.slice().get_start(), slice.slice().get_end()),
                    self.line_number,
                );
            } else {
                merged.push(slice.clone());
            }
        }
        self.slices = merged;
    }

    pub fn merge_right(&mut self, other: &SliceLine) {
        assert!(
            self.line_number == other.line_number,
            "Cannot merge slice lines with different line numbers"
        );
        if other.slices.is_empty() {
            return;
        }
        if self.slices.is_empty() {
            self.slices.clone_from(&other.slices);
            self.maintain_slices();
            return;
        }

        let current_end = self.slices.last().unwrap().slice().get_end().get_x();
        let other_start = other.slices[0].slice().get_start().get_x();
        let mut other_index = 0;
        if current_end >= other_start {
            let current = self.slices.last_mut().unwrap();
            *current = AnnotatedSlice::new(
                Slice::new(
                    current.slice().get_start(),
                    other.slices[0].slice().get_end(),
                ),
                self.line_number,
            );
            other_index = 1;
        }
        self.slices
            .extend(other.slices.iter().skip(other_index).cloned());
        self.maintain_slices();
    }

    #[must_use]
    pub fn does_overlap(&self, bottom: &SliceLine) -> bool {
        if self.slices.is_empty()
            || bottom.slices.is_empty()
            || self.line_number.checked_add(1) != Some(bottom.line_number)
        {
            return false;
        }
        self.slices
            .iter()
            .any(|top_slice| bottom.slices.iter().any(|slice| top_slice.touches(slice)))
    }

    #[must_use]
    pub fn overlaps_in_any_way(&self, other: &SliceLine) -> bool {
        self.slices.iter().any(|slice| {
            other.slices.iter().any(|other_slice| {
                let start = slice.slice().get_start().get_x();
                let end = slice.slice().get_end().get_x();
                let other_start = other_slice.slice().get_start().get_x();
                let other_end = other_slice.slice().get_end().get_x();
                (start <= other_end - 1.0 && end >= other_start + 1.0)
                    || (other_start <= end - 1.0 && other_end >= start + 1.0)
            })
        })
    }

    pub(super) fn expand_by(&mut self, pixels: f64) {
        for slice in &mut self.slices {
            let new_start = slice.slice().get_start().plus(Vec2D::new(-pixels, 0.0));
            let new_end = slice.slice().get_end().plus(Vec2D::new(pixels, 0.0));
            *slice = AnnotatedSlice::new(Slice::new(&new_start, &new_end), slice.line_number());
        }
    }

    pub fn add_unchecked(&mut self, slice: AnnotatedSlice) {
        assert!(
            slice.line_number() == self.line_number,
            "Slice line number does not match SliceLine's line number"
        );
        self.slices.push(slice);
    }

    pub fn add(&mut self, slice: AnnotatedSlice) {
        assert!(
            slice.line_number() == self.line_number,
            "Slice line number does not match SliceLine's line number"
        );
        self.slices.push(slice);
        self.maintain_slices();
    }

    pub fn add_slices(&mut self, slice_line: &SliceLine) {
        assert!(
            slice_line.line_number == self.line_number,
            "Slice line number does not match SliceLine's line number"
        );
        self.slices.extend(slice_line.slices.clone());
        self.maintain_slices();
    }

    #[must_use]
    pub fn get_line_number(&self) -> i32 {
        self.line_number
    }

    #[must_use]
    pub fn get_slices(&self) -> &[AnnotatedSlice] {
        &self.slices
    }
}
