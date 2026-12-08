#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::service::EnrichedMosaic;

use super::EnrichedMosaicGql;

#[derive(async_graphql::SimpleObject, Clone)]
pub struct FrameResultsGql {
    session_id: String,
    frame_timestamp_ms: i64,
    mosaics: Vec<EnrichedMosaicGql>,
}

impl FrameResultsGql {
    pub(super) fn new(
        session_id: String,
        frame_timestamp_ms: i64,
        mosaics: Vec<EnrichedMosaic>,
    ) -> Self {
        Self {
            session_id,
            frame_timestamp_ms,
            mosaics: mosaics.into_iter().map(Into::into).collect(),
        }
    }

    pub(super) fn belongs_to_session(&self, session_id: &str) -> bool {
        self.session_id == session_id
    }
}
