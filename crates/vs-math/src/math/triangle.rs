use rs_math3d::Vec3d;

#[derive(Clone)]
pub struct Triangle {
    first_point: Vec3d,
    second_point: Vec3d,
    third_point: Vec3d,
}

impl Triangle {
    pub fn new(first_point: Vec3d, second_point: Vec3d, third_point: Vec3d) -> Self {
        Self {
            first_point,
            second_point,
            third_point,
        }
    }
}
