#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::{
    math::{CoordinatedCircle2D, CoordinatedPoint2D, CoordinatedRectangle2D, Point2D},
    slices::SliceMatrix,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;
use vs_math3d::math::Vec3d;

use super::Mosaic;

#[derive(Clone)]
pub struct WrappedMosaic {
    mosaic: Arc<Mutex<Mosaic>>,
}

impl WrappedMosaic {
    #[must_use]
    pub fn new(slice_matrix: SliceMatrix) -> Self {
        Self {
            mosaic: Arc::new(Mutex::new(Mosaic::new(slice_matrix))),
        }
    }

    pub(super) fn new_unexpanded(slice_matrix: SliceMatrix) -> Self {
        Self {
            mosaic: Arc::new(Mutex::new(Mosaic::new_unexpanded(slice_matrix))),
        }
    }

    pub(super) fn merge_all_slices(&self, other: &WrappedMosaic) -> Result<(), String> {
        let other_snapshot = other.snapshot_mosaic();
        self.mosaic
            .lock()
            .unwrap()
            .merge_all_slices(&other_snapshot)
    }

    #[must_use]
    pub fn get_uuid(&self) -> Uuid {
        self.mosaic.lock().unwrap().uuid()
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> CoordinatedRectangle2D {
        let mut mosaic = self.mosaic.lock().unwrap();
        mosaic.get_bounding_box()
    }

    #[must_use]
    pub fn get_bounding_circle(&self) -> CoordinatedCircle2D {
        let mut mosaic = self.mosaic.lock().unwrap();
        mosaic.get_bounding_circle()
    }

    #[must_use]
    pub fn get_center_of_mass(&self) -> CoordinatedPoint2D {
        let mut mosaic = self.mosaic.lock().unwrap();
        mosaic.get_center_of_mass()
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        let mut mosaic = self.mosaic.lock().unwrap();
        mosaic.get_area()
    }

    #[must_use]
    pub fn contains_point(&self, point: &CoordinatedPoint2D) -> bool {
        let mosaic = self.mosaic.lock().unwrap();
        mosaic.contains_point(point)
    }

    #[must_use]
    pub fn contains_global_point_fast(&self, point: &Point2D) -> bool {
        let mosaic = self.mosaic.lock().unwrap();
        mosaic.contains_global_point_fast(point)
    }

    #[must_use]
    pub fn deduce_longest_distance_point(
        &self,
        point: &CoordinatedPoint2D,
    ) -> Option<CoordinatedPoint2D> {
        let mosaic = self.mosaic.lock().unwrap();
        mosaic.deduce_longest_distance_point(point)
    }
    #[must_use]
    pub fn get_slice_matrix(&self) -> SliceMatrix {
        let mosaic = self.mosaic.lock().unwrap();
        mosaic.slice_matrix().clone()
    }

    #[must_use]
    pub fn get_average_color(&self) -> Vec3d {
        let mut mosaic = self.mosaic.lock().unwrap();
        mosaic.get_average_color()
    }

    /// Returns whether `other` touches this mosaic on the right.
    ///
    /// Returns an error when the mosaics do not share the same source image and options.
    pub fn touching_right(&self, other: &WrappedMosaic) -> Result<bool, String> {
        let other_snapshot = other.snapshot_mosaic();
        let mosaic = self.mosaic.lock().unwrap();
        mosaic.touching_right(&other_snapshot)
    }

    /// Returns whether `other` touches this mosaic below it.
    ///
    /// Returns an error when the mosaics do not share the same source image and options.
    #[must_use = "the result indicates whether the mosaics touch below"]
    pub fn touching_down(&self, other: &WrappedMosaic) -> Result<bool, String> {
        let other_snapshot = other.snapshot_mosaic();
        let mosaic = self.mosaic.lock().unwrap();
        mosaic.touching_down(&other_snapshot)
    }

    /// Merges `other` into this mosaic when it touches on the right.
    ///
    /// Returns `Ok(false)` when the mosaics do not touch, or an error when their source image
    /// or options differ. Clones of this wrapper observe the mutation.
    #[must_use = "the result indicates whether a merge occurred"]
    pub fn try_merge_right(&self, other: &WrappedMosaic) -> Result<bool, String> {
        let other_snapshot = other.snapshot_mosaic();
        let mut mosaic = self.mosaic.lock().unwrap();
        mosaic.try_merge_right(&other_snapshot)
    }

    /// Merges `other` into this mosaic when it touches below it.
    ///
    /// Returns `Ok(false)` when the mosaics do not touch, or an error when their source image
    /// or options differ. Clones of this wrapper observe the mutation.
    #[must_use = "the result indicates whether a merge occurred"]
    pub fn try_merge_down(&self, other: &WrappedMosaic) -> Result<bool, String> {
        let other_snapshot = other.snapshot_mosaic();
        let mut mosaic = self.mosaic.lock().unwrap();
        mosaic.try_merge_down(&other_snapshot)
    }

    fn snapshot_mosaic(&self) -> Mosaic {
        self.mosaic.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::{Mosaic, WrappedMosaic};
    use crate::math::{AnonymizedCoordinateSystem, CoordinateSystem2D};
    use crate::mosaics::{AnonymizedMosaic, Results};
    use crate::slices::{AnnotatedSlice, Slice, SliceLine, SliceMatrix, WrappedRgbImage};
    use vs_math2d::math::Vec2D;

    fn point(x: f64, y: f64) -> crate::math::CoordinatedPoint2D {
        crate::math::CoordinatedPoint2D::new(
            AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
                Vec2D::new(0.0, 0.0),
                Vec2D::new(1.0, 0.0),
                Vec2D::new(0.0, 1.0),
            )),
            Vec2D::new(x, y),
        )
    }

