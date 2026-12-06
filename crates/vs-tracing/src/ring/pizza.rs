use crate::math::CoordinatedLine2D;
use crate::ring::ring_sector::RingSector;
use crate::traces::Skeleton;
use crate::traces::TraceParams;
use rs_math3d::Vec3d;
use vs_math2d::math::CoordinatedTriangle2D;
use vs_math2d::math::{
    AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D, CoordinatedRegionedAngle2D,
};

#[derive(Clone)]
pub struct Pizza {
    ring_sectors: Vec<RingSector>,
}

impl Pizza {
    #[must_use]
    pub fn new(ring_sectors: Vec<RingSector>) -> Self {
        Self { ring_sectors }
    }

    pub fn add_ring_sector(&mut self, ring_sector: RingSector) {
        self.ring_sectors.push(ring_sector);
    }

    #[must_use]
    pub fn get_ring_sectors(&self) -> &Vec<RingSector> {
        &self.ring_sectors
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        self.ring_sectors
            .iter()
            .map(super::ring_sector::RingSector::get_area)
            .sum()
    }

    #[must_use]
    pub fn get_contained_lines(
        &self,
        coordinated_regioned_angle: &CoordinatedRegionedAngle2D,
        radius: f64,
    ) -> Vec<CoordinatedLine2D> {
        let mut contained_lines = Vec::new();
        for ring_sector in &self.ring_sectors {
            let mut coordinate_system = coordinated_regioned_angle
                .get_coordinate_system()
                .duplicate();
            coordinate_system.rotate(coordinated_regioned_angle.get_regioned_angle().inverted());
            contained_lines
                .extend(ring_sector.get_intersection_with_x_axis(&coordinate_system, radius));
        }
        contained_lines
    }

    /// # Panics
    ///
    /// Panics if the pizza contains no ring sectors.
    #[must_use]
    pub fn calculate_smallest_possible_surrounding_skeleton(
        &self,
        num_skeleton: usize,
    ) -> Skeleton {
        let all_center_of_masses = self
            .ring_sectors
            .iter()
            .map(|rs| (rs.get_center_of_mass(), rs.get_area()))
            .collect::<Vec<_>>();
        let weighted_center_of_mass =
            all_center_of_masses
                .iter()
                .fold((0.0, 0.0, 0.0), |acc, (point, area)| {
                    let Vec3d { x, y, z } = point.to_global_point().get_local_point();
                    (acc.0 + x * area, acc.1 + y * area, acc.2 + z * area)
                });
        let total_area: f64 = all_center_of_masses.iter().map(|(_, area)| *area).sum();
        let weighted_center_of_mass = Vec3d::new(
            weighted_center_of_mass.0 / total_area,
            weighted_center_of_mass.1 / total_area,
            weighted_center_of_mass.2 / total_area,
        );
        let global_coordinate_system =
            AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ));
        let global_weighted_center_of_mass =
            CoordinatedPoint2D::new(global_coordinate_system.clone(), weighted_center_of_mass);
        let skeleton_coordinate_system =
            AnonymizedCoordinateSystem::new_direct(CoordinateSystem2D::new(
                weighted_center_of_mass,
                Vec3d::new(1.0, 0.0, 0.0),
                Vec3d::new(0.0, 1.0, 0.0),
            ));
        let longest_radius = self
            .ring_sectors
            .iter()
            .map(|rs| rs.get_max_distance_to_point(&global_weighted_center_of_mass))
            .max_by(f64::total_cmp)
            .expect("a pizza must contain at least one ring sector");
        Skeleton::new_from_trace_params(
            skeleton_coordinate_system,
            TraceParams::new(num_skeleton),
            longest_radius,
        )
    }

    #[must_use]
    pub fn calculate_triangles(&self, target_area: f64) -> Vec<CoordinatedTriangle2D> {
        self.ring_sectors
            .iter()
            .flat_map(|rs| rs.calculate_triangles_with_adjusted_area(target_area))
            .collect()
    }
}
