#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::slices::WrappedRgbImage;
use async_graphql::{Context, Error, Result, Schema, Upload};
use std::io::Read;

use super::{GraphqlAppState, MutationRoot, QueryRoot, SubscriptionRoot};

pub type VideoSentinelSchema = Schema<QueryRoot, MutationRoot, SubscriptionRoot>;

#[must_use]
pub fn create_schema() -> VideoSentinelSchema {
    create_schema_with_state(GraphqlAppState::default())
}

#[must_use]
pub fn create_schema_with_state(state: GraphqlAppState) -> VideoSentinelSchema {
    Schema::build(QueryRoot, MutationRoot, SubscriptionRoot)
        .data(state)
        .finish()
}

pub(super) fn app_state(ctx: &Context<'_>) -> Result<GraphqlAppState> {
    ctx.data::<GraphqlAppState>()
        .cloned()
        .map_err(|_| Error::new("GraphQL app state not available"))
}

pub(super) fn read_upload_bytes(ctx: &Context<'_>, upload: Upload) -> Result<Vec<u8>> {
    let upload_value = upload.value(ctx)?;
    let mut content = upload_value.content;
    let mut bytes = Vec::new();
    content
        .read_to_end(&mut bytes)
        .map_err(|error| Error::new(format!("Failed to read uploaded file: {error}")))?;
    Ok(bytes)
}

pub(super) fn wrapped_rgb_image_from_jpeg(bytes: &[u8]) -> Result<WrappedRgbImage> {
    WrappedRgbImage::from_jpeg_bytes(bytes)
        .map_err(|error| Error::new(format!("Failed to decode JPEG upload: {error}")))
}

pub(super) fn message_error(message: &str) -> Error {
    Error::new(message)
}
