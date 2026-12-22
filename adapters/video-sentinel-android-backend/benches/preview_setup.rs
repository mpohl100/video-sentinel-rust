//! Benchmarks setup cost for multiple service-backed reference objects.
use criterion::{Criterion, black_box, criterion_group, criterion_main};
use std::sync::Arc;
use video_sentinel_android_backend::{
    BasicPreviewParams, MultipleObjectPreview, ObjectPreviewParams, ReferenceObjectInput,
    VideoSentinelService,
};

/// Measures setup cost for one four-reference service session.
fn benchmark_multiple_reference_setup(criterion: &mut Criterion) {
    let references = (0..4)
        .map(|index| ReferenceObjectInput {
            object_id: format!("object-{index}"),
            ascii_art: "#######\n#######\n#######\n#######\n#######\n#######\n#######".to_owned(),
            color_map: std::collections::HashMap::new(),
            image_width: 0,
            image_height: 0,
            image_rgb: Vec::new(),
            rectangle_x: 0.0,
            rectangle_y: 0.0,
            rectangle_width: 0.0,
            rectangle_height: 0.0,
            include_biggest_mosaics_number: None,
        })
        .collect::<Vec<_>>();
    let basic = BasicPreviewParams {
        do_grayscale: false,
        gradient_threshold: 15,
        blur_kernel_size: 0,
        num_mosaic_expansions: 1,
        include_ascii_art: Some(true),
        include_complete_image_ascii: Some(true),
        min_area: None,
        relative_slice_tile_x: None,
        relative_slice_tile_y: None,
    };
    let params = ObjectPreviewParams {
        tile_x: 0.5,
        tile_y: 0.5,
        bucket_delta: 0.25,
        num_skeleton: 12,
        target_similarity: 0.9,
        do_adjust_similarity: None,
        show_sub_mosaics: Some(true),
    };
    criterion.bench_function("multiple_reference_preview_setup", |bencher| {
        bencher.iter(|| {
            let service = Arc::new(VideoSentinelService::new());
            let preview =
                MultipleObjectPreview::new(Arc::clone(&service), basic, params, references.clone())
                    .unwrap();
            black_box(preview);
        });
    });
}
criterion_group!(benches, benchmark_multiple_reference_setup);
criterion_main!(benches);
