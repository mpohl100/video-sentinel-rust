use nalgebra::Vector3 as NalgebraVector3;
use nalgebra::Matrix3 as Mat3d;
use std::sync::{Arc, Mutex};
use std::f64::consts::PI;

pub type Vector = NalgebraVector3<f64>;
pub type Vec3d = NalgebraVector3<f64>;

trait Vec3dExt {
    fn length(&self) -> f64;
}

impl Vec3dExt for Vec3d {
    fn length(&self) -> f64 {
        self.norm()
    }
}

fn cross(left: &Vec3d, right: &Vec3d) -> Vec3d {
    left.cross(right)
}

fn dot(left: &Vec3d, right: &Vec3d) -> f64 {
    left.dot(right)
}

#[derive(Clone, Debug)]
pub struct Line {
    start: Vec3d,
    end: Vec3d,
}

impl PartialEq for Line {
    fn eq(&self, other: &Self) -> bool {
        let start_diff = self.start - other.start;
        let end_diff = self.end - other.end;
        start_diff.length() < 1e-6 && end_diff.length() < 1e-6
    }
}

impl Line {
    pub fn new(start: Vec3d, end: Vec3d) -> Self {
        Self { start, end }
    }

    pub fn direction(&self) -> Vec3d {
        self.end - self.start
    }

    pub fn intersects(&self, other: &Line) -> bool {
        let p = self.start;
        let r = self.end - self.start;
        let q = other.start;
        let s = other.end - other.start;

        let r_cross_s = cross(&r, &s);
        let q_minus_p = q - p;

        if r_cross_s.length() < 1e-6 {
            // Lines are parallel
            return false;
        }

        let t = cross(&q_minus_p, &s).z / r_cross_s.z;
        let u = cross(&q_minus_p, &r).z / r_cross_s.z;

        (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
    }

    pub fn get_intersection_point(&self, other: &Line) -> Vec3d {
        let p = self.start;
        let r = self.end - self.start;
        let q = other.start;
        let s = other.end - other.start;

        let r_cross_s = cross(&r, &s);
        let q_minus_p = q - p;

        if r_cross_s.length() < 1e-6 {
            // Lines are parallel, return the midpoint of the overlapping segment as the intersection point
            return (self.start + self.end) / 2.0;
        }

        let t = cross(&q_minus_p, &s).z / r_cross_s.z;
        p + r * t
    }

    pub fn angle_between(&self, other: &Line) -> RegionedAngle {
        let v1 = self.end - self.start;
        let v2 = other.end - other.start;
        // calculate the angle between v1 and v2 using the dot product
        let dot_product = dot(&v1, &v2);
        let v1_length = v1.length();
        let v2_length = v2.length();
        if v1_length < 1e-6 || v2_length < 1e-6 {
            return RegionedAngle {
                angle_degrees: 0.0,
                min_degrees: -180.0,
                max_degrees: 180.0,
            }; // avoid division by zero, treat zero-length vectors as having zero angle between them
        }
        let cos_angle = (dot_product / (v1_length * v2_length)).clamp(-1.0, 1.0);
        RegionedAngle {
            angle_degrees: cos_angle.acos().to_degrees(),
            min_degrees: -180.0,
            max_degrees: 180.0,
        }
    }
}

#[derive(Clone)]
pub struct RegionedAngle {
    pub angle_degrees: f64,
    pub min_degrees: f64,
    pub max_degrees: f64,
}

impl RegionedAngle {
    pub fn new(degrees: f64, min_degrees: f64, max_degrees: f64) -> Self {
        let mut regioned_angle = Self {
            angle_degrees: degrees,
            min_degrees,
            max_degrees,
        };
        regioned_angle.adjust();
        regioned_angle
    }

    pub fn new_from_points(
        start: Vec3d,
        end: Vec3d,
        mid: Vec3d,
        min_degrees: f64,
        max_degrees: f64,
    ) -> Self {
        let start_to_mid_line = Line::new(start, mid);
        let start_to_end_line = Line::new(start, end);
        let angle_radians = start_to_mid_line
            .angle_between(&start_to_end_line)
            .radians();
        let angle_degrees = angle_radians.to_degrees();
        let mut regioned_angle = Self::new(angle_degrees, min_degrees, max_degrees);
        regioned_angle.adjust();
        regioned_angle
    }

    pub fn new_from_lines(line1: Line, line2: Line, min_degrees: f64, max_degrees: f64) -> Self {
        let angle_radians = line1.angle_between(&line2).radians();
        let angle_degrees = angle_radians.to_degrees();
        let mut regioned_angle = Self::new(angle_degrees, min_degrees, max_degrees);
        regioned_angle.adjust();
        regioned_angle
    }

    pub fn radians(&self) -> f64 {
        self.angle_degrees.to_radians()
    }

    pub fn get_angle(&self) -> f64 {
        self.angle_degrees
    }

    pub fn get_min_degrees(&self) -> f64 {
        self.min_degrees
    }

    pub fn get_max_degrees(&self) -> f64 {
        self.max_degrees
    }

    pub fn add_angle(&self, other: RegionedAngle) -> RegionedAngle {
        let new_angle_degrees = self.angle_degrees + other.angle_degrees;
        let mut result = Self::new(new_angle_degrees, self.min_degrees, self.max_degrees);
        result.adjust();
        result
    }

    fn adjust(&mut self) {
        while self.angle_degrees < self.min_degrees {
            self.angle_degrees += 360.0;
        }
        while self.angle_degrees > self.max_degrees {
            self.angle_degrees -= 360.0;
        }
    }

