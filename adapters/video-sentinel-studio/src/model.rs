use async_graphql::{Enum, ID, InputObject, SimpleObject};
use clap::ValueEnum;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "lowercase")]
pub enum Platform {
    #[default]
    Auto,
    Linux,
    Windows,
    Macos,
}

impl Platform {
    pub fn backend(self) -> i32 {
        match self {
            Self::Auto => opencv::videoio::CAP_ANY,
            Self::Linux => opencv::videoio::CAP_V4L2,
            Self::Windows => opencv::videoio::CAP_MSMF,
            Self::Macos => opencv::videoio::CAP_AVFOUNDATION,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Macos => "macos",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PreviewOutputMode {
    #[graphql(name = "WEB_RTC")]
    WebRtc,
    #[graphql(name = "PNG_FILE")]
    PngFile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CaptureKind {
    #[graphql(name = "WEBCAM")]
    Webcam,
    #[graphql(name = "APP")]
    App,
    #[graphql(name = "DESKTOP")]
    Desktop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum, ValueEnum)]
#[value(rename_all = "kebab-case")]
pub enum LlmProvider {
    #[graphql(name = "OPENAI")]
    #[value(name = "openai")]
    OpenAi,
    #[graphql(name = "ANTHROPIC")]
    #[value(name = "anthropic")]
    Anthropic,
    #[graphql(name = "GEMINI")]
    #[value(name = "gemini")]
    Gemini,
    #[graphql(name = "DEEPSEEK")]
    #[value(name = "deepseek")]
    DeepSeek,
    #[graphql(name = "CEREBRAS")]
    #[value(name = "cerebras")]
    Cerebras,
    #[graphql(name = "HUGGING_FACE")]
    #[value(name = "hugging-face")]
    HuggingFace,
    #[graphql(name = "OPENROUTER")]
    #[value(name = "openrouter")]
    OpenRouter,
    #[graphql(name = "OLLAMA")]
    #[value(name = "ollama")]
    Ollama,
    #[graphql(name = "MISTRALRS")]
    #[value(name = "mistralrs")]
    MistralRs,
    #[graphql(name = "APPLE_FM")]
    #[value(name = "apple-fm")]
    AppleFoundationModels,
    #[graphql(name = "OPENAI_COMPATIBLE")]
    #[value(name = "openai-compatible")]
    OpenAiCompatible,
    #[graphql(name = "RESPONSES_API")]
    #[value(name = "responses-api")]
    ResponsesApi,
}

#[derive(Clone, InputObject)]
#[graphql(rename_fields = "camelCase")]
pub struct LlmConfigInput {
    pub provider: LlmProvider,
    pub model: Option<String>,
    pub base_url: Option<String>,
    pub api_key: Option<String>,
}

#[derive(Clone, Debug, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct LlmConfigStatus {
    pub configured: bool,
    pub provider: Option<LlmProvider>,
    pub model: Option<String>,
}

#[derive(Clone, Debug, PartialEq, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct LlmResponseEvent {
    pub session_id: String,
    pub source_uuid: ID,
    pub kind: CaptureKind,
    pub frame_index: i32,
    pub captured_at_ms: f64,
    pub response: Option<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct NothingChangedEvent {
    pub session_id: String,
    pub source_uuid: ID,
    pub kind: CaptureKind,
    pub frame_index: i32,
    pub captured_at_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SourceChange {
    Added,
    Removed,
    Updated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CameraChange {
    Added,
    Removed,
}

#[derive(Clone, Debug, PartialEq, Eq, SimpleObject, Serialize)]
#[serde(rename_all = "camelCase")]
#[graphql(rename_fields = "camelCase")]
pub struct CameraDevice {
    pub device_id: String,
    pub name: String,
}

#[derive(Clone, Debug, SimpleObject, Serialize)]
#[serde(rename_all = "camelCase")]
#[graphql(rename_fields = "camelCase")]
pub struct CameraDiscoveryEvent {
    pub change: CameraChange,
    pub device: CameraDevice,
}

#[derive(Clone, Debug, PartialEq, Eq, SimpleObject, Serialize)]
#[serde(rename_all = "camelCase")]
#[graphql(rename_fields = "camelCase")]
pub struct CaptureSource {
    pub uuid: ID,
    pub kind: CaptureKind,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, SimpleObject, Serialize)]
#[serde(rename_all = "camelCase")]
#[graphql(rename_fields = "camelCase")]
pub struct CaptureSourceDiscoveryEvent {
    pub change: SourceChange,
    pub source: CaptureSource,
}

#[derive(Clone, Debug, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct CaptureSourceStatus {
    pub kind: CaptureKind,
    pub supported: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug, InputObject)]
#[graphql(rename_fields = "camelCase")]
pub struct CamSession {
    pub kind: CaptureKind,
    pub uuid: ID,
    pub label: String,
    pub prompt: Option<String>,
    #[graphql(default = 0.0)]
    pub changed_area_threshold_percentage: f64,
    pub num_preview_frames_per_second: u16,
    pub preview_frame_width: u32,
    pub preview_output_mode: PreviewOutputMode,
    pub preview_num_retain_files: usize,
}

#[derive(Clone, Debug, InputObject)]
#[graphql(rename_fields = "camelCase")]
pub struct WebcamPreviewSettings {
    pub prompt: Option<String>,
    #[graphql(default = 0.0)]
    pub changed_area_threshold_percentage: f64,
    pub num_preview_frames_per_second: u16,
    pub preview_frame_width: u32,
    pub preview_output_mode: PreviewOutputMode,
    pub preview_num_retain_files: usize,
}

#[derive(Clone, Debug, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct PreviewArtifact {
    pub source_uuid: ID,
    pub kind: CaptureKind,
    pub label: String,
    pub path: String,
    pub frame_index: i32,
    pub captured_at_ms: f64,
}

