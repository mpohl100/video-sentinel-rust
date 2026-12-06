use super::{
    Circle3D, CoordinatedPoint3D, Line3D, Rectangle3D, Vec3d, Vector, WrappedCoordinateSystem3D,
    dot,
};

pub fn expand_rectangle(rectangle: &Rectangle3D, expansion: f64) -> Rectangle3D {
    let top_left = rectangle.get_top_left();
    let bottom_right = rectangle.get_bottom_right();
    let expanded_top_left = Vec3d::new(top_left.x - expansion, top_left.y - expansion, 0.0);
    let expanded_bottom_right =
        Vec3d::new(bottom_right.x + expansion, bottom_right.y + expansion, 0.0);
    Rectangle3D::new(expanded_top_left, expanded_bottom_right)
}

pub fn global_coordinate_system() -> WrappedCoordinateSystem3D {
    WrappedCoordinateSystem3D::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
        Vec3d::new(0.0, 0.0, 1.0),
    )
}

pub fn point(x: f64, y: f64, z: f64) -> CoordinatedPoint3D {
    CoordinatedPoint3D::new(global_coordinate_system(), Vec3d::new(x, y, z))
}

pub fn point_from_tuple(values: (f64, f64, f64)) -> CoordinatedPoint3D {
    point(values.0, values.1, values.2)
}

pub fn point_from_vector(vector: Vector) -> CoordinatedPoint3D {
    CoordinatedPoint3D::new(global_coordinate_system(), vector)
}

pub fn vector(x: f64, y: f64, z: f64) -> Vector {
    Vec3d::new(x, y, z)
}

pub fn vector_from_tuple(values: (f64, f64, f64)) -> Vector {
    vector(values.0, values.1, values.2)
}

pub(super) fn get_circle_line_intersection_points(circle: &Circle3D, line: &Line3D) -> Vec<Vec3d> {
    let d = line.end - line.start;
    let f = line.start - circle.center;

    let a = dot(&d, &d);
    let b = 2.0 * dot(&f, &d);
    let c = dot(&f, &f) - circle.radius * circle.radius;

    let discriminant = b * b - 4.0 * a * c;
    if discriminant < 0.0 {
        vec![] // No intersection
    } else {
        let sqrt_discriminant = discriminant.sqrt();
        let t1 = (-b - sqrt_discriminant) / (2.0 * a);
        let t2 = (-b + sqrt_discriminant) / (2.0 * a);
        let mut points = Vec::new();
        if (0.0..=1.0).contains(&t1) {
            points.push(line.start + d * t1);
        }
        if (0.0..=1.0).contains(&t2) {
            points.push(line.start + d * t2);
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
        assert!(disjoint.is_empty());
    }
}
