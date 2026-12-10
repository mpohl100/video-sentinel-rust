#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::SliceMatrix;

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
