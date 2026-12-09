#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::{
    math::{CoordinatedCircle2D, CoordinatedPoint2D, CoordinatedRectangle2D, Point2D},
    slices::SliceMatrix,
};
use std::sync::{Arc, Mutex};
use uuid::Uuid;
use vs_math3d::math::Vec3d;

use super::{AnonymizedMosaic, Object};

#[derive(Clone)]
pub struct WrappedObject {
    object: Arc<Mutex<Object>>,
}

impl WrappedObject {
    pub fn new(mosaics: Vec<AnonymizedMosaic>) -> Result<Self, String> {
        Ok(Self {
            object: Arc::new(Mutex::new(Object::new(mosaics)?)),
        })
    }

    #[must_use]
    pub fn get_uuid(&self) -> Uuid {
        self.object.lock().unwrap().get_uuid()
    }

    #[must_use]
    pub fn get_bounding_box(&self) -> CoordinatedRectangle2D {
        self.object.lock().unwrap().get_bounding_box()
    }

    #[must_use]
    pub fn get_bounding_circle(&self) -> CoordinatedCircle2D {
        self.object.lock().unwrap().get_bounding_circle()
    }

    #[must_use]
    pub fn get_center_of_mass(&self) -> CoordinatedPoint2D {
        self.object.lock().unwrap().get_center_of_mass()
    }

    #[must_use]
    pub fn get_area(&self) -> f64 {
        self.object.lock().unwrap().get_area()
    }

    #[must_use]
    pub fn contains_point(&self, point: &CoordinatedPoint2D) -> bool {
        self.object.lock().unwrap().contains_point(point)
    }

    #[must_use]
    pub fn contains_global_point_fast(&self, point: &Point2D) -> bool {
        self.object
            .lock()
            .unwrap()
            .contains_global_point_fast(point)
    }

    #[must_use]
    pub fn deduce_longest_distance_point(
        &self,
        point: &CoordinatedPoint2D,
    ) -> Option<CoordinatedPoint2D> {
        self.object
            .lock()
            .unwrap()
            .deduce_longest_distance_point(point)
    }

    #[must_use]
    pub fn get_slice_matrix(&self) -> SliceMatrix {
        self.object.lock().unwrap().get_slice_matrix()
    }

    #[must_use]
    pub fn get_average_color(&self) -> Vec3d {
        self.object.lock().unwrap().get_average_color()
    }
}
