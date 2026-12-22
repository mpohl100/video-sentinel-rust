#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::{Rectangle, SliceMatrix};
use vs_math2d::math::Vec2D;

use super::{WrappedMosaic, WrappedRelativeMosaic};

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
    use super::deduce_rectangles;
    use crate::math::{AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D};
    use crate::mosaics::WrappedMosaic;
    use crate::slices::{AnnotatedSlice, Slice, SliceLine, SliceMatrix, WrappedRgbImage};
    use vs_math2d::math::Vec2D;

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
