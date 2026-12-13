use criterion::{Criterion, black_box, criterion_group, criterion_main};
use opencv::{
    core::{self, Mat, Scalar},
    imgproc,
    prelude::*,
};
use vs_imaging::slices::cvt_color;

fn color_conversion_benchmarks(c: &mut Criterion) {
    let rows = 1080;
    let cols = 1920;
    let mut source =
        Mat::new_rows_cols_with_default(rows, cols, core::CV_8UC3, Scalar::default()).unwrap();
    for (index, byte) in source.data_bytes_mut().unwrap().iter_mut().enumerate() {
        *byte = u8::try_from(index % 251).unwrap();
    }
    let mut rgba_source =
        Mat::new_rows_cols_with_default(rows, cols, core::CV_8UC4, Scalar::default()).unwrap();
    for (index, byte) in rgba_source.data_bytes_mut().unwrap().iter_mut().enumerate() {
        *byte = u8::try_from(index % 251).unwrap();
    }

    let mut group = c.benchmark_group("color_conversion_1080p");
    for (name, source, code) in [
        ("channel_swap", &source, imgproc::COLOR_BGR2RGB),
        ("rgb_to_gray", &source, imgproc::COLOR_RGB2GRAY),
        ("rgba_to_bgr", &rgba_source, imgproc::COLOR_RGBA2BGR),
    ] {
        group.bench_function(format!("homemade/{name}"), |b| {
            let mut destination = Mat::default();
            b.iter(|| {
                cvt_color(black_box(source), &mut destination, code).unwrap();
                black_box(&destination);
            });
        });
        group.bench_function(format!("opencv/{name}"), |b| {
            let mut destination = Mat::default();
            b.iter(|| {
                imgproc::cvt_color_def(black_box(source), &mut destination, code).unwrap();
                black_box(&destination);
            });
        });
    }
    group.finish();
}

criterion_group!(benches, color_conversion_benchmarks);
criterion_main!(benches);
