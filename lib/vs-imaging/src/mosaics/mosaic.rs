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
pub(super) struct Mosaic {
    uuid: Uuid,
    slice_matrix: SliceMatrix,
    cached_data: Option<CachedData>,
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
    pub fn new(mut slice_matrix: SliceMatrix) -> Self {
        for _ in 0..slice_matrix.num_mosaic_expansions() {
            slice_matrix.expand();
            slice_matrix.clip_to_image_bounds();
        }
        Self {
            uuid: Uuid::new_v4(),
            slice_matrix,
            cached_data: None,
        }
    }

    pub fn get_bounding_box(&mut self) -> CoordinatedRectangle2D {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_bounding_box()
    }

    pub fn get_bounding_circle(&mut self) -> CoordinatedCircle2D {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_bounding_circle()
    }

    pub fn get_center_of_mass(&mut self) -> CoordinatedPoint2D {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_center_of_mass()
    }

    pub fn get_area(&mut self) -> f64 {
        self.calculate_cached_data();
        self.cached_data.as_ref().unwrap().get_area()
    }

    pub fn deduce_longest_distance_point(
        &self,
        point: &CoordinatedPoint2D,
    ) -> Option<CoordinatedPoint2D> {
        self.slice_matrix.deduce_longest_distance_point(point)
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