    fn matrix(image: WrappedRgbImage, slices: &[(i32, f64, f64)]) -> SliceMatrix {
        let mut matrix = SliceMatrix::new(image);
        for &(row, start_x, end_x) in slices {
            let y = f64::from(row);
            matrix.add(SliceLine::new(
                row,
                vec![AnnotatedSlice::new(
                    Slice::new(&point(start_x, y), &point(end_x, y)),
                    row,
                )],
            ));
        }
        matrix
    }

    fn matrix_with_options(
        image: WrappedRgbImage,
        slices: &[(i32, f64, f64)],
        expansions: u32,
        include_ascii_art: bool,
    ) -> SliceMatrix {
        let mut matrix = SliceMatrix::new_with_options(image, expansions, include_ascii_art);
        for &(row, start_x, end_x) in slices {
            let y = f64::from(row);
            matrix.add(SliceLine::new(
                row,
                vec![AnnotatedSlice::new(
                    Slice::new(&point(start_x, y), &point(end_x, y)),
                    row,
                )],
            ));
        }
        matrix
    }

    #[test]
    fn wrapped_and_anonymized_clones_preserve_mosaic_uuid() {
        let image = WrappedRgbImage::new_with_color(1, 1, [0, 0, 0]);
        let mosaic = WrappedMosaic::new(SliceMatrix::new(image));
        let uuid = mosaic.get_uuid();
        let clone = mosaic.clone();
        let anonymized = AnonymizedMosaic::new(Results::Absolute, mosaic, None);

        assert_eq!(clone.get_uuid(), uuid);
        assert_eq!(anonymized.get_uuid(), uuid);
    }

    #[test]
    fn each_wrapped_mosaic_gets_a_distinct_uuid() {
        let first = WrappedMosaic::new(SliceMatrix::new(WrappedRgbImage::new_with_color(
            1,
            1,
            [0, 0, 0],
        )));
        let second = WrappedMosaic::new(SliceMatrix::new(WrappedRgbImage::new_with_color(
            1,
            1,
            [0, 0, 0],
        )));

        assert_ne!(first.get_uuid(), second.get_uuid());
    }

