#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::{
    math::{CoordinatedCircle2D, CoordinatedPoint2D, CoordinatedRectangle2D, Point2D},
    slices::{CachedData, SliceMatrix},
};
use uuid::Uuid;
use vs_math3d::math::Vec3d;

#[derive(Clone)]
/// A shape backed by its source image's exact slice geometry.
pub struct Mosaic {
    uuid: Uuid,
    slice_matrix: SliceMatrix,
    cached_data: Option<CachedData>,
    expansion_pending: bool,
}

impl Mosaic {
    pub(super) fn uuid(&self) -> Uuid {
        self.uuid
    }

    pub(super) fn slice_matrix(&self) -> &SliceMatrix {
        &self.slice_matrix
    }
}

impl Mosaic {
    /// Creates a mosaic from a slice matrix and applies its configured expansions.
    #[must_use]
    pub fn new(slice_matrix: SliceMatrix) -> Self {
        let mut mosaic = Self::new_unexpanded(slice_matrix);
        mosaic.apply_configured_expansion();
        mosaic
    }

    pub(super) fn new_unexpanded(slice_matrix: SliceMatrix) -> Self {
        Self {
            uuid: Uuid::new_v4(),
            slice_matrix,
            cached_data: None,
            expansion_pending: true,
        }
    }

    pub(super) fn apply_configured_expansion(&mut self) {
        if !self.expansion_pending {
            return;
        }
        for _ in 0..self.slice_matrix.num_mosaic_expansions() {
            self.slice_matrix.expand();
            self.slice_matrix.clip_to_image_bounds();
        }
        self.expansion_pending = false;
        self.cached_data = None;
    }

    pub(super) fn merge_all_slices(&mut self, other: &Mosaic) -> Result<(), String> {
        let self_was_expanded =
            !self.expansion_pending && self.slice_matrix.num_mosaic_expansions() > 0;
        let other_was_expanded =
            !other.expansion_pending && other.slice_matrix.num_mosaic_expansions() > 0;
        if self_was_expanded || other_was_expanded {
            return Err("only unexpanded mosaics can be merged during tile assembly".to_owned());
        }
        self.slice_matrix
            .merge_slice_matrix_as_union(other.slice_matrix.clone())?;
        self.cached_data = None;
        Ok(())
    }

    /// Returns the smallest rectangle containing this mosaic's slices.
    pub fn get_bounding_box(&mut self) -> CoordinatedRectangle2D {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_bounding_box()
    }

    /// Returns the circle centered at the center of mass and reaching the farthest slice pixel.
    pub fn get_bounding_circle(&mut self) -> CoordinatedCircle2D {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_bounding_circle()
    }

    /// Returns the area-weighted center of mass of this mosaic.
    pub fn get_center_of_mass(&mut self) -> CoordinatedPoint2D {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_center_of_mass()
    }

    /// Returns the total pixel mass of this mosaic.
    pub fn get_area(&mut self) -> f64 {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_area()
    }

    /// Returns the slice endpoint farthest from `point`, if this mosaic contains any slices.
    #[must_use]
    pub fn deduce_longest_distance_point(
        &self,
        point: &CoordinatedPoint2D,
    ) -> Option<CoordinatedPoint2D> {
        self.slice_matrix.deduce_longest_distance_point(point)
    }

    /// Returns whether `other` touches this mosaic on the right.
    ///
    /// Returns an error when the mosaics do not share the same source image and options.
    pub fn touching_right(&self, other: &Mosaic) -> Result<bool, String> {
        self.slice_matrix
            .validate_compatibility(&other.slice_matrix)?;
        Ok(self.slice_matrix.touching_right(&other.slice_matrix))
    }

    /// Returns whether `other` touches this mosaic below it.
    ///
    /// Returns an error when the mosaics do not share the same source image and options.
    pub fn touching_down(&self, other: &Mosaic) -> Result<bool, String> {
        self.slice_matrix
            .validate_compatibility(&other.slice_matrix)?;
        Ok(self.slice_matrix.touching_down(&other.slice_matrix))
    }

    /// Merges `other` into this mosaic when it touches on the right.
    ///
    /// Returns an error when the mosaics do not share the same source image and options.
    pub fn try_merge_right(&mut self, other: &Mosaic) -> Result<bool, String> {
        if !self.touching_right(other)? {
            return Ok(false);
        }
        self.slice_matrix.merge_right(&other.slice_matrix);
        self.cached_data = None;
        Ok(true)
    }

    /// Merges `other` into this mosaic when it touches below it.
    ///
    /// Returns an error when the mosaics do not share the same source image and options.
    pub fn try_merge_down(&mut self, other: &Mosaic) -> Result<bool, String> {
        if !self.touching_down(other)? {
            return Ok(false);
        }
        self.slice_matrix.merge_down(&other.slice_matrix);
        self.cached_data = None;
        Ok(true)
    }

    fn calculate_cached_data(&mut self) {
        if self.cached_data.is_some() {
            return;
        }
        self.cached_data = Some(self.slice_matrix.calculate_cached_data());
    }

    pub(super) fn contains_point(&self, point: &CoordinatedPoint2D) -> bool {
        self.slice_matrix.contains_point(point)
    }

    pub(super) fn contains_global_point_fast(&self, point: &Point2D) -> bool {
        self.slice_matrix.contains_global_point_fast(point)
    }

    pub(super) fn get_average_color(&mut self) -> Vec3d {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_average_color_vec()
    }
}
