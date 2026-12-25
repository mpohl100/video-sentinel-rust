#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::{Rectangle, SliceMatrix, find_connected_slices};

use super::{Graph, WrappedMosaic};

/// Stores mosaics assembled for one rectangle and indexes mosaics touching each side.
#[derive(Clone)]
pub struct MosaicsPerRectangle {
    mosaics: Vec<WrappedMosaic>,
    rectangle: Rectangle,
    touching_right: Vec<usize>,
    touching_left: Vec<usize>,
    touching_down: Vec<usize>,
    touching_up: Vec<usize>,
}

impl MosaicsPerRectangle {
    /// Creates an empty container associated with `rectangle`.
    #[must_use]
    pub fn new(rectangle: Rectangle) -> Self {
        Self {
            mosaics: Vec::new(),
            rectangle,
            touching_right: Vec::new(),
            touching_left: Vec::new(),
            touching_down: Vec::new(),
            touching_up: Vec::new(),
        }
    }

    /// Returns all mosaics in insertion order.
    #[must_use]
    pub fn get_mosaics(&self) -> &[WrappedMosaic] {
        &self.mosaics
    }

    /// Returns clones of the mosaics touching the rectangle's right edge.
    #[must_use]
    pub fn get_mosaics_touching_right(&self) -> Vec<WrappedMosaic> {
        self.mosaics_at(&self.touching_right)
    }

    /// Returns clones of the mosaics touching the rectangle's left edge.
    #[must_use]
    pub fn get_mosaics_touching_left(&self) -> Vec<WrappedMosaic> {
        self.mosaics_at(&self.touching_left)
    }

    /// Returns clones of the mosaics touching the rectangle's bottom edge.
    #[must_use]
    pub fn get_mosaics_touching_down(&self) -> Vec<WrappedMosaic> {
        self.mosaics_at(&self.touching_down)
    }

    /// Returns clones of the mosaics touching the rectangle's top edge.
    #[must_use]
    pub fn get_mosaics_touching_up(&self) -> Vec<WrappedMosaic> {
        self.mosaics_at(&self.touching_up)
    }

    /// Replaces the rectangle and reclassifies all stored mosaics against it.
    pub fn set_rectangle(&mut self, rectangle: Rectangle) {
        self.rectangle = rectangle;
        self.reclassify();
    }

    /// Returns the rectangle associated with this container.
    #[must_use]
    pub fn get_rectangle(&self) -> Rectangle {
        self.rectangle
    }

    /// Adds a mosaic and classifies it against the current rectangle.
    pub fn insert_mosaic(&mut self, mosaic: WrappedMosaic) {
        self.mosaics.push(mosaic);
        self.reclassify();
    }

    /// Appends the horizontally adjacent `other` container, merging touching boundary mosaics.
    ///
    /// The rectangles must have an exactly shared vertical boundary and matching top and bottom
    /// coordinates. The containers remain unchanged when alignment or mosaic compatibility fails.
    #[allow(clippy::float_cmp)]
    pub fn append_right(&mut self, other: &Self) -> Result<(), String> {
        let this_top_left = self.rectangle.get_top_left();
        let current_bottom_right = self.rectangle.get_bottom_right();
        let other_top_left = other.rectangle.get_top_left();
        let incoming_bottom_right = other.rectangle.get_bottom_right();
        if current_bottom_right.x != other_top_left.x
            || this_top_left.y != other_top_left.y
            || current_bottom_right.y != incoming_bottom_right.y
        {
            return Err("rectangles are not aligned for a right append".to_owned());
        }

        let primary = self.mosaics_at(&self.touching_right);
        let secondary = other.mosaics_at(&other.touching_left);
        let mut graph = Graph::new(primary.len() + secondary.len());
        for (primary_index, left) in primary.iter().enumerate() {
            for (secondary_index, right) in secondary.iter().enumerate() {
                if left.touching_right(right)? {
                    graph.add_edge(primary_index, primary.len() + secondary_index);
                }
            }
        }
        let connected_mosaics = Self::merge_graph_components(&primary, &secondary, &graph)?;
        let mut mosaics = self.mosaics_excluding(&self.touching_right);
        mosaics.extend(other.mosaics_excluding(&other.touching_left));
        mosaics.extend(connected_mosaics);

        self.rectangle = Rectangle::new(
            this_top_left,
            vs_math2d::math::Vec2D::new(incoming_bottom_right.x, current_bottom_right.y),
        );
        self.mosaics = mosaics;
        self.reclassify();
        Ok(())
    }