    pub fn inverted(&self) -> Self {
        Self::new(-self.angle_degrees, self.min_degrees, self.max_degrees)
    }
}

#[derive(Clone, PartialEq)]
pub struct Rectangle {
    lines: Vec<Line>,
}

impl Rectangle {
    pub fn new(top_left: Vec3d, bottom_right: Vec3d) -> Self {
        let top_right = Vec3d::new(bottom_right.x, top_left.y, 0.0);
        let bottom_left = Vec3d::new(top_left.x, bottom_right.y, 0.0);
        let lines = vec![
            Line::new(top_left, top_right),
            Line::new(top_right, bottom_right),
            Line::new(bottom_right, bottom_left),
            Line::new(bottom_left, top_left),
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

    pub fn new_from_lines(lines: Vec<Line>) -> Self {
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

    pub fn intersects(&self, other: &Rectangle) -> bool {
        for line1 in &self.lines {
            for line2 in &other.lines {
                if line1.intersects(line2) {
                    return true;
                }
            }
        }
        false
    }

    pub fn overlaps(&self, other: &Rectangle) -> bool {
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

pub fn expand_rectangle(rectangle: &Rectangle, expansion: f64) -> Rectangle {
    let top_left = rectangle.get_top_left();
    let bottom_right = rectangle.get_bottom_right();
    let expanded_top_left = Vec3d::new(top_left.x - expansion, top_left.y - expansion, 0.0);
    let expanded_bottom_right =
        Vec3d::new(bottom_right.x + expansion, bottom_right.y + expansion, 0.0);
    Rectangle::new(expanded_top_left, expanded_bottom_right)
}

#[derive(Clone)]
pub struct Circle {
    center: Vec3d,
    radius: f64,
}

impl PartialEq for Circle {
    fn eq(&self, other: &Self) -> bool {
        let center_diff = self.center - other.center;
        (center_diff.length() < 1e-6) && (self.radius - other.radius).abs() < 1e-6
    }
}

impl Circle {
    pub fn new(center: Vec3d, radius: f64) -> Self {
        Self { center, radius }
    }

    pub fn intersects(&self, other: &Circle) -> bool {
        let center_diff = self.center - other.center;
        center_diff.length() < (self.radius + other.radius)
    }

    pub fn get_bounding_box(&self) -> Rectangle {
        let top_left = Vec3d::new(
            self.center.x - self.radius,
            self.center.y - self.radius,
            0.0,
        );
        let bottom_right = Vec3d::new(
            self.center.x + self.radius,
            self.center.y + self.radius,
            0.0,
        );
        Rectangle::new(top_left, bottom_right)
    }

    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    pub fn get_center(&self) -> Vec3d {
        self.center
    }

    pub fn get_radius(&self) -> f64 {
        self.radius
    }
}

#[derive(Debug)]
struct CoordinateSystem {
    origin: Vec3d,
    x_axis: Vec3d,
    y_axis: Vec3d,
    z_axis: Vec3d,
}

impl CoordinateSystem {
    pub fn new(origin: Vec3d, x_axis: Vec3d, y_axis: Vec3d, z_axis: Vec3d) -> Self {
        let normalized_x_axis = x_axis.normalize();
        let normalized_y_axis = y_axis.normalize();
        let normalized_z_axis = z_axis.normalize();
        // Assert the axes are orthogonal
        let xy_dot_product = normalized_x_axis.dot(&normalized_y_axis);
        let xz_dot_product = normalized_x_axis.dot(&normalized_z_axis);
        let yz_dot_product = normalized_y_axis.dot(&normalized_z_axis);
        assert!(
            xy_dot_product.abs() < 1e-6,
            "X and Y axes are not orthogonal: dot product = {}, x_axis = {:?}, y_axis = {:?}",
            xy_dot_product,
            normalized_x_axis,
            normalized_y_axis
        );
        assert!(
            xz_dot_product.abs() < 1e-6,
            "X and Z axes are not orthogonal: dot product = {}, x_axis = {:?}, z_axis = {:?}",
            xz_dot_product,
            normalized_x_axis,
            normalized_z_axis
        );
        assert!(
            yz_dot_product.abs() < 1e-6,
            "Y and Z axes are not orthogonal: dot product = {}, y_axis = {:?}, z_axis = {:?}",
            yz_dot_product,
            normalized_y_axis,
            normalized_z_axis
        );
        Self {
            origin,
            x_axis: normalized_x_axis,
            y_axis: normalized_y_axis,
            z_axis: normalized_z_axis,
        }
    }

    pub fn from_x_and_z_axes(origin: Vec3d, x_axis: Vec3d, z_axis: Vec3d) -> Self {
        let normalized_x_axis = x_axis.normalize();
        let normalized_z_axis = z_axis.normalize();
        let normalized_y_axis = cross(&normalized_z_axis, &normalized_x_axis).normalize();
        // Assert the axes are orthogonal
        let xy_dot_product = normalized_x_axis.dot(&normalized_y_axis);
        let xz_dot_product = normalized_x_axis.dot(&normalized_z_axis);
        let yz_dot_product = normalized_y_axis.dot(&normalized_z_axis);
        assert!(
            xy_dot_product.abs() < 1e-6,
            "X and Y axes are not orthogonal: dot product = {}, x_axis = {:?}, y_axis = {:?}",
            xy_dot_product,
            normalized_x_axis,
            normalized_y_axis
        );
        assert!(
            xz_dot_product.abs() < 1e-6,
            "X and Z axes are not orthogonal: dot product = {}, x_axis = {:?}, z_axis = {:?}",
            xz_dot_product,
            normalized_x_axis,
            normalized_z_axis
        );
        assert!(
            yz_dot_product.abs() < 1e-6,
            "Y and Z axes are not orthogonal: dot product = {}, y_axis = {:?}, z_axis = {:?}",
            yz_dot_product,
            normalized_y_axis,
            normalized_z_axis
        );
        Self {
            origin,
            x_axis: normalized_x_axis,
            y_axis: normalized_y_axis,
            z_axis: normalized_z_axis,
        }
    }

    pub fn rotate_z_axis_to(&mut self, target_z_axis: Vec3d) {
        let (axis, angle) = self.get_axis_and_angle(self.z_axis, target_z_axis);
        self.rotate_around_axis(axis, angle);
    }

    pub fn get_axis_and_angle(&self, start_axis: Vec3d, target_axis: Vec3d) -> (Vec3d, f64) {
        let start = start_axis.normalize();
        let target = target_axis.normalize();

        let mut axis = start.cross(&target);
        let sin_angle = axis.norm();
        let cos_angle = start.dot(&target).clamp(-1.0, 1.0);
        let angle;

        if sin_angle < 1e-10 {
            if cos_angle > 0.0 {
                return (Vec3d::new(1.0, 0.0, 0.0), 0.0);
            }
            let mut helper = Vec3d::new(1.0, 0.0, 0.0);
            if start.dot(&helper).abs() < 1e-6 {
                helper = Vec3d::new(0.0, 1.0, 0.0);
            }
            axis = start.cross(&helper).normalize();
            angle = PI;
        } else {
            axis /= sin_angle;
            angle = sin_angle.atan2(cos_angle);
        }
        (axis, angle)
    }

    pub fn rotate(&mut self, angle: RegionedAngle) {
        self.rotate_around_z_axis(angle);
    }

    pub fn rotate_around_z_axis(&mut self, angle: RegionedAngle) {
        let radians = angle.radians();
        let cosine = radians.cos();
        let sine = radians.sin();
        let vec = Vec3d::new(1.0, 0.0, 0.0);
        let rotation_matrix_around_z = Mat3d::new(
            cosine, -sine, 0.0,
            sine, cosine, 0.0,
            0.0, 0.0, 1.0,
        );
        let rotated_vec = rotation_matrix_around_z * vec;
        let global_coordinate_system = global_coordinate_system();
        let coordinated_rotated_point = CoordinatedPoint::new(
            WrappedCoordinateSystem::new(
                self.origin,
                self.x_axis,
                self.y_axis,
                self.z_axis,
            ),
            rotated_vec,
        );
        let converted_rotated_point = coordinated_rotated_point.convert_to(global_coordinate_system);
        let new_x_axis = (converted_rotated_point.local_coordinates - self.origin).normalize();
        let new_z_axis = self.z_axis;
        let new_y_axis = new_z_axis.cross(&new_x_axis).normalize();

        self.x_axis = new_x_axis;
        self.y_axis = new_y_axis;
        self.z_axis = new_z_axis;
    }

    pub fn rotate_around_y_axis(&mut self, angle: RegionedAngle) {
        let radians = angle.radians();
        let cosine = radians.cos();
        let sine = radians.sin();
        let vec = Vec3d::new(1.0, 0.0, 0.0);
        let rotation_matrix_around_y = Mat3d::new(
            cosine, 0.0, sine,
            0.0, 1.0, 0.0,
            -sine, 0.0, cosine,
        );
        let rotated_vec = rotation_matrix_around_y * vec;
        let global_coordinate_system = global_coordinate_system();
        let coordinated_rotated_point = CoordinatedPoint::new(
            WrappedCoordinateSystem::new(
                self.origin,
                self.x_axis,
                self.y_axis,
                self.z_axis,
            ),
            rotated_vec,
        );
        let converted_rotated_point = coordinated_rotated_point.convert_to(global_coordinate_system);
        let new_x_axis = (converted_rotated_point.local_coordinates - self.origin).normalize();
        let new_y_axis = self.y_axis;
        let new_z_axis = new_x_axis.cross(&new_y_axis).normalize();

        self.x_axis = new_x_axis;
        self.y_axis = new_y_axis;
        self.z_axis = new_z_axis;        
    }

    pub fn rotate_around_x_axis(&mut self, angle: RegionedAngle) {
        let radians = angle.radians();
        let cosine = radians.cos();
        let sine = radians.sin();
        let vec = Vec3d::new(0.0, 1.0, 0.0);
        let rotation_matrix_around_x = Mat3d::new(
            1.0, 0.0, 0.0,
            0.0, cosine, -sine,
            0.0, sine, cosine,
        );
        let rotated_vec = rotation_matrix_around_x * vec;
        let global_coordinate_system = global_coordinate_system();
        let coordinated_rotated_point = CoordinatedPoint::new(
            WrappedCoordinateSystem::new(
                self.origin,
                self.x_axis,
                self.y_axis,
                self.z_axis,
            ),
            rotated_vec,
        );
        let converted_rotated_point = coordinated_rotated_point.convert_to(global_coordinate_system);
        let new_y_axis = (converted_rotated_point.local_coordinates - self.origin).normalize();
        let new_x_axis = self.x_axis;
        let new_z_axis = new_x_axis.cross(&new_y_axis).normalize();

        self.x_axis = new_x_axis;
        self.y_axis = new_y_axis;
        self.z_axis = new_z_axis;
    }

    fn rotate_around_axis(&mut self, axis: Vec3d, angle: f64) {
        let norm = axis.norm();
        if norm == 0.0 {
            panic!("Axis vector cannot be zero");
        }
        let normalized_axis = axis.normalize();
        let rotation_matrix = self.get_rotation_matrix(normalized_axis, angle);
        self.apply_rotation_matrix(rotation_matrix);
    }

    pub fn get_rotation_matrix(&self, axis: Vec3d, angle: f64) -> Mat3d<f64> {
        let (x, y, z) = (axis.x, axis.y, axis.z);

        let c = angle.cos();
        let s = angle.sin();
        let t = 1.0 - c;

        Mat3d::new(
            t*x*x + c,     t*x*y - s*z, t*x*z + s*y,
            t*x*y + s*z, t*y*y + c,     t*y*z - s*x,
            t*x*z - s*y, t*y*z + s*x, t*z*z + c,
        )
    }

    pub fn apply_rotation_matrix(&mut self, rotation_matrix: Mat3d<f64>) {
        self.x_axis = rotation_matrix * self.x_axis;
        self.y_axis = rotation_matrix * self.y_axis;
        self.z_axis = rotation_matrix * self.z_axis;
    }

    pub fn to_local(&self, point: CoordinatedPoint) -> CoordinatedPoint {
        let global_point = point.wrapped_coordinate_system.to_global(point.clone());
        let local_coordinates = self.to_local_coordinates(global_point);
        CoordinatedPoint::new(
            WrappedCoordinateSystem::new(self.origin, self.x_axis, self.y_axis, self.z_axis),
            local_coordinates,
        )
    }

    pub fn convert_from_global(&self, point: Vec3d) -> CoordinatedPoint {
        let local_coordinates = self.to_local_coordinates(point);
        CoordinatedPoint::new(
            WrappedCoordinateSystem::new(self.origin, self.x_axis, self.y_axis, self.z_axis),
            local_coordinates,
        )
    }

    pub fn to_global(&self, point: CoordinatedPoint) -> Vec3d {
        let local = point.local_coordinates;
        self.origin + self.x_axis * local.x + self.y_axis * local.y + self.z_axis * local.z
    }

    fn to_local_coordinates(&self, global: Vec3d) -> Vec3d {
        let relative = global - self.origin;
        let x = dot(&relative, &self.x_axis) / dot(&self.x_axis, &self.x_axis);
        let y = dot(&relative, &self.y_axis) / dot(&self.y_axis, &self.y_axis);
        let z = dot(&relative, &self.z_axis) / dot(&self.z_axis, &self.z_axis);
        Vec3d::new(x, y, z)
    }
}

#[derive(Clone, Debug)]
pub struct WrappedCoordinateSystem {
    coordinate_system: Arc<Mutex<CoordinateSystem>>,
}

impl WrappedCoordinateSystem {
    pub fn new(origin: Vec3d, x_axis: Vec3d, y_axis: Vec3d, z_axis: Vec3d) -> Self {
        let coordinate_system = CoordinateSystem::new(origin, x_axis, y_axis, z_axis);
        Self {
            coordinate_system: Arc::new(Mutex::new(coordinate_system)),
        }
    }

    pub fn get_axis_and_angle(&self, start_axis: Vec3d, target_axis: Vec3d) -> (Vec3d, f64) {
        let cs = self.coordinate_system.lock().unwrap();
        cs.get_axis_and_angle(start_axis, target_axis)
    }

    pub fn get_rotation_matrix(&self, axis: Vec3d, angle: f64) -> Mat3d<f64> {
        let cs = self.coordinate_system.lock().unwrap();
        cs.get_rotation_matrix(axis, angle)
    }

    pub fn apply_rotation_matrix(&self, rotation_matrix: Mat3d<f64>) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.apply_rotation_matrix(rotation_matrix);
    }

    pub fn rotate_z_axis_to(&self, target_z_axis: Vec3d) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_z_axis_to(target_z_axis);
    }

    pub fn rotate(&self, angle: RegionedAngle) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate(angle);
    }

    pub fn rotate_around_z_axis(&self, angle: RegionedAngle) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_around_z_axis(angle);
    }

    pub fn rotate_around_x_axis(&self, angle: RegionedAngle) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_around_x_axis(angle);
    }

