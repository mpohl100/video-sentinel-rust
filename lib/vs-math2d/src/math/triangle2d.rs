use super::Vec2D;

#[derive(Clone)]
pub struct Triangle2D {
    a: Vec2D,
    b: Vec2D,
    c: Vec2D,
}

impl Triangle2D {
    #[must_use]
    pub fn new(a: Vec2D, b: Vec2D, c: Vec2D) -> Self {
        Self { a, b, c }
    }

    #[must_use]
    pub fn get_a(&self) -> &Vec2D {
        &self.a
    }

    #[must_use]
    pub fn get_b(&self) -> &Vec2D {
        &self.b
    }

    #[must_use]
    pub fn get_c(&self) -> &Vec2D {
        &self.c
    }
}
