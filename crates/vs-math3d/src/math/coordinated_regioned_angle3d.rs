use super::{CoordinatedLine3D, RegionedAngle3D, Vector, WrappedCoordinateSystem3D};

#[derive(Clone)]
pub struct CoordinatedRegionedAngle3D {
    pub(super) wrapped_coordinate_system: WrappedCoordinateSystem3D,
    pub(super) regioned_angle: RegionedAngle3D,
}

impl CoordinatedRegionedAngle3D {
    #[must_use]
    pub fn new(
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
        regioned_angle: RegionedAngle3D,
    ) -> Self {
        Self {
            wrapped_coordinate_system,
            regioned_angle,
        }
    }

    #[must_use]
    pub fn new_from_lines(
        line1: &CoordinatedLine3D,
        line2: &CoordinatedLine3D,
        min_degrees: f64,
        max_degrees: f64,
        fallback_z_axis: Vector,
    ) -> Self {
        println!("Creating CoordinatedRegionedAngle3D from lines: {line1:?} and {line2:?}");
        let global_line1 = line1.to_global_line();
        let global_line2 = line2.to_global_line();
        println!("Global lines: {global_line1:?} and {global_line2:?}");
        let angle_radians = global_line1.angle_between(&global_line2).radians();
        let angle_degrees = angle_radians.to_degrees();
        let regioned_angle = RegionedAngle3D::new(angle_degrees, min_degrees, max_degrees);
        let global_line_1_direction = global_line1.direction().normalize();
        let global_line_2_direction = global_line2.direction().normalize();
        println!(
            "Global line directions: {global_line_1_direction:?} and {global_line_2_direction:?}"
        );
        if (global_line_1_direction + global_line_2_direction).magnitude() < 1e-6
            || (global_line_1_direction - global_line_2_direction).magnitude() < 1e-6
        {
            let primary_x_axis = global_line_1_direction;
            let derived_y_axis = fallback_z_axis.cross(&primary_x_axis).normalize();
            println!(
                "New fallback coordinate system axes: x = {primary_x_axis:?}, y = {derived_y_axis:?}, z = {fallback_z_axis:?}"
            );
            let new_coordinate_system = WrappedCoordinateSystem3D::new(
                global_line1.start,
                primary_x_axis,
                derived_y_axis,
                fallback_z_axis,
            );
            return CoordinatedRegionedAngle3D::new(new_coordinate_system, regioned_angle);
        }
        let normal_z_axis = global_line_1_direction
            .cross(&global_line_2_direction)
            .normalize();
        let primary_x_axis = global_line_1_direction;
        let derived_y_axis = normal_z_axis.cross(&primary_x_axis).normalize();
        println!(
            "New coordinate system axes: x = {primary_x_axis:?}, y = {derived_y_axis:?}, z = {normal_z_axis:?}"
        );
        let new_coordinate_system = WrappedCoordinateSystem3D::new(
            global_line1.start,
            primary_x_axis,
            derived_y_axis,
            normal_z_axis,
        );
        CoordinatedRegionedAngle3D::new(new_coordinate_system, regioned_angle)
    }

    #[must_use]
    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
    ) -> CoordinatedRegionedAngle3D {
        let angle_between_coordinate_systems = self
            .wrapped_coordinate_system
            .get_angle_between(&wrapped_coordinate_system);
        let new_regioned_angle = self.regioned_angle.add_angle(&RegionedAngle3D::new(
            -angle_between_coordinate_systems.angle_degrees,
            self.regioned_angle.min_degrees,
            self.regioned_angle.max_degrees,
        ));
        CoordinatedRegionedAngle3D::new(wrapped_coordinate_system, new_regioned_angle)
    }

    #[must_use]
    pub fn get_regioned_angle(&self) -> RegionedAngle3D {
        self.regioned_angle
    }

    #[must_use]
    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem3D {
        self.wrapped_coordinate_system.clone()
    }

    #[must_use]
    pub fn get_angle_degrees(&self) -> f64 {
        self.regioned_angle.angle_degrees
    }

    #[must_use]
    pub fn get_min_degrees(&self) -> f64 {
        self.regioned_angle.min_degrees
    }

    #[must_use]
    pub fn get_max_degrees(&self) -> f64 {
        self.regioned_angle.max_degrees
    }
}
