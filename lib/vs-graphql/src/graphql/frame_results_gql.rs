#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::service::{AsciiArt, EnrichedMosaic};

use super::{AsciiArtGql, EnrichedMosaicGql};

#[derive(async_graphql::SimpleObject, Clone)]
pub struct FrameResultsGql {
    session_id: String,
    frame_timestamp_ms: i64,
    complete_image_ascii: Option<AsciiArtGql>,
    mosaics: Vec<EnrichedMosaicGql>,
}

impl FrameResultsGql {
    pub(super) fn new(
        session_id: String,
        frame_timestamp_ms: i64,
        mosaics: Vec<EnrichedMosaic>,
        complete_image_ascii: Option<AsciiArt>,
    ) -> Self {
        Self {
            session_id,
            frame_timestamp_ms,
            complete_image_ascii: complete_image_ascii.map(Into::into),
            mosaics: mosaics.into_iter().map(Into::into).collect(),
        }
    }

    pub(super) fn belongs_to_session(&self, session_id: &str) -> bool {
        self.session_id == session_id
    }
}
