#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::service::ObjectDetectionParamsInput;
use async_graphql::InputObject;

use super::{TileParamsInputGql, TraceParamsInputGql};

#[derive(InputObject, Clone)]
pub struct ObjectDetectionParamsInputGql {
    tile_params: TileParamsInputGql,
    bucket_delta: f64,
    trace_params: TraceParamsInputGql,
    target_similarity: f64,
    #[graphql(default = true)]
    do_adjust_similarity: bool,
    #[graphql(default = true)]
    show_sub_mosaics: bool,
}

impl From<ObjectDetectionParamsInputGql> for ObjectDetectionParamsInput {
    fn from(value: ObjectDetectionParamsInputGql) -> Self {
        Self {
            tile_params: value.tile_params.into(),
            bucket_delta: value.bucket_delta,
            trace_params: value.trace_params.into(),
            target_similarity: value.target_similarity,
            do_adjust_similarity: value.do_adjust_similarity,
            show_sub_mosaics: value.show_sub_mosaics,
        }
    }
}
