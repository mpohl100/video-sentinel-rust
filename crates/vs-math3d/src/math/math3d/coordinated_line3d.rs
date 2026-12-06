use super::*;

#[derive(Clone, Debug)]
pub struct CoordinatedLine3D {
    pub(super) start: CoordinatedPoint3D,
    pub(super) end: CoordinatedPoint3D,
}

impl CoordinatedLine3D {
    pub fn new(start: CoordinatedPoint3D, end: CoordinatedPoint3D) -> Self {
        Self { start, end }
    }

    pub fn length(&self) -> f64 {
        self.start.distance_to(self.end.clone())
    }

    pub fn direction(&self) -> Vec3d {
        self.end.to_global_point().get_local_point()
            - self.start.to_global_point().get_local_point()
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
    ) -> CoordinatedLine3D {
        CoordinatedLine3D {
            start: self.start.convert_to(wrapped_coordinate_system.clone()),
            end: self.end.convert_to(wrapped_coordinate_system),
        }
    }

    pub fn is_line(&self) -> bool {
        !((self.start.get_x() - self.end.get_x()).abs() < f64::EPSILON
            && (self.start.get_y() - self.end.get_y()).abs() < f64::EPSILON
            && (self.start.get_z() - self.end.get_z()).abs() < f64::EPSILON)
    }

    pub fn to_global_line(&self) -> Line3D {
        let global_start = self
            .start
            .wrapped_coordinate_system
            .to_global(self.start.clone());
        let global_end = self
            .end
            .wrapped_coordinate_system
            .to_global(self.end.clone());
        Line3D::new(global_start, global_end)
    }

    pub fn get_intersection_point(&self, other: CoordinatedLine3D) -> Option<CoordinatedPoint3D> {
        let global_line1 = self.to_global_line();
        let global_line2 = other.to_global_line();
        if global_line1.intersects(&global_line2) {
            // For simplicity, we will return the midpoint of the intersection as the intersection point
            let global_intersection_point = global_line1.get_intersection_point(&global_line2);
            let target_coordinate_system = self.start.wrapped_coordinate_system.clone();
            let intersection_point =
                target_coordinate_system.from_global(global_intersection_point);
            Some(intersection_point)
        } else {
            None
        }
    }

    pub fn intersects(&self, other: CoordinatedLine3D) -> bool {
        let global_line1 = self.to_global_line();
        let global_line2 = other.to_global_line();
        global_line1.intersects(&global_line2)
    }

    pub fn get_start(&self) -> CoordinatedPoint3D {
        self.start.clone()
    }

    pub fn get_end(&self) -> CoordinatedPoint3D {
        self.end.clone()
    }
}