    /// Appends the vertically adjacent `other` container, merging touching boundary mosaics.
    ///
    /// The rectangles must have an exactly shared horizontal boundary and matching left and right
    /// coordinates. The containers remain unchanged when alignment or mosaic compatibility fails.
    #[allow(clippy::float_cmp)]
    pub fn append_down(&mut self, other: &Self) -> Result<(), String> {
        let this_top_left = self.rectangle.get_top_left();
        let current_bottom_right = self.rectangle.get_bottom_right();
        let other_top_left = other.rectangle.get_top_left();
        let incoming_bottom_right = other.rectangle.get_bottom_right();
        if current_bottom_right.y != other_top_left.y
            || this_top_left.x != other_top_left.x
            || current_bottom_right.x != incoming_bottom_right.x
        {
            return Err("rectangles are not aligned for a down append".to_owned());
        }

        let primary = self.mosaics_at(&self.touching_down);
        let secondary = other.mosaics_at(&other.touching_up);
        let mut graph = Graph::new(primary.len() + secondary.len());
        for (primary_index, upper) in primary.iter().enumerate() {
            for (secondary_index, lower) in secondary.iter().enumerate() {
                if upper.touching_down(lower)? {
                    graph.add_edge(primary_index, primary.len() + secondary_index);
                }
            }
        }
        let unchanged_mosaics = graph
            .find_subgraphs()
            .into_iter()
            .filter_map(|component| {
                (component.len() == 1).then(|| {
                    let index = component[0];
                    if index < primary.len() {
                        primary[index].clone()
                    } else {
                        secondary[index - primary.len()].clone()
                    }
                })
            })
            .collect::<Vec<_>>();
        let connected_mosaics =
            Self::merge_connected_graph_components(&primary, &secondary, &graph)?;
        let connected_mosaics = Self::canonicalize_mosaics(connected_mosaics)?;
        let mut mosaics = self.mosaics_excluding(&self.touching_down);
        mosaics.extend(other.mosaics_excluding(&other.touching_up));
        mosaics.extend(connected_mosaics);
        mosaics.extend(unchanged_mosaics);

        self.rectangle = Rectangle::new(
            this_top_left,
            vs_math2d::math::Vec2D::new(current_bottom_right.x, incoming_bottom_right.y),
        );
        self.mosaics = mosaics;
        self.reclassify();
        Ok(())
    }

    fn mosaics_at(&self, indices: &[usize]) -> Vec<WrappedMosaic> {
        indices
            .iter()
            .map(|&index| self.mosaics[index].clone())
            .collect()
    }

    fn merge_graph_components(
        primary: &[WrappedMosaic],
        secondary: &[WrappedMosaic],
        graph: &Graph,
    ) -> Result<Vec<WrappedMosaic>, String> {
        let inputs = primary.iter().chain(secondary).cloned().collect::<Vec<_>>();
        graph
            .find_subgraphs()
            .into_iter()
            .map(|component| {
                let (&first_index, remaining) = component
                    .split_first()
                    .expect("graph components are non-empty");
                let merged = inputs[first_index].clone();
                for &index in remaining {
                    merged.merge_all_slices(&inputs[index])?;
                }
                Ok(merged)
            })
            .collect()
    }

    fn merge_connected_graph_components(
        primary: &[WrappedMosaic],
        secondary: &[WrappedMosaic],
        graph: &Graph,
    ) -> Result<Vec<WrappedMosaic>, String> {
        let inputs = primary.iter().chain(secondary).cloned().collect::<Vec<_>>();
        graph
            .find_subgraphs()
            .into_iter()
            .filter(|component| component.len() > 1)
            .map(|component| {
                let (&first_index, remaining) = component
                    .split_first()
                    .expect("connected graph components are non-empty");
                let merged = inputs[first_index].clone();
                for &index in remaining {
                    merged.merge_all_slices(&inputs[index])?;
                }
                Ok(merged)
            })
            .collect()
    }

    fn canonicalize_mosaics(mosaics: Vec<WrappedMosaic>) -> Result<Vec<WrappedMosaic>, String> {
        let mut empty_mosaics = Vec::new();
        let mut originals = Vec::new();
        for mosaic in mosaics {
            let matrix = mosaic.get_slice_matrix();
            if matrix.get_mass() <= 0.0 {
                empty_mosaics.push(mosaic);
            } else {
                originals.push((mosaic, matrix));
            }
        }

        let Some((_, first_matrix)) = originals.first() else {
            return Ok(empty_mosaics);
        };
        let mut union = first_matrix.clone();
        for (_, matrix) in originals.iter().skip(1) {
            union.merge_slice_matrix_as_union(matrix.clone())?;
        }

        let mut canonical = empty_mosaics;
        for component in find_connected_slices(&mut union) {
            let existing = originals
                .iter()
                .find(|(_, matrix)| Self::same_slice_geometry(matrix, &component))
                .map(|(mosaic, _)| mosaic.clone());
            canonical.push(existing.unwrap_or_else(|| WrappedMosaic::new_unexpanded(component)));
        }
        Ok(canonical)
    }

