#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::{
    math::{
        AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedCircle2D, CoordinatedPoint2D,
        CoordinatedRectangle2D, Point2D,
    },
    slices::SliceMatrix,
};
use uuid::Uuid;
use vs_math2d::math::Vec2D;
use vs_math3d::math::Vec3d;

use super::AnonymizedMosaic;

#[derive(Clone)]
pub struct Object {
    uuid: Uuid,
    mosaics: Vec<AnonymizedMosaic>,
    slice_matrix: SliceMatrix,
}

impl Object {
    pub fn new(mosaics: Vec<AnonymizedMosaic>) -> Result<Self, String> {
        let Some((first, remaining)) = mosaics.split_first() else {
            return Err("an object must contain at least one mosaic".to_owned());
        };
        let compatible_results = remaining.iter().all(|mosaic| match (first, mosaic) {
            (AnonymizedMosaic::Absolute(_), AnonymizedMosaic::Absolute(_)) => true,
            (AnonymizedMosaic::Relative(first), AnonymizedMosaic::Relative(other)) => {
                first.get_absolute_rectangle() == other.get_absolute_rectangle()
            }
            _ => false,
        });
        if !compatible_results {
            return Err(
                "object mosaics must use the same result mode and coordinate bounds".to_owned(),
            );
        }
        let total_area: f64 = mosaics.iter().map(AnonymizedMosaic::get_area).sum();
        if !total_area.is_finite() || total_area <= 0.0 {
            return Err("object mosaics must have a finite, positive total area".to_owned());
        }
        let mut slice_matrix = first.get_mosaic().get_slice_matrix();
        for mosaic in remaining {
            slice_matrix.merge_slice_matrix(mosaic.get_mosaic().get_slice_matrix())?;
        }
        Ok(Self {
            uuid: Uuid::new_v4(),
            mosaics,
            slice_matrix,
        })
    }

    #[must_use]
    pub fn get_uuid(&self) -> Uuid {
        self.uuid
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> CoordinatedRectangle2D {
        let global_coordinate_system = global_coordinate_system();
        let mut min = Vec2D::new(f64::INFINITY, f64::INFINITY);
        let mut max = Vec2D::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
        for mosaic in &self.mosaics {
            let rectangle = mosaic.get_bounding_box().to_global_rectangle();
            let top_left = rectangle.get_top_left();
            let bottom_right = rectangle.get_bottom_right();
            min.x = min.x.min(top_left.x);
            min.y = min.y.min(top_left.y);
            max.x = max.x.max(bottom_right.x);
            max.y = max.y.max(bottom_right.y);
        }
        CoordinatedRectangle2D::new(
            CoordinatedPoint2D::new(global_coordinate_system.clone(), min),
            CoordinatedPoint2D::new(global_coordinate_system, max),
        )
    }

    #[must_use]
    pub fn get_bounding_circle(&self) -> CoordinatedCircle2D {
        let center = self.get_center_of_mass();
        let radius = self
            .mosaics
            .iter()
            .map(|mosaic| {
                let circle = mosaic.get_bounding_circle();
                let circle_center = circle.get_center().convert_to(global_coordinate_system());
                center.distance_to(&circle_center) + circle.get_radius()
            })
            .fold(0.0, f64::max);
        CoordinatedCircle2D::new(center, radius)
    }

    #[must_use]
    pub fn get_center_of_mass(&self) -> CoordinatedPoint2D {
        let global_coordinate_system = global_coordinate_system();
        let total_area = self.get_area();
        let weighted_center = self
            .mosaics
            .iter()
            .fold(Vec2D::new(0.0, 0.0), |sum, mosaic| {
                let center = mosaic
                    .get_center_of_mass()
                    .convert_to(global_coordinate_system.clone())
                    .get_local_point();
                sum + center * mosaic.get_area()
            });
        CoordinatedPoint2D::new(global_coordinate_system, weighted_center / total_area)
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        self.mosaics.iter().map(AnonymizedMosaic::get_area).sum()
    }

    #[must_use]
    pub fn deduce_longest_distance_point(
        &self,
        point: &CoordinatedPoint2D,
    ) -> Option<CoordinatedPoint2D> {
        self.slice_matrix.deduce_longest_distance_point(point)
    }

    #[must_use]
    pub fn contains_point(&self, point: &CoordinatedPoint2D) -> bool {
        self.mosaics
            .iter()
            .any(|mosaic| mosaic.get_mosaic().contains_point(point))
    }

    #[must_use]
    pub fn contains_global_point_fast(&self, point: &Point2D) -> bool {
        self.mosaics
            .iter()
            .any(|mosaic| mosaic.get_mosaic().contains_global_point_fast(point))
    }

    #[must_use]
    pub fn get_slice_matrix(&self) -> SliceMatrix {
        self.slice_matrix.clone()
    }

    #[must_use]
    pub fn get_average_color(&self) -> Vec3d {
        let total_area = self.get_area();
        self.mosaics
            .iter()
            .fold(Vec3d::new(0.0, 0.0, 0.0), |sum, mosaic| {
                sum + mosaic.get_average_color() * mosaic.get_area()
            })
            / total_area
    }
}

fn global_coordinate_system() -> AnonymizedCoordinateSystem {
    AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
        Vec2D::new(0.0, 0.0),
        Vec2D::new(1.0, 0.0),
        Vec2D::new(0.0, 1.0),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        mosaics::{Results, WrappedMosaic},
        slices::{AnnotatedSlice, Slice, SliceLine, WrappedRgbImage},
    };

