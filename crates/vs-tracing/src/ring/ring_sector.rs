use crate::traces::{f64_from_usize, usize_from_f64};
use rs_math3d::FloatVector;
use rs_math3d::Vec3d;
use vs_math2d::math::AnonymizedCoordinateSystem;
use vs_math2d::math::CoordinatedCircle2D;
use vs_math2d::math::CoordinatedLine2D;
use vs_math2d::math::CoordinatedPartialCircle2D;
use vs_math2d::math::CoordinatedPoint2D;
use vs_math2d::math::CoordinatedRegionedAngle2D;
use vs_math2d::math::CoordinatedTriangle2D;
use vs_math2d::math::PolarCoordinates2D;
use vs_math2d::math::RegionedAngle2D;

#[derive(Clone)]
pub struct RingSector {
    top_left: PolarCoordinates2D,
    bottom_right: PolarCoordinates2D,
}

impl RingSector {
    #[must_use]
    pub fn new_from_radiuses_and_angles(
        radiuses: (f64, f64),
        angles: &(CoordinatedRegionedAngle2D, CoordinatedRegionedAngle2D),
    ) -> Self {
        let bigger_radius = radiuses.0.max(radiuses.1);
        let smaller_radius = radiuses.0.min(radiuses.1);
        let converted_angles = (
            angles.0.clone(),
            angles.1.convert_to(angles.0.get_coordinate_system()),
        );
        let (start_angle, end_angle) = Self::order_angles(&converted_angles.0, &converted_angles.1);
        Self {
            top_left: PolarCoordinates2D::new(bigger_radius, start_angle),
            bottom_right: PolarCoordinates2D::new(smaller_radius, end_angle),
        }
    }

    #[must_use]
    pub fn new_from_polar_coordinates(
        top_left: PolarCoordinates2D,
        bottom_right: PolarCoordinates2D,
    ) -> Self {
        Self {
            top_left,
            bottom_right,
        }
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        let top_left_radius = self.top_left.get_radius();
        let bottom_right_radius = self.bottom_right.get_radius();
        let angle_diff = self.angle_span_degrees();
        (top_left_radius.powi(2) - bottom_right_radius.powi(2)) * angle_diff.to_radians() * 0.5
    }

    #[must_use]
    pub fn get_center_of_mass(&self) -> CoordinatedPoint2D {
        let radius = f64::midpoint(self.top_left.get_radius(), self.bottom_right.get_radius());
        let (start_angle, _) = self.ordered_arc_angles();
        let angle_degrees = start_angle.get_angle_degrees() + self.angle_span_degrees() / 2.0;
        let start_regioned_angle = start_angle.get_regioned_angle();
        let coordinated_regioned_angle = CoordinatedRegionedAngle2D::new(
            start_angle.get_coordinate_system(),
            RegionedAngle2D::new(
                angle_degrees,
                start_regioned_angle.get_min_degrees(),
                start_regioned_angle.get_max_degrees(),
            ),
        );
        let polar_coordinares = PolarCoordinates2D::new(radius, coordinated_regioned_angle);
        polar_coordinares.to_cartesian()
    }

    #[must_use]
    pub fn get_max_distance_to_point(&self, point: &CoordinatedPoint2D) -> f64 {
        let (coordinated_start_angle, coordinated_end_angle) = self.ordered_arc_angles();
        let top_circle = CoordinatedCircle2D::new(
            CoordinatedPoint2D::new(
                self.top_left.get_coordinate_system(),
                Vec3d::new(0.0, 0.0, 0.0),
            ),
            self.top_left.get_radius(),
        );
        let top_partial_circle = CoordinatedPartialCircle2D::new(
            top_circle.clone(),
            coordinated_start_angle.clone(),
            coordinated_end_angle.clone(),
        );
        let bottom_circle = CoordinatedCircle2D::new(
            CoordinatedPoint2D::new(
                self.bottom_right.get_coordinate_system(),
                Vec3d::new(0.0, 0.0, 0.0),
            ),
            self.bottom_right.get_radius(),
        );
        let bottom_partial_circle = CoordinatedPartialCircle2D::new(
            bottom_circle.clone(),
            coordinated_start_angle,
            coordinated_end_angle,
        );

        let distance_to_top = top_partial_circle.get_max_distance_to_point(point);
        let distance_to_bottom = bottom_partial_circle.get_max_distance_to_point(point);
        distance_to_top.max(distance_to_bottom)
    }