    fn same_coordinate(left: f64, right: f64) -> bool {
        left.partial_cmp(&right) == Some(std::cmp::Ordering::Equal)
    }

    fn same_slice_geometry(left: &SliceMatrix, right: &SliceMatrix) -> bool {
        let left_lines = left.get_slice_lines();
        let right_lines = right.get_slice_lines();
        left_lines.len() == right_lines.len()
            && left_lines
                .iter()
                .zip(right_lines)
                .all(|(left_line, right_line)| {
                    left_line.get_line_number() == right_line.get_line_number()
                        && left_line.get_slices().len() == right_line.get_slices().len()
                        && left_line
                            .get_slices()
                            .iter()
                            .zip(right_line.get_slices())
                            .all(|(left_slice, right_slice)| {
                                let left_slice = left_slice.get_slice();
                                let right_slice = right_slice.get_slice();
                                Self::same_coordinate(
                                    left_slice.get_start().get_x(),
                                    right_slice.get_start().get_x(),
                                ) && Self::same_coordinate(
                                    left_slice.get_start().get_y(),
                                    right_slice.get_start().get_y(),
                                ) && Self::same_coordinate(
                                    left_slice.get_end().get_x(),
                                    right_slice.get_end().get_x(),
                                ) && Self::same_coordinate(
                                    left_slice.get_end().get_y(),
                                    right_slice.get_end().get_y(),
                                )
                            })
                })
    }

    fn mosaics_excluding(&self, excluded: &[usize]) -> Vec<WrappedMosaic> {
        self.mosaics
            .iter()
            .enumerate()
            .filter(|(index, _)| !excluded.contains(index))
            .map(|(_, mosaic)| mosaic.clone())
            .collect()
    }

