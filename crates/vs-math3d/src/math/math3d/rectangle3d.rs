use super::*;

#[derive(Clone, PartialEq)]
pub struct Rectangle3D {
    pub(super) lines: Vec<Line3D>,
}

impl Rectangle3D {
    pub fn new(top_left: Vec3d, bottom_right: Vec3d) -> Self {
        let top_right = Vec3d::new(bottom_right.x, top_left.y, 0.0);
        let bottom_left = Vec3d::new(top_left.x, bottom_right.y, 0.0);
        let lines = vec![
            Line3D::new(top_left, top_right),
            Line3D::new(top_right, bottom_right),
            Line3D::new(bottom_right, bottom_left),
            Line3D::new(bottom_left, top_left),
        ];
        Self { lines }
    }

    pub fn contains_point(&self, point: Vec3d) -> bool {
        let top_left = self.get_top_left();
        let bottom_right = self.get_bottom_right();
        !(point.x < top_left.x
            || point.x > bottom_right.x
            || point.y < top_left.y
            || point.y > bottom_right.y)
    }

    pub fn new_from_lines(lines: Vec<Line3D>) -> Self {
        Self { lines }
    }

    pub fn get_area(&self) -> f64 {
        let width = (self.lines[0].end.x - self.lines[0].start.x).abs();
        let height = (self.lines[1].end.y - self.lines[1].start.y).abs();
        width * height
    }

    pub fn get_center(&self) -> Vec3d {
        let center_x = (self.lines[0].start.x + self.lines[0].end.x) / 2.0;
        let center_y = (self.lines[1].start.y + self.lines[1].end.y) / 2.0;
        Vec3d::new(center_x, center_y, 0.0)
    }

    pub fn get_top_left(&self) -> Vec3d {
        self.lines[0].start
    }

    pub fn get_bottom_right(&self) -> Vec3d {
        self.lines[1].end
    }

    pub fn get_width(&self) -> f64 {
        (self.lines[0].end.x - self.lines[0].start.x).abs()
    }

    pub fn get_height(&self) -> f64 {
        (self.lines[1].end.y - self.lines[1].start.y).abs()
    }

    pub fn intersects(&self, other: &Rectangle3D) -> bool {
        for line1 in &self.lines {
            for line2 in &other.lines {
                if line1.intersects(line2) {
                    return true;
                }
            }
        }
        false
    }

    pub fn overlaps(&self, other: &Rectangle3D) -> bool {
        let self_top_left = self.get_top_left();
        let self_bottom_right = self.get_bottom_right();
        let other_top_left = other.get_top_left();
        let other_bottom_right = other.get_bottom_right();

        !(self_bottom_right.x < other_top_left.x
            || self_top_left.x > other_bottom_right.x
            || self_bottom_right.y < other_top_left.y
            || self_top_left.y > other_bottom_right.y)
    }
}