#[derive(Clone, Debug, PartialEq, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct StudioFrameEvent {
    pub session_id: String,
    pub source_uuid: ID,
    pub kind: CaptureKind,
    pub frame_index: i32,
    pub captured_at_ms: f64,
    pub preview_path: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Enum, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PromptEventTransition {
    #[graphql(name = "INITIAL")]
    Initial,
    #[graphql(name = "CHANGED")]
    Changed,
}

#[derive(Clone, Debug, InputObject)]
#[graphql(rename_fields = "camelCase")]
pub struct PromptEventInput {
    pub monitor_id: ID,
    pub session_id: String,
    pub frame_index: i32,
    pub captured_at_ms: f64,
    pub transition: PromptEventTransition,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct PromptEvent {
    pub event_id: ID,
    pub monitor_id: ID,
    pub session_id: String,
    pub source_uuid: ID,
    pub kind: CaptureKind,
    pub frame_index: i32,
    pub captured_at_ms: f64,
    pub transition: PromptEventTransition,
    pub summary: String,
}

#[derive(Clone, Debug, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct CaptureSession {
    pub session_id: String,
    pub source_uuid: ID,
    pub kind: CaptureKind,
    pub label: String,
    pub preview_output_mode: PreviewOutputMode,
    pub active: bool,
    pub last_error: Option<String>,
    pub whep_url: Option<String>,
}

#[derive(Clone, Debug, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct WebcamSession {
    pub session_id: String,
    pub device_id: String,
    pub source_uuid: ID,
    pub kind: CaptureKind,
    pub label: String,
    pub preview_output_mode: PreviewOutputMode,
    pub active: bool,
    pub last_error: Option<String>,
    pub whep_url: Option<String>,
}

#[cfg(test)]
mod tests {
    use async_graphql::ID;

    use super::{
        CameraChange, CameraDevice, CameraDiscoveryEvent, CaptureKind, CaptureSource,
        CaptureSourceDiscoveryEvent, SourceChange,
    };

    #[test]
    fn discovery_event_serializes_only_the_fields_needed_to_select_a_camera() {
        let event = CameraDiscoveryEvent {
            change: CameraChange::Added,
            device: CameraDevice {
                device_id: "opencv/auto/0".to_owned(),
                name: "Camera 0".to_owned(),
            },
        };
        let value = serde_json::to_value(event).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "change": "ADDED",
                "device": {
                    "deviceId": "opencv/auto/0",
                    "name": "Camera 0"
                }
            })
        );
    }

    #[test]
    fn source_discovery_serializes_only_compact_source_identity() {
        let event = CaptureSourceDiscoveryEvent {
            change: SourceChange::Added,
            source: CaptureSource {
                uuid: ID::from("a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"),
                kind: CaptureKind::App,
                label: "Firefox: Project dashboard".to_owned(),
            },
        };
        let value = serde_json::to_value(event).unwrap();
        assert_eq!(
            value,
            serde_json::json!({
                "change": "ADDED",
                "source": {
                    "uuid": "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11",
                    "kind": "APP",
                    "label": "Firefox: Project dashboard"
                }
            })
        );
    }
}
