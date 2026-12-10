#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::math::AnonymizedCoordinateSystem;
use crate::math::CoordinateSystem2D;
use crate::math::CoordinatedRegionedAngle2D;
use crate::math::PolarCoordinates2D;
use crate::math::RegionedAngle2D;
use crate::mosaics::WrappedMosaic;
use crate::ring::Pizza;
use crate::traces::PolarSlice;
use crate::traces::Skeleton;
use crate::traces::absolute_trace::AbsoluteTrace;
use std::fmt::Write as _;
use std::sync::Mutex;
#[cfg(test)]
use std::sync::MutexGuard;
use vs_math2d::math::Vec2D;

use super::{
    RatioLine, TraceParams, calculate_center_of_mass, calculate_total_mass,
    calculate_total_surrounding_circle_area, compare_with_rotation, deduce_longest_radius,
    deduce_slices_from_mosaic, f64_from_usize, trace_debug_enabled,
};

/// Options controlling trace similarity comparison.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComparisonParams {
    /// Similarity at which rotation comparison can stop.
    pub target_similarity: f64,
    /// Whether to weight similarity by the traces' mass-density closeness.
    pub do_adjust_similarity: bool,
}

impl ComparisonParams {
    /// Creates comparison options for the given threshold and adjustment mode.
    #[must_use]
    pub const fn new(target_similarity: f64, do_adjust_similarity: bool) -> Self {
        Self {
            target_similarity,
            do_adjust_similarity,
        }
    }
}

#[derive(Clone)]
pub enum TraceSource {
    Single(WrappedMosaic),
    Multiple(Vec<WrappedMosaic>),
    AbsoluteTrace,
}

pub struct Trace {
    source: Option<TraceSource>,
    params: TraceParams,
    skeleton: Mutex<Skeleton>,
    ratio_lines: Mutex<Vec<RatioLine>>,
    ratio_lines_populated: Mutex<bool>,
    total_mass: f64,
    total_surrounding_circle_area: f64,
}

impl Clone for Trace {
    fn clone(&self) -> Self {
        Self {
            source: self.source.clone(),
            params: self.params,
            skeleton: Mutex::new(self.skeleton.lock().unwrap().clone()),
            ratio_lines: Mutex::new(self.ratio_lines.lock().unwrap().clone()),
            ratio_lines_populated: Mutex::new(*self.ratio_lines_populated.lock().unwrap()),
            total_mass: self.total_mass,
            total_surrounding_circle_area: self.total_surrounding_circle_area,
        }
    }
}

impl Trace {
    #[cfg(test)]
    pub(super) fn new(
        ratio_lines: Vec<RatioLine>,
        total_mass: f64,
        total_surrounding_circle_area: f64,
    ) -> Self {
        Self {
            source: None,
            params: TraceParams::new(ratio_lines.len()),
            skeleton: Mutex::new(Skeleton::default()),
            ratio_lines: Mutex::new(ratio_lines),
            ratio_lines_populated: Mutex::new(true),
            total_mass,
            total_surrounding_circle_area,
        }
    }

    #[cfg(test)]
    pub(super) fn ratio_lines(&self) -> MutexGuard<'_, Vec<RatioLine>> {
        self.populate_ratio_lines();
        self.ratio_lines.lock().unwrap()
    }
}

impl Trace {
    /// Creates a trace whose ratio lines are not computed yet; call
    #[must_use]
    pub fn new_from_mosaic(mosaic: &WrappedMosaic, params: TraceParams) -> Self {
        Trace {
            source: Some(TraceSource::Single(mosaic.clone())),
            params,
            skeleton: Mutex::new(Skeleton::default()),
            ratio_lines: Mutex::new(Vec::new()),
            ratio_lines_populated: Mutex::new(false),
            total_mass: calculate_total_mass(std::slice::from_ref(mosaic)),
            total_surrounding_circle_area: calculate_total_surrounding_circle_area(
                std::slice::from_ref(mosaic),
            ),
        }
    }

    /// Creates a trace whose ratio lines are not computed yet; call
    #[must_use]
    pub fn new_from_mosaics(mosaics: &[WrappedMosaic], params: TraceParams) -> Self {
        Trace {
            source: Some(TraceSource::Multiple(mosaics.to_vec())),
            params,
            skeleton: Mutex::new(Skeleton::default()),
            ratio_lines: Mutex::new(Vec::new()),
            ratio_lines_populated: Mutex::new(false),
            total_mass: calculate_total_mass(mosaics),
            total_surrounding_circle_area: calculate_total_surrounding_circle_area(mosaics),
        }
    }