    fn reclassify(&mut self) {
        self.touching_right.clear();
        self.touching_left.clear();
        self.touching_down.clear();
        self.touching_up.clear();

        let rectangle_top_left = self.rectangle.get_top_left();
        let rectangle_bottom_right = self.rectangle.get_bottom_right();
        for (index, mosaic) in self.mosaics.iter().enumerate() {
            let slice_matrix = mosaic.get_slice_matrix();
            let bounds = slice_matrix.get_bounding_box();
            let mosaic_top_left = bounds.get_top_left();
            let mosaic_bottom_right = bounds.get_bottom_right();
            if !mosaic_top_left.x.is_finite()
                || !mosaic_top_left.y.is_finite()
                || !mosaic_bottom_right.x.is_finite()
                || !mosaic_bottom_right.y.is_finite()
            {
                continue;
            }

            if mosaic_bottom_right.x >= rectangle_bottom_right.x - 1.0 {
                self.touching_right.push(index);
            }
            if mosaic_top_left.x <= rectangle_top_left.x {
                self.touching_left.push(index);
            }
            if slice_matrix
                .get_bottom_line_number()
                .is_some_and(|line| f64::from(line) >= rectangle_bottom_right.y - 1.0)
            {
                self.touching_down.push(index);
            }
            let touches_up = slice_matrix
                .get_slice_lines()
                .first()
                .and_then(|line| line.get_slices().first())
                .is_some_and(|slice| slice.get_start().get_y() <= rectangle_top_left.y);
            if touches_up {
                self.touching_up.push(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::MosaicsPerRectangle;
    use crate::{
        math::{AnonymizedCoordinateSystem, CoordinateSystem2D, CoordinatedPoint2D},
        mosaics::WrappedMosaic,
        slices::{AnnotatedSlice, Rectangle, Slice, SliceLine, SliceMatrix, WrappedRgbImage},
    };
    use vs_math2d::math::Vec2D;

    fn point(x: f64, y: f64) -> CoordinatedPoint2D {
        CoordinatedPoint2D::new(
            AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
                Vec2D::new(0.0, 0.0),
                Vec2D::new(1.0, 0.0),
                Vec2D::new(0.0, 1.0),
            )),
            Vec2D::new(x, y),
        )
    }

    fn mosaic(image: WrappedRgbImage, slices: &[(i32, f64, f64)]) -> WrappedMosaic {
        let mut matrix = SliceMatrix::new(image);
        for &(row, start_x, end_x) in slices {
            let y = f64::from(row);
            matrix.add(SliceLine::new(
                row,
                vec![AnnotatedSlice::new(
                    Slice::new(&point(start_x, y), &point(end_x, y)),
                    row,
                )],
            ));
        }
        WrappedMosaic::new(matrix)
    }

    fn rectangle(left: f64, top: f64, right: f64, bottom: f64) -> Rectangle {
        Rectangle::new(Vec2D::new(left, top), Vec2D::new(right, bottom))
    }

    fn uuids(mosaics: &[WrappedMosaic]) -> Vec<uuid::Uuid> {
        mosaics.iter().map(WrappedMosaic::get_uuid).collect()
    }

    #[test]
    fn insertion_classifies_each_edge_and_ignores_empty_mosaics() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let mut container = MosaicsPerRectangle::new(rectangle(0.0, 0.0, 5.0, 5.0));
        let inside = mosaic(image.clone(), &[(2, 1.0, 3.0)]);
        let right = mosaic(image.clone(), &[(2, 4.0, 4.0)]);
        let left = mosaic(image.clone(), &[(2, 0.0, 0.0)]);
        let down = mosaic(image.clone(), &[(4, 2.0, 3.0)]);
        let up = mosaic(image.clone(), &[(0, 2.0, 3.0)]);
        let empty = WrappedMosaic::new(SliceMatrix::new(image));

        for candidate in [
            inside,
            right.clone(),
            left.clone(),
            down.clone(),
            up.clone(),
            empty,
        ] {
            container.insert_mosaic(candidate);
        }

        assert_eq!(container.get_mosaics().len(), 6);
        assert_eq!(
            uuids(&container.get_mosaics_touching_right()),
            vec![right.get_uuid()]
        );
        assert_eq!(
            uuids(&container.get_mosaics_touching_left()),
            vec![left.get_uuid()]
        );
        assert_eq!(
            uuids(&container.get_mosaics_touching_down()),
            vec![down.get_uuid()]
        );
        assert_eq!(
            uuids(&container.get_mosaics_touching_up()),
            vec![up.get_uuid()]
        );
    }

    #[test]
    fn empty_leading_row_does_not_mark_a_mosaic_as_touching_up() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let mut matrix = SliceMatrix::new(image);
        matrix.add(SliceLine::new(0, Vec::new()));
        matrix.add(SliceLine::new(
            2,
            vec![AnnotatedSlice::new(
                Slice::new(&point(1.0, 2.0), &point(3.0, 2.0)),
                2,
            )],
        ));
        let mosaic = WrappedMosaic::new(matrix);
        let mut container = MosaicsPerRectangle::new(rectangle(0.0, 0.0, 5.0, 5.0));

        container.insert_mosaic(mosaic);

        assert!(container.get_mosaics_touching_up().is_empty());
    }

    #[test]
    fn append_right_merges_touching_boundaries_and_preserves_other() {
        let image = WrappedRgbImage::new_with_color(10, 10, [0, 0, 0]);
        let mut left = MosaicsPerRectangle::new(rectangle(0.0, 0.0, 4.0, 4.0));
        let left_boundary = mosaic(image.clone(), &[(1, 1.0, 3.0)]);
        left.insert_mosaic(left_boundary.clone());
        left.insert_mosaic(mosaic(image.clone(), &[(2, 1.0, 2.0)]));

        let mut right = MosaicsPerRectangle::new(rectangle(4.0, 0.0, 8.0, 4.0));
        let right_boundary = mosaic(image.clone(), &[(1, 4.0, 5.0)]);
        right.insert_mosaic(right_boundary.clone());
        right.insert_mosaic(mosaic(image, &[(2, 6.0, 7.0)]));
        let other_ids = uuids(right.get_mosaics());
        let other_areas = right
            .get_mosaics()
            .iter()
            .map(WrappedMosaic::get_area)
            .collect::<Vec<_>>();

        left.append_right(&right).unwrap();

        assert_eq!(left.get_mosaics().len(), 3);
        assert_eq!(left.get_rectangle().get_bottom_right().x, 8.0);
        assert_eq!(left.get_mosaics()[2].get_area(), 5.0);
        assert_eq!(uuids(right.get_mosaics()), other_ids);
        assert_eq!(
            right
                .get_mosaics()
                .iter()
                .map(WrappedMosaic::get_area)
                .collect::<Vec<_>>(),
            other_areas
        );
        assert_eq!(right.get_rectangle().get_bottom_right().x, 8.0);
        assert_eq!(
            right.get_mosaics_touching_left()[0].get_uuid(),
            right_boundary.get_uuid()
        );
    }