    #[test]
    fn mosaic_directional_merges_only_mutate_when_touching() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let mut left = Mosaic::new(matrix(image.clone(), &[(1, 1.0, 2.0)]));
        let right = Mosaic::new(matrix(image.clone(), &[(1, 3.0, 4.0)]));

        assert_eq!(left.touching_right(&right), Ok(true));
        assert_eq!(left.try_merge_right(&right), Ok(true));
        assert_eq!(left.get_area(), 4.0);

        let mut upper = Mosaic::new(matrix(image.clone(), &[(2, 1.0, 3.0)]));
        let lower = Mosaic::new(matrix(image, &[(3, 1.0, 3.0)]));

        assert_eq!(upper.touching_down(&lower), Ok(true));
        assert_eq!(upper.try_merge_down(&lower), Ok(true));
        assert_eq!(upper.get_area(), 6.0);
    }

    #[test]
    fn wrapped_directional_merges_preserve_clone_identity_and_refresh_cache() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let left = WrappedMosaic::new(matrix(image.clone(), &[(1, 1.0, 2.0)]));
        let left_clone = left.clone();
        let right = WrappedMosaic::new(matrix(image.clone(), &[(1, 3.0, 4.0)]));

        assert_eq!(left.get_area(), 2.0);
        let uuid = left.get_uuid();
        assert_eq!(left_clone.touching_right(&right), Ok(true));
        assert_eq!(left_clone.try_merge_right(&right), Ok(true));

        assert_eq!(left.get_uuid(), uuid);
        assert_eq!(left.get_area(), 4.0);
        assert_eq!(left_clone.get_area(), 4.0);
        assert_eq!(right.get_area(), 2.0);
        assert_eq!(
            left.get_bounding_box()
                .to_global_rectangle()
                .get_bottom_right()
                .x,
            4.0
        );

        let upper = WrappedMosaic::new(matrix(image.clone(), &[(2, 1.0, 3.0)]));
        let lower = WrappedMosaic::new(matrix(image, &[(3, 1.0, 3.0)]));
        assert_eq!(upper.touching_down(&lower), Ok(true));
        assert_eq!(upper.try_merge_down(&lower), Ok(true));
        assert_eq!(upper.get_area(), 6.0);
    }

    #[test]
    fn directional_operations_reject_different_images_or_options() {
        let first_image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let second_image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let first = WrappedMosaic::new(matrix(first_image.clone(), &[(1, 1.0, 2.0)]));
        let different_image = WrappedMosaic::new(matrix(second_image, &[(1, 3.0, 4.0)]));
        let different_options =
            WrappedMosaic::new(matrix_with_options(first_image, &[(1, 3.0, 4.0)], 0, true));

        assert!(first.touching_right(&different_image).is_err());
        assert!(first.try_merge_right(&different_image).is_err());
        assert!(first.touching_right(&different_options).is_err());
        assert!(first.try_merge_right(&different_options).is_err());
        assert_eq!(first.get_area(), 2.0);
    }

    #[test]
    fn self_merge_returns_without_deadlocking_or_mutating() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let mosaic = WrappedMosaic::new(matrix(image, &[(1, 1.0, 2.0)]));

        assert_eq!(mosaic.try_merge_right(&mosaic), Ok(false));
        assert_eq!(mosaic.try_merge_down(&mosaic), Ok(false));
        assert_eq!(mosaic.get_area(), 2.0);
    }

    #[test]
    fn bounding_circle_and_farthest_point_use_slice_row_endpoints() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let mut mosaic = Mosaic::new(matrix(image, &[(2, 1.0, 3.0)]));

        assert!((mosaic.get_bounding_circle().get_radius() - 1.0).abs() < 1e-8);
        let farthest = mosaic
            .deduce_longest_distance_point(&point(2.0, 2.0))
            .unwrap();
        assert_eq!(farthest.get_local_point(), Vec2D::new(1.0, 2.0));
    }
}