    pub fn rotate_around_y_axis(&self, angle: RegionedAngle) {
        let mut cs = self.coordinate_system.lock().unwrap();
        cs.rotate_around_y_axis(angle);
    }

    pub fn to_local(&self, point: CoordinatedPoint) -> CoordinatedPoint {
        let cs = self.coordinate_system.lock().unwrap();
        cs.to_local(point)
    }

    pub fn from_global(&self, point: Vec3d) -> CoordinatedPoint {
        let cs = self.coordinate_system.lock().unwrap();
        cs.convert_from_global(point)
    }

    pub fn from_x_and_z_axes(origin: Vec3d, x_axis: Vec3d, z_axis: Vec3d) -> Self {
        let coordinate_system = CoordinateSystem::from_x_and_z_axes(origin, x_axis, z_axis);
        Self {
            coordinate_system: Arc::new(Mutex::new(coordinate_system)),
        }
    }

    pub fn to_global(&self, point: CoordinatedPoint) -> Vec3d {
        let cs = self.coordinate_system.lock().unwrap();
        cs.to_global(point)
    }

    pub fn get_angle_between(&self, other: &WrappedCoordinateSystem) -> RegionedAngle {
        if Arc::ptr_eq(&self.coordinate_system, &other.coordinate_system) {
            return RegionedAngle::new(0.0, -180.0, 180.0);
        }

        let cs1 = self.coordinate_system.lock().unwrap();
        let cs2 = other.coordinate_system.lock().unwrap();
        let self_x_axis = cs1.x_axis;
        let other_x_axis = cs2.x_axis;
        let dot = dot(&self_x_axis, &other_x_axis);
        let cross = cross(&self_x_axis, &other_x_axis);

        RegionedAngle::new(cross.z.atan2(dot).to_degrees(), -180.0, 180.0)
    }

    pub fn duplicate(&self) -> Self {
        let cs = self.coordinate_system.lock().unwrap();
        WrappedCoordinateSystem::new(cs.origin, cs.x_axis, cs.y_axis, cs.z_axis)
    }

    pub fn align_x_axis_with(&self, other: &WrappedCoordinateSystem) {
        let angle_between = self.get_angle_between(other);
        let angle_to_rotate = RegionedAngle::new(
            -angle_between.angle_degrees,
            angle_between.min_degrees,
            angle_between.max_degrees,
        );
        self.rotate(angle_to_rotate);
    }

    pub fn get_origin(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.origin
    }

    pub fn get_x_axis(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.x_axis
    }

    pub fn get_y_axis(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.y_axis
    }

    pub fn get_z_axis(&self) -> Vector {
        let cs = self.coordinate_system.lock().unwrap();
        cs.z_axis
    }

    pub fn to_global_vector(&self, vector: Vector) -> Vector {
        let point_begin = CoordinatedPoint::new(self.duplicate(), Vec3d::new(0.0, 0.0, 0.0));
        let point_end = CoordinatedPoint::new(self.duplicate(), vector);
        let converted_point_begin = self.to_global(point_begin);
        let converted_point_end = self.to_global(point_end);
        Vec3d::new(
            converted_point_end.x - converted_point_begin.x,
            converted_point_end.y - converted_point_begin.y,
            converted_point_end.z - converted_point_begin.z,
        )
    }

    pub fn from_global_vector(&self, vector: Vector) -> CoordinatedVector {
        let global_coordinate_system = global_coordinate_system();
        let point_end = CoordinatedPoint::new(global_coordinate_system.clone(), vector);
        let point_begin = CoordinatedPoint::new(global_coordinate_system, Vec3d::new(0.0, 0.0, 0.0));
        let converted_point_begin = self.from_global(point_begin.local_coordinates);
        let converted_point_end = self.from_global(point_end.local_coordinates);
        CoordinatedVector::new(
            self.duplicate(),
            Vec3d::new(
                converted_point_end.get_x() - converted_point_begin.get_x(),
                converted_point_end.get_y() - converted_point_begin.get_y(),
                converted_point_end.get_z() - converted_point_begin.get_z(),
            ),
        )
    }
}

pub fn global_coordinate_system() -> WrappedCoordinateSystem {
    WrappedCoordinateSystem::new(
        Vec3d::new(0.0, 0.0, 0.0),
        Vec3d::new(1.0, 0.0, 0.0),
        Vec3d::new(0.0, 1.0, 0.0),
        Vec3d::new(0.0, 0.0, 1.0),
    )
}

pub fn point(x: f64, y: f64, z: f64) -> CoordinatedPoint {
    CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(x, y, z))
}

pub fn point_from_tuple(values: (f64, f64, f64)) -> CoordinatedPoint {
    point(values.0, values.1, values.2)
}

