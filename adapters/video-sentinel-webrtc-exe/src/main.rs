#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

mod frame_publisher;
mod rabbitmq_publisher;
mod whep_receiver;

use std::error::Error;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use async_graphql::http::{GraphQLPlaygroundConfig, playground_source};
use async_graphql_axum::{GraphQLRequest, GraphQLResponse, GraphQLSubscription};
use axum::Router;
use axum::extract::State;
use axum::response::Html;
use axum::routing::post;
use axum_server::tls_rustls::RustlsConfig;
use clap::{Parser, ValueEnum};
use tokio::sync::Mutex;

use frame_publisher::{ConsoleFramePublisher, FileFramePublisher, FrameResultPublisher};
use rabbitmq_publisher::RabbitMqFramePublisher;
use vs_graphql::graphql::{GraphqlAppState, VideoSentinelSchema, create_schema_with_state};
use vs_service::service::Service;
use vs_session_config::{SessionConfig, load_session_config};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "kebab-case")]
enum OutputMode {
    #[default]
    Graphql,
    Rabbitmq,
    Console,
    FilePerFrame,
    FilePerFrameWithJson,
}

#[derive(Parser)]
#[command(name = "video-sentinel-webrtc-exe")]
struct CliArgs {
    #[arg(long)]
    whep_url: String,

    #[arg(long)]
    config: PathBuf,

    #[arg(long, default_value_t = 8080)]
    graphql_port: u16,

    #[arg(long, value_enum, default_value = "graphql")]
    output: OutputMode,

    #[arg(long)]
    frame_width: Option<u32>,

    #[arg(long)]
    max_files: Option<usize>,

    #[arg(long)]
    frame_output_filename: Option<String>,

    #[arg(long)]
    rabbitmq_uri: Option<String>,

    #[arg(long, default_value = "video-sentinel.frame-results")]
    rabbitmq_exchange: String,

    #[arg(long)]
    rabbitmq_routing_key: Option<String>,

    #[arg(long = "ice-server")]
    ice_servers: Vec<String>,

    #[arg(long, requires = "turn_credential")]
    turn_username: Option<String>,

    #[arg(long, requires = "turn_username")]
    turn_credential: Option<String>,
}

#[tokio::main(flavor = "multi_thread", worker_threads = 4)]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let args = CliArgs::parse();
    validate_cli_args(&args)?;
    let whep_url = reqwest::Url::parse(&args.whep_url)?;
    if !matches!(whep_url.scheme(), "http" | "https") {
        return Err("WHEP URL must use http or https".into());
    }

    let config = load_session_config(&args.config)?;
    if matches!(config, SessionConfig::ThreeDTriangle { .. }) {
        return Err(
            "video-sentinel-webrtc-exe accepts only ordinary, eye, or object RGB sessions".into(),
        );
    }

    let session_id = config.id().to_owned();
    let mut service = Service::new();
    config.configure_service(&mut service)?;
    let service = Arc::new(Mutex::new(service));

    let common = (
        whep_url,
        args.ice_servers,
        args.turn_username.unwrap_or_default(),
        args.turn_credential.unwrap_or_default(),
        service,
        session_id,
    );

    match args.output {
        OutputMode::Graphql => {
            let graphql_state = GraphqlAppState::with_service(common.4.clone());
            let schema = create_schema_with_state(graphql_state.clone());
            let publisher = FrameResultPublisher::Graphql(graphql_state);
            let server = tokio::spawn(run_graphql_server(schema, args.graphql_port));
            tokio::select! {
                stream_result = whep_receiver::run_forever(
                    common.0,
                    common.1,
                    common.2,
                    common.3,
                    common.4,
                    publisher,
                    common.5,
                ) => stream_result.map_err(Into::into),
                server_result = server => match server_result {
                    Ok(Ok(())) => Err("GraphQL server stopped unexpectedly".into()),
                    Ok(Err(error)) => Err(error),
                    Err(error) => Err(format!("GraphQL server task failed: {error}").into()),
                }
            }
        }
        OutputMode::Rabbitmq => {
            let uri = args
                .rabbitmq_uri
                .or_else(|| std::env::var("RABBITMQ_URI").ok())
                .ok_or("RabbitMQ output requires --rabbitmq-uri or RABBITMQ_URI")?;
            let routing_key = args
                .rabbitmq_routing_key
                .unwrap_or_else(|| format!("frame-results.{}", common.5));
            let rabbitmq_publisher =
                RabbitMqFramePublisher::new(uri, args.rabbitmq_exchange, routing_key)?;
            whep_receiver::run_forever(
                common.0,
                common.1,
                common.2,
                common.3,
                common.4,
                FrameResultPublisher::RabbitMq(rabbitmq_publisher),
                common.5,
            )
            .await
            .map_err(Into::into)
        }
        OutputMode::Console => whep_receiver::run_forever(
            common.0,
            common.1,
            common.2,
            common.3,
            common.4,
            FrameResultPublisher::Console(ConsoleFramePublisher::default()),
            common.5,
        )
        .await
        .map_err(Into::into),
        OutputMode::FilePerFrame | OutputMode::FilePerFrameWithJson => {
            let publisher = FileFramePublisher::new(
                args.frame_output_filename
                    .clone()
                    .expect("validated frame output filename"),
                args.frame_width.expect("validated frame width"),
                args.max_files.expect("validated file count"),
                args.output == OutputMode::FilePerFrameWithJson,
            );
            whep_receiver::run_forever(
                common.0,
                common.1,
                common.2,
                common.3,
                common.4,
                FrameResultPublisher::Files(publisher),
                common.5,
            )
            .await
            .map_err(Into::into)
        }
    }
}

