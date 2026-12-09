#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::service::{EnrichedMosaic, MosaicType, SubEnrichedMosaic};
use async_graphql::Enum;

use super::{
    AsciiArtGql, CircleGql, ColorGql, RectangleGql, ResultsGql, RgbColorGql, SliceLineGql, Vec3Gql,
};

#[derive(async_graphql::SimpleObject, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnrichedMosaicGql {
    #[graphql(name = "type")]
    #[serde(rename = "type")]
    mosaic_type: MosaicTypeGql,
    uuid: String,
    bounding_box: RectangleGql,
    bounding_circle: CircleGql,
    color: ColorGql,
    label: Option<String>,
    area: f64,
    center_of_mass: Vec3Gql,
    slice_matrix: Vec<SliceLineGql>,
    average_color: RgbColorGql,
    ascii_art: Option<AsciiArtGql>,
    results: ResultsGql,
    sub_mosaics: Vec<SubEnrichedMosaicGql>,
}

impl From<EnrichedMosaic> for EnrichedMosaicGql {
    fn from(value: EnrichedMosaic) -> Self {
        Self {
            mosaic_type: value.mosaic_type.into(),
            uuid: value.uuid.to_string(),
            bounding_box: value.bounding_box.into(),
            bounding_circle: value.bounding_circle.into(),
            color: value.color.into(),
            label: value.label,
            area: value.area,
            center_of_mass: value.center_of_mass.into(),
            slice_matrix: value.slice_matrix.into_iter().map(Into::into).collect(),
            average_color: value.average_color.into(),
            ascii_art: value.ascii_art.map(Into::into),
            results: value.results.into(),
            sub_mosaics: value.sub_mosaics.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(async_graphql::SimpleObject, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct SubEnrichedMosaicGql {
    uuid: String,
    bounding_box: RectangleGql,
    bounding_circle: CircleGql,
    color: ColorGql,
    label: Option<String>,
    area: f64,
    center_of_mass: Vec3Gql,
    slice_matrix: Vec<SliceLineGql>,
    average_color: RgbColorGql,
    ascii_art: Option<AsciiArtGql>,
    results: ResultsGql,
}

impl From<SubEnrichedMosaic> for SubEnrichedMosaicGql {
    fn from(value: SubEnrichedMosaic) -> Self {
        Self {
            uuid: value.uuid.to_string(),
            bounding_box: value.bounding_box.into(),
            bounding_circle: value.bounding_circle.into(),
            color: value.color.into(),
            label: value.label,
            area: value.area,
            center_of_mass: value.center_of_mass.into(),
            slice_matrix: value.slice_matrix.into_iter().map(Into::into).collect(),
            average_color: value.average_color.into(),
            ascii_art: value.ascii_art.map(Into::into),
            results: value.results.into(),
        }
    }
}

#[derive(Enum, Copy, Clone, Eq, PartialEq, serde::Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum MosaicTypeGql {
    Mosaic,
    Object,
}

impl From<MosaicType> for MosaicTypeGql {
    fn from(value: MosaicType) -> Self {
        match value {
            MosaicType::Mosaic => Self::Mosaic,
            MosaicType::Object => Self::Object,
        }
    }
}