    #[must_use]
    pub fn new_from_absolute_trace(absolute_trace: &AbsoluteTrace) -> Self {
        let relative_ratio_lines = Self::make_relative_ratio_lines(
            absolute_trace.ratio_lines(),
            absolute_trace.skeleton(),
        );
        Trace {
            source: Some(TraceSource::AbsoluteTrace),
            params: *absolute_trace.params(),
            skeleton: Mutex::new(absolute_trace.skeleton().clone()),
            ratio_lines: Mutex::new(relative_ratio_lines),
            ratio_lines_populated: Mutex::new(true),
            total_mass: absolute_trace.total_mass(),
            total_surrounding_circle_area: absolute_trace.total_surrounding_circle_area(),
        }
    }

    #[must_use]
    pub fn get_skeleton(&self) -> Skeleton {
        self.populate_ratio_lines();
        self.skeleton.lock().unwrap().clone()
    }

    fn make_relative_ratio_lines(ratio_lines: &[RatioLine], skeleton: &Skeleton) -> Vec<RatioLine> {
        let mut relative_ratio_lines = Vec::with_capacity(ratio_lines.len());
        for (i, ratio_line) in ratio_lines.iter().enumerate() {
            let angle_degrees = skeleton.get_delta_angle_degrees() * f64_from_usize(i);
            let regioned_angle = RegionedAngle2D::new(angle_degrees, 0.0, 360.0);
            let coordinated_regioned_angle = CoordinatedRegionedAngle2D::new(
                skeleton.get_coordinate_system().clone(),
                regioned_angle,
            );
            let mut relative_polar_slices = Vec::new();
            for polar_slice in ratio_line.slices() {
                let new_start_polar_coordinates = PolarCoordinates2D::new(
                    polar_slice.get_start().get_radius() / skeleton.get_radius(),
                    coordinated_regioned_angle.clone(),
                );
                let new_end_polar_coordinates = PolarCoordinates2D::new(
                    polar_slice.get_end().get_radius() / skeleton.get_radius(),
                    coordinated_regioned_angle.clone(),
                );
                relative_polar_slices.push(PolarSlice::new(
                    new_start_polar_coordinates,
                    new_end_polar_coordinates,
                ));
            }
            relative_ratio_lines.push(RatioLine::new(relative_polar_slices));
        }
        relative_ratio_lines
    }

    #[cfg(test)]
    pub(super) fn ratio_lines_populated(&self) -> bool {
        *self.ratio_lines_populated.lock().unwrap()
    }

    /// Computes and caches the ratio lines. Does nothing if already populated.
    fn populate_ratio_lines(&self) {
        let mut ratio_lines_populated = self.ratio_lines_populated.lock().unwrap();
        if *ratio_lines_populated {
            return;
        }
        let (skeleton, ratio_lines) = match &self.source {
            Some(TraceSource::Single(mosaic)) => Self::ratio_lines_from_mosaic(mosaic, self.params),
            Some(TraceSource::Multiple(mosaics)) => {
                Self::ratio_lines_from_mosaics(mosaics, self.params)
            }
            Some(TraceSource::AbsoluteTrace) => {
                let skeleton = self.skeleton.lock().unwrap().clone();
                let ratio_lines = self.ratio_lines.lock().unwrap().clone();
                (skeleton, ratio_lines)
            }
            None => (Skeleton::default(), Vec::new()),
        };
        *self.skeleton.lock().unwrap() = skeleton;
        *self.ratio_lines.lock().unwrap() = ratio_lines;
        *ratio_lines_populated = true;
    }

