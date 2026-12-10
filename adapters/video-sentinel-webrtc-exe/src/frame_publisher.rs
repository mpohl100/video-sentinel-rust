use std::io::{self, Write};
use std::sync::{Arc, Mutex};

use crate::rabbitmq_publisher::RabbitMqFramePublisher;
use serde::Serialize;
use vs_graphql::graphql::GraphqlAppState;
use vs_graphql::graphql::{AsciiArtGql, EnrichedMosaicGql};
use vs_service::service::{AsciiArt, EnrichedMosaic};

#[derive(Clone, Default)]
pub struct ConsoleFramePublisher {
    next_frame_index: Arc<Mutex<usize>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConsoleFrameEnvelope {
    frame_index: usize,
    timestamp_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    complete_image_ascii: Option<AsciiArtGql>,
    mosaics: Vec<EnrichedMosaicGql>,
}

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
    Console(ConsoleFramePublisher),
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
            Self::Console(publisher) => publisher.publish(frame),
        }
    }
}

impl ConsoleFramePublisher {
    fn publish(&self, frame: FrameResult) -> Result<(), String> {
        let mut next_frame_index = self
            .next_frame_index
            .lock()
            .map_err(|_| "console frame index lock was poisoned".to_owned())?;
        let output = serialize_next_frame_record(&mut next_frame_index, frame)?;
        writeln!(io::stdout().lock(), "{output}")
            .map_err(|error| format!("failed to write console frame result: {error}"))
    }
}

fn serialize_next_frame_record(
    next_frame_index: &mut usize,
    frame: FrameResult,
) -> Result<String, String> {
    let frame_index = *next_frame_index;
    let next_index = frame_index
        .checked_add(1)
        .ok_or_else(|| "console frame index overflowed".to_owned())?;
    let output = serialize_console_frame(
        frame_index,
        Some(frame.frame_timestamp_ms),
        frame.mosaics.into_iter().map(Into::into).collect(),
        frame.complete_image_ascii.map(Into::into),
    )
    .map_err(|error| format!("failed to serialize console frame result: {error}"))?;
    *next_frame_index = next_index;
    Ok(output)
}

fn serialize_console_frame(
    frame_index: usize,
    timestamp_ms: Option<i64>,
    mosaics: Vec<EnrichedMosaicGql>,
    complete_image_ascii: Option<AsciiArtGql>,
) -> Result<String, serde_json::Error> {
    serde_json::to_string(&ConsoleFrameEnvelope {
        frame_index,
        timestamp_ms,
        complete_image_ascii,
        mosaics,
    })
}

#[cfg(test)]
mod tests {
    use super::{FrameResult, serialize_console_frame, serialize_next_frame_record};
    use std::collections::BTreeMap;
    use vs_graphql::graphql::AsciiArtGql;
    use vs_service::service::AsciiArt;

    #[test]
    fn console_record_matches_the_cli_envelope_with_full_frame_ascii() {
        let output = serialize_console_frame(
            7,
            Some(123),
            Vec::new(),
            Some(AsciiArtGql::from(AsciiArt {
                ascii_str: "whole".to_owned(),
                color_map: BTreeMap::new(),
            })),
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();

        assert_eq!(
            value,
            serde_json::json!({
                "frameIndex": 7,
                "timestampMs": 123,
                "completeImageAscii": {
                    "asciiStr": "whole",
                    "colorMap": {}
                },
                "mosaics": []
            })
        );
    }

    #[test]
    fn console_records_use_sequential_indices_and_omit_missing_full_frame_ascii() {
        let mut next_frame_index = 0;
        let first = serde_json::from_str::<serde_json::Value>(
            &serialize_next_frame_record(&mut next_frame_index, frame(12)).unwrap(),
        )
        .unwrap();
        let second = serde_json::from_str::<serde_json::Value>(
            &serialize_next_frame_record(&mut next_frame_index, frame(24)).unwrap(),
        )
        .unwrap();

        assert_eq!(first["frameIndex"], 0);
        assert_eq!(first["timestampMs"], 12);
        assert_eq!(first["mosaics"], serde_json::json!([]));
        assert!(first.get("completeImageAscii").is_none());
        assert_eq!(second["frameIndex"], 1);
        assert_eq!(second["timestampMs"], 24);
    }

    fn frame(frame_timestamp_ms: i64) -> FrameResult {
        FrameResult {
            session_id: "session".to_owned(),
            frame_timestamp_ms,
            mosaics: Vec::new(),
            complete_image_ascii: None,
        }
    }
}