pub fn point_from_vector(vector: Vector) -> CoordinatedPoint {
    CoordinatedPoint::new(global_coordinate_system(), vector)
}

pub fn vector(x: f64, y: f64, z: f64) -> Vector {
    Vec3d::new(x, y, z)
}

pub fn vector_from_tuple(values: (f64, f64, f64)) -> Vector {
    vector(values.0, values.1, values.2)
}

#[derive(Clone, Debug)]
pub struct CoordinatedPoint {
    wrapped_coordinate_system: WrappedCoordinateSystem,
    local_coordinates: Vec3d,
}

impl PartialEq for CoordinatedPoint {
    fn eq(&self, other: &Self) -> bool {
        let global_self = self.wrapped_coordinate_system.to_global(self.clone());
        let global_other = other.wrapped_coordinate_system.to_global(other.clone());
        let diff = global_self - global_other;
        diff.length() < 1e-6
    }
}

impl CoordinatedPoint {
    pub fn new(
        wrapped_coordinate_system: WrappedCoordinateSystem,
        local_coordinates: Vec3d,
    ) -> Self {
        Self {
            wrapped_coordinate_system,
            local_coordinates,
        }
    }

    pub fn set_y(&mut self, y: f64) {
        self.local_coordinates.y = y;
    }

    pub fn set_x(&mut self, x: f64) {
        self.local_coordinates.x = x;
    }

    pub fn set_z(&mut self, z: f64) {
        self.local_coordinates.z = z;
    }

    pub fn to_global_point(&self) -> CoordinatedPoint {
        self.convert_to(global_coordinate_system())
    }

    pub fn get_rotated_point_around_z_axis(
        coordinate_system: WrappedCoordinateSystem,
        radius: f64,
        angle: RegionedAngle,
    ) -> CoordinatedPoint {
        let cos_angle = angle.radians().cos();
        let sin_angle = angle.radians().sin();
        let rotated_x = radius * cos_angle - radius * sin_angle;
        let rotated_y = radius * sin_angle + radius * cos_angle;
        let new_local = Vec3d::new(rotated_x, rotated_y, 0.0);
        CoordinatedPoint::new(coordinate_system, new_local)
    }