fn validate_cli_args(args: &CliArgs) -> Result<(), Box<dyn Error>> {
    let file_mode = matches!(
        args.output,
        OutputMode::FilePerFrame | OutputMode::FilePerFrameWithJson
    );
    if file_mode {
        if args.frame_width.is_none()
            || args.max_files.is_none()
            || args.frame_output_filename.is_none()
        {
            return Err(
                "per-frame output modes require --frame-width, --max-files, and --frame-output-filename"
                    .into(),
            );
        }
        if args.frame_width == Some(0) || args.max_files == Some(0) {
            return Err("--frame-width and --max-files must be positive".into());
        }
        let filename = args
            .frame_output_filename
            .as_deref()
            .expect("validated frame output filename");
        if filename.matches("{frame_index}").count() != 1 {
            return Err("--frame-output-filename must contain exactly one {frame_index}".into());
        }
        if PathBuf::from(filename)
            .extension()
            .and_then(|ext| ext.to_str())
            != Some("png")
        {
            return Err("--frame-output-filename must have a .png extension".into());
        }
    } else if args.frame_width.is_some()
        || args.max_files.is_some()
        || args.frame_output_filename.is_some()
    {
        return Err(
            "--frame-width, --max-files, and --frame-output-filename require a per-frame output mode"
                .into(),
        );
    }
    Ok(())
}

async fn run_graphql_server(
    schema: VideoSentinelSchema,
    port: u16,
) -> Result<(), Box<dyn Error + Send + Sync>> {
    let tls_config = build_tls_config().await?;
    let app = Router::new()
        .route("/graphql", post(graphql_handler).get(graphql_playground))
        .route_service("/graphql/ws", GraphQLSubscription::new(schema.clone()))
        .with_state(schema);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    println!(
        "GraphQL endpoint available at https://localhost:{port}/graphql (subscriptions: wss://localhost:{port}/graphql/ws)"
    );

    axum_server::bind_rustls(addr, tls_config)
        .serve(app.into_make_service())
        .await?;
    Ok(())
}

async fn build_tls_config() -> Result<RustlsConfig, Box<dyn Error + Send + Sync>> {
    let cert = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()])?;
    let cert_pem = cert.cert.pem().into_bytes();
    let key_pem = cert.signing_key.serialize_pem().into_bytes();
    Ok(RustlsConfig::from_pem(cert_pem, key_pem).await?)
}

