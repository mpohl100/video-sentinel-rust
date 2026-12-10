use crate::rabbitmq_publisher::RabbitMqFramePublisher;
use vs_graphql::graphql::GraphqlAppState;
use vs_service::service::{AsciiArt, EnrichedMosaic};

pub struct FrameResult {
    pub session_id: String,
    pub frame_timestamp_ms: i64,
    pub mosaics: Vec<EnrichedMosaic>,
    pub complete_image_ascii: Option<AsciiArt>,
}

#[derive(Clone)]
pub enum FrameResultPublisher {
    Graphql(GraphqlAppState),
    RabbitMq(RabbitMqFramePublisher),
}

impl FrameResultPublisher {
    pub async fn publish(&self, frame: FrameResult) -> Result<(), String> {
        match self {
            Self::Graphql(state) => {
                let _ = state.publish_frame_results(
                    &frame.session_id,
                    frame.frame_timestamp_ms,
                    frame.mosaics,
                    frame.complete_image_ascii,
                );
                Ok(())
            }
            Self::RabbitMq(publisher) => publisher.publish(frame).await,
        }
    }
}
