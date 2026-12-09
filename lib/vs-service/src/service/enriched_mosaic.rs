#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use std::collections::BTreeMap;

use crate::mosaics::Results;
use crate::slices::Color;
use crate::slices::Rectangle;
use uuid::Uuid;
use vs_core::math::Vec2D;

use super::{Circle, RgbColor, SliceLine};

#[derive(Clone, Debug)]
pub struct AsciiArt {
    pub ascii_str: String,
    pub color_map: BTreeMap<char, RgbColor>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MosaicType {
    Mosaic,
    Object,
}

#[derive(Clone)]
pub struct EnrichedMosaic {
    pub uuid: Uuid,
    pub mosaic_type: MosaicType,
    pub bounding_box: Rectangle,
    pub bounding_circle: Circle,
    pub color: Color,
    pub label: Option<String>,
    pub area: f64,
    pub center_of_mass: Vec2D,
    pub slice_matrix: Vec<SliceLine>,
    pub average_color: RgbColor,
    pub ascii_art: Option<AsciiArt>,
    pub results: Results,
    pub sub_mosaics: Vec<SubEnrichedMosaic>,
}

#[derive(Clone)]
pub struct SubEnrichedMosaic {
    pub uuid: Uuid,
    pub bounding_box: Rectangle,
    pub bounding_circle: Circle,
    pub color: Color,
    pub label: Option<String>,
    pub area: f64,
    pub center_of_mass: Vec2D,
    pub slice_matrix: Vec<SliceLine>,
    pub average_color: RgbColor,
    pub ascii_art: Option<AsciiArt>,
    pub results: Results,
}

impl From<EnrichedMosaic> for SubEnrichedMosaic {
    fn from(value: EnrichedMosaic) -> Self {
        Self {
            uuid: value.uuid,
            bounding_box: value.bounding_box,
            bounding_circle: value.bounding_circle,
            color: value.color,
            label: value.label,
            area: value.area,
            center_of_mass: value.center_of_mass,
            slice_matrix: value.slice_matrix,
            average_color: value.average_color,
            ascii_art: value.ascii_art,
            results: value.results,
        }
    }
}
