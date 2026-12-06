use super::*;

#[derive(Clone)]
pub struct CoordinatedVector3D {
    pub(super) wrapped_coordinate_system: WrappedCoordinateSystem3D,
    pub(super) local_coordinates: Vec3d,
}

impl CoordinatedVector3D {
    pub fn new(
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
        local_coordinates: Vec3d,
    ) -> Self {
        Self {
            wrapped_coordinate_system,
            local_coordinates,
        }
    }

    pub fn from_points(start: CoordinatedPoint3D, end: CoordinatedPoint3D) -> Self {
        let global_start = start.wrapped_coordinate_system.to_global(start.clone());
        let global_end = end.wrapped_coordinate_system.to_global(end.clone());
        let global_vector = global_end - global_start;
        start
            .wrapped_coordinate_system
            .from_global_vector(global_vector)
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem3D,
    ) -> CoordinatedVector3D {
        let global_vector = self
            .wrapped_coordinate_system
            .to_global_vector(self.local_coordinates);
        wrapped_coordinate_system.from_global_vector(global_vector)
    }

    pub fn to_global_vector(&self) -> Vec3d {
        self.wrapped_coordinate_system
            .to_global_vector(self.local_coordinates)
    }

    pub fn get_x(&self) -> f64 {
        self.local_coordinates.x
    }

    pub fn get_y(&self) -> f64 {
        self.local_coordinates.y
    }

    pub fn get_z(&self) -> f64 {
        self.local_coordinates.z
    }

    pub fn get_local_vector(&self) -> Vec3d {
        self.local_coordinates
    }

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem3D {
        self.wrapped_coordinate_system.clone()
    }

    pub fn plus_vector(&self, other: CoordinatedVector3D) -> CoordinatedVector3D {
        let global_self = self
            .wrapped_coordinate_system
            .to_global_vector(self.local_coordinates);
        let global_other = other
            .wrapped_coordinate_system
            .to_global_vector(other.local_coordinates);
        let global_result = global_self + global_other;
        self.wrapped_coordinate_system
            .from_global_vector(global_result)
    }
}
