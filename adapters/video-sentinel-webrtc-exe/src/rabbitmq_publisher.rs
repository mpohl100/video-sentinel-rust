use std::time::Duration;

use lapin::options::{BasicPublishOptions, ConfirmSelectOptions, ExchangeDeclareOptions};
use lapin::types::FieldTable;
use lapin::{
    BasicProperties, Channel, Confirmation, Connection, ConnectionProperties, ExchangeKind,
};
use serde::Serialize;
use tokio::sync::mpsc;
use tokio::time::sleep;
use uuid::Uuid;
use vs_graphql::graphql::{AsciiArtGql, EnrichedMosaicGql};

use crate::frame_publisher::FrameResult;

const PUBLISH_QUEUE_CAPACITY: usize = 64;
const INITIAL_RETRY_DELAY: Duration = Duration::from_secs(1);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(30);
const FRAME_RESULT_SCHEMA_VERSION: u16 = 1;

#[derive(Clone)]
pub struct RabbitMqFramePublisher {
    sender: mpsc::Sender<PendingPublication>,
}

struct PendingPublication {
    message_id: String,
    payload: Vec<u8>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FrameResultEnvelope<Mosaics> {
    schema_version: u16,
    message_id: String,
    session_id: String,
    frame_timestamp_ms: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    complete_image_ascii: Option<AsciiArtGql>,
    mosaics: Mosaics,
}

impl RabbitMqFramePublisher {
    pub fn new(uri: String, exchange: String, routing_key: String) -> Result<Self, String> {
        uri.parse::<lapin::uri::AMQPUri>()
            .map_err(|_| "invalid RabbitMQ URI; expected an amqp:// or amqps:// URI".to_owned())?;
        let (sender, receiver) = mpsc::channel(PUBLISH_QUEUE_CAPACITY);
        tokio::spawn(publish_forever(uri, exchange, routing_key, receiver));
        Ok(Self { sender })
    }

    pub async fn publish(&self, frame: FrameResult) -> Result<(), String> {
        let message_id = Uuid::new_v4().to_string();
        let mosaics: Vec<EnrichedMosaicGql> = frame.mosaics.into_iter().map(Into::into).collect();
        let payload = serialize_frame_result(
            message_id.clone(),
            frame.session_id,
            frame.frame_timestamp_ms,
            mosaics,
            frame.complete_image_ascii.map(Into::into),
        )
        .map_err(|error| format!("failed to serialize RabbitMQ frame result: {error}"))?;

        self.sender
            .send(PendingPublication {
                message_id,
                payload,
            })
            .await
            .map_err(|_| "RabbitMQ publisher task stopped unexpectedly".to_owned())
    }
}

fn serialize_frame_result<Mosaics: Serialize>(
    message_id: String,
    session_id: String,
    frame_timestamp_ms: i64,
    mosaics: Mosaics,
    complete_image_ascii: Option<AsciiArtGql>,
) -> Result<Vec<u8>, serde_json::Error> {
    serde_json::to_vec(&FrameResultEnvelope {
        schema_version: FRAME_RESULT_SCHEMA_VERSION,
        message_id,
        session_id,
        frame_timestamp_ms,
        complete_image_ascii,
        mosaics,
    })
}

async fn publish_forever(
    uri: String,
    exchange: String,
    routing_key: String,
    mut receiver: mpsc::Receiver<PendingPublication>,
) {
    let mut connection_and_channel = None;
    let mut pending = None;
    let mut retry_delay = INITIAL_RETRY_DELAY;

    loop {
        if connection_and_channel.is_none() {
            if let Ok(connection) = connect(&uri, &exchange).await {
                connection_and_channel = Some(connection);
                retry_delay = INITIAL_RETRY_DELAY;
            } else {
                eprintln!(
                    "RabbitMQ connection failed; broker URI details are withheld; retrying after {retry_delay:?}"
                );
                sleep(retry_delay).await;
                retry_delay = retry_delay.saturating_mul(2).min(MAX_RETRY_DELAY);
                continue;
            }
        }

        if pending.is_none() {
            pending = receiver.recv().await;
            if pending.is_none() {
                return;
            }
        }

        let Some((_, channel)) = connection_and_channel.as_ref() else {
            continue;
        };
        let Some(publication) = pending.as_ref() else {
            continue;
        };
        if publish_confirmed(channel, &exchange, &routing_key, publication)
            .await
            .is_ok()
        {
            pending = None;
            retry_delay = INITIAL_RETRY_DELAY;
        } else {
            eprintln!(
                "RabbitMQ publish was not confirmed or was unroutable; retrying the same message after {retry_delay:?}"
            );
            connection_and_channel = None;
            sleep(retry_delay).await;
            retry_delay = retry_delay.saturating_mul(2).min(MAX_RETRY_DELAY);
        }
    }
}

async fn connect(exchange_uri: &str, exchange: &str) -> Result<(Connection, Channel), ()> {
    let connection = Connection::connect(exchange_uri, ConnectionProperties::default())
        .await
        .map_err(|_| ())?;
    let channel = connection.create_channel().await.map_err(|_| ())?;
    channel
        .exchange_declare(
            exchange.to_owned().into(),
            ExchangeKind::Topic,
            ExchangeDeclareOptions {
                durable: true,
                ..ExchangeDeclareOptions::default()
            },
            FieldTable::default(),
        )
        .await
        .map_err(|_| ())?;
    channel
        .confirm_select(ConfirmSelectOptions::default())
        .await
        .map_err(|_| ())?;
    Ok((connection, channel))
}

async fn publish_confirmed(
    channel: &Channel,
    exchange: &str,
    routing_key: &str,
    publication: &PendingPublication,
) -> Result<(), ()> {
    let confirm = channel
        .basic_publish(
            exchange.to_owned().into(),
            routing_key.to_owned().into(),
            BasicPublishOptions {
                mandatory: true,
                ..BasicPublishOptions::default()
            },
            &publication.payload,
            BasicProperties::default()
                .with_content_type("application/json".into())
                .with_delivery_mode(2)
                .with_message_id(publication.message_id.clone().into()),
        )
        .await
        .map_err(|_| ())?;
    match confirm.await.map_err(|_| ())? {
        Confirmation::Ack(None) => Ok(()),
        Confirmation::Ack(Some(_)) | Confirmation::Nack(_) | Confirmation::NotRequested => Err(()),
    }
}

#[cfg(test)]
mod tests {
    use super::{RabbitMqFramePublisher, serialize_frame_result};
    use std::collections::BTreeMap;
    use vs_core::math::Vec2D;
    use vs_core::mosaics::Results;
    use vs_core::slices::{Color, Rectangle};
    use vs_graphql::graphql::{AsciiArtGql, EnrichedMosaicGql};
    use vs_service::service::{
        AsciiArt, Circle, EnrichedMosaic, Point, RgbColor, Slice, SliceLine,
    };

