#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

mod auto_stream;
mod camera;
mod control;
mod event_output;
mod llm;
mod model;
mod screen_capture;
mod state;
mod whip;

use std::error::Error;
use std::fs;
use std::future::IntoFuture;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;

use async_graphql::http::{GraphQLPlaygroundConfig, playground_source};
use async_graphql_axum::{GraphQLRequest, GraphQLResponse, GraphQLSubscription};
use axum::Router;
use axum::extract::State;
use axum::response::Html;
use axum::routing::post;
use clap::Parser;
use tokio::net::TcpListener;

use control::{StudioSchema, create_schema};
use event_output::{EventOutputMode, start_event_output};
use model::{LlmConfigInput, LlmProvider, Platform};
use state::{StudioState, start_capture_source_discovery};

#[derive(Parser)]
#[command(name = "video-sentinel-studio")]
struct CliArgs {
    #[arg(long, default_value_t = 8082)]
    port: u16,

    #[arg(long, default_value_t = 8)]
    camera_index_limit: u32,

    #[arg(long, value_enum, default_value = "auto")]
    platform: Platform,

    #[arg(long, value_enum, default_value = "graphql-subscription")]
    output_mode: EventOutputMode,

    #[arg(long)]
    rabbitmq_uri: Option<String>,

    #[arg(long, default_value = "video-sentinel.capture-source-discovery")]
    rabbitmq_exchange: String,

    #[arg(long, default_value = "video-sentinel-previews")]
    preview_directory: PathBuf,

    /// Automatically capture previews for all discovered sources.
    #[arg(long)]
    auto_stream: bool,

    #[arg(long = "ice-server")]
    ice_servers: Vec<String>,

    #[arg(long, requires = "turn_credential")]
    turn_username: Option<String>,

    #[arg(long, requires = "turn_username")]
    turn_credential: Option<String>,

    #[arg(long, value_enum)]
    llm_provider: Option<LlmProvider>,

    #[arg(long, requires = "llm_provider")]
    llm_model: Option<String>,

    #[arg(long, requires = "llm_provider")]
    llm_base_url: Option<String>,

    #[arg(long, requires = "llm_provider")]
    llm_api_key: Option<String>,
}

