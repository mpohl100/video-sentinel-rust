use crate::bucketed_mosaics::BucketedMosaics;
use vs_imaging::slices::Rectangle;
use vs_tracing::ring::Pizza;
use vs_tracing::traced_mosaics::TracedRelativeMosaic;
use vs_tracing::traces::AbsoluteTrace;
use vs_tracing::traces::combine_skeletons;

pub fn deduce_bucketized_mosaics_cut_by_depth(
    bucketed_colored_regions: BucketedMosaics,
    bucketed_depth_regions: BucketedMosaics,
) -> Vec<Pizza> {
    // Implement the logic to cut colored regions by depth regions
    let mut result = Vec::new();
    for traced_relative_mosaic in bucketed_colored_regions.get_all_mosaics() {
        let rectangle = Rectangle::new_from_math_rectangle(
            &traced_relative_mosaic
                .get_relative_mosaic()
                .get_bounding_box()
                .to_global_rectangle(),
        );
        let depth_sections = bucketed_depth_regions.get_overlapping_sections(rectangle.clone());
        let overlapping_depth_sections = depth_sections
            .iter()
            .map(|section| section.get_overlapping_mosaics(&rectangle))
            .flatten()
            .collect::<Vec<_>>();
        let cut_regions = cut_colored_by_depth(traced_relative_mosaic, &overlapping_depth_sections);
        for cut_region in cut_regions {
            result.push(cut_region);
        }
    }
    result
}

fn cut_colored_by_depth(
    colored_region: TracedRelativeMosaic,
    depth_regions: &[TracedRelativeMosaic],
) -> Vec<Pizza> {
    // Implement the logic to cut the colored region by the overlapping depth regions
    depth_regions
        .iter()
        .map(|depth_region| {
            let colored_region_trace = colored_region.get_trace();
            let depth_region_trace = depth_region.get_trace();
            let colored_region_pizza = colored_region_trace.to_pizza();
            let depth_region_pizza = depth_region_trace.to_pizza();
            let colored_region_skeleton = colored_region_trace.get_skeleton();
            let depth_region_skeleton = depth_region_trace.get_skeleton();
            let combined_skeleton =
                combine_skeletons(&[colored_region_skeleton, depth_region_skeleton]);
            let result_pizza;
            match combined_skeleton {
                Some(skeleton) => {
                    let mut colored_region_absolute_trace =
                        AbsoluteTrace::new_from_pizza(skeleton.clone(), &colored_region_pizza);
                    let depth_region_absolute_trace =
                        AbsoluteTrace::new_from_pizza(skeleton, &depth_region_pizza);
                    colored_region_absolute_trace.intersect_trace(depth_region_absolute_trace);
                    let intersected_pizza = colored_region_absolute_trace.to_pizza();

                    // TODO find the smallest possible skeleton for the intersected pizza and generate a different pizza from it
                    let direct_skeleton = intersected_pizza.calculate_smallest_possible_surrounding_skeleton();
                    let final_pizza = if let Some(skeleton) = direct_skeleton {
                        AbsoluteTrace::new_from_pizza(skeleton, &intersected_pizza).to_pizza()
                    } else {
                        intersected_pizza
                    };
                    result_pizza = Some(final_pizza);
                }
                None => return None,
            };
            result_pizza
        })
        .filter(|pizza| pizza.is_some())
        .map(|pizza| pizza.unwrap())
        .collect()
}
