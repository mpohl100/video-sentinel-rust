use rs_math3d::Vec3d;

#[derive(Clone)]
pub struct Triangle2D {
    a: Vec3d,
    b: Vec3d,
    c: Vec3d,
}

impl Triangle2D {
    #[must_use]
    pub fn new(a: Vec3d, b: Vec3d, c: Vec3d) -> Self {
        Self { a, b, c }
    }

    #[must_use]
    pub fn get_a(&self) -> &Vec3d {
        &self.a
    }

    #[must_use]
    pub fn get_b(&self) -> &Vec3d {
        &self.b
    }

    #[must_use]
    pub fn get_c(&self) -> &Vec3d {
        &self.c
    }
}
