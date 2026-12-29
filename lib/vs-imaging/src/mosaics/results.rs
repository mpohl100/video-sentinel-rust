#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
/// Controls whether enriched outputs use source mosaic coordinates (`Absolute`)
/// or normalized coordinates derived from `WrappedRelativeMosaic` (`Relative`).
pub enum Results {
    Absolute,
    Relative,
}

#[cfg(test)]
mod tests {

    use crate::math::CoordinateSystem2D;
    use crate::mosaics::*;
    use crate::slices::{AnnotatedSlice, Slice, SliceLine, WrappedRgbImage};
    use crate::{
        math::{
            AnonymizedCoordinateSystem, CoordinatedCircle2D, CoordinatedPoint2D,
            CoordinatedRectangle2D, Rectangle2D,
        },
        slices::SliceMatrix,
    };
    use vs_math2d::math::Vec2D;
    use vs_math3d::math::Vec3d;

    const EPSILON: f64 = 1e-8;

    fn assert_float_eq(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    fn assert_vec_eq(actual: Vec2D, expected: Vec2D) {
        assert_float_eq(actual.x, expected.x);
        assert_float_eq(actual.y, expected.y);
    }

    fn assert_color_eq(actual: Vec3d, expected: Vec3d) {
        assert_float_eq(actual.x, expected.x);
        assert_float_eq(actual.y, expected.y);
        assert_float_eq(actual.z, expected.z);
    }

    fn global_coordinate_system() -> AnonymizedCoordinateSystem {
        AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ))
    }

    fn point(x: f64, y: f64) -> CoordinatedPoint2D {
        CoordinatedPoint2D::new(global_coordinate_system(), Vec2D::new(x, y))
    }

    fn slice(x1: f64, y: f64, x2: f64) -> Slice {
        Slice::new(&point(x1, y), &point(x2, y))
    }

    fn annotated_slice(x1: f64, y: f64, x2: f64, line_number: i32) -> AnnotatedSlice {
        AnnotatedSlice::new(slice(x1, y, x2), line_number)
    }

    fn sample_slice_matrix(color: [u8; 3]) -> SliceMatrix {
        let image = WrappedRgbImage::new_with_color(32, 32, color);
        let mut matrix = SliceMatrix::new(image);
        matrix.add(SliceLine::new(1, vec![annotated_slice(1.0, 1.0, 3.0, 1)]));
        matrix.add(SliceLine::new(2, vec![annotated_slice(1.0, 2.0, 3.0, 2)]));
        matrix.add(SliceLine::new(3, vec![annotated_slice(1.0, 3.0, 3.0, 3)]));
        matrix
    }

    #[test]
    fn mosaic_constructor_expands_slice_matrix_the_configured_number_of_times() {
        let image = WrappedRgbImage::new_with_color(32, 32, [12, 34, 56]);
        let mut matrix = SliceMatrix::new_with_mosaic_expansions(image, 2);
        matrix.add(SliceLine::new(1, vec![annotated_slice(1.0, 1.0, 3.0, 1)]));
        matrix.add(SliceLine::new(2, vec![annotated_slice(1.0, 2.0, 3.0, 2)]));
        matrix.add(SliceLine::new(3, vec![annotated_slice(1.0, 3.0, 3.0, 3)]));

        let slice_matrix = WrappedMosaic::new(matrix).get_slice_matrix();
        let expanded_lines = slice_matrix.get_slice_lines();

        assert_eq!(expanded_lines.len(), 6);
        assert_eq!(expanded_lines.first().unwrap().get_line_number(), 0);
        assert_eq!(expanded_lines.last().unwrap().get_line_number(), 5);
        assert_float_eq(expanded_lines[3].get_slices()[0].get_start().get_x(), 0.0);
        assert_float_eq(expanded_lines[3].get_slices()[0].get_end().get_x(), 5.0);
    }

    #[test]
    fn cached_relative_data_getters_return_constructor_values() {
        let coordinate_system = global_coordinate_system();
        let bounding_box = CoordinatedRectangle2D::new(point(0.1, 0.2), point(0.3, 0.4));
        let bounding_circle = CoordinatedCircle2D::new(point(0.2, 0.3), 0.15);
        let center_of_mass = CoordinatedPoint2D::new(coordinate_system, Vec2D::new(0.25, 0.35));
        let cached = CachedRelativeData::new(
            bounding_box.clone(),
            bounding_circle.clone(),
            center_of_mass.clone(),
            0.45,
            Vec3d::new(10.0, 20.0, 30.0),
        );

        assert_float_eq(
            cached
                .get_bounding_box()
                .to_global_rectangle()
                .get_top_left()
                .x,
            0.1,
        );
        assert_float_eq(cached.get_bounding_circle().get_radius(), 0.15);
        assert_vec_eq(
            cached.get_center_of_mass().get_local_point(),
            Vec2D::new(0.25, 0.35),
        );
        assert_float_eq(cached.get_area(), 0.45);
        assert_color_eq(cached.get_average_color_vec(), Vec3d::new(10.0, 20.0, 30.0));
    }

    #[test]
    fn mosaic_methods_compute_expected_cached_geometry() {
        let mut mosaic = Mosaic::new(sample_slice_matrix([12, 34, 56]));

        assert_vec_eq(
            mosaic
                .get_bounding_box()
                .to_global_rectangle()
                .get_top_left(),
            Vec2D::new(1.0, 1.0),
        );
        assert_vec_eq(
            mosaic
                .get_bounding_box()
                .to_global_rectangle()
                .get_bottom_right(),
            Vec2D::new(3.0, 3.0),
        );
        assert_float_eq(
            mosaic.get_bounding_circle().get_radius(),
            std::f64::consts::SQRT_2,
        );
        assert_vec_eq(
            mosaic
                .get_center_of_mass()
                .convert_to(global_coordinate_system())
                .get_local_point(),
            Vec2D::new(2.0, 2.0),
        );
        assert_float_eq(mosaic.get_area(), 9.0);
        assert!(mosaic.contains_point(&point(2.0, 2.0)));
        assert!(!mosaic.contains_point(&point(4.0, 4.0)));
        assert_vec_eq(
            mosaic
                .deduce_longest_distance_point(&point(2.0, 2.0))
                .unwrap()
                .get_local_point(),
            Vec2D::new(1.0, 1.0),
        );
        assert_color_eq(mosaic.get_average_color(), Vec3d::new(12.0, 34.0, 56.0));
    }

    #[test]
    fn relative_mosaic_methods_map_values_into_relative_space() {
        let wrapped_mosaic = WrappedMosaic::new(sample_slice_matrix([90, 80, 70]));
        let absolute_rectangle = Rectangle2D::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 20.0));
        let mut relative_mosaic =
            RelativeMosaic::new(wrapped_mosaic.clone(), absolute_rectangle.clone());

        assert_float_eq(
            relative_mosaic.get_mosaic().get_area(),
            wrapped_mosaic.get_area(),
        );
        assert!(relative_mosaic.get_absolute_rectangle() == absolute_rectangle);
        assert_vec_eq(
            relative_mosaic
                .get_bounding_box()
                .to_global_rectangle()
                .get_top_left(),
            Vec2D::new(0.090_909_090_909_090_91, 0.047_619_047_619_047_616),
        );
        assert_vec_eq(
            relative_mosaic
                .get_bounding_box()
                .to_global_rectangle()
                .get_bottom_right(),
            Vec2D::new(0.363_636_363_636_363_65, 0.190_476_190_476_190_47),
        );
        assert_vec_eq(
            relative_mosaic
                .get_center_of_mass()
                .convert_to(global_coordinate_system())
                .get_local_point(),
            Vec2D::new(0.2, 0.1),
        );
        assert_float_eq(
            relative_mosaic.get_bounding_circle().get_radius(),
            std::f64::consts::SQRT_2 / 10.0,
        );
        assert_float_eq(relative_mosaic.get_area(), 0.045);
        assert_color_eq(
            relative_mosaic.get_average_color(),
            Vec3d::new(90.0, 80.0, 70.0),
        );
    }

    #[test]
    fn wrapped_mosaic_and_relative_mosaic_methods_forward_to_inner_types() {
        let wrapped_mosaic = WrappedMosaic::new(sample_slice_matrix([1, 2, 3]));
        let wrapped_relative = WrappedRelativeMosaic::new(
            wrapped_mosaic.clone(),
            Rectangle2D::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 20.0)),
        );

        assert_float_eq(wrapped_mosaic.get_area(), 9.0);
        assert!(wrapped_mosaic.contains_point(&point(2.0, 2.0)));
        assert_eq!(wrapped_mosaic.get_slice_matrix().get_slice_lines().len(), 3);
        assert_color_eq(
            wrapped_mosaic.get_average_color(),
            Vec3d::new(1.0, 2.0, 3.0),
        );
        assert_float_eq(wrapped_relative.get_area(), 0.045);
        assert_color_eq(
            wrapped_relative.get_average_color(),
            Vec3d::new(1.0, 2.0, 3.0),
        );
        assert_float_eq(
            wrapped_relative.get_mosaic().get_area(),
            wrapped_mosaic.get_area(),
        );
    }

    #[test]
    fn wrapped_relative_mosaic_identity_and_deduce_mosaics_behave_as_expected() {
        let first_matrix = sample_slice_matrix([5, 6, 7]);
        let second_matrix = sample_slice_matrix([8, 9, 10]);
        let math_rectangle =
            crate::math::Rectangle2D::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 20.0));
        let mosaics = deduce_mosaics(
            vec![first_matrix.clone(), second_matrix.clone()],
            0.0,
            &math_rectangle,
        );
        let first_wrapped = mosaics[0].clone();
        let same_wrapper = first_wrapped.clone();
        let distinct_wrapper = mosaics[0].clone();

        assert_eq!(mosaics.len(), 2);
        assert!(first_wrapped.shares_identity_with(&same_wrapper));
        assert!(first_wrapped.shares_identity_with(&distinct_wrapper));
    }

    #[test]
    fn deduce_mosaics_filters_by_strict_slice_matrix_mass() {
        let matrices = vec![
            sample_slice_matrix([5, 6, 7]),
            sample_slice_matrix([8, 9, 10]),
        ];
        assert_float_eq(matrices[0].get_mass(), 9.0);
        let rectangle = crate::math::Rectangle2D::new(Vec2D::new(0.0, 0.0), Vec2D::new(10.0, 20.0));

        assert!(deduce_mosaics(matrices.clone(), 9.0, &rectangle).is_empty());
        assert_eq!(deduce_mosaics(matrices, 8.99, &rectangle).len(), 2);
    }
}
