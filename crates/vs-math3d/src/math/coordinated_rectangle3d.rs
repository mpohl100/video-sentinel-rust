use super::{
    CoordinatedLine3D, CoordinatedPoint3D, Line3D, Rectangle3D, Vec3d, WrappedCoordinateSystem3D,
};

#[derive(Clone)]
pub struct CoordinatedRectangle3D {
    pub(super) lines: Vec<CoordinatedLine3D>,
}

impl CoordinatedRectangle3D {
    #[must_use]
    pub fn new(top_left: &CoordinatedPoint3D, bottom_right: &CoordinatedPoint3D) -> Self {
        let top_right = CoordinatedPoint3D::new(
            top_left.wrapped_coordinate_system.clone(),
            Vec3d::new(
                bottom_right.local_coordinates.x,
                top_left.local_coordinates.y,
                0.0,
            ),
        );
        let bottom_left = CoordinatedPoint3D::new(
            top_left.wrapped_coordinate_system.clone(),
            Vec3d::new(
                top_left.local_coordinates.x,
                bottom_right.local_coordinates.y,
                0.0,
            ),
        );
        let lines = vec![
            CoordinatedLine3D::new(top_left.clone(), top_right.clone()),
            CoordinatedLine3D::new(top_right.clone(), bottom_right.clone()),
            CoordinatedLine3D::new(bottom_right.clone(), bottom_left.clone()),
            CoordinatedLine3D::new(bottom_left.clone(), top_left.clone()),
        ];
        Self { lines }
    }

    #[must_use]
    pub fn new_from_rectangle(
        rectangle: &Rectangle3D,
        wrapped_coordinate_system: &WrappedCoordinateSystem3D,
    ) -> Self {
        let lines = rectangle
            .lines
            .iter()
            .map(|line| {
                let start = wrapped_coordinate_system.from_global(line.start);
                let end = wrapped_coordinate_system.from_global(line.end);
                CoordinatedLine3D::new(start, end)
            })
            .collect();
        Self { lines }
    }

    #[must_use]
    pub fn convert_to(
        &self,
        wrapped_coordinate_system: &WrappedCoordinateSystem3D,
    ) -> CoordinatedRectangle3D {
        CoordinatedRectangle3D {
            lines: self
                .lines
                .iter()
                .map(|line| line.convert_to(wrapped_coordinate_system))
                .collect(),
        }
    }

    #[must_use]
    pub fn to_global_rectangle(&self) -> Rectangle3D {
        let global_lines: Vec<Line3D> = self
            .lines
            .iter()
            .map(super::coordinated_line3d::CoordinatedLine3D::to_global_line)
            .collect();
        Rectangle3D::new_from_lines(global_lines)
    }

    #[must_use]
    pub fn overlaps(&self, other: &CoordinatedRectangle3D) -> bool {
        let global_rectangle1 = self.to_global_rectangle();
        let global_rectangle2 = other.to_global_rectangle();
        global_rectangle1.overlaps(&global_rectangle2)
    }

    #[must_use]
    pub fn intersects(&self, other: &CoordinatedRectangle3D) -> bool {
        let global_rectangle1 = self.to_global_rectangle();
        let global_rectangle2 = other.to_global_rectangle();
        global_rectangle1.intersects(&global_rectangle2)
    }

    #[must_use]
    /// # Panics
    ///
    /// Panics if more than two unique intersection points are found.
    pub fn get_intersection_line(&self, line: &CoordinatedLine3D) -> Option<CoordinatedLine3D> {
        let global_rectangle = self.to_global_rectangle();
        let global_line = line.to_global_line();
        let mut intersection_points = Vec::new();
        for rect_line in &global_rectangle.lines {
            if rect_line.intersects(&global_line) {
                let global_intersection_point = rect_line.get_intersection_point(&global_line);
                let target_coordinate_system = line.start.wrapped_coordinate_system.clone();
                let intersection_point =
                    target_coordinate_system.from_global(global_intersection_point);
                intersection_points.push(intersection_point);
            }
        }
        // make sure the intersection points are unique
        intersection_points.sort_by(|a, b| {
            a.get_x()
                .partial_cmp(&b.get_x())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        intersection_points.dedup_by(|a, b| {
            (a.get_x() - b.get_x()).abs() < 1e-8 && (a.get_y() - b.get_y()).abs() < 1e-8
        });
        assert!(intersection_points.len() <= 2);
        if intersection_points.len() == 2 {
            Some(CoordinatedLine3D::new(
                intersection_points[0].clone(),
                intersection_points[1].clone(),
            ))
        } else if intersection_points.len() == 1 {
            // return the one line of [input_line.begin, intersection_point] or [input_line.end, intersection_point] depending on which one is inside the coordinated rectangle
            let input_line_begin = line.start.clone();
            let input_line_end = line.end.clone();
            let intersection_point = intersection_points[0].clone();
            if self.contains_point(&input_line_begin) {
                Some(CoordinatedLine3D::new(input_line_begin, intersection_point))
            } else if self.contains_point(&input_line_end) {
                Some(CoordinatedLine3D::new(input_line_end, intersection_point))
            } else {
                None
            }
        } else {
            None
        }
    }

    fn contains_point(&self, point: &CoordinatedPoint3D) -> bool {
        let global_rectangle = self.to_global_rectangle();
        let global_point = point.wrapped_coordinate_system.to_global(point);
        global_rectangle.contains_point(global_point)
    }
}