    #[must_use]
    pub fn get_intersection_with_x_axis(
        &self,
        coordinate_system: &AnonymizedCoordinateSystem,
        radius: f64,
    ) -> Option<CoordinatedLine2D> {
        let top_left = self
            .get_top_left_cartesian()
            .convert_to(coordinate_system.duplicate());
        let bottom_right = self
            .get_bottom_right_cartesian()
            .convert_to(coordinate_system.duplicate());
        let top_right = self
            .get_top_right_cartesian()
            .convert_to(coordinate_system.duplicate());
        let bottom_left = self
            .get_bottom_left_cartesian()
            .convert_to(coordinate_system.duplicate());

        let (coordinated_start_angle, coordinated_end_angle) = self.ordered_arc_angles();
        // calculate the intersection of the top partial circle with the x-axis as an Option<f64>
        let top_circle = CoordinatedCircle2D::new(
            CoordinatedPoint2D::new(
                self.top_left.get_coordinate_system(),
                Vec3d::new(0.0, 0.0, 0.0),
            ),
            self.top_left.get_radius(),
        );
        let x_axis_line = CoordinatedLine2D::new(
            CoordinatedPoint2D::new(coordinate_system.duplicate(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint2D::new(coordinate_system.duplicate(), Vec3d::new(radius, 0.0, 0.0)),
        );
        let top_partial_circle = CoordinatedPartialCircle2D::new(
            top_circle.clone(),
            coordinated_start_angle.clone(),
            coordinated_end_angle.clone(),
        );
        let intersection_points_top_partial_circle =
            top_partial_circle.get_intersection_points(&x_axis_line);
        // calculate the intersection of the bottom partial circle with the x-axis as an Option<f64>
        let bottom_circle = CoordinatedCircle2D::new(
            CoordinatedPoint2D::new(
                self.bottom_right.get_coordinate_system(),
                Vec3d::new(0.0, 0.0, 0.0),
            ),
            self.bottom_right.get_radius(),
        );
        let bottom_partial_circle = CoordinatedPartialCircle2D::new(
            bottom_circle.clone(),
            coordinated_start_angle,
            coordinated_end_angle,
        );
        let intersection_points_bottom_partial_circle =
            bottom_partial_circle.get_intersection_points(&x_axis_line);

        // calculate the intersection of the left line of the ring sector with the x-axis as an Option<f64>
        let left_line = CoordinatedLine2D::new(top_left.clone(), bottom_left.clone());
        let intersection_point_left = left_line.get_intersection_point(&x_axis_line);
        // calculate the intersection of the right line of the ring sector with the x-axis as an Option<f64>
        let right_line = CoordinatedLine2D::new(top_right.clone(), bottom_right.clone());
        let intersection_point_right = right_line.get_intersection_point(&x_axis_line);

        // two of the above calculations should contains some coordinate and return the coordinated line of those
        // concatenate all intersection points into a single vector
        let mut all_intersection_points = Vec::new();
        all_intersection_points.extend(intersection_points_top_partial_circle);
        all_intersection_points.extend(intersection_points_bottom_partial_circle);
        if let Some(point) = intersection_point_left {
            all_intersection_points.push(point);
        }
        if let Some(point) = intersection_point_right {
            all_intersection_points.push(point);
        }

        match all_intersection_points.len().cmp(&2) {
            std::cmp::Ordering::Less => None,
            std::cmp::Ordering::Greater => {
                // If there are more than two intersection points, return the
                // line connecting the pair with the largest distance.
                let mut max_distance = 0.0;
                let mut line = None;
                for i in 0..all_intersection_points.len() {
                    for j in i + 1..all_intersection_points.len() {
                        let distance = (all_intersection_points[i].get_local_point()
                            - all_intersection_points[j].get_local_point())
                        .length();
                        if distance > max_distance {
                            max_distance = distance;
                            line = Some(CoordinatedLine2D::new(
                                all_intersection_points[i].clone(),
                                all_intersection_points[j].clone(),
                            ));
                        }
                    }
                }
                line
            }
            std::cmp::Ordering::Equal => Some(CoordinatedLine2D::new(
                all_intersection_points[0].clone(),
                all_intersection_points[1].clone(),
            )),
        }
    }

    #[must_use]
    pub fn calculate_triangles_with_adjusted_area(
        &self,
        target_area: f64,
    ) -> Vec<CoordinatedTriangle2D> {
        let subdivided_ring_sectors = self.subdivide_to_target_area(target_area);
        subdivided_ring_sectors
            .iter()
            .flat_map(RingSector::calculate_two_contained_triangles)
            .collect()
    }

    fn subdivide_to_target_area(&self, target_area: f64) -> Vec<RingSector> {
        let factor = self.get_area() / target_area;
        let sqrt_of_factor = factor.sqrt();
        let num_steps = usize_from_f64(sqrt_of_factor.ceil());
        let (num_steps_angle, num_steps_radius) = (num_steps, num_steps);
        let mut subdivided_ring_sectors = Vec::new();
        for i in 0..num_steps_angle {
            for j in 0..num_steps_radius {
                let tl_radius = self.bottom_right.get_radius()
                    + (self.top_left.get_radius() - self.bottom_right.get_radius())
                        * (f64_from_usize(j + 1) / f64_from_usize(num_steps_radius));
                let br_radius = self.bottom_right.get_radius()
                    + (self.top_left.get_radius() - self.bottom_right.get_radius())
                        * (f64_from_usize(j) / f64_from_usize(num_steps_radius));
                let (start_angle, _) = self.ordered_arc_angles();
                let tl_angle = start_angle.get_angle_degrees()
                    + self.angle_span_degrees()
                        * (f64_from_usize(i) / f64_from_usize(num_steps_angle));
                let br_angle = start_angle.get_angle_degrees()
                    + self.angle_span_degrees()
                        * (f64_from_usize(i + 1) / f64_from_usize(num_steps_angle));

                let tl_regioned_angle = RegionedAngle2D::new(tl_angle, 0.0, 360.0);
                let br_regioned_angle = RegionedAngle2D::new(br_angle, 0.0, 360.0);

                let tl_coordinated_regioned_angle = CoordinatedRegionedAngle2D::new(
                    start_angle.get_coordinate_system(),
                    tl_regioned_angle,
                );
                let br_coordinated_regioned_angle = CoordinatedRegionedAngle2D::new(
                    start_angle.get_coordinate_system(),
                    br_regioned_angle,
                );

                let tl = PolarCoordinates2D::new(tl_radius, tl_coordinated_regioned_angle);
                let br = PolarCoordinates2D::new(br_radius, br_coordinated_regioned_angle);
                subdivided_ring_sectors.push(RingSector::new_from_polar_coordinates(tl, br));
            }
        }
        subdivided_ring_sectors
    }

    fn angle_span_degrees(&self) -> f64 {
        let (start, end) = self.ordered_arc_angles();
        (end.get_angle_degrees() - start.get_angle_degrees()).rem_euclid(360.0)
    }

    fn order_angles(
        start_angle: &CoordinatedRegionedAngle2D,
        end_angle: &CoordinatedRegionedAngle2D,
    ) -> (CoordinatedRegionedAngle2D, CoordinatedRegionedAngle2D) {
        let end_angle = end_angle.convert_to(start_angle.get_coordinate_system());
        let span =
            (end_angle.get_angle_degrees() - start_angle.get_angle_degrees()).rem_euclid(360.0);
        if span > 180.0 {
            (end_angle, start_angle.clone())
        } else {
            (start_angle.clone(), end_angle)
        }
    }

    fn ordered_arc_angles(&self) -> (CoordinatedRegionedAngle2D, CoordinatedRegionedAngle2D) {
        Self::order_angles(&self.top_left.get_angle(), &self.bottom_right.get_angle())
    }

    fn calculate_two_contained_triangles(&self) -> Vec<CoordinatedTriangle2D> {
        vec![
            CoordinatedTriangle2D::new(
                self.get_top_left_cartesian(),
                self.get_top_right_cartesian(),
                self.get_bottom_right_cartesian(),
            ),
            CoordinatedTriangle2D::new(
                self.get_top_left_cartesian(),
                self.get_bottom_right_cartesian(),
                self.get_bottom_left_cartesian(),
            ),
        ]
    }

    fn get_top_left_cartesian(&self) -> CoordinatedPoint2D {
        self.top_left.to_cartesian()
    }

    fn get_top_right_cartesian(&self) -> CoordinatedPoint2D {
        PolarCoordinates2D::new(self.top_left.get_radius(), self.bottom_right.get_angle())
            .to_cartesian()
    }

    fn get_bottom_right_cartesian(&self) -> CoordinatedPoint2D {
        self.bottom_right.to_cartesian()
    }

    fn get_bottom_left_cartesian(&self) -> CoordinatedPoint2D {
        PolarCoordinates2D::new(self.bottom_right.get_radius(), self.top_left.get_angle())
            .to_cartesian()
    }
}
