use super::{Line3D, Vec3d};

#[derive(Clone, PartialEq)]
pub struct Rectangle3D {
    pub(super) lines: Vec<Line3D>,
}

impl Rectangle3D {
    #[must_use]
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

    #[must_use]
    pub fn contains_point(&self, point: Vec3d) -> bool {
        let top_left = self.get_top_left();
        let bottom_right = self.get_bottom_right();
        !(point.x < top_left.x
            || point.x > bottom_right.x
            || point.y < top_left.y
            || point.y > bottom_right.y)
    }

    #[must_use]
    pub fn new_from_lines(lines: Vec<Line3D>) -> Self {
        Self { lines }
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        let width = (self.lines[0].end.x - self.lines[0].start.x).abs();
        let height = (self.lines[1].end.y - self.lines[1].start.y).abs();
        width * height
    }

    #[must_use]
    pub fn get_center(&self) -> Vec3d {
        let center_x = f64::midpoint(self.lines[0].start.x, self.lines[0].end.x);
        let center_y = f64::midpoint(self.lines[1].start.y, self.lines[1].end.y);
        Vec3d::new(center_x, center_y, 0.0)
    }

    #[must_use]
    pub fn get_top_left(&self) -> Vec3d {
        self.lines[0].start
    }

    #[must_use]
    pub fn get_bottom_right(&self) -> Vec3d {
        self.lines[1].end
    }

    #[must_use]
    pub fn get_width(&self) -> f64 {
        (self.lines[0].end.x - self.lines[0].start.x).abs()
    }

    #[must_use]
    pub fn get_height(&self) -> f64 {
        (self.lines[1].end.y - self.lines[1].start.y).abs()
    }

    #[must_use]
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

    #[must_use]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::expand_rectangle;
    use crate::math::test_utils::*;

    #[test]
    fn rectangle_and_expansion_methods_cover_dimensions_and_intersections() {
        let rectangle = Rectangle3D::new(Vec3d::new(1.0, 2.0, 0.0), Vec3d::new(5.0, 8.0, 0.0));
        let from_lines = Rectangle3D::new_from_lines(rectangle.lines.clone());
        let overlapping = Rectangle3D::new(Vec3d::new(4.0, 4.0, 0.0), Vec3d::new(7.0, 10.0, 0.0));
        let disjoint = Rectangle3D::new(Vec3d::new(6.0, 9.0, 0.0), Vec3d::new(8.0, 12.0, 0.0));
        let expanded = expand_rectangle(&rectangle, 1.5);

        assert_eq!(rectangle.lines.len(), 4);
        assert!(from_lines == rectangle);
        assert_float_eq(rectangle.get_area(), 24.0);
        assert_vec_eq(rectangle.get_center(), Vec3d::new(3.0, 5.0, 0.0));
        assert_vec_eq(rectangle.get_top_left(), Vec3d::new(1.0, 2.0, 0.0));
        assert_vec_eq(rectangle.get_bottom_right(), Vec3d::new(5.0, 8.0, 0.0));
        assert_float_eq(rectangle.get_width(), 4.0);
        assert_float_eq(rectangle.get_height(), 6.0);
        assert!(rectangle.intersects(&overlapping));
        assert!(!rectangle.intersects(&disjoint));
        assert_vec_eq(expanded.get_top_left(), Vec3d::new(-0.5, 0.5, 0.0));
        assert_vec_eq(expanded.get_bottom_right(), Vec3d::new(6.5, 9.5, 0.0));
    }
}