    #[test]
    fn one_envelope_contains_the_timestamp_and_all_enriched_mosaics() {
        let mosaics: Vec<EnrichedMosaicGql> =
            vec![enriched_mosaic("first"), enriched_mosaic("second")]
                .into_iter()
                .map(EnrichedMosaicGql::from)
                .collect::<Vec<_>>();
        let payload = serialize_frame_result(
            "frame-id".to_owned(),
            "session-a".to_owned(),
            1_234,
            mosaics,
            Some(AsciiArtGql::from(AsciiArt {
                ascii_str: "whole".to_owned(),
                color_map: BTreeMap::new(),
            })),
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_slice(&payload).unwrap();

        assert_eq!(value["schemaVersion"], 1);
        assert_eq!(value["messageId"], "frame-id");
        assert_eq!(value["sessionId"], "session-a");
        assert_eq!(value["frameTimestampMs"], 1_234);
        assert_eq!(value["completeImageAscii"]["asciiStr"], "whole");
        assert_eq!(value["mosaics"].as_array().unwrap().len(), 2);
        let first = &value["mosaics"][0];
        for field in [
            "boundingBox",
            "boundingCircle",
            "color",
            "label",
            "area",
            "centerOfMass",
            "sliceMatrix",
            "averageColor",
            "asciiArt",
            "results",
        ] {
            assert!(first.get(field).is_some(), "missing mosaic field {field}");
        }
        assert_eq!(first["label"], "first");
        assert_eq!(value["mosaics"][1]["label"], "second");
        assert_eq!(first["boundingBox"]["topLeft"]["x"], 1.0);
        assert_eq!(first["boundingBox"]["topLeft"]["z"], 0.0);
        assert_eq!(first["color"], "RED");
        assert_eq!(first["sliceMatrix"][0]["slices"][0]["start"]["x"], 1.0);
        assert_eq!(first["results"], "ABSOLUTE");
        assert_eq!(first["asciiArt"]["asciiStr"], "a");
        assert_eq!(first["asciiArt"]["colorMap"]["a"]["red"], 12);
    }

    #[test]
    fn rejects_invalid_broker_uris_without_starting_a_worker() {
        assert!(
            RabbitMqFramePublisher::new(
                "not-a-rabbit-uri".to_owned(),
                "exchange".to_owned(),
                "routing-key".to_owned(),
            )
            .is_err()
        );
    }

    fn enriched_mosaic(label: &str) -> EnrichedMosaic {
        EnrichedMosaic {
            uuid: uuid::Uuid::new_v4(),
            mosaic_type: vs_service::service::MosaicType::Mosaic,
            bounding_box: Rectangle::new(Vec2D::new(1.0, 2.0), Vec2D::new(3.0, 4.0)),
            bounding_circle: Circle {
                center: Vec2D::new(2.0, 3.0),
                radius: 2.0,
            },
            color: Color::Red,
            label: Some(label.to_owned()),
            area: 9.0,
            center_of_mass: Vec2D::new(2.0, 3.0),
            slice_matrix: vec![SliceLine {
                slices: vec![Slice {
                    start: Point { x: 1.0, y: 2.0 },
                    end: Point { x: 3.0, y: 2.0 },
                    average_color: Some(RgbColor {
                        red: 12,
                        green: 34,
                        blue: 56,
                    }),
                }],
                line_number: 1,
            }],
            average_color: RgbColor {
                red: 12,
                green: 34,
                blue: 56,
            },
            ascii_art: Some(AsciiArt {
                ascii_str: "a".to_owned(),
                color_map: BTreeMap::from([(
                    'a',
                    RgbColor {
                        red: 12,
                        green: 34,
                        blue: 56,
                    },
                )]),
            }),
            results: Results::Absolute,
            sub_mosaics: Vec::new(),
        }
    }
}
