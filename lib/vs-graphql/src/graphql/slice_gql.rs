#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::PointGql;
use super::RgbColorGql;

#[derive(async_graphql::SimpleObject, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SliceGql {
    start: PointGql,
    end: PointGql,
    average_color: Option<RgbColorGql>,
}

impl From<crate::service::Slice> for SliceGql {
    fn from(value: crate::service::Slice) -> Self {
        Self {
            start: value.start.into(),
            end: value.end.into(),
            average_color: value.average_color.map(Into::into),
        }
    }
}
