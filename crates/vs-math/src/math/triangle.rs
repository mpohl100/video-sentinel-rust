use rs_math3d::Vec3d;

#[allow(dead_code)]

#[derive(Clone)]
pub struct Triangle {
    a: Vec3d,
    b: Vec3d,
    c: Vec3d,
}

impl Triangle {
    pub fn new(a: Vec3d, b: Vec3d, c: Vec3d) -> Self {
        Self {
            a,
            b,
            c,
        }
    }
}
