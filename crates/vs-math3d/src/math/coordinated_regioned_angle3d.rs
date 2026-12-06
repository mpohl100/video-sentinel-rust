use super::*;

#[derive(Clone)]
pub struct CoordinatedRegionedAngle3D {
    pub(super) wrapped_coordinate_system: WrappedCoordinateSystem3D,
    pub(super) regioned_angle: RegionedAngle3D,
}

impl CoordinatedRegionedAngle3D {
    pub fn new(
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
        regioned_angle: RegionedAngle3D,
    ) -> Self {
        Self {
            wrapped_coordinate_system,
            regioned_angle,
        }
    }

    pub fn new_from_lines(
        line1: CoordinatedLine3D,
        line2: CoordinatedLine3D,
        min_degrees: f64,
        max_degrees: f64,
        fallback_z_axis: Vector,
    ) -> Self {
        println!(
            "Creating CoordinatedRegionedAngle3D from lines: {:?} and {:?}",
            line1, line2
        );
        let global_line1 = line1.to_global_line();
        let global_line2 = line2.to_global_line();
        println!("Global lines: {:?} and {:?}", global_line1, global_line2);
        let angle_radians = global_line1.angle_between(&global_line2).radians();
        let angle_degrees = angle_radians.to_degrees();
        let regioned_angle = RegionedAngle3D::new(angle_degrees, min_degrees, max_degrees);
        let global_line_1_direction = global_line1.direction().normalize();
        let global_line_2_direction = global_line2.direction().normalize();
        println!(
            "Global line directions: {:?} and {:?}",
            global_line_1_direction, global_line_2_direction
        );
        if (global_line_1_direction + global_line_2_direction).magnitude() < 1e-6
            || (global_line_1_direction - global_line_2_direction).magnitude() < 1e-6
        {
            let new_z_axis = fallback_z_axis;
            let new_x_axis = global_line_1_direction;
            let new_y_axis = new_z_axis.cross(&new_x_axis).normalize();
            println!(
                "New fallback coordinate system axes: x = {:?}, y = {:?}, z = {:?}",
                new_x_axis, new_y_axis, new_z_axis
            );
            let new_coordinate_system = WrappedCoordinateSystem3D::new(
                global_line1.start,
                new_x_axis,
                new_y_axis,
                new_z_axis,
            );
            return CoordinatedRegionedAngle3D::new(new_coordinate_system, regioned_angle);
        }
        let new_z_axis = global_line_1_direction
            .cross(&global_line_2_direction)
            .normalize();
        let new_x_axis = global_line_1_direction;
        let new_y_axis = new_z_axis.cross(&new_x_axis).normalize();
        println!(
            "New coordinate system axes: x = {:?}, y = {:?}, z = {:?}",
            new_x_axis, new_y_axis, new_z_axis
        );
        let new_coordinate_system =
            WrappedCoordinateSystem3D::new(global_line1.start, new_x_axis, new_y_axis, new_z_axis);
        CoordinatedRegionedAngle3D::new(new_coordinate_system, regioned_angle)
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
    ) -> CoordinatedRegionedAngle3D {
        let angle_between_coordinate_systems = self
            .wrapped_coordinate_system
            .get_angle_between(&wrapped_coordinate_system);
        let new_regioned_angle = self.regioned_angle.add_angle(RegionedAngle3D::new(
            -angle_between_coordinate_systems.angle_degrees,
            self.regioned_angle.min_degrees,
            self.regioned_angle.max_degrees,
        ));
        CoordinatedRegionedAngle3D::new(wrapped_coordinate_system, new_regioned_angle)
    }

    pub fn get_regioned_angle(&self) -> RegionedAngle3D {
        self.regioned_angle.clone()
    }

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem3D {
        self.wrapped_coordinate_system.clone()
    }

    pub fn get_angle_degrees(&self) -> f64 {
        self.regioned_angle.angle_degrees
    }

    pub fn get_min_degrees(&self) -> f64 {
        self.regioned_angle.min_degrees
    }

    pub fn get_max_degrees(&self) -> f64 {
        self.regioned_angle.max_degrees
    }
}
