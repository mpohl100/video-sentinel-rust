use async_graphql::{Enum, InputObject, SimpleObject};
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

#[derive(Clone, Debug, InputObject)]
#[graphql(rename_fields = "camelCase")]
pub struct CamSession {
    pub num_preview_frames_per_second: u16,
    pub preview_frame_width: u32,
    pub preview_output_mode: PreviewOutputMode,
    pub preview_num_retain_files: usize,
}

#[derive(Clone, Debug, SimpleObject)]
#[graphql(rename_fields = "camelCase")]
pub struct WebcamSession {
    pub session_id: String,
    pub device_id: String,
    pub preview_output_mode: PreviewOutputMode,
    pub active: bool,
    pub last_error: Option<String>,
    pub whep_url: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{CameraChange, CameraDevice, CameraDiscoveryEvent};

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
}