    fn point(x: f64, y: f64) -> CoordinatedPoint2D {
        CoordinatedPoint2D::new(global_coordinate_system(), Vec2D::new(x, y))
    }

    fn matrix(image: WrappedRgbImage, start_x: f64, end_x: f64) -> SliceMatrix {
        let mut matrix = SliceMatrix::new(image);
        matrix.add(SliceLine::new(
            0,
            vec![AnnotatedSlice::new(
                Slice::new(&point(start_x, 0.0), &point(end_x, 0.0)),
                0,
            )],
        ));
        matrix
    }

    fn mosaic(image: WrappedRgbImage, start_x: f64, end_x: f64) -> AnonymizedMosaic {
        AnonymizedMosaic::new(
            Results::Absolute,
            WrappedMosaic::new(matrix(image, start_x, end_x)),
            None,
        )
    }

    #[test]
    fn object_aggregates_child_geometry_and_color_by_area() {
        let image = WrappedRgbImage::new_with_color(4, 1, [0, 0, 0]);
        image.set_pixel(0, 0, [255, 0, 0]);
        image.set_pixel(1, 0, [255, 0, 0]);
        image.set_pixel(2, 0, [0, 0, 255]);
        image.set_pixel(3, 0, [0, 0, 255]);
        let object = Object::new(vec![
            mosaic(image.clone(), 0.0, 1.0),
            mosaic(image, 2.0, 3.0),
        ])
        .unwrap();

        assert_eq!(object.get_area(), 4.0);
        assert_eq!(
            object.get_center_of_mass().get_local_point(),
            Vec2D::new(1.5, 0.0)
        );
        let bounds = object.get_bounding_box().to_global_rectangle();
        assert_eq!(bounds.get_top_left(), Vec2D::new(0.0, 0.0));
        assert_eq!(bounds.get_bottom_right(), Vec2D::new(3.0, 0.0));
        let average = object.get_average_color();
        assert_eq!(average, Vec3d::new(127.5, 0.0, 127.5));
    }

    #[test]
    fn object_uuid_is_unique_and_preserved_by_clone() {
        let image = WrappedRgbImage::new_with_color(2, 1, [10, 20, 30]);
        let first = Object::new(vec![mosaic(image.clone(), 0.0, 1.0)]).unwrap();
        let first_uuid = first.get_uuid();
        let clone = first.clone();
        let second = Object::new(vec![mosaic(image, 0.0, 1.0)]).unwrap();

        assert_eq!(clone.get_uuid(), first_uuid);
        assert_ne!(second.get_uuid(), first_uuid);
    }

    #[test]
    fn object_and_slice_matrix_merge_preserve_duplicate_contributions() {
        let image = WrappedRgbImage::new_with_color(2, 1, [10, 20, 30]);
        let child = mosaic(image.clone(), 0.0, 1.0);
        let object = Object::new(vec![child.clone(), child]).unwrap();

        assert_eq!(object.get_area(), 4.0);
        assert_eq!(
            object.get_center_of_mass().get_local_point(),
            Vec2D::new(0.5, 0.0)
        );
        assert_eq!(
            object.get_slice_matrix().get_slice_lines()[0]
                .get_slices()
                .len(),
            2
        );
    }

    #[test]
    fn merge_rejects_matrices_from_different_source_images() {
        let mut first = matrix(WrappedRgbImage::new_with_color(2, 1, [1, 2, 3]), 0.0, 1.0);
        let second = matrix(WrappedRgbImage::new_with_color(2, 1, [1, 2, 3]), 0.0, 1.0);

        assert!(first.merge_slice_matrix(second).is_err());
    }

    #[test]
    fn slice_average_color_uses_the_pixels_in_its_inclusive_span() {
        let image = WrappedRgbImage::new_with_color(2, 1, [0, 0, 0]);
        image.set_pixel(0, 0, [0, 20, 100]);
        image.set_pixel(1, 0, [200, 40, 0]);
        let matrix = matrix(image, 0.0, 1.0);
        let slice = matrix.get_slice_lines()[0].get_slices()[0].clone();

        assert_eq!(
            matrix.get_average_color_for_slice(&slice),
            Vec3d::new(100.0, 30.0, 50.0)
        );
    }
}