    pub fn to_global_vector(&self) -> Vector {
        self.to_global_point().local_coordinates
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> CoordinatedPoint {
        let global_point = self.wrapped_coordinate_system.to_global(self.clone());
        wrapped_coordinate_system.from_global(global_point)
    }

    pub fn plus(&self, other: Vec3d) -> CoordinatedPoint {
        let new_local = self.local_coordinates + other;
        CoordinatedPoint::new(self.wrapped_coordinate_system.clone(), new_local)
    }

    pub fn minus_point(&self, other: &CoordinatedPoint) -> Vector {
        self.to_global_vector() - other.to_global_vector()
    }

    pub fn rotate(&self, around: CoordinatedPoint, angle: RegionedAngle) -> CoordinatedPoint {
        let around_local = around.convert_to(self.wrapped_coordinate_system.clone());
        let translated_x = self.local_coordinates.x - around_local.local_coordinates.x;
        let translated_y = self.local_coordinates.y - around_local.local_coordinates.y;
        let cos_angle = angle.radians().cos();
        let sin_angle = angle.radians().sin();
        let rotated_x = translated_x * cos_angle - translated_y * sin_angle;
        let rotated_y = translated_x * sin_angle + translated_y * cos_angle;
        let new_local = Vec3d::new(
            rotated_x + around_local.local_coordinates.x,
            rotated_y + around_local.local_coordinates.y,
            0.0,
        );
        CoordinatedPoint::new(self.wrapped_coordinate_system.clone(), new_local)
    }

    pub fn distance_to(&self, other: CoordinatedPoint) -> f64 {
        let global_self = self.wrapped_coordinate_system.to_global(self.clone());
        let global_other = other.wrapped_coordinate_system.to_global(other.clone());
        (global_self - global_other).length()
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

    pub fn get_local_point(&self) -> Vec3d {
        self.local_coordinates
    }

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem {
        self.wrapped_coordinate_system.clone()
    }
}

#[derive(Clone)]
pub struct CoordinatedVector {
    wrapped_coordinate_system: WrappedCoordinateSystem,
    local_coordinates: Vec3d,
}

impl CoordinatedVector {
    pub fn new(
        wrapped_coordinate_system: WrappedCoordinateSystem,
        local_coordinates: Vec3d,
    ) -> Self {
        Self {
            wrapped_coordinate_system,
            local_coordinates,
        }
    }

    pub fn from_points(start: CoordinatedPoint, end: CoordinatedPoint) -> Self {
        let global_start = start.wrapped_coordinate_system.to_global(start.clone());
        let global_end = end.wrapped_coordinate_system.to_global(end.clone());
        let global_vector = global_end - global_start;
        start
            .wrapped_coordinate_system
            .from_global_vector(global_vector)
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> CoordinatedVector {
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

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem {
        self.wrapped_coordinate_system.clone()
    }

    pub fn plus_vector(&self, other: CoordinatedVector) -> CoordinatedVector {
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

#[derive(Clone, Debug)]
pub struct CoordinatedLine {
    start: CoordinatedPoint,
    end: CoordinatedPoint,
}

impl CoordinatedLine {
    pub fn new(start: CoordinatedPoint, end: CoordinatedPoint) -> Self {
        Self { start, end }
    }

    pub fn length(&self) -> f64 {
        self.start.distance_to(self.end.clone())
    }

    pub fn direction(&self) -> Vec3d {
        self.end.to_global_point().get_local_point()
            - self.start.to_global_point().get_local_point()
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> CoordinatedLine {
        CoordinatedLine {
            start: self.start.convert_to(wrapped_coordinate_system.clone()),
            end: self.end.convert_to(wrapped_coordinate_system),
        }
    }

    pub fn is_line(&self) -> bool {
        !((self.start.get_x() - self.end.get_x()).abs() < f64::EPSILON
            && (self.start.get_y() - self.end.get_y()).abs() < f64::EPSILON
            && (self.start.get_z() - self.end.get_z()).abs() < f64::EPSILON)
    }

    pub fn to_global_line(&self) -> Line {
        let global_start = self
            .start
            .wrapped_coordinate_system
            .to_global(self.start.clone());
        let global_end = self
            .end
            .wrapped_coordinate_system
            .to_global(self.end.clone());
        Line::new(global_start, global_end)
    }

    pub fn get_intersection_point(&self, other: CoordinatedLine) -> Option<CoordinatedPoint> {
        let global_line1 = self.to_global_line();
        let global_line2 = other.to_global_line();
        if global_line1.intersects(&global_line2) {
            // For simplicity, we will return the midpoint of the intersection as the intersection point
            let global_intersection_point = global_line1.get_intersection_point(&global_line2);
            let target_coordinate_system = self.start.wrapped_coordinate_system.clone();
            let intersection_point =
                target_coordinate_system.from_global(global_intersection_point);
            Some(intersection_point)
        } else {
            None
        }
    }

    pub fn intersects(&self, other: CoordinatedLine) -> bool {
        let global_line1 = self.to_global_line();
        let global_line2 = other.to_global_line();
        global_line1.intersects(&global_line2)
    }

    pub fn get_start(&self) -> CoordinatedPoint {
        self.start.clone()
    }

    pub fn get_end(&self) -> CoordinatedPoint {
        self.end.clone()
    }
}

#[derive(Clone)]
pub struct CoordinatedRectangle {
    lines: Vec<CoordinatedLine>,
}

impl CoordinatedRectangle {
    pub fn new(top_left: CoordinatedPoint, bottom_right: CoordinatedPoint) -> Self {
        let top_right = CoordinatedPoint::new(
            top_left.wrapped_coordinate_system.clone(),
            Vec3d::new(
                bottom_right.local_coordinates.x,
                top_left.local_coordinates.y,
                0.0,
            ),
        );
        let bottom_left = CoordinatedPoint::new(
            top_left.wrapped_coordinate_system.clone(),
            Vec3d::new(
                top_left.local_coordinates.x,
                bottom_right.local_coordinates.y,
                0.0,
            ),
        );
        let lines = vec![
            CoordinatedLine::new(top_left.clone(), top_right.clone()),
            CoordinatedLine::new(top_right.clone(), bottom_right.clone()),
            CoordinatedLine::new(bottom_right.clone(), bottom_left.clone()),
            CoordinatedLine::new(bottom_left.clone(), top_left.clone()),
        ];
        Self { lines }
    }

    pub fn new_from_rectangle(
        rectangle: Rectangle,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> Self {
        let lines = rectangle
            .lines
            .iter()
            .map(|line| {
                let start = wrapped_coordinate_system.from_global(line.start);
                let end = wrapped_coordinate_system.from_global(line.end);
                CoordinatedLine::new(start, end)
            })
            .collect();
        Self { lines }
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> CoordinatedRectangle {
        CoordinatedRectangle {
            lines: self
                .lines
                .iter()
                .map(|line| line.convert_to(wrapped_coordinate_system.clone()))
                .collect(),
        }
    }

    pub fn to_global_rectangle(&self) -> Rectangle {
        let global_lines: Vec<Line> = self
            .lines
            .iter()
            .map(|line| line.to_global_line())
            .collect();
        Rectangle::new_from_lines(global_lines)
    }

    pub fn overlaps(&self, other: &CoordinatedRectangle) -> bool {
        let global_rectangle1 = self.to_global_rectangle();
        let global_rectangle2 = other.to_global_rectangle();
        global_rectangle1.overlaps(&global_rectangle2)
    }

    pub fn intersects(&self, other: &CoordinatedRectangle) -> bool {
        let global_rectangle1 = self.to_global_rectangle();
        let global_rectangle2 = other.to_global_rectangle();
        global_rectangle1.intersects(&global_rectangle2)
    }

    pub fn get_intersection_line(&self, line: CoordinatedLine) -> Option<CoordinatedLine> {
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
            Some(CoordinatedLine::new(
                intersection_points[0].clone(),
                intersection_points[1].clone(),
            ))
        } else if intersection_points.len() == 1 {
            // return the one line of [input_line.begin, intersection_point] or [input_line.end, intersection_point] depending on which one is inside the coordinated rectangle
            let input_line_begin = line.start.clone();
            let input_line_end = line.end.clone();
            let intersection_point = intersection_points[0].clone();
            if self.contains_point(input_line_begin.clone()) {
                Some(CoordinatedLine::new(input_line_begin, intersection_point))
            } else if self.contains_point(input_line_end.clone()) {
                Some(CoordinatedLine::new(input_line_end, intersection_point))
            } else {
                None
            }
        } else {
            None
        }
    }

    fn contains_point(&self, point: CoordinatedPoint) -> bool {
        let global_rectangle = self.to_global_rectangle();
        let global_point = point.wrapped_coordinate_system.clone().to_global(point);
        global_rectangle.contains_point(global_point)
    }
}

#[derive(Clone)]
pub struct CoordinatedCircle {
    center: CoordinatedPoint,
    radius: f64,
}

impl CoordinatedCircle {
    pub fn new(center: CoordinatedPoint, radius: f64) -> Self {
        Self { center, radius }
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> CoordinatedCircle {
        CoordinatedCircle {
            center: self.center.convert_to(wrapped_coordinate_system.clone()),
            radius: self.radius,
        }
    }

    pub fn to_global_circle(&self) -> Circle {
        let global_center = self
            .center
            .wrapped_coordinate_system
            .to_global(self.center.clone());
        Circle::new(global_center, self.radius)
    }

    pub fn intersects(&self, other: &CoordinatedCircle) -> bool {
        let global_circle1 = self.to_global_circle();
        let global_circle2 = other.to_global_circle();
        global_circle1.intersects(&global_circle2)
    }

    pub fn get_center(&self) -> CoordinatedPoint {
        self.center.clone()
    }

    pub fn get_radius(&self) -> f64 {
        self.radius
    }

    pub fn get_bounding_box(&self) -> CoordinatedRectangle {
        let top_left = CoordinatedPoint::new(
            self.center.wrapped_coordinate_system.clone(),
            Vec3d::new(
                self.center.local_coordinates.x - self.radius,
                self.center.local_coordinates.y - self.radius,
                0.0,
            ),
        );
        let bottom_right = CoordinatedPoint::new(
            self.center.wrapped_coordinate_system.clone(),
            Vec3d::new(
                self.center.local_coordinates.x + self.radius,
                self.center.local_coordinates.y + self.radius,
                0.0,
            ),
        );
        CoordinatedRectangle::new(top_left, bottom_right)
    }

    pub fn get_area(&self) -> f64 {
        std::f64::consts::PI * self.radius * self.radius
    }

    pub fn contains_point(&self, point: CoordinatedPoint) -> bool {
        let global_center = self
            .center
            .wrapped_coordinate_system
            .to_global(self.center.clone());
        let global_point = point.wrapped_coordinate_system.to_global(point.clone());
        (global_center - global_point).length() <= self.radius
    }

    pub fn get_intersection_line(&self, line: CoordinatedLine) -> Option<CoordinatedLine> {
        let global_circle = self.to_global_circle();
        let global_line = line.to_global_line();
        let intersection_points = get_circle_line_intersection_points(&global_circle, &global_line);
        if intersection_points.len() == 2 {
            let target_coordinate_system = line.start.wrapped_coordinate_system.clone();
            Some(CoordinatedLine::new(
                target_coordinate_system.from_global(intersection_points[0]),
                target_coordinate_system.from_global(intersection_points[1]),
            ))
        } else {
            None
        }
    }
}

fn get_circle_line_intersection_points(circle: &Circle, line: &Line) -> Vec<Vec3d> {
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

#[derive(Clone)]
pub struct CoordinatedRegionedAngle {
    wrapped_coordinate_system: WrappedCoordinateSystem,
    regioned_angle: RegionedAngle,
}

impl CoordinatedRegionedAngle {
    pub fn new(
        wrapped_coordinate_system: WrappedCoordinateSystem,
        regioned_angle: RegionedAngle,
    ) -> Self {
        Self {
            wrapped_coordinate_system,
            regioned_angle,
        }
    }

    pub fn new_from_lines(
        line1: CoordinatedLine,
        line2: CoordinatedLine,
        min_degrees: f64,
        max_degrees: f64,
        fallback_z_axis: Vector,
    ) -> Self {
        println!(
            "Creating CoordinatedRegionedAngle from lines: {:?} and {:?}",
            line1, line2
        );
        let global_line1 = line1.to_global_line();
        let global_line2 = line2.to_global_line();
        println!("Global lines: {:?} and {:?}", global_line1, global_line2);
        let angle_radians = global_line1.angle_between(&global_line2).radians();
        let angle_degrees = angle_radians.to_degrees();
        let regioned_angle = RegionedAngle::new(angle_degrees, min_degrees, max_degrees);
        let global_line_1_direction = global_line1.direction().normalize();
        let global_line_2_direction = global_line2.direction().normalize();
        println!(
            "Global line directions: {:?} and {:?}",
            global_line_1_direction, global_line_2_direction
        );
        if (global_line_1_direction + global_line_2_direction).magnitude() < 1e-6
            || (global_line_1_direction - global_line_2_direction).magnitude() < 1e-6
        {
            let new_z_axis = fallback_z_axis;
            let new_x_axis = global_line_1_direction;
            let new_y_axis = new_z_axis.cross(&new_x_axis).normalize();
            println!(
                "New fallback coordinate system axes: x = {:?}, y = {:?}, z = {:?}",
                new_x_axis, new_y_axis, new_z_axis
            );
            let new_coordinate_system = WrappedCoordinateSystem::new(
                global_line1.start,
                new_x_axis,
                new_y_axis,
                new_z_axis,
            );
            return CoordinatedRegionedAngle::new(new_coordinate_system, regioned_angle);
        }
        let new_z_axis = global_line_1_direction
            .cross(&global_line_2_direction)
            .normalize();
        let new_x_axis = global_line_1_direction;
        let new_y_axis = new_z_axis.cross(&new_x_axis).normalize();
        println!(
            "New coordinate system axes: x = {:?}, y = {:?}, z = {:?}",
            new_x_axis, new_y_axis, new_z_axis
        );
        let new_coordinate_system =
            WrappedCoordinateSystem::new(global_line1.start, new_x_axis, new_y_axis, new_z_axis);
        CoordinatedRegionedAngle::new(new_coordinate_system, regioned_angle)
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> CoordinatedRegionedAngle {
        let angle_between_coordinate_systems = self
            .wrapped_coordinate_system
            .get_angle_between(&wrapped_coordinate_system);
        let new_regioned_angle = self.regioned_angle.add_angle(RegionedAngle::new(
            -angle_between_coordinate_systems.angle_degrees,
            self.regioned_angle.min_degrees,
            self.regioned_angle.max_degrees,
        ));
        CoordinatedRegionedAngle::new(wrapped_coordinate_system, new_regioned_angle)
    }

    pub fn get_regioned_angle(&self) -> RegionedAngle {
        self.regioned_angle.clone()
    }

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem {
        self.wrapped_coordinate_system.clone()
    }

    pub fn get_angle_degrees(&self) -> f64 {
        self.regioned_angle.angle_degrees
    }

    pub fn get_min_degrees(&self) -> f64 {
        self.regioned_angle.min_degrees
    }

    pub fn get_max_degrees(&self) -> f64 {
        self.regioned_angle.max_degrees
    }
}

#[derive(Clone)]
pub struct PolarCoordinates {
    radius: f64,
    angle: CoordinatedRegionedAngle,
}

impl PolarCoordinates {
    pub fn new(radius: f64, angle: CoordinatedRegionedAngle) -> Self {
        Self { radius, angle }
    }

    pub fn convert_to(
        &self,
        wrapped_coordinate_system: WrappedCoordinateSystem,
    ) -> PolarCoordinates {
        let new_angle = self.angle.convert_to(wrapped_coordinate_system);
        PolarCoordinates::new(self.radius, new_angle)
    }

    pub fn to_cartesian(&self) -> CoordinatedPoint {
        let angle_radians = self.angle.get_regioned_angle().radians();
        let x = self.radius * angle_radians.cos();
        let y = self.radius * angle_radians.sin();
        CoordinatedPoint::new(self.angle.get_coordinate_system(), Vec3d::new(x, y, 0.0))
    }

    pub fn get_radius(&self) -> f64 {
        self.radius
    }

    pub fn get_angle(&self) -> CoordinatedRegionedAngle {
        self.angle.clone()
    }

    pub fn get_coordinate_system(&self) -> WrappedCoordinateSystem {
        self.angle.get_coordinate_system()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f64 = 1e-8;

    fn assert_float_eq(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= EPSILON,
            "expected {expected}, got {actual}"
        );
    }

    fn assert_vec_eq(actual: Vec3d, expected: Vec3d) {
        assert_float_eq(actual.x, expected.x);
        assert_float_eq(actual.y, expected.y);
        assert_float_eq(actual.z, expected.z);
    }

    fn global_coordinate_system() -> WrappedCoordinateSystem {
        WrappedCoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        )
    }

    fn translated_coordinate_system() -> WrappedCoordinateSystem {
        WrappedCoordinateSystem::new(
            Vec3d::new(10.0, -5.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        )
    }

    fn rotated_coordinate_system() -> WrappedCoordinateSystem {
        WrappedCoordinateSystem::new(
            Vec3d::new(1.0, 2.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        )
    }

    fn assert_global_point_eq(point: CoordinatedPoint, expected: Vec3d) {
        let global_point = point.convert_to(global_coordinate_system());
        assert_vec_eq(global_point.get_local_point(), expected);
    }

    #[test]
    fn line_methods_cover_equality_intersections_and_angles() {
        let line = Line::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.0, 0.0));
        let almost_equal = Line::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.0000005, 0.0));
        let different = Line::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 2.01, 0.0));
        let crossing = Line::new(Vec3d::new(0.0, 2.0, 0.0), Vec3d::new(2.0, 0.0, 0.0));
        let parallel = Line::new(Vec3d::new(0.0, 1.0, 0.0), Vec3d::new(2.0, 1.0, 0.0));
        let horizontal = Line::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 0.0, 0.0));
        let vertical = Line::new(Vec3d::new(1.0, -1.0, 0.0), Vec3d::new(1.0, 1.0, 0.0));
        let disjoint = Line::new(Vec3d::new(3.0, 0.0, 0.0), Vec3d::new(4.0, 0.0, 0.0));
        let zero_length = Line::new(Vec3d::new(1.0, 1.0, 0.0), Vec3d::new(1.0, 1.0, 0.0));

        assert_vec_eq(line.start, Vec3d::new(0.0, 0.0, 0.0));
        assert_vec_eq(line.end, Vec3d::new(2.0, 2.0, 0.0));
        assert!(line == almost_equal);
        assert!(line != different);
        assert!(line.intersects(&crossing));
        assert!(horizontal.intersects(&vertical));
        assert!(!horizontal.intersects(&parallel));
        assert!(!horizontal.intersects(&disjoint));
        assert_vec_eq(
            line.get_intersection_point(&crossing),
            Vec3d::new(1.0, 1.0, 0.0),
        );
        assert_vec_eq(
            horizontal.get_intersection_point(&parallel),
            Vec3d::new(1.0, 0.0, 0.0),
        );
        assert_float_eq(horizontal.angle_between(&vertical).angle_degrees, 90.0);
        assert_float_eq(zero_length.angle_between(&horizontal).angle_degrees, 0.0);
    }

    #[test]
    fn regioned_angle_methods_cover_adjustment_and_construction() {
        let adjusted_positive = RegionedAngle::new(450.0, -180.0, 180.0);
        let adjusted_negative = RegionedAngle::new(-270.0, -180.0, 180.0);
        let from_points = RegionedAngle::new_from_points(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 2.0, 0.0),
            Vec3d::new(2.0, 0.0, 0.0),
            -180.0,
            180.0,
        );
        let from_lines = RegionedAngle::new_from_lines(
            Line::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(2.0, 0.0, 0.0)),
            Line::new(Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(0.0, 2.0, 0.0)),
            -180.0,
            180.0,
        );
        let pi_angle = RegionedAngle::new(180.0, -180.0, 180.0);
        let sum = RegionedAngle::new(150.0, -180.0, 180.0)
            .add_angle(RegionedAngle::new(60.0, -180.0, 180.0));

        assert_float_eq(adjusted_positive.angle_degrees, 90.0);
        assert_float_eq(adjusted_negative.angle_degrees, 90.0);
        assert_float_eq(from_points.angle_degrees, 90.0);
        assert_float_eq(from_lines.angle_degrees, 90.0);
        assert_float_eq(pi_angle.radians(), 3.141592653589793);
        assert_float_eq(pi_angle.get_min_degrees(), -180.0);
        assert_float_eq(pi_angle.get_max_degrees(), 180.0);
        assert_float_eq(sum.angle_degrees, -150.0);
    }

    #[test]
    fn rectangle_and_expansion_methods_cover_dimensions_and_intersections() {
        let rectangle = Rectangle::new(Vec3d::new(1.0, 2.0, 0.0), Vec3d::new(5.0, 8.0, 0.0));
        let from_lines = Rectangle::new_from_lines(rectangle.lines.clone());
        let overlapping = Rectangle::new(Vec3d::new(4.0, 4.0, 0.0), Vec3d::new(7.0, 10.0, 0.0));
        let disjoint = Rectangle::new(Vec3d::new(6.0, 9.0, 0.0), Vec3d::new(8.0, 12.0, 0.0));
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

    #[test]
    fn circle_methods_cover_geometry_and_intersections() {
        let circle = Circle::new(Vec3d::new(2.0, -1.0, 0.0), 2.0);
        let almost_equal = Circle::new(Vec3d::new(2.0, -1.0, 0.0), 2.0000005);
        let overlapping = Circle::new(Vec3d::new(5.0, -1.0, 0.0), 2.0);
        let tangent = Circle::new(Vec3d::new(6.0, -1.0, 0.0), 2.0);
        let separate = Circle::new(Vec3d::new(7.0, -1.0, 0.0), 2.0);
        let bounding_box = circle.get_bounding_box();

        assert_vec_eq(circle.get_center(), Vec3d::new(2.0, -1.0, 0.0));
        assert_float_eq(circle.get_radius(), 2.0);
        assert!(circle == almost_equal);
        assert!(circle.intersects(&overlapping));
        assert!(!circle.intersects(&tangent));
        assert!(!circle.intersects(&separate));
        assert_vec_eq(bounding_box.get_top_left(), Vec3d::new(0.0, -3.0, 0.0));
        assert_vec_eq(bounding_box.get_bottom_right(), Vec3d::new(4.0, 1.0, 0.0));
        assert_float_eq(circle.get_area(), 12.566370614359172);
    }

    #[test]
    fn coordinate_system_methods_cover_rotation_and_coordinate_conversion() {
        let translated = CoordinateSystem::new(
            Vec3d::new(10.0, -5.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let rotated = CoordinateSystem::new(
            Vec3d::new(1.0, 2.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let local_point = translated.convert_from_global(Vec3d::new(12.0, -2.0, 0.0));
        let point_in_global =
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 0.0));
        let mut standard = CoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        assert_vec_eq(translated.origin, Vec3d::new(10.0, -5.0, 0.0));
        assert_vec_eq(translated.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(translated.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(local_point.get_local_point(), Vec3d::new(2.0, 3.0, 0.0));
        assert_vec_eq(
            translated.to_global(CoordinatedPoint::new(
                translated_coordinate_system(),
                Vec3d::new(2.0, 3.0, 0.0),
            )),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            rotated.to_local_coordinates(Vec3d::new(4.0, 5.0, 0.0)),
            Vec3d::new(3.0, -3.0, 0.0),
        );
        assert_vec_eq(
            translated.to_local(point_in_global).get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );

        standard.rotate(RegionedAngle::new(90.0, -180.0, 180.0));

        assert_vec_eq(standard.x_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(standard.y_axis, Vec3d::new(-1.0, 0.0, 0.0));
        assert_vec_eq(standard.z_axis, Vec3d::new(0.0, 0.0, 1.0));
        assert_vec_eq(
            standard.to_global(CoordinatedPoint::new(
                global_coordinate_system(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(0.0, 1.0, 0.0),
        );
    }

    #[test]
    fn coordinate_system_axis_specific_rotations_keep_expected_axes() {
        let mut around_z = CoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut around_y = CoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut around_x = CoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        around_z.rotate_around_z_axis(RegionedAngle::new(90.0, -180.0, 180.0));
        around_y.rotate_around_y_axis(RegionedAngle::new(90.0, -180.0, 180.0));
        around_x.rotate_around_x_axis(RegionedAngle::new(90.0, -180.0, 180.0));

        assert_vec_eq(around_z.x_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(around_z.y_axis, Vec3d::new(-1.0, 0.0, 0.0));
        assert_vec_eq(around_z.z_axis, Vec3d::new(0.0, 0.0, 1.0));

        assert_vec_eq(around_y.x_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(around_y.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(around_y.z_axis, Vec3d::new(1.0, 0.0, 0.0));

        assert_vec_eq(around_x.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(around_x.y_axis, Vec3d::new(0.0, 0.0, 1.0));
        assert_vec_eq(around_x.z_axis, Vec3d::new(0.0, -1.0, 0.0));
    }

    #[test]
    fn coordinate_system_rotate_z_axis_to_rotates_to_perpendicular_targets() {
        let mut target_y = CoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let mut target_x = CoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(1.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );

        target_y.rotate_z_axis_to(Vec3d::new(0.0, 2.0, 0.0));
        target_x.rotate_z_axis_to(Vec3d::new(3.0, 0.0, 0.0));

        assert_vec_eq(target_y.x_axis, Vec3d::new(1.0, 0.0, 0.0));
        assert_vec_eq(target_y.y_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(target_y.z_axis, Vec3d::new(0.0, 1.0, 0.0));

        assert_vec_eq(target_x.x_axis, Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(target_x.y_axis, Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(target_x.z_axis, Vec3d::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn wrapped_coordinate_system_rotate_z_axis_to_updates_axes() {
        let coordinate_system = global_coordinate_system();

        coordinate_system.rotate_z_axis_to(Vec3d::new(3.0, 0.0, 0.0));

        assert_vec_eq(coordinate_system.get_x_axis(), Vec3d::new(0.0, 0.0, -1.0));
        assert_vec_eq(coordinate_system.get_y_axis(), Vec3d::new(0.0, 1.0, 0.0));
        assert_vec_eq(coordinate_system.get_z_axis(), Vec3d::new(1.0, 0.0, 0.0));
    }

    #[test]
    fn wrapped_coordinate_system_methods_cover_round_trips_angles_and_alignment() {
        let translated = translated_coordinate_system();
        let point = CoordinatedPoint::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0));
        let global = global_coordinate_system();
        let rotated = WrappedCoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let duplicate = global.duplicate();
        let alignable = global_coordinate_system();

        assert_vec_eq(
            translated.to_global(point.clone()),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            translated
                .from_global(Vec3d::new(12.0, -2.0, 0.0))
                .get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );
        assert_vec_eq(
            translated
                .to_local(CoordinatedPoint::new(
                    global.clone(),
                    Vec3d::new(12.0, -2.0, 0.0),
                ))
                .get_local_point(),
            Vec3d::new(2.0, 3.0, 0.0),
        );
        assert_float_eq(global.get_angle_between(&rotated).angle_degrees, 90.0);
        assert_float_eq(rotated.get_angle_between(&global).angle_degrees, -90.0);

        global.rotate(RegionedAngle::new(90.0, -180.0, 180.0));

        assert_vec_eq(
            global.to_global(CoordinatedPoint::new(
                global.clone(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(0.0, 1.0, 0.0),
        );
        assert_vec_eq(
            duplicate.to_global(CoordinatedPoint::new(
                duplicate.clone(),
                Vec3d::new(1.0, 0.0, 0.0),
            )),
            Vec3d::new(1.0, 0.0, 0.0),
        );

        alignable.align_x_axis_with(&rotated);

        assert_float_eq(alignable.get_angle_between(&rotated).angle_degrees, 180.0);
    }

    #[test]
    fn coordinated_point_methods_cover_conversion_rotation_and_distance() {
        let translated = translated_coordinate_system();
        let rotated = rotated_coordinate_system();
        let point = CoordinatedPoint::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0));
        let same_global =
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(12.0, -2.0, 0.0));
        let plus_result = point.plus(Vec3d::new(1.0, -2.0, 0.0));
        let rotated_point =
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(2.0, 0.0, 0.0)).rotate(
                CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
                RegionedAngle::new(90.0, -180.0, 180.0),
            );

        assert!(point == same_global);
        assert_vec_eq(
            point
                .convert_to(global_coordinate_system())
                .get_local_point(),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            point.convert_to(rotated).get_local_point(),
            Vec3d::new(-4.0, -11.0, 0.0),
        );
        assert_vec_eq(plus_result.get_local_point(), Vec3d::new(3.0, 1.0, 0.0));
        assert_global_point_eq(rotated_point, Vec3d::new(0.0, 2.0, 0.0));
        assert_float_eq(
            point.distance_to(CoordinatedPoint::new(
                global_coordinate_system(),
                Vec3d::new(15.0, 2.0, 0.0),
            )),
            5.0,
        );
        assert_float_eq(point.get_x(), 2.0);
        assert_float_eq(point.get_y(), 3.0);
        assert_float_eq(point.get_z(), 0.0);
        assert_vec_eq(point.get_local_point(), Vec3d::new(2.0, 3.0, 0.0));
    }

    #[test]
    fn coordinated_line_methods_cover_length_conversion_and_intersection() {
        let translated = translated_coordinate_system();
        let line = CoordinatedLine::new(
            CoordinatedPoint::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0)),
            CoordinatedPoint::new(translated.clone(), Vec3d::new(5.0, 7.0, 0.0)),
        );
        let converted = line.convert_to(global_coordinate_system());
        let diagonal = CoordinatedLine::new(
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(4.0, 4.0, 0.0)),
        );
        let cross_system = CoordinatedLine::new(
            CoordinatedPoint::new(translated.clone(), Vec3d::new(-10.0, 9.0, 0.0)),
            CoordinatedPoint::new(translated.clone(), Vec3d::new(-6.0, 5.0, 0.0)),
        );
        let separate = CoordinatedLine::new(
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(5.0, 0.0, 0.0)),
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(6.0, 0.0, 0.0)),
        );

        assert_float_eq(line.length(), 5.0);
        assert_vec_eq(
            converted.get_start().get_local_point(),
            Vec3d::new(12.0, -2.0, 0.0),
        );
        assert_vec_eq(
            converted.get_end().get_local_point(),
            Vec3d::new(15.0, 2.0, 0.0),
        );
        assert_vec_eq(line.to_global_line().start, Vec3d::new(12.0, -2.0, 0.0));
        assert_vec_eq(line.to_global_line().end, Vec3d::new(15.0, 2.0, 0.0));
        assert!(diagonal.intersects(cross_system.clone()));
        assert!(!diagonal.intersects(separate));

        let intersection = diagonal.get_intersection_point(cross_system);

        assert!(intersection.is_some());
        assert_global_point_eq(intersection.unwrap(), Vec3d::new(2.0, 2.0, 0.0));
        assert_global_point_eq(line.get_start(), Vec3d::new(12.0, -2.0, 0.0));
        assert_global_point_eq(line.get_end(), Vec3d::new(15.0, 2.0, 0.0));
    }

    #[test]
    fn coordinated_rectangle_methods_cover_conversion_and_intersection_lines() {
        let rectangle = CoordinatedRectangle::new(
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(4.0, 4.0, 0.0)),
        );
        let source = Rectangle::new(Vec3d::new(10.0, -5.0, 0.0), Vec3d::new(14.0, -1.0, 0.0));
        let from_rectangle = CoordinatedRectangle::new_from_rectangle(
            source.clone(),
            translated_coordinate_system(),
        );
        let converted = rectangle.convert_to(rotated_coordinate_system());
        let overlapping = CoordinatedRectangle::new_from_rectangle(
            Rectangle::new(Vec3d::new(2.0, 2.0, 0.0), Vec3d::new(6.0, 6.0, 0.0)),
            translated_coordinate_system(),
        );
        let line = CoordinatedLine::new(
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(-1.0, 2.0, 0.0)),
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(5.0, 2.0, 0.0)),
        );

        assert_vec_eq(
            rectangle.to_global_rectangle().get_top_left(),
            Vec3d::new(0.0, 0.0, 0.0),
        );
        assert_vec_eq(
            rectangle.to_global_rectangle().get_bottom_right(),
            Vec3d::new(4.0, 4.0, 0.0),
        );
        assert!(from_rectangle.to_global_rectangle() == source);
        assert!(converted.to_global_rectangle() == rectangle.to_global_rectangle());
        assert!(rectangle.intersects(&overlapping));

        let intersection = rectangle.get_intersection_line(line);

        assert!(intersection.is_some());
        let intersection = intersection.unwrap();
        assert_global_point_eq(intersection.get_start(), Vec3d::new(0.0, 2.0, 0.0));
        assert_global_point_eq(intersection.get_end(), Vec3d::new(4.0, 2.0, 0.0));
    }

    #[test]
    fn coordinated_circle_and_circle_line_helper_cover_global_and_local_cases() {
        let translated = translated_coordinate_system();
        let circle = CoordinatedCircle::new(
            CoordinatedPoint::new(translated.clone(), Vec3d::new(2.0, 3.0, 0.0)),
            5.0,
        );
        let converted = circle.convert_to(global_coordinate_system());
        let overlapping = CoordinatedCircle::new(
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(16.0, -2.0, 0.0)),
            2.0,
        );
        let bbox = circle.get_bounding_box();
        let secant_points = get_circle_line_intersection_points(
            &Circle::new(Vec3d::new(0.0, 0.0, 0.0), 2.0),
            &Line::new(Vec3d::new(-3.0, 0.0, 0.0), Vec3d::new(3.0, 0.0, 0.0)),
        );
        let tangent_points = get_circle_line_intersection_points(
            &Circle::new(Vec3d::new(0.0, 0.0, 0.0), 2.0),
            &Line::new(Vec3d::new(2.0, -3.0, 0.0), Vec3d::new(2.0, 3.0, 0.0)),
        );
        let no_points = get_circle_line_intersection_points(
            &Circle::new(Vec3d::new(0.0, 0.0, 0.0), 2.0),
            &Line::new(Vec3d::new(3.0, 3.0, 0.0), Vec3d::new(5.0, 5.0, 0.0)),
        );
        let line = CoordinatedLine::new(
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(6.0, -2.0, 0.0)),
            CoordinatedPoint::new(global_coordinate_system(), Vec3d::new(18.0, -2.0, 0.0)),
        );

        assert_global_point_eq(circle.get_center(), Vec3d::new(12.0, -2.0, 0.0));
        assert_float_eq(circle.get_radius(), 5.0);
        assert_global_point_eq(converted.get_center(), Vec3d::new(12.0, -2.0, 0.0));
        assert!(circle.intersects(&overlapping));
        assert_vec_eq(
            bbox.to_global_rectangle().get_top_left(),
            Vec3d::new(7.0, -7.0, 0.0),
        );
        assert_vec_eq(
            bbox.to_global_rectangle().get_bottom_right(),
            Vec3d::new(17.0, 3.0, 0.0),
        );
        assert_float_eq(circle.get_area(), 78.53981633974483);
        assert!(circle.contains_point(CoordinatedPoint::new(
            global_coordinate_system(),
            Vec3d::new(15.0, 2.0, 0.0),
        )));
        assert!(!circle.contains_point(CoordinatedPoint::new(
            global_coordinate_system(),
            Vec3d::new(18.0, 2.0, 0.0),
        )));

        let intersection = circle.get_intersection_line(line);

        assert!(intersection.is_some());
        let intersection = intersection.unwrap();
        assert_global_point_eq(intersection.get_start(), Vec3d::new(7.0, -2.0, 0.0));
        assert_global_point_eq(intersection.get_end(), Vec3d::new(17.0, -2.0, 0.0));
        assert_eq!(secant_points.len(), 2);
        assert_vec_eq(secant_points[0], Vec3d::new(-2.0, 0.0, 0.0));
        assert_vec_eq(secant_points[1], Vec3d::new(2.0, 0.0, 0.0));
        assert_eq!(tangent_points.len(), 2);
        assert_vec_eq(tangent_points[0], Vec3d::new(2.0, 0.0, 0.0));
        assert_vec_eq(tangent_points[1], Vec3d::new(2.0, 0.0, 0.0));
        assert!(no_points.is_empty());
    }

    #[test]
    fn coordinated_regioned_angle_and_polar_coordinates_cover_signed_conversion() {
        let global = global_coordinate_system();
        let rotated = WrappedCoordinateSystem::new(
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(0.0, 1.0, 0.0),
            Vec3d::new(-1.0, 0.0, 0.0),
            Vec3d::new(0.0, 0.0, 1.0),
        );
        let line1 = CoordinatedLine::new(
            CoordinatedPoint::new(global.clone(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint::new(global.clone(), Vec3d::new(2.0, 0.0, 0.0)),
        );
        let line2 = CoordinatedLine::new(
            CoordinatedPoint::new(global.clone(), Vec3d::new(0.0, 0.0, 0.0)),
            CoordinatedPoint::new(global.clone(), Vec3d::new(0.0, 2.0, 0.0)),
        );
        let angle =
            CoordinatedRegionedAngle::new(global.clone(), RegionedAngle::new(30.0, -180.0, 180.0));
        let converted_angle = angle.convert_to(rotated.clone());
        let polar = PolarCoordinates::new(2.0, converted_angle.clone());
        let converted_polar = PolarCoordinates::new(
            2.0,
            CoordinatedRegionedAngle::new(global.clone(), RegionedAngle::new(45.0, -180.0, 180.0)),
        )
        .convert_to(rotated.clone());
        let cartesian = polar.to_cartesian();
        let converted_cartesian = converted_polar.to_cartesian();
        let fallback_vec = line1.direction().cross(&line2.direction()).normalize();
        let from_lines =
            CoordinatedRegionedAngle::new_from_lines(line1, line2, -180.0, 180.0, fallback_vec);

        assert_float_eq(from_lines.get_angle_degrees(), 90.0);
        assert_float_eq(converted_angle.get_angle_degrees(), -60.0);
        assert_float_eq(converted_angle.get_min_degrees(), -180.0);
        assert_float_eq(converted_angle.get_max_degrees(), 180.0);
        assert_float_eq(
            converted_angle
                .get_coordinate_system()
                .get_angle_between(&rotated)
                .angle_degrees,
            0.0,
        );
        assert_float_eq(polar.get_radius(), 2.0);
        assert_float_eq(polar.get_angle().get_angle_degrees(), -60.0);
        assert_float_eq(
            polar
                .get_coordinate_system()
                .get_angle_between(&rotated)
                .angle_degrees,
            0.0,
        );
        assert_vec_eq(
            cartesian.get_local_point(),
            Vec3d::new(1.0, -1.7320508075688772, 0.0),
        );
        assert_global_point_eq(cartesian, Vec3d::new(1.7320508075688772, 1.0, 0.0));
        assert_float_eq(converted_polar.get_angle().get_angle_degrees(), -45.0);
        assert_vec_eq(
            converted_cartesian.get_local_point(),
            Vec3d::new(1.4142135623730951, -1.414213562373095, 0.0),
        );
        assert_global_point_eq(
            converted_cartesian,
            Vec3d::new(1.414213562373095, 1.4142135623730951, 0.0),
        );
    }
}
