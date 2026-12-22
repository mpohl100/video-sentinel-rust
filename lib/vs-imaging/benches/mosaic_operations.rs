use criterion::{BatchSize, Criterion, black_box, criterion_group, criterion_main};
use vs_imaging::{
    mosaics::{Graph, MosaicMerger, MosaicsPerRectangle, WrappedMosaic, deduce_rectangles, dfs},
    slices::{
        AnnotatedSlice, Rectangle, Slice, SliceLine, SliceMatrix, WrappedRgbImage,
        calculate_slices_from_mask,
    },
};
use vs_math2d::math::{AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D, Vec2D};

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

fn slice_line(row: i32, start_x: f64, end_x: f64) -> SliceLine {
    let y = f64::from(row);
    SliceLine::new(
        row,
        vec![AnnotatedSlice::new(
            Slice::new(&point(start_x, y), &point(end_x, y)),
            row,
        )],
    )
}

fn slice_matrix(image: WrappedRgbImage, row_count: usize, x_offset: f64) -> SliceMatrix {
    let mut matrix = SliceMatrix::new(image);
    for row in 0..row_count {
        let row = i32::try_from(row).unwrap();
        let start_x = x_offset + f64::from(row % 4);
        matrix.add(slice_line(row, start_x, start_x + 2.0));
    }
    matrix
}

fn mosaic(image: WrappedRgbImage, row: i32, start_x: f64, end_x: f64) -> WrappedMosaic {
    let mut matrix = SliceMatrix::new(image);
    matrix.add(slice_line(row, start_x, end_x));
    WrappedMosaic::new(matrix)
}

fn rectangle(left: f64, top: f64, right: f64, bottom: f64) -> Rectangle {
    Rectangle::new(Vec2D::new(left, top), Vec2D::new(right, bottom))
}

fn graph_with_components(vertex_count: usize, component_size: usize) -> Graph {
    let mut graph = Graph::new(vertex_count);
    for component_start in (0..vertex_count).step_by(component_size) {
        let component_end = (component_start + component_size).min(vertex_count);
        for vertex in component_start..component_end.saturating_sub(1) {
            graph.add_edge(vertex, vertex + 1);
        }
    }
    graph
}

fn connected_adjacency(vertex_count: usize) -> Vec<Vec<bool>> {
    let mut adjacency = vec![vec![false; vertex_count]; vertex_count];
    for vertex in 0..vertex_count.saturating_sub(1) {
        adjacency[vertex][vertex + 1] = true;
        adjacency[vertex + 1][vertex] = true;
    }
    adjacency
}

fn graph_benchmarks(c: &mut Criterion) {
    for vertex_count in [64, 256] {
        let graph = graph_with_components(vertex_count, 8);
        c.bench_function(
            &format!("graph/find_subgraphs/vertices_{vertex_count}"),
            |b| b.iter(|| black_box(black_box(&graph).find_subgraphs())),
        );
    }

    let vertex_count = 256;
    let adjacency = connected_adjacency(vertex_count);
    c.bench_function("graph/dfs/connected_256", |b| {
        b.iter_batched(
            || (vec![false; vertex_count], Vec::with_capacity(vertex_count)),
            |(mut visited, mut component)| {
                dfs(
                    black_box(0),
                    black_box(&adjacency),
                    &mut visited,
                    &mut component,
                );
                black_box(component)
            },
            BatchSize::SmallInput,
        );
    });
}

fn mosaics_for_merger(count: usize, image: &WrappedRgbImage) -> Vec<WrappedMosaic> {
    (0..count)
        .map(|_| WrappedMosaic::new(SliceMatrix::new(image.clone())))
        .collect()
}

fn mosaic_merger_benchmarks(c: &mut Criterion) {
    for side_count in [8, 24] {
        let image = WrappedRgbImage::new_with_color(1, 1, [7, 11, 13]);
        let primary = mosaics_for_merger(side_count, &image);
        let secondary = mosaics_for_merger(side_count, &image);
        c.bench_function(
            &format!("mosaic_merger/connect_all_mosaics/dense_{side_count}x{side_count}"),
            |b| {
                b.iter_batched(
                    || {
                        MosaicMerger::new(
                            primary.clone(),
                            secondary.clone(),
                            |left, _right| Ok(left),
                            |_primary, _secondary| Ok(true),
                        )
                    },
                    |mut merger| black_box(merger.connect_all_mosaics().unwrap()),
                    BatchSize::SmallInput,
                );
            },
        );
    }
}

