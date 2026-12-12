use std::collections::VecDeque;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::rabbitmq_publisher::RabbitMqFramePublisher;
use serde::Serialize;
use vs_core::slices::WrappedRgbImage;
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
    pub image: WrappedRgbImage,
    pub mosaics: Vec<EnrichedMosaic>,
    pub complete_image_ascii: Option<AsciiArt>,
}

#[derive(Clone)]
pub struct FileFramePublisher {
    state: Arc<Mutex<FileFrameState>>,
}

struct FileFrameState {
    filename_template: String,
    frame_width: u32,
    max_files: usize,
    include_json: bool,
    next_frame_index: usize,
    recent_outputs: VecDeque<(PathBuf, Option<PathBuf>)>,
}

#[derive(Clone)]
pub enum FrameResultPublisher {
    Graphql(GraphqlAppState),
    RabbitMq(RabbitMqFramePublisher),
    Console(ConsoleFramePublisher),
    Files(FileFramePublisher),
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
            Self::Files(publisher) => publisher.publish(frame),
        }
    }
}

impl FileFramePublisher {
    pub fn new(
        filename_template: String,
        frame_width: u32,
        max_files: usize,
        include_json: bool,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(FileFrameState {
                filename_template,
                frame_width,
                max_files,
                include_json,
                next_frame_index: 0,
                recent_outputs: VecDeque::new(),
            })),
        }
    }

    fn publish(&self, frame: FrameResult) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "per-frame file output lock was poisoned".to_owned())?;
        let frame_index = state.next_frame_index;
        let next_frame_index = frame_index
            .checked_add(1)
            .ok_or_else(|| "per-frame output index overflowed".to_owned())?;
        let png_path = PathBuf::from(
            state
                .filename_template
                .replace("{frame_index}", &frame_index.to_string()),
        );
        let json_path = state.include_json.then(|| png_path.with_extension("json"));
        let FrameResult {
            frame_timestamp_ms,
            image,
            mosaics,
            complete_image_ascii,
            ..
        } = frame;
        let json = if state.include_json {
            Some(
                serialize_console_frame(
                    frame_index,
                    Some(frame_timestamp_ms),
                    mosaics.into_iter().map(Into::into).collect(),
                    complete_image_ascii.map(Into::into),
                )
                .map_err(|error| format!("failed to serialize per-frame JSON output: {error}"))?,
            )
        } else {
            None
        };
        let resized_image = image
            .resize_to_width(state.frame_width)
            .map_err(|error| format!("failed to resize decoded frame {frame_index}: {error}"))?;
        resized_image
            .save_to_file(path_as_str(&png_path)?)
            .map_err(|error| {
                format!("failed to write PNG frame {}: {error}", png_path.display())
            })?;
        if let (Some(path), Some(contents)) = (&json_path, json) {
            fs::write(path, contents).map_err(|error| {
                format!("failed to write frame JSON {}: {error}", path.display())
            })?;
        }

        state.recent_outputs.push_back((png_path, json_path));
        if state.recent_outputs.len() > state.max_files {
            let (old_png_path, old_json_path) = state
                .recent_outputs
                .pop_front()
                .expect("oldest output exists after capacity is exceeded");
            fs::remove_file(&old_png_path).map_err(|error| {
                format!(
                    "failed to remove old PNG {}: {error}",
                    old_png_path.display()
                )
            })?;
            if let Some(old_json_path) = old_json_path {
                fs::remove_file(&old_json_path).map_err(|error| {
                    format!(
                        "failed to remove old frame JSON {}: {error}",
                        old_json_path.display()
                    )
                })?;
            }
        }
        state.next_frame_index = next_frame_index;
        Ok(())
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

fn path_as_str(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("output path is not valid UTF-8: {}", path.display()))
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
    use super::{
        FileFramePublisher, FrameResult, serialize_console_frame, serialize_next_frame_record,
    };
    use std::collections::BTreeMap;
    use std::fs;
    use vs_core::slices::WrappedRgbImage;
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

    #[test]
    fn file_publisher_resizes_rolls_and_writes_console_json_envelopes() {
        let output_dir = tempfile::tempdir().unwrap();
        let filename_template = output_dir
            .path()
            .join("frame-{frame_index}.png")
            .to_string_lossy()
            .into_owned();
        let publisher = FileFramePublisher::new(filename_template, 2, 1, true);

        publisher.publish(frame(100)).unwrap();
        publisher.clone().publish(frame(200)).unwrap();

        let old_png = output_dir.path().join("frame-0.png");
        let old_json = output_dir.path().join("frame-0.json");
        let png_path = output_dir.path().join("frame-1.png");
        let json_path = output_dir.path().join("frame-1.json");
        assert!(!old_png.exists());
        assert!(!old_json.exists());
        let image = WrappedRgbImage::from_file(png_path.to_str().unwrap()).unwrap();
        assert_eq!((image.width(), image.height()), (2, 1));
        assert_eq!(image.get_pixel(0, 0), [10, 20, 30]);
        let json = fs::read_to_string(json_path).unwrap();
        assert_eq!(
            json,
            serialize_console_frame(1, Some(200), Vec::new(), None).unwrap()
        );
    }

    #[test]
    fn file_publisher_can_write_png_only() {
        let output_dir = tempfile::tempdir().unwrap();
        let filename_template = output_dir
            .path()
            .join("frame-{frame_index}.png")
            .to_string_lossy()
            .into_owned();
        let publisher = FileFramePublisher::new(filename_template, 4, 2, false);

        publisher.publish(frame(100)).unwrap();

        assert!(output_dir.path().join("frame-0.png").exists());
        assert!(!output_dir.path().join("frame-0.json").exists());
    }

    fn frame(frame_timestamp_ms: i64) -> FrameResult {
        FrameResult {
            session_id: "session".to_owned(),
            frame_timestamp_ms,
            image: WrappedRgbImage::new_with_color(4, 2, [10, 20, 30]),
            mosaics: Vec::new(),
            complete_image_ascii: None,
        }
    }
}
