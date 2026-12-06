use rs_math3d::Vec3d;
use vs_detection::bucketed_mosaics::{BucketedMosaics, BucketedMosaicsPerSection, TileParams};
use vs_detection::triangles_3d::funcs::deduce_bucketized_mosaics_cut_by_depth;
use vs_imaging::mosaics::{WrappedMosaic, WrappedRelativeMosaic};
use vs_imaging::slices::{
    AnnotatedSlice, Rectangle, RelativeRectangle, Slice, SliceLine, SliceMatrix,
    WrappedRelativeRectangle, WrappedRgbImage,
};
use vs_math2d::math::{AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D};
use vs_tracing::traced_mosaics::TracedRelativeMosaic;
use vs_tracing::traces::TraceParams;

fn global_cs() -> AnonymizedCoordinateSystem {
    AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
    ))
}

fn traced_mosaic_at(x: f64, y: f64) -> TracedRelativeMosaic {
    let mut matrix = SliceMatrix::new(WrappedRgbImage::new_with_color(16, 16, [40, 80, 120]));
    for (line_number, offset) in [(1_usize, 0.0), (2, 1.0)] {
        let start = CoordinatedPoint2D::new(global_cs(), Vec3d::new(x + offset, y + offset, 0.0));
        let end =
            CoordinatedPoint2D::new(global_cs(), Vec3d::new(x + offset + 2.0, y + offset, 0.0));
        let slice = AnnotatedSlice::new(Slice::new(&start, &end), line_number);
        matrix.add(SliceLine::new(line_number, vec![slice]));
    }
    let mosaic = WrappedMosaic::new(matrix);
    let relative = WrappedRelativeMosaic::new(
        mosaic,
        vs_math2d::math::Rectangle2D::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(15.0, 15.0, 0.0)),
    );
    TracedRelativeMosaic::new(relative, TraceParams::new(4))
}

fn unit_region() -> WrappedRelativeRectangle {
    WrappedRelativeRectangle::new(RelativeRectangle::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0, 1.0, 0.0),
    ))
}

#[test]
fn tile_parameters_accept_closed_upper_and_reject_nonpositive_or_oversized_values() {
    let unit = TileParams::new(1.0, 1.0);
    assert_eq!(unit.relative_tile_x(), 1.0);
    assert_eq!(unit.relative_tile_y(), 1.0);

    for (width, height) in [
        (0.0, 0.5),
        (-0.1, 0.5),
        (0.5, 0.0),
        (0.5, -0.1),
        (f64::NAN, 0.5),
    ] {
        assert!(
            std::panic::catch_unwind(|| TileParams::new(width, height)).is_err(),
            "dimensions ({width}, {height}) must be positive"
        );
    }
    for (width, height) in [(1.01, 0.5), (0.5, 1.01)] {
        assert!(
            std::panic::catch_unwind(|| TileParams::new(width, height)).is_err(),
            "dimensions ({width}, {height}) must not exceed one"
        );
    }
}

#[test]
fn section_exposes_region_and_returns_all_and_only_overlapping_mosaics() {
    let region = unit_region();
    let mut section = BucketedMosaicsPerSection::new(region, 0.5);
    let in_region = traced_mosaic_at(1.0, 1.0);
    let outside = traced_mosaic_at(10.0, 10.0);
    section.add_mosaic(in_region.clone());
    section.add_mosaic(outside);

    assert!(section.region().to_rectangle().overlaps(&Rectangle::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(0.5, 0.5, 0.0),
    )));
    assert_eq!(section.get_all_mosaics().len(), 2);

    let overlapping = section.get_overlapping_mosaics(&Rectangle::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(0.3, 0.3, 0.0),
    ));
    assert_eq!(overlapping.len(), 1);
    assert!(
        overlapping[0]
            .get_relative_mosaic()
            .shares_identity_with(&in_region.get_relative_mosaic())
    );

    let no_matches = section.get_overlapping_mosaics(&Rectangle::new(
        Vec3d::new(0.8, 0.8, 0.0),
        Vec3d::new(0.9, 0.9, 0.0),
    ));
    assert!(no_matches.is_empty());
}

#[test]
fn bucketed_mosaics_exposes_sections_and_collects_overlaps_without_duplicates() {
    let mut buckets = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);
    let item = traced_mosaic_at(1.0, 1.0);
    buckets.add_mosaic(&item);

    assert_eq!(buckets.get_sections().len(), 4);
    assert_eq!(buckets.get_all_mosaics().len(), 1);
    assert_eq!(
        buckets
            .get_overlapping_sections(Rectangle::new(
                Vec3d::new(0.1, 0.1, 0.0),
                Vec3d::new(0.2, 0.2, 0.0),
            ))
            .len(),
        1
    );
    assert!(
        buckets
            .get_overlapping_sections(Rectangle::new(
                Vec3d::new(2.0, 2.0, 0.0),
                Vec3d::new(3.0, 3.0, 0.0),
            ))
            .is_empty()
    );
}

#[test]
fn all_mosaics_collection_does_not_repeat_a_mosaic_crossing_tile_boundaries() {
    let mut buckets = BucketedMosaics::new(TileParams::new(0.5, 0.5), 0.5);
    let crossing = traced_mosaic_at(6.0, 6.0);
    buckets.add_mosaic(&crossing);

    assert_eq!(buckets.get_all_mosaics().len(), 1);
}

#[test]
fn depth_cut_returns_empty_when_no_depth_sections_overlap() {
    let mut colored = BucketedMosaics::new(TileParams::new(1.0, 1.0), 0.5);
    let depth = BucketedMosaics::new(TileParams::new(1.0, 1.0), 0.5);
    colored.add_mosaic(&traced_mosaic_at(1.0, 1.0));

    assert!(deduce_bucketized_mosaics_cut_by_depth(&colored, &depth).is_empty());
}

#[test]
fn depth_cut_intersects_overlapping_colored_and_depth_mosaics() {
    let mut colored = BucketedMosaics::new(TileParams::new(1.0, 1.0), 0.5);
    let mut depth = BucketedMosaics::new(TileParams::new(1.0, 1.0), 0.5);
    let colored_item = traced_mosaic_at(1.0, 1.0);
    let depth_item = traced_mosaic_at(1.0, 1.0);
    colored.add_mosaic(&colored_item);
    depth.add_mosaic(&depth_item);

    let cut = deduce_bucketized_mosaics_cut_by_depth(&colored, &depth);
    assert_eq!(cut.len(), 1);
    assert!(cut[0].get_area() > 0.0);
}