fn slice_matrix_merge_benchmarks(c: &mut Criterion) {
    for row_count in [16, 256] {
        let image = WrappedRgbImage::new_with_color(512, 256, [7, 11, 13]);
        c.bench_function(
            &format!("slice_matrix/merge_slice_matrix/rows_{row_count}"),
            |b| {
                b.iter_batched(
                    || {
                        (
                            slice_matrix(image.clone(), row_count, 1.0),
                            slice_matrix(image.clone(), row_count, 8.0),
                        )
                    },
                    |(mut left, right)| {
                        left.merge_slice_matrix(right).unwrap();
                        black_box(left)
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }
}

fn append_right_inputs(count: usize) -> (MosaicsPerRectangle, MosaicsPerRectangle) {
    let image = WrappedRgbImage::new_with_color(132, u32::try_from(count + 2).unwrap(), [0, 0, 0]);
    let mut left = MosaicsPerRectangle::new(rectangle(
        0.0,
        0.0,
        64.0,
        f64::from(u32::try_from(count + 1).unwrap()),
    ));
    let mut right = MosaicsPerRectangle::new(rectangle(
        64.0,
        0.0,
        128.0,
        f64::from(u32::try_from(count + 1).unwrap()),
    ));
    for row in 1..=count {
        let row = i32::try_from(row).unwrap();
        left.insert_mosaic(mosaic(image.clone(), row, 60.0, 63.0));
        right.insert_mosaic(mosaic(image.clone(), row, 64.0, 67.0));
    }
    (left, right)
}

fn append_down_inputs(count: usize) -> (MosaicsPerRectangle, MosaicsPerRectangle) {
    let image = WrappedRgbImage::new_with_color(132, 132, [0, 0, 0]);
    let mut upper = MosaicsPerRectangle::new(rectangle(0.0, 0.0, 128.0, 64.0));
    let mut lower = MosaicsPerRectangle::new(rectangle(0.0, 64.0, 128.0, 128.0));
    for index in 0..count {
        let start_x = 1.0 + 3.0 * f64::from(u32::try_from(index).unwrap());
        upper.insert_mosaic(mosaic(image.clone(), 63, start_x, start_x + 2.0));
        lower.insert_mosaic(mosaic(image.clone(), 64, start_x + 1.0, start_x + 3.0));
    }
    (upper, lower)
}

fn append_benchmarks(c: &mut Criterion) {
    for count in [8, 32] {
        c.bench_function(
            &format!("mosaics_per_rectangle/append_right/boundary_mosaics_{count}"),
            |b| {
                b.iter_batched(
                    || append_right_inputs(count),
                    |(mut left, right)| {
                        left.append_right(&right).unwrap();
                        black_box(left)
                    },
                    BatchSize::SmallInput,
                );
            },
        );
        c.bench_function(
            &format!("mosaics_per_rectangle/append_down/boundary_mosaics_{count}"),
            |b| {
                b.iter_batched(
                    || append_down_inputs(count),
                    |(mut upper, lower)| {
                        upper.append_down(&lower).unwrap();
                        black_box(upper)
                    },
                    BatchSize::SmallInput,
                );
            },
        );
    }
}

fn mask_fixture(width: u32, height: u32) -> (WrappedRgbImage, WrappedRgbImage, Rectangle) {
    let source = WrappedRgbImage::new_with_color(width, height, [17, 29, 43]);
    let pixel_count = usize::try_from(width).unwrap() * usize::try_from(height).unwrap();
    let mut mask_data = vec![0; pixel_count * 3];
    for y in 0..height {
        for x in 0..width {
            if (x + 3 * y) % 17 < 6 {
                let offset = usize::try_from((y * width + x) * 3).unwrap();
                mask_data[offset..offset + 3].fill(255);
            }
        }
    }
    let mask = WrappedRgbImage::from_rgb_data(width, height, &mask_data).unwrap();
    let rectangle = rectangle(0.0, 0.0, f64::from(width), f64::from(height));
    (source, mask, rectangle)
}

fn calculate_slices_benchmarks(c: &mut Criterion) {
    for (width, height) in [(64, 64), (256, 256)] {
        let (source, mask, roi) = mask_fixture(width, height);
        c.bench_function(
            &format!("calculate_slices_from_mask/{width}x{height}"),
            |b| {
                b.iter(|| {
                    black_box(
                        calculate_slices_from_mask(
                            black_box(&source),
                            black_box(&mask),
                            black_box(roi),
                        )
                        .unwrap(),
                    )
                });
            },
        );
    }
}

fn deduce_rectangles_benchmarks(c: &mut Criterion) {
    for mosaic_count in [16, 128] {
        let image = WrappedRgbImage::new_with_color(512, 16, [7, 11, 13]);
        let mosaics = (0..mosaic_count)
            .map(|index| {
                if index % 16 == 0 {
                    WrappedMosaic::new(SliceMatrix::new(image.clone()))
                } else {
                    WrappedMosaic::new(slice_matrix(
                        image.clone(),
                        4,
                        1.0 + f64::from(u32::try_from(index).unwrap()),
                    ))
                }
            })
            .collect::<Vec<_>>();
        c.bench_function(&format!("deduce_rectangles/mosaics_{mosaic_count}"), |b| {
            b.iter(|| black_box(deduce_rectangles(black_box(&mosaics))));
        });
    }
}

fn imaging_operation_benchmarks(c: &mut Criterion) {
    graph_benchmarks(c);
    mosaic_merger_benchmarks(c);
    slice_matrix_merge_benchmarks(c);
    append_benchmarks(c);
    calculate_slices_benchmarks(c);
    deduce_rectangles_benchmarks(c);
}

criterion_group!(benches, imaging_operation_benchmarks);
criterion_main!(benches);
