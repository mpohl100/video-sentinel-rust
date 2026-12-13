use lapin::options::{BasicPublishOptions, ConfirmSelectOptions, ExchangeDeclareOptions};
use lapin::types::FieldTable;
use lapin::{
    BasicProperties, Channel, Confirmation, Connection, ConnectionProperties, ExchangeKind,
};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

use crate::model::CaptureSourceDiscoveryEvent;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
#[value(rename_all = "kebab-case")]
pub enum EventOutputMode {
    #[default]
    GraphqlSubscription,
    #[value(name = "rabbitmq")]
    RabbitMq,
    ConsoleOut,
}

pub async fn start_event_output(
    mode: EventOutputMode,
    mut receiver: broadcast::Receiver<CaptureSourceDiscoveryEvent>,
    rabbitmq_uri: Option<String>,
    exchange: String,
) -> Result<Option<JoinHandle<Result<(), String>>>, String> {
    match mode {
        EventOutputMode::GraphqlSubscription => Ok(None),
        EventOutputMode::ConsoleOut => Ok(Some(tokio::spawn(async move {
            loop {
                let event = receive_event(&mut receiver).await?;
                let json = serde_json::to_string(&event).map_err(|error| {
                    format!("failed to serialize capture-source event: {error}")
                })?;
                println!("{json}");
            }
        }))),
        EventOutputMode::RabbitMq => {
            let uri = rabbitmq_uri
                .ok_or_else(|| "--rabbitmq-uri is required for rabbitmq output".to_owned())?;
            uri.parse::<lapin::uri::AMQPUri>()
                .map_err(|_| "invalid RabbitMQ URI; expected amqp:// or amqps://".to_owned())?;
            let connection = Connection::connect(&uri, ConnectionProperties::default())
                .await
                .map_err(|_| {
                    "failed to connect to RabbitMQ; broker URI details are withheld".to_owned()
                })?;
            let channel = connection
                .create_channel()
                .await
                .map_err(|error| format!("failed to create RabbitMQ channel: {error}"))?;
            channel
                .exchange_declare(
                    exchange.clone().into(),
                    ExchangeKind::Topic,
                    ExchangeDeclareOptions {
                        durable: true,
                        ..ExchangeDeclareOptions::default()
                    },
                    FieldTable::default(),
                )
                .await
                .map_err(|error| format!("failed to declare RabbitMQ exchange: {error}"))?;
            channel
                .confirm_select(ConfirmSelectOptions::default())
                .await
                .map_err(|error| format!("failed to enable RabbitMQ confirms: {error}"))?;
            Ok(Some(tokio::spawn(async move {
                publish_events(&channel, &exchange, &mut receiver).await
            })))
        }
    }
}

async fn publish_events(
    channel: &Channel,
    exchange: &str,
    receiver: &mut broadcast::Receiver<CaptureSourceDiscoveryEvent>,
) -> Result<(), String> {
    loop {
        let event = receive_event(receiver).await?;
        let payload = serde_json::to_vec(&event)
            .map_err(|error| format!("failed to serialize capture-source event: {error}"))?;
        let confirmation = channel
            .basic_publish(
                exchange.to_owned().into(),
                "capture.source.discovery".into(),
                BasicPublishOptions {
                    mandatory: true,
                    ..BasicPublishOptions::default()
                },
                &payload,
                BasicProperties::default()
                    .with_content_type("application/json".into())
                    .with_delivery_mode(2),
            )
            .await
            .map_err(|error| format!("failed to publish capture-source event: {error}"))?
            .await
            .map_err(|error| format!("RabbitMQ capture-source event was not confirmed: {error}"))?;
        if !matches!(confirmation, Confirmation::Ack(None)) {
            return Err("RabbitMQ did not confirm or route a capture-source event".to_owned());
        }
    }
}

async fn receive_event(
    receiver: &mut broadcast::Receiver<CaptureSourceDiscoveryEvent>,
) -> Result<CaptureSourceDiscoveryEvent, String> {
    match receiver.recv().await {
        Ok(event) => Ok(event),
        Err(broadcast::error::RecvError::Lagged(count)) => Err(format!(
            "capture-source event output lagged and missed {count} event(s)"
        )),
        Err(broadcast::error::RecvError::Closed) => {
            Err("capture-source event channel closed unexpectedly".to_owned())
        }
    }
}
