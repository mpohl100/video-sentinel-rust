#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::service::GetRectanglesSuccess;

use super::{AsciiArtGql, EnrichedMosaicGql};

#[derive(async_graphql::SimpleObject, Clone)]
#[graphql(rename_fields = "camelCase")]
pub struct GetRectanglesGql {
    complete_image_ascii: Option<AsciiArtGql>,
    mosaics: Vec<EnrichedMosaicGql>,
}

impl From<GetRectanglesSuccess> for GetRectanglesGql {
    fn from(value: GetRectanglesSuccess) -> Self {
        Self {
            complete_image_ascii: value.complete_image_ascii.map(Into::into),
            mosaics: value.mosaics.into_iter().map(Into::into).collect(),
        }
    }
}