async fn graphql_handler(
    State(schema): State<VideoSentinelSchema>,
    request: GraphQLRequest,
) -> GraphQLResponse {
    schema.execute(request.into_inner()).await.into()
}

async fn graphql_playground() -> Html<String> {
    Html(playground_source(
        GraphQLPlaygroundConfig::new("/graphql").subscription_endpoint("/graphql/ws"),
    ))
}

#[cfg(test)]
mod tests {
    use super::{CliArgs, OutputMode, validate_cli_args};
    use clap::Parser;

    #[test]
    fn graphql_remains_the_default_output() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-webrtc-exe",
            "--whep-url",
            "https://example.test/whep",
            "--config",
            "session.yaml",
        ])
        .unwrap();
        assert_eq!(args.output, OutputMode::Graphql);
    }

    #[test]
    fn rabbitmq_can_be_selected_as_the_output() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-webrtc-exe",
            "--whep-url",
            "https://example.test/whep",
            "--config",
            "session.yaml",
            "--output",
            "rabbitmq",
            "--rabbitmq-uri",
            "amqp://guest:guest@localhost:5672/%2f",
        ])
        .unwrap();
        assert_eq!(args.output, OutputMode::Rabbitmq);
    }

    #[test]
    fn console_can_be_selected_as_the_output() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-webrtc-exe",
            "--whep-url",
            "https://example.test/whep",
            "--config",
            "session.yaml",
            "--output",
            "console",
        ])
        .unwrap();
        assert_eq!(args.output, OutputMode::Console);
    }

    #[test]
    fn file_output_modes_require_valid_file_settings() {
        for (mode, expected_mode) in [
            ("file-per-frame", OutputMode::FilePerFrame),
            ("file-per-frame-with-json", OutputMode::FilePerFrameWithJson),
        ] {
            let args = CliArgs::try_parse_from([
                "video-sentinel-webrtc-exe",
                "--whep-url",
                "https://example.test/whep",
                "--config",
                "session.yaml",
                "--output",
                mode,
                "--frame-width",
                "320",
                "--max-files",
                "8",
                "--frame-output-filename",
                "/tmp/frames/frame-{frame_index}.png",
            ])
            .unwrap();
            assert_eq!(args.output, expected_mode);
            validate_cli_args(&args).unwrap();
        }

        let missing_settings = CliArgs::try_parse_from([
            "video-sentinel-webrtc-exe",
            "--whep-url",
            "https://example.test/whep",
            "--config",
            "session.yaml",
            "--output",
            "file-per-frame",
        ])
        .unwrap();
        assert!(validate_cli_args(&missing_settings).is_err());

        for (frame_width, max_files, filename) in [
            ("0", "8", "/tmp/frames/frame-{frame_index}.png"),
            ("320", "0", "/tmp/frames/frame-{frame_index}.png"),
            ("320", "8", "/tmp/frames/frame-{frame_index}.jpg"),
            ("320", "8", "/tmp/frames/frame.png"),
        ] {
            let args = CliArgs::try_parse_from([
                "video-sentinel-webrtc-exe",
                "--whep-url",
                "https://example.test/whep",
                "--config",
                "session.yaml",
                "--output",
                "file-per-frame",
                "--frame-width",
                frame_width,
                "--max-files",
                max_files,
                "--frame-output-filename",
                filename,
            ])
            .unwrap();
            assert!(validate_cli_args(&args).is_err());
        }

        let settings_for_console = CliArgs::try_parse_from([
            "video-sentinel-webrtc-exe",
            "--whep-url",
            "https://example.test/whep",
            "--config",
            "session.yaml",
            "--output",
            "console",
            "--frame-width",
            "320",
        ])
        .unwrap();
        assert!(validate_cli_args(&settings_for_console).is_err());
    }
}