    fn ratio_lines_from_mosaic(
        mosaic: &WrappedMosaic,
        params: TraceParams,
    ) -> (Skeleton, Vec<RatioLine>) {
        let global_coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));

        let coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            mosaic
                .get_center_of_mass()
                .convert_to(global_coordinate_system.clone())
                .get_local_point(),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));
        let skeleton = Skeleton::new_from_trace_params(
            coordinate_system.duplicate(),
            params,
            mosaic.get_bounding_circle().get_radius(),
        );
        let ratio_lines = (0..params.num_skeleton())
            .map(|i| {
                let coordinated_regioned_angle = CoordinatedRegionedAngle2D::new(
                    coordinate_system.duplicate(),
                    RegionedAngle2D::new(
                        f64_from_usize(i) * (360.0 / f64_from_usize(params.num_skeleton())),
                        0.0,
                        360.0,
                    ),
                );
                RatioLine::new(deduce_slices_from_mosaic(
                    std::slice::from_ref(mosaic),
                    &coordinated_regioned_angle,
                    mosaic.get_bounding_circle().get_radius(),
                ))
            })
            .collect();
        (skeleton, ratio_lines)
    }

    fn ratio_lines_from_mosaics(
        mosaics: &[WrappedMosaic],
        params: TraceParams,
    ) -> (Skeleton, Vec<RatioLine>) {
        let global_coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            Vec2D::new(0.0, 0.0),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));
        let center_of_mass =
            calculate_center_of_mass(mosaics).convert_to(global_coordinate_system.clone());
        let coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
            center_of_mass.clone().get_local_point(),
            Vec2D::new(1.0, 0.0),
            Vec2D::new(0.0, 1.0),
        ));
        let longest_radius = deduce_longest_radius(mosaics, &center_of_mass);
        let skeleton =
            Skeleton::new_from_trace_params(coordinate_system.duplicate(), params, longest_radius);
        let ratio_lines = (0..params.num_skeleton())
            .map(|i| {
                let coordinated_regioned_angle = CoordinatedRegionedAngle2D::new(
                    coordinate_system.duplicate(),
                    RegionedAngle2D::new(
                        f64_from_usize(i) * (360.0 / f64_from_usize(params.num_skeleton())),
                        0.0,
                        360.0,
                    ),
                );
                RatioLine::new(deduce_slices_from_mosaic(
                    mosaics,
                    &coordinated_regioned_angle,
                    longest_radius,
                ))
            })
            .collect();
        (skeleton, ratio_lines)
    }

    #[must_use]
    pub fn to_pizza(&self) -> Pizza {
        self.populate_ratio_lines();
        let mut pizza = Pizza::new(Vec::new());
        let ratio_lines = self.ratio_lines.lock().unwrap();
        let delta_angle_degrees = 360.0 / f64_from_usize(ratio_lines.len());
        for ratio_line in ratio_lines.iter() {
            for slice in ratio_line.slices() {
                let coordinated_regioned_delta_angle = CoordinatedRegionedAngle2D::new(
                    slice
                        .get_start()
                        .get_angle()
                        .get_coordinate_system()
                        .duplicate(),
                    RegionedAngle2D::new(delta_angle_degrees, -180.0, 180.0),
                );
                pizza.add_ring_sector(
                    slice
                        .get_ring_sector(&coordinated_regioned_delta_angle)
                        .clone(),
                );
            }
        }
        pizza
    }

    #[must_use]
    pub fn compare_with(&mut self, params: ComparisonParams, other: &mut Trace) -> f64 {
        self.populate_ratio_lines();
        other.populate_ratio_lines();
        let self_ratio_lines = self.ratio_lines.lock().unwrap();
        let other_ratio_lines = other.ratio_lines.lock().unwrap();
        let mut highest_similarity = 0.0;
        let closeness = if params.do_adjust_similarity {
            let first_factor = self.total_mass / self.total_surrounding_circle_area;
            let second_factor = other.total_mass / other.total_surrounding_circle_area;
            Some((first_factor.min(second_factor) / first_factor.max(second_factor)).max(0.0))
        } else {
            None
        };

        for i in 0..self_ratio_lines.len() {
            let similarity = compare_with_rotation(&self_ratio_lines, &other_ratio_lines, i);
            let adjusted_similarity = closeness.map_or(similarity, |factor| similarity * factor);
            if trace_debug_enabled() {
                println!(
                    "trace.compare_with rotation={i} similarity={similarity:.8} highest_before={highest_similarity:.8} target={:.8}",
                    params.target_similarity,
                );
            }
            if adjusted_similarity > highest_similarity {
                highest_similarity = adjusted_similarity;
            }
            if highest_similarity >= params.target_similarity {
                break;
            }
        }
        if trace_debug_enabled() {
            println!("trace.compare_with final highest_similarity={highest_similarity:.8}");
        }
        highest_similarity
    }

    #[must_use]
    pub fn dump_details(&mut self) -> String {
        self.populate_ratio_lines();
        let ratio_lines = self.ratio_lines.lock().unwrap();
        let mut output = String::new();
        let _ = writeln!(
            output,
            "Trace {{ ratio_line_count: {} }}",
            ratio_lines.len()
        );

        for (line_index, ratio_line) in ratio_lines.iter().enumerate() {
            let _ = writeln!(
                output,
                "  ratio_line[{line_index}] {{ slice_count: {} }}",
                ratio_line.slices().len()
            );

            for (slice_index, slice) in ratio_line.slices().iter().enumerate() {
                let start = slice.get_start();
                let end = slice.get_end();
                let start_cartesian = start.to_cartesian();
                let end_cartesian = end.to_cartesian();

                let _ = writeln!(
                    output,
                    "    slice[{slice_index}] {{ start_radius: {:.8}, start_angle_degrees: {:.8}, end_radius: {:.8}, end_angle_degrees: {:.8}, start_cartesian: ({:.8}, {:.8}), end_cartesian: ({:.8}, {:.8}) }}",
                    start.get_radius(),
                    start.get_angle().get_angle_degrees(),
                    end.get_radius(),
                    end.get_angle().get_angle_degrees(),
                    start_cartesian.get_x(),
                    start_cartesian.get_y(),
                    end_cartesian.get_x(),
                    end_cartesian.get_y(),
                );
            }
        }

        output
    }
}
