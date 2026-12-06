use super::{
    Circle3D, CoordinatedPoint3D, Line3D, Rectangle3D, Vec3d, Vector, WrappedCoordinateSystem3D,
    dot,
};

#[must_use]
pub fn expand_rectangle(rectangle: &Rectangle3D, expansion: f64) -> Rectangle3D {
    let top_left = rectangle.get_top_left();
    let bottom_right = rectangle.get_bottom_right();
    let expanded_top_left = Vec3d::new(top_left.x - expansion, top_left.y - expansion, 0.0);
    let expanded_bottom_right =
        Vec3d::new(bottom_right.x + expansion, bottom_right.y + expansion, 0.0);
    Rectangle3D::new(expanded_top_left, expanded_bottom_right)
}

#[must_use]
pub fn global_coordinate_system() -> WrappedCoordinateSystem3D {
    WrappedCoordinateSystem3D::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
        Vec3d::new(0.0, 0.0, 1.0),
    )
}

#[must_use]
pub fn point(x: f64, y: f64, z: f64) -> CoordinatedPoint3D {
    CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(x, y, z))
}

#[must_use]
pub fn point_from_tuple(values: (f64, f64, f64)) -> CoordinatedPoint3D {
    point(values.0, values.1, values.2)
}

#[must_use]
pub fn point_from_vector(vector: Vector) -> CoordinatedPoint3D {
    CoordinatedPoint3D::new(global_coordinate_system(), vector)
}

#[must_use]
pub fn vector(x: f64, y: f64, z: f64) -> Vector {
    Vec3d::new(x, y, z)
}

#[must_use]
pub fn vector_from_tuple(values: (f64, f64, f64)) -> Vector {
    vector(values.0, values.1, values.2)
}

pub(super) fn get_circle_line_intersection_points(circle: &Circle3D, line: &Line3D) -> Vec<Vec3d> {
    let segment_direction = line.end - line.start;
    let center_offset = line.start - circle.center;

    let direction_squared = dot(&segment_direction, &segment_direction);
    let offset_direction_product = 2.0 * dot(&center_offset, &segment_direction);
    let offset_squared_minus_radius_squared =
        dot(&center_offset, &center_offset) - circle.radius * circle.radius;

    let quadratic_discriminant = offset_direction_product * offset_direction_product
        - 4.0 * direction_squared * offset_squared_minus_radius_squared;
    if quadratic_discriminant < 0.0 {
        vec![] // No intersection
    } else {
        let square_root_discriminant = quadratic_discriminant.sqrt();
        let first_intersection_parameter =
            (-offset_direction_product - square_root_discriminant) / (2.0 * direction_squared);
        let second_intersection_parameter =
            (-offset_direction_product + square_root_discriminant) / (2.0 * direction_squared);
        let mut points = Vec::new();
        if (0.0..=1.0).contains(&first_intersection_parameter) {
            points.push(line.start + segment_direction * first_intersection_parameter);
        }
        if (0.0..=1.0).contains(&second_intersection_parameter) {
            points.push(line.start + segment_direction * second_intersection_parameter);
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::test_utils::assert_vec_eq;

    #[test]
    fn circle_line_intersection_helper_handles_secant_tangent_and_disjoint_lines() {
        let circle = Circle3D::new(Vec3d::new(0.0, 0.0, 0.0), 2.0);
        let secant = get_circle_line_intersection_points(
            &circle,
            &Line3D::new(Vec3d::new(-3.0, 0.0, 0.0), Vec3d::new(3.0, 0.0, 0.0)),
        );
        let tangent = get_circle_line_intersection_points(
            &circle,
            &Line3D::new(Vec3d::new(2.0, -3.0, 0.0), Vec3d::new(2.0, 3.0, 0.0)),
        );
        let disjoint = get_circle_line_intersection_points(
            &circle,
            &Line3D::new(Vec3d::new(3.0, 3.0, 0.0), Vec3d::new(5.0, 5.0, 0.0)),
        );

        assert_eq!(secant.len(), 2);
        assert_vec_eq(secant[0], Vec3d::new(-2.0, 0.0, 0.0));
        assert_vec_eq(secant[1], Vec3d::new(2.0, 0.0, 0.0));
        assert_eq!(tangent.len(), 2);
        assert_vec_eq(tangent[0], Vec3d::new(2.0, 0.0, 0.0));
        assert_vec_eq(tangent[1], Vec3d::new(2.0, 0.0, 0.0));
        assert_eq!(disjoint, Vec::<Vec3d>::new());
    }
}
