#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use super::FrameResultsGql;
use crate::service::Service;
use crate::service::{AsciiArt, EnrichedMosaic};
use std::sync::Arc;
use tokio::sync::{Mutex, broadcast};

const FRAME_RESULTS_CHANNEL_CAPACITY: usize = 64;

#[derive(Clone)]
pub struct GraphqlAppState {
    pub service: Arc<Mutex<Service>>,
    frame_results: broadcast::Sender<FrameResultsGql>,
}

impl Default for GraphqlAppState {
    fn default() -> Self {
        Self::with_service(Arc::new(Mutex::new(Service::new())))
    }
}

impl GraphqlAppState {
    #[must_use]
    pub fn with_service(service: Arc<Mutex<Service>>) -> Self {
        let (frame_results, _) = broadcast::channel(FRAME_RESULTS_CHANNEL_CAPACITY);
        Self {
            service,
            frame_results,
        }
    }

    #[must_use = "use the subscriber count or explicitly discard it"]
    pub fn publish_frame_results(
        &self,
        session_id: &str,
        frame_timestamp_ms: i64,
        mosaics: Vec<EnrichedMosaic>,
        complete_image_ascii: Option<AsciiArt>,
    ) -> usize {
        let event = FrameResultsGql::new(
            session_id.to_owned(),
            frame_timestamp_ms,
            mosaics,
            complete_image_ascii,
        );
        self.frame_results.send(event).unwrap_or_default()
    }

    pub(super) fn subscribe_frame_results(&self) -> broadcast::Receiver<FrameResultsGql> {
        self.frame_results.subscribe()
    }
}
