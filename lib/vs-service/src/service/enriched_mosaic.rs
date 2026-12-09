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
use vs_core::math::Vec2D;

use super::{Circle, RgbColor, SliceLine};

#[derive(Clone, Debug)]
pub struct AsciiArt {
    pub ascii_str: String,
    pub color_map: BTreeMap<char, RgbColor>,
}

#[derive(Clone)]
pub struct EnrichedMosaic {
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
