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
    output: FileFrameOutput,
    frame_width: u32,
    mosaic_pngs_from_source: bool,
    max_files: usize,
    next_frame_index: usize,
    recent_outputs: VecDeque<RetainedFrameOutput>,
}

enum FileFrameOutput {
    Files {
        filename_template: String,
        include_json: bool,
    },
    Directory {
        directory_template: String,
    },
}

enum RetainedFrameOutput {
    Files {
        png_path: PathBuf,
        json_path: Option<PathBuf>,
    },
    Directory(PathBuf),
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
                output: FileFrameOutput::Files {
                    filename_template,
                    include_json,
                },
                frame_width,
                mosaic_pngs_from_source: false,
                max_files,
                next_frame_index: 0,
                recent_outputs: VecDeque::new(),
            })),
        }
    }

    pub fn new_directory(
        directory_template: String,
        frame_width: u32,
        max_files: usize,
        mosaic_pngs_from_source: bool,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(FileFrameState {
                output: FileFrameOutput::Directory { directory_template },
                frame_width,
                mosaic_pngs_from_source,
                max_files,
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
        let FrameResult {
            frame_timestamp_ms,
            image,
            mosaics,
            complete_image_ascii,
            ..
        } = frame;
        let is_directory = matches!(&state.output, FileFrameOutput::Directory { .. });
        let mosaic_images = if is_directory {
            Some(mosaic_pngs(
                &mosaics,
                &image,
                state.frame_width,
                state.mosaic_pngs_from_source,
            )?)
        } else {
            None
        };
        let include_json = match &state.output {
            FileFrameOutput::Files { include_json, .. } => *include_json,
            FileFrameOutput::Directory { .. } => true,
        };
        let json = if include_json {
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
        let retained_output = match &state.output {
            FileFrameOutput::Files {
                filename_template, ..
            } => {
                let png_path = PathBuf::from(
                    filename_template.replace("{frame_index}", &frame_index.to_string()),
                );
                let json_path = include_json.then(|| png_path.with_extension("json"));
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
                RetainedFrameOutput::Files {
                    png_path,
                    json_path,
                }
            }
            FileFrameOutput::Directory { directory_template } => {
                let output_directory = PathBuf::from(
                    directory_template.replace("{frame_index}", &frame_index.to_string()),
                );
                if let Some(parent) = output_directory
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                {
                    fs::create_dir_all(parent).map_err(|error| {
                        format!(
                            "failed to create output parent directory {}: {error}",
                            parent.display()
                        )
                    })?;
                }
                fs::create_dir(&output_directory).map_err(|error| {
                    format!(
                        "failed to create frame output directory {}: {error}",
                        output_directory.display()
                    )
                })?;
                let write_result = (|| -> Result<(), String> {
                    resized_image
                        .save_to_file(path_as_str(&output_directory.join("frame.png"))?)
                        .map_err(|error| {
                            format!(
                                "failed to write PNG frame {}: {error}",
                                output_directory.join("frame.png").display()
                            )
                        })?;
                    fs::write(
                        output_directory.join("frame.json"),
                        json.expect("JSON enabled"),
                    )
                    .map_err(|error| {
                        format!(
                            "failed to write frame JSON {}: {error}",
                            output_directory.join("frame.json").display()
                        )
                    })?;
                    for (uuid, mosaic_image) in
                        mosaic_images.expect("directory mode has mosaic images")
                    {
                        let path = output_directory.join(format!("mosaic-{uuid}.png"));
                        mosaic_image
                            .save_to_file(path_as_str(&path)?)
                            .map_err(|error| {
                                format!("failed to write mosaic PNG {}: {error}", path.display())
                            })?;
                    }
                    Ok(())
                })();
                if let Err(error) = write_result {
                    return match fs::remove_dir_all(&output_directory) {
                        Ok(()) => Err(error),
                        Err(cleanup_error) => Err(format!(
                            "{error}; failed to remove incomplete output directory {}: {cleanup_error}",
                            output_directory.display()
                        )),
                    };
                }
                RetainedFrameOutput::Directory(output_directory)
            }
        };

        state.recent_outputs.push_back(retained_output);
        if state.recent_outputs.len() > state.max_files {
            let oldest_output = state
                .recent_outputs
                .front()
                .expect("oldest output exists after capacity is exceeded");
            match oldest_output {
                RetainedFrameOutput::Files {
                    png_path,
                    json_path,
                } => {
                    fs::remove_file(png_path).map_err(|error| {
                        format!("failed to remove old PNG {}: {error}", png_path.display())
                    })?;
                    if let Some(json_path) = json_path {
                        fs::remove_file(json_path).map_err(|error| {
                            format!(
                                "failed to remove old frame JSON {}: {error}",
                                json_path.display()
                            )
                        })?;
                    }
                }
                RetainedFrameOutput::Directory(path) => {
                    fs::remove_dir_all(path).map_err(|error| {
                        format!(
                            "failed to remove old frame output directory {}: {error}",
                            path.display()
                        )
                    })?;
                }
            }
            state.recent_outputs.pop_front();
        }
        state.next_frame_index = next_frame_index;
        Ok(())
    }
}

fn mosaic_pngs(
    mosaics: &[EnrichedMosaic],
    source_image: &WrappedRgbImage,
    max_dimension: u32,
    from_source_pixels: bool,
) -> Result<Vec<(String, WrappedRgbImage)>, String> {
    let rasterizer = from_source_pixels
        .then(|| vs_service::service::MosaicRasterizer::new(source_image))
        .transpose()?;
    let mut images = Vec::new();
    for mosaic in mosaics {
        images.push((
            mosaic.uuid.to_string(),
            mosaic_png_image(
                &mosaic.slice_matrix,
                mosaic.ascii_art.as_ref(),
                mosaic.uuid,
                rasterizer.as_ref(),
                max_dimension,
            )?,
        ));
        for sub_mosaic in &mosaic.sub_mosaics {
            images.push((
                sub_mosaic.uuid.to_string(),
                mosaic_png_image(
                    &sub_mosaic.slice_matrix,
                    sub_mosaic.ascii_art.as_ref(),
                    sub_mosaic.uuid,
                    rasterizer.as_ref(),
                    max_dimension,
                )?,
            ));
        }
    }
    Ok(images)
}

fn mosaic_png_image(
    slice_matrix: &[vs_service::service::SliceLine],
    ascii_art: Option<&AsciiArt>,
    uuid: uuid::Uuid,
    rasterizer: Option<&vs_service::service::MosaicRasterizer>,
    max_dimension: u32,
) -> Result<WrappedRgbImage, String> {
    if let Some(rasterizer) = rasterizer {
        rasterizer.render(slice_matrix, max_dimension)
    } else {
        ascii_art_image(ascii_art, uuid)
    }
}

fn ascii_art_image(
    ascii_art: Option<&AsciiArt>,
    uuid: uuid::Uuid,
) -> Result<WrappedRgbImage, String> {
    let ascii_art = ascii_art.ok_or_else(|| format!("mosaic {uuid} has no ASCII art"))?;
    let color_map = ascii_art
        .color_map
        .iter()
        .map(|(character, color)| (*character, [color.red, color.green, color.blue]))
        .collect();
    Ok(WrappedRgbImage::new_from_ascii_art_with_colors(
        &ascii_art.ascii_str,
        &color_map,
    ))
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
    use vs_core::math::Vec2D;
    use vs_core::mosaics::Results;
    use vs_core::slices::{Color, Rectangle, WrappedRgbImage};
    use vs_graphql::graphql::AsciiArtGql;
    use vs_service::service::{
        AsciiArt, Circle, EnrichedMosaic, MosaicType, RgbColor, SubEnrichedMosaic,
    };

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

    #[test]
    fn directory_publisher_writes_nested_mosaics_and_rolls_frame_directories() {
        let output_dir = tempfile::tempdir().unwrap();
        let directory_template = output_dir
            .path()
            .join("frame-{frame_index}")
            .to_string_lossy()
            .into_owned();
        let publisher = FileFramePublisher::new_directory(directory_template, 2, 1, false);
        let (mosaics, root_uuid, sub_uuid) = mosaics_with_sub_mosaic();

        publisher.publish(frame(100)).unwrap();
        publisher.publish(frame_with_mosaics(200, mosaics)).unwrap();

        let old_directory = output_dir.path().join("frame-0");
        let frame_directory = output_dir.path().join("frame-1");
        assert!(!old_directory.exists());
        let resized =
            WrappedRgbImage::from_file(frame_directory.join("frame.png").to_str().unwrap())
                .unwrap();
        assert_eq!((resized.width(), resized.height()), (2, 1));
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(frame_directory.join("frame.json")).unwrap()).unwrap();
        assert_eq!(json["frameIndex"], 1);
        assert_eq!(json["timestampMs"], 200);
        assert_eq!(
            json["mosaics"][0]["subMosaics"].as_array().unwrap().len(),
            1
        );

        for (uuid, expected_color) in [(root_uuid, [10, 20, 30]), (sub_uuid, [40, 50, 60])] {
            let path = frame_directory.join(format!("mosaic-{uuid}.png"));
            let image = WrappedRgbImage::from_file(path.to_str().unwrap()).unwrap();
            assert_eq!((image.width(), image.height()), (1, 1));
            assert_eq!(image.get_pixel(0, 0), expected_color);
        }

        let collision_directory = output_dir.path().join("frame-2");
        fs::create_dir(&collision_directory).unwrap();
        let marker = collision_directory.join("keep.txt");
        fs::write(&marker, "preserve").unwrap();
        assert!(publisher.publish(frame(300)).is_err());
        assert_eq!(fs::read_to_string(marker).unwrap(), "preserve");
    }

    #[test]
    fn directory_publisher_can_skip_ascii_and_rasterize_mosaics_from_source_pixels() {
        let output_dir = tempfile::tempdir().unwrap();
        let directory_template = output_dir
            .path()
            .join("frame-{frame_index}")
            .to_string_lossy()
            .into_owned();
        let publisher = FileFramePublisher::new_directory(directory_template, 2, 1, true);
        let (mut mosaics, root_uuid, sub_uuid) = mosaics_with_sub_mosaic();
        for mosaic in &mut mosaics {
            mosaic.ascii_art = None;
            for sub_mosaic in &mut mosaic.sub_mosaics {
                sub_mosaic.ascii_art = None;
            }
        }

        publisher.publish(frame_with_mosaics(300, mosaics)).unwrap();

        let frame_directory = output_dir.path().join("frame-0");
        let json: serde_json::Value =
            serde_json::from_slice(&fs::read(frame_directory.join("frame.json")).unwrap()).unwrap();
        let json_text = json.to_string();
        assert!(!json_text.contains("asciiStr"));
        assert!(json["completeImageAscii"].is_null());

        for uuid in [root_uuid, sub_uuid] {
            let path = frame_directory.join(format!("mosaic-{uuid}.png"));
            let image = WrappedRgbImage::from_file(path.to_str().unwrap()).unwrap();
            assert_eq!((image.width(), image.height()), (1, 1));
            assert_eq!(image.get_pixel(0, 0), [10, 20, 30]);
        }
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

    fn frame_with_mosaics(frame_timestamp_ms: i64, mosaics: Vec<EnrichedMosaic>) -> FrameResult {
        let mut frame = frame(frame_timestamp_ms);
        frame.mosaics = mosaics;
        frame
    }

    fn mosaics_with_sub_mosaic() -> (Vec<EnrichedMosaic>, uuid::Uuid, uuid::Uuid) {
        let root_uuid = uuid::Uuid::new_v4();
        let sub_uuid = uuid::Uuid::new_v4();
        let root_color = RgbColor {
            red: 10,
            green: 20,
            blue: 30,
        };
        let sub_color = RgbColor {
            red: 40,
            green: 50,
            blue: 60,
        };
        let rectangle = || Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(1.0, 1.0));
        let circle = || Circle {
            center: Vec2D::new(0.5, 0.5),
            radius: 1.0,
        };
        (
            vec![EnrichedMosaic {
                uuid: root_uuid,
                mosaic_type: MosaicType::Mosaic,
                bounding_box: rectangle(),
                bounding_circle: circle(),
                color: Color::Red,
                label: None,
                area: 1.0,
                center_of_mass: Vec2D::new(0.5, 0.5),
                slice_matrix: vec![vs_service::service::SliceLine {
                    line_number: 0,
                    slices: vec![vs_service::service::Slice {
                        start: vs_service::service::Point { x: 0.0, y: 0.0 },
                        end: vs_service::service::Point { x: 0.0, y: 0.0 },
                        average_color: Some(root_color),
                    }],
                }],
                average_color: root_color,
                ascii_art: Some(AsciiArt {
                    ascii_str: "R".to_owned(),
                    color_map: BTreeMap::from([('R', root_color)]),
                }),
                results: Results::Absolute,
                sub_mosaics: vec![SubEnrichedMosaic {
                    uuid: sub_uuid,
                    bounding_box: rectangle(),
                    bounding_circle: circle(),
                    color: Color::Blue,
                    label: None,
                    area: 1.0,
                    center_of_mass: Vec2D::new(0.5, 0.5),
                    slice_matrix: vec![vs_service::service::SliceLine {
                        line_number: 0,
                        slices: vec![vs_service::service::Slice {
                            start: vs_service::service::Point { x: 0.0, y: 0.0 },
                            end: vs_service::service::Point { x: 0.0, y: 0.0 },
                            average_color: Some(sub_color),
                        }],
                    }],
                    average_color: sub_color,
                    ascii_art: Some(AsciiArt {
                        ascii_str: "S".to_owned(),
                        color_map: BTreeMap::from([('S', sub_color)]),
                    }),
                    results: Results::Absolute,
                }],
            }],
            root_uuid,
            sub_uuid,
        )
    }
}