    #[test]
    fn append_right_retains_unmatched_boundary_mosaics() {
        let image = WrappedRgbImage::new_with_color(10, 10, [0, 0, 0]);
        let mut left = MosaicsPerRectangle::new(rectangle(0.0, 0.0, 4.0, 4.0));
        let left_boundary = mosaic(image.clone(), &[(1, 1.0, 3.0)]);
        left.insert_mosaic(left_boundary.clone());
        let mut right = MosaicsPerRectangle::new(rectangle(4.0, 0.0, 8.0, 4.0));
        let right_boundary = mosaic(image, &[(2, 4.0, 5.0)]);
        right.insert_mosaic(right_boundary.clone());

        left.append_right(&right).unwrap();

        assert_eq!(left.get_mosaics().len(), 2);
        assert_eq!(
            uuids(left.get_mosaics()),
            vec![left_boundary.get_uuid(), right_boundary.get_uuid()]
        );
    }

    #[test]
    fn append_down_merges_touching_boundaries_and_retains_unmatched_mosaics() {
        let image = WrappedRgbImage::new_with_color(10, 10, [0, 0, 0]);
        let mut upper = MosaicsPerRectangle::new(rectangle(0.0, 0.0, 4.0, 3.0));
        let upper_boundary = mosaic(image.clone(), &[(2, 1.0, 3.0)]);
        let unmatched_upper = mosaic(image.clone(), &[(2, 0.0, 0.0)]);
        upper.insert_mosaic(upper_boundary.clone());
        upper.insert_mosaic(unmatched_upper.clone());
        let mut lower = MosaicsPerRectangle::new(rectangle(0.0, 3.0, 4.0, 6.0));
        let lower_boundary = mosaic(image.clone(), &[(3, 2.0, 4.0)]);
        let unmatched_lower = mosaic(image, &[(3, 4.0, 4.0)]);
        lower.insert_mosaic(lower_boundary.clone());
        lower.insert_mosaic(unmatched_lower.clone());

        upper.append_down(&lower).unwrap();

        assert_eq!(upper.get_mosaics().len(), 3);
        assert_eq!(upper.get_rectangle().get_bottom_right().y, 6.0);
        assert!(
            upper
                .get_mosaics()
                .iter()
                .any(|candidate| (candidate.get_area() - 6.0).abs() < f64::EPSILON)
        );
        let result_ids = uuids(upper.get_mosaics());
        assert!(result_ids.contains(&unmatched_upper.get_uuid()));
        assert!(result_ids.contains(&unmatched_lower.get_uuid()));
    }

    #[test]
    fn invalid_alignment_returns_error_without_mutating_either_container() {
        let image = WrappedRgbImage::new_with_color(8, 8, [0, 0, 0]);
        let mut left = MosaicsPerRectangle::new(rectangle(0.0, 0.0, 3.0, 3.0));
        left.insert_mosaic(mosaic(image.clone(), &[(1, 1.0, 2.0)]));
        let mut misaligned_right = MosaicsPerRectangle::new(rectangle(4.0, 0.0, 7.0, 3.0));
        misaligned_right.insert_mosaic(mosaic(image.clone(), &[(1, 4.0, 5.0)]));
        let left_before = uuids(left.get_mosaics());
        let right_before = uuids(misaligned_right.get_mosaics());

        assert!(left.append_right(&misaligned_right).is_err());
        assert_eq!(uuids(left.get_mosaics()), left_before);
        assert_eq!(uuids(misaligned_right.get_mosaics()), right_before);
        assert_eq!(left.get_rectangle().get_bottom_right().x, 3.0);
        assert_eq!(misaligned_right.get_rectangle().get_top_left().x, 4.0);

        let mut misaligned_down = MosaicsPerRectangle::new(rectangle(0.0, 4.0, 3.0, 7.0));
        misaligned_down.insert_mosaic(mosaic(image, &[(4, 1.0, 2.0)]));
        let down_before = uuids(misaligned_down.get_mosaics());
        assert!(left.append_down(&misaligned_down).is_err());
        assert_eq!(uuids(left.get_mosaics()), left_before);
        assert_eq!(uuids(misaligned_down.get_mosaics()), down_before);
        assert_eq!(left.get_rectangle().get_bottom_right().y, 3.0);
    }
}