#[tokio::main]
async fn main() {
    if let Err(error) = run().await {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let args = CliArgs::parse();
    validate_args(&args)?;

    let llm_config = args.llm_provider.map(|provider| LlmConfigInput {
        provider,
        model: args.llm_model.clone(),
        base_url: args.llm_base_url.clone(),
        api_key: args.llm_api_key.clone(),
    });
    fs::create_dir_all(&args.preview_directory)?;
    let preview_directory = fs::canonicalize(args.preview_directory)?;
    let state = StudioState::new(
        args.platform,
        args.camera_index_limit,
        preview_directory,
        args.ice_servers,
        args.turn_username.unwrap_or_default(),
        args.turn_credential.unwrap_or_default(),
        args.auto_stream,
    );
    state
        .configure_llm(llm_config)
        .await
        .map_err(|error| format!("failed to configure LLM: {error}"))?;
    let mut event_output = start_event_output(
        args.output_mode,
        state.subscribe_discovery(),
        args.rabbitmq_uri,
        args.rabbitmq_exchange,
    )
    .await?;
    let schema = create_schema(state.clone());
    let app = Router::new()
        .route("/graphql", post(graphql_handler).get(graphql_playground))
        .route_service("/graphql/ws", GraphQLSubscription::new(schema.clone()))
        .with_state(schema);

    let address = SocketAddr::new(Ipv4Addr::LOCALHOST.into(), args.port);
    let listener = TcpListener::bind(address).await?;
    eprintln!("Video Sentinel Studio GraphQL: http://{address}/graphql");
    let mut auto_stream = args
        .auto_stream
        .then(|| auto_stream::start(state.clone(), state.subscribe_discovery()));
    let discovery = start_capture_source_discovery(state);
    let server = axum::serve(listener, app).into_future();
    tokio::pin!(server);

    let mut auto_stream_finished = false;
    let result = tokio::select! {
        result = &mut server => result.map_err(Box::<dyn Error>::from),
        output = async {
            match &mut event_output {
                Some(task) => task.await,
                None => std::future::pending().await,
            }
        } => match output {
            Ok(Ok(())) => Err("capture-source event output stopped unexpectedly".into()),
            Ok(Err(error)) => Err(error.into()),
            Err(error) => Err(format!("camera event output task failed: {error}").into()),
        },
        output = async {
            match &mut auto_stream {
                Some((_, task)) => task.await,
                None => std::future::pending().await,
            }
        } => {
            auto_stream_finished = true;
            match output {
                Ok(Ok(())) => Err("auto-stream manager stopped unexpectedly".into()),
                Ok(Err(error)) => Err(format!("auto-stream manager failed: {error}").into()),
                Err(error) => Err(format!("auto-stream manager failed: {error}").into()),
            }
        }
    };

    discovery.abort();
    if let Some((stop, task)) = auto_stream.filter(|_| !auto_stream_finished) {
        let _ = stop.send(());
        task.await
            .map_err(|error| format!("auto-stream manager failed: {error}"))?
            .map_err(|error| format!("auto-stream manager failed: {error}"))?;
    }
    result
}

fn validate_args(args: &CliArgs) -> Result<(), Box<dyn Error>> {
    if !(1..=256).contains(&args.camera_index_limit) {
        return Err("--camera-index-limit must be between 1 and 256".into());
    }
    if args.output_mode == EventOutputMode::RabbitMq && args.rabbitmq_uri.is_none() {
        return Err("--rabbitmq-uri is required for rabbitmq output".into());
    }
    if args.output_mode != EventOutputMode::RabbitMq && args.rabbitmq_uri.is_some() {
        return Err("--rabbitmq-uri is only valid with --output-mode rabbitmq".into());
    }
    if args.turn_username.is_some() && args.ice_servers.is_empty() {
        return Err(
            "--turn-username and --turn-credential require at least one --ice-server".into(),
        );
    }
    if let Some(provider) = args.llm_provider {
        llm::validate_input(&LlmConfigInput {
            provider,
            model: args.llm_model.clone(),
            base_url: args.llm_base_url.clone(),
            api_key: args.llm_api_key.clone(),
        })?;
    } else if args.llm_model.is_some() || args.llm_base_url.is_some() || args.llm_api_key.is_some()
    {
        return Err("--llm-provider is required with other --llm-* options".into());
    }
    let requested_os = match args.platform {
        Platform::Auto => None,
        Platform::Linux => Some("linux"),
        Platform::Windows => Some("windows"),
        Platform::Macos => Some("macos"),
    };
    let current_os = if cfg!(target_os = "linux") {
        "linux"
    } else if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "unsupported"
    };
    if requested_os.is_some_and(|platform| platform != current_os) {
        return Err(format!(
            "--platform {} is not supported by this {} build",
            requested_os.unwrap_or_default(),
            current_os
        )
        .into());
    }
    Ok(())
}

async fn graphql_handler(
    State(schema): State<StudioSchema>,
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
    use super::{CliArgs, LlmProvider};
    use clap::Parser;

    #[test]
    fn auto_stream_is_opt_in() {
        assert!(!CliArgs::try_parse_from(["studio"]).unwrap().auto_stream);
        assert!(
            CliArgs::try_parse_from(["studio", "--auto-stream"])
                .unwrap()
                .auto_stream
        );
    }

    #[test]
    fn llm_provider_options_are_accepted_at_startup() {
        let args = CliArgs::try_parse_from([
            "studio",
            "--llm-provider",
            "openai-compatible",
            "--llm-model",
            "vision-model",
            "--llm-base-url",
            "http://localhost:8000/v1",
        ])
        .unwrap();
        assert_eq!(args.llm_provider, Some(LlmProvider::OpenAiCompatible));
        assert_eq!(args.llm_model.as_deref(), Some("vision-model"));
    }

    #[test]
    fn llm_options_require_a_provider() {
        assert!(CliArgs::try_parse_from(["studio", "--llm-api-key", "test-key"]).is_err());
    }
}
