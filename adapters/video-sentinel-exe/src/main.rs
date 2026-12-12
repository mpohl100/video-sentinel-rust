#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use clap::{Parser, Subcommand, ValueEnum};
use num_traits::ToPrimitive;
use serde::Serialize;
use video_rs::{Decoder, Encoder, Frame};
use vs_preview::{FrameCalculationStatus, SessionPreview};

use vs_core::math::Vec2D;
use vs_core::mosaics::Results;
use vs_core::slices::{Color, Rectangle, WrappedRgbImage};
use vs_graphql::graphql::{AsciiArtGql, EnrichedMosaicGql};
use vs_service::service::{
    AddObjectToBeDetectedResult, BasicParamsInput, CreateEyeSessionResult,
    CreateObjectSessionResult, CreateOrdinarySessionResult, EyeParamsInput, GetRectanglesResult,
    ObjectDetectionParamsInput, Service, TileParamsInput, TraceParamsInput,
};
use vs_session_config::{SessionConfig, load_session_config};

#[derive(Parser)]
#[command(name = "video-sentinel-exe")]
#[allow(clippy::struct_excessive_bools)]
struct CliArgs {
    #[arg(long, conflicts_with = "image_file")]
    input_video: Option<PathBuf>,

    #[arg(long, conflicts_with = "input_video")]
    image_file: Option<PathBuf>,

    #[arg(long, value_enum, default_value = "same")]
    output_mode: OutputModeArg,

    #[arg(long)]
    output: Option<PathBuf>,

    #[arg(long)]
    frame_width: Option<u32>,

    #[arg(long)]
    max_files: Option<usize>,

    #[arg(long)]
    frame_output_filename: Option<String>,

    #[arg(
        long,
        num_args = 2,
        value_names = ["START_SECONDS", "END_SECONDS"],
        allow_hyphen_values = true
    )]
    time_range: Option<Vec<f64>>,

    #[arg(long, conflicts_with = "config")]
    session_id: Option<String>,

    #[arg(long, action = clap::ArgAction::Set, conflicts_with = "config")]
    do_grayscale: Option<bool>,

    #[arg(long, conflicts_with = "config")]
    gradient_threshold: Option<u8>,

    #[arg(long, conflicts_with = "config")]
    blur_kernel_size: Option<u32>,

    #[arg(long, conflicts_with = "config")]
    num_mosaic_expansions: Option<u32>,

    #[arg(long, conflicts_with = "config")]
    min_area: Option<f64>,

    #[arg(long, action = clap::ArgAction::Set, conflicts_with = "no_ascii")]
    include_ascii_art: Option<bool>,

    #[arg(long, action = clap::ArgAction::Set)]
    include_complete_image_ascii: Option<bool>,

    #[arg(long, conflicts_with = "include_ascii_art")]
    no_ascii: bool,

    #[arg(long, value_enum, conflicts_with = "config")]
    results: Option<ResultModeArg>,

    #[arg(long, conflicts_with = "image_file")]
    finish_after_two_frames: bool,

    #[arg(long, requires = "input_video", conflicts_with = "image_file")]
    use_previews: bool,

    #[arg(long)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    session: Option<SessionArgs>,
}

fn set_config_complete_image_ascii(config: &mut SessionConfig, value: bool) {
    match config {
        SessionConfig::Ordinary { basic_params, .. }
        | SessionConfig::Eye { basic_params, .. }
        | SessionConfig::Object { basic_params, .. } => {
            basic_params.include_complete_image_ascii = value;
        }
        SessionConfig::ThreeDTriangle { .. } => {}
    }
}

fn i32_from_u32(value: u32) -> i32 {
    value
        .to_i32()
        .expect("image dimension should fit within i32")
}

fn u32_from_usize(value: usize) -> u32 {
    value
        .to_u32()
        .expect("frame dimension should fit within u32")
}

fn usize_from_u32(value: u32) -> usize {
    value
        .to_usize()
        .expect("frame dimension should fit within usize")
}

fn i32_from_f64(value: f64) -> i32 {
    value
        .to_i32()
        .expect("rectangle coordinate should fit within i32")
}

#[derive(Subcommand)]
enum SessionArgs {
    Ordinary,
    Eye(TrackingParamsArgs),
    Object(ObjectDetectionArgs),
}

#[derive(Copy, Clone, ValueEnum)]
enum ResultModeArg {
    Absolute,
    Relative,
}

#[derive(Copy, Clone, ValueEnum, PartialEq, Eq)]
#[value(rename_all = "kebab-case")]
enum OutputModeArg {
    Same,
    Stream,
    FilesPerFrame,
    FilePerFrameWithJson,
}

#[derive(Clone, Copy)]
struct VideoTimeRange {
    start_seconds: f64,
    end_seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameTimeRangePosition {
    Before,
    Inside,
    After,
}

struct VideoTimeRangeFilter {
    range: Option<VideoTimeRange>,
    origin_seconds: Option<f64>,
}

impl VideoTimeRangeFilter {
    fn from_args(args: &CliArgs) -> Self {
        let range = args.time_range.as_ref().map(|range| VideoTimeRange {
            start_seconds: range[0],
            end_seconds: range[1],
        });
        Self {
            range,
            origin_seconds: None,
        }
    }

    fn classify_timestamp(
        &mut self,
        timestamp: video_rs::Time,
    ) -> Result<FrameTimeRangePosition, Box<dyn Error>> {
        if self.range.is_none() {
            return Ok(FrameTimeRangePosition::Inside);
        }
        let timestamp_seconds = timestamp
            .with_time_base(video_rs::ffmpeg::Rational::new(1, 1_000_000))
            .into_value()
            .ok_or("decoded video frame is missing its timestamp")?
            .to_f64()
            .ok_or("decoded video timestamp cannot be represented in seconds")?
            / 1_000_000.0;
        if !timestamp_seconds.is_finite() {
            return Err("decoded video timestamp is not finite".into());
        }
        Ok(self.classify_seconds(timestamp_seconds))
    }

    fn classify_seconds(&mut self, timestamp_seconds: f64) -> FrameTimeRangePosition {
        let Some(range) = self.range else {
            return FrameTimeRangePosition::Inside;
        };
        let origin_seconds = *self.origin_seconds.get_or_insert(timestamp_seconds);
        let relative_seconds = timestamp_seconds - origin_seconds;
        if relative_seconds < range.start_seconds {
            FrameTimeRangePosition::Before
        } else if relative_seconds >= range.end_seconds {
            FrameTimeRangePosition::After
        } else {
            FrameTimeRangePosition::Inside
        }
    }
}

fn report_empty_time_range(args: &CliArgs, eligible_frame_count: usize) {
    if eligible_frame_count != 0 {
        return;
    }
    if let Some(time_range) = &args.time_range {
        eprintln!(
            "no decoded frames in requested time range [{}, {}) seconds",
            time_range[0], time_range[1]
        );
    }
}

#[derive(clap::Args, Clone)]
struct TrackingParamsArgs {
    #[arg(long, default_value_t = 0.1)]
    tile_x: f64,

    #[arg(long, default_value_t = 0.1)]
    tile_y: f64,

    #[arg(long, default_value_t = 0.05)]
    bucket_delta: f64,

    #[arg(long, default_value_t = 18)]
    num_skeleton: usize,

    #[arg(long, default_value_t = 0.7)]
    target_similarity: f64,

    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    do_adjust_similarity: bool,
}

#[derive(clap::Args, Clone)]
struct ObjectDetectionArgs {
    #[command(flatten)]
    tracking: TrackingParamsArgs,

    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    show_sub_mosaics: bool,

    #[arg(long = "object-file", required = true)]
    object_files: Vec<PathBuf>,

    #[arg(long = "object-rectangle", required = true, value_name = "x1,y1,x2,y2")]
    object_rectangles: Vec<String>,

    #[arg(
        long = "include-biggest-mosaics-number",
        value_name = "OBJECT_ID=COUNT"
    )]
    include_biggest_mosaics_numbers: Vec<String>,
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

    let mut service = Service::new();
    let session_id = configure_session(&mut service, &args)?;

    if let Some(input_video) = args.input_video.as_deref() {
        if args.use_previews {
            process_video_with_previews(
                &args,
                Arc::new(Mutex::new(service)),
                &session_id,
                input_video,
            )
            .await
        } else {
            process_video(&args, &mut service, &session_id, input_video).await
        }
    } else {
        process_image(&args, &mut service, &session_id).await
    }
}

fn validate_cli_args(args: &CliArgs) -> Result<(), Box<dyn Error>> {
    if args.input_video.is_some() == args.image_file.is_some() {
        return Err("provide exactly one of --input-video or --image-file".into());
    }
    if let Some(time_range) = &args.time_range {
        if args.input_video.is_none() {
            return Err("--time-range requires --input-video".into());
        }
        if time_range.len() != 2 {
            return Err("--time-range requires start and end seconds".into());
        }
        let [start_seconds, end_seconds] = [time_range[0], time_range[1]];
        if !start_seconds.is_finite()
            || !end_seconds.is_finite()
            || start_seconds < 0.0
            || end_seconds < 0.0
            || start_seconds >= end_seconds
        {
            return Err(
                "--time-range requires finite, non-negative seconds with start before end".into(),
            );
        }
    }
    let file_mode = matches!(
        args.output_mode,
        OutputModeArg::FilesPerFrame | OutputModeArg::FilePerFrameWithJson
    );
    match args.output_mode {
        OutputModeArg::Same if args.output.is_none() => {
            return Err("--output is required in Same output mode".into());
        }
        OutputModeArg::Stream if args.output.is_some() => {
            return Err("--output is only valid in Same output mode".into());
        }
        OutputModeArg::Same | OutputModeArg::Stream => {}
        OutputModeArg::FilesPerFrame | OutputModeArg::FilePerFrameWithJson => {
            if args.output.is_some() {
                return Err("--output is only valid in Same output mode".into());
            }
            if args.input_video.is_none() {
                return Err("per-frame output modes require --input-video".into());
            }
        }
    }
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
            .expect("validated frame filename");
        if filename.matches("{frame_index}").count() != 1 {
            return Err("--frame-output-filename must contain exactly one {frame_index}".into());
        }
        if Path::new(filename).extension().and_then(|ext| ext.to_str()) != Some("png") {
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
    if args.config.is_some() == args.session.is_some() {
        return Err("provide exactly one of --config or a session subcommand".into());
    }
    if args.config.is_some()
        && (args.session_id.is_some()
            || args.do_grayscale.is_some()
            || args.gradient_threshold.is_some()
            || args.blur_kernel_size.is_some()
            || args.num_mosaic_expansions.is_some()
            || args.results.is_some())
    {
        return Err("session CLI options cannot be combined with --config".into());
    }
    if args.finish_after_two_frames && args.image_file.is_some() {
        return Err("--finish-after-two-frames requires --input-video".into());
    }
    Ok(())
}

struct FrameFileWriter {
    filename_template: String,
    frame_width: u32,
    max_files: usize,
    include_json: bool,
    recent_outputs: VecDeque<(PathBuf, Option<PathBuf>)>,
}

impl FrameFileWriter {
    fn from_args(args: &CliArgs) -> Option<Self> {
        let include_json = match args.output_mode {
            OutputModeArg::FilesPerFrame => false,
            OutputModeArg::FilePerFrameWithJson => true,
            OutputModeArg::Same | OutputModeArg::Stream => return None,
        };
        Some(Self {
            filename_template: args
                .frame_output_filename
                .clone()
                .expect("validated frame output filename"),
            frame_width: args.frame_width.expect("validated frame width"),
            max_files: args.max_files.expect("validated file count"),
            include_json,
            recent_outputs: VecDeque::new(),
        })
    }

    fn write_frame(
        &mut self,
        frame_index: usize,
        timestamp_ms: Option<i64>,
        source_image: &WrappedRgbImage,
        frame_result: vs_service::service::GetRectanglesSuccess,
    ) -> Result<(), Box<dyn Error>> {
        let png_path = PathBuf::from(
            self.filename_template
                .replace("{frame_index}", &frame_index.to_string()),
        );
        let json_path = self.include_json.then(|| png_path.with_extension("json"));
        let json = if self.include_json {
            Some(serialize_frame_record(
                frame_index,
                timestamp_ms,
                frame_result,
            )?)
        } else {
            None
        };

        source_image
            .resize_to_width(self.frame_width)?
            .save_to_file(path_as_str(&png_path)?)?;
        if let (Some(path), Some(contents)) = (&json_path, json) {
            fs::write(path, contents)?;
        }

        self.recent_outputs.push_back((png_path, json_path));
        if self.recent_outputs.len() > self.max_files {
            let (old_png_path, old_json_path) = self
                .recent_outputs
                .pop_front()
                .expect("oldest output exists after capacity is exceeded");
            fs::remove_file(old_png_path)?;
            if let Some(old_json_path) = old_json_path {
                fs::remove_file(old_json_path)?;
            }
        }
        Ok(())
    }
}

fn emit_video_frame(
    args: &CliArgs,
    encoder: &mut Option<Encoder>,
    file_writer: &mut Option<FrameFileWriter>,
    frame_index: usize,
    timestamp: video_rs::Time,
    image: &WrappedRgbImage,
    frame_result: vs_service::service::GetRectanglesSuccess,
) -> Result<(), Box<dyn Error>> {
    match args.output_mode {
        OutputModeArg::Same => {
            let output_image = draw_rectangles(image, &frame_result.mosaics);
            let output_frame = rgb_image_to_frame(&output_image)?;
            encoder
                .as_mut()
                .expect("encoder exists in Same output mode")
                .encode(&output_frame, timestamp)?;
        }
        OutputModeArg::Stream => {
            let timestamp_ms = timestamp
                .with_time_base(video_rs::ffmpeg::Rational::new(1, 1_000))
                .into_value()
                .ok_or("decoded video frame is missing its timestamp")?;
            write_frame_record(frame_index, Some(timestamp_ms), frame_result)?;
        }
        OutputModeArg::FilesPerFrame | OutputModeArg::FilePerFrameWithJson => {
            let timestamp_ms = if args.output_mode == OutputModeArg::FilePerFrameWithJson {
                Some(
                    timestamp
                        .with_time_base(video_rs::ffmpeg::Rational::new(1, 1_000))
                        .into_value()
                        .ok_or("decoded video frame is missing its timestamp")?,
                )
            } else {
                None
            };
            file_writer
                .as_mut()
                .expect("file writer exists in a per-frame output mode")
                .write_frame(frame_index, timestamp_ms, image, frame_result)?;
        }
    }
    Ok(())
}

async fn process_video(
    args: &CliArgs,
    service: &mut Service,
    session_id: &str,
    input_video: &Path,
) -> Result<(), Box<dyn Error>> {
    video_rs::init()?;
    let mut decoder = Decoder::new(input_video)?;
    let (width, height) = decoder.size_out();
    let frame_rate = decoder.frame_rate();
    let mut encoder = if args.output_mode == OutputModeArg::Same {
        let settings = video_rs::encode::Settings::preset_h264_yuv420p(
            usize_from_u32(width),
            usize_from_u32(height),
            false,
        );
        Some(Encoder::new(
            args.output.as_deref().expect("validated output path"),
            settings,
        )?)
    } else {
        None
    };
    let mut file_writer = FrameFileWriter::from_args(args);
    let mut time_range_filter = VideoTimeRangeFilter::from_args(args);
    let mut eligible_frame_count = 0;

    for (frame_index, frame_result) in decoder.decode_iter().enumerate() {
        let (timestamp, frame) = frame_result
            .map_err(|error| format!("failed to decode frame {frame_index}: {error}"))?;
        match time_range_filter.classify_timestamp(timestamp)? {
            FrameTimeRangePosition::Before => continue,
            FrameTimeRangePosition::After => break,
            FrameTimeRangePosition::Inside => eligible_frame_count += 1,
        }

        eprintln!("processing frame {frame_index} at timestamp {timestamp} ms");
        let wrapped_rgb_image = frame_to_rgb_image(&frame)?;

        let frame_result = get_rectangles(service, session_id, &wrapped_rgb_image).await?;
        emit_video_frame(
            args,
            &mut encoder,
            &mut file_writer,
            frame_index,
            timestamp,
            &wrapped_rgb_image,
            frame_result,
        )?;

        if args.finish_after_two_frames && eligible_frame_count >= 2 {
            if args.time_range.is_some() {
                eprintln!("stopping early after processing two frames in the time range");
            } else {
                eprintln!("stopping early after processing two frames");
            }
            break;
        }
    }

    report_empty_time_range(args, eligible_frame_count);
    if let Some(mut encoder) = encoder {
        encoder.finish()?;
        eprintln!(
            "wrote annotated output to {} at {frame_rate:.3} fps",
            args.output
                .as_deref()
                .expect("validated output path")
                .display()
        );
    }
    Ok(())
}

async fn process_video_with_previews(
    args: &CliArgs,
    service: Arc<Mutex<Service>>,
    session_id: &str,
    input_video: &Path,
) -> Result<(), Box<dyn Error>> {
    video_rs::init()?;
    let mut decoder = Decoder::new(input_video)?;
    let (width, height) = decoder.size_out();
    let frame_rate = decoder.frame_rate();
    let mut encoder = if args.output_mode == OutputModeArg::Same {
        let settings = video_rs::encode::Settings::preset_h264_yuv420p(
            usize_from_u32(width),
            usize_from_u32(height),
            false,
        );
        Some(Encoder::new(
            args.output.as_deref().expect("validated output path"),
            settings,
        )?)
    } else {
        None
    };
    let mut file_writer = FrameFileWriter::from_args(args);
    let preview = SessionPreview::new(service, session_id.to_owned())?;
    let mut cadence = tokio::time::interval(Duration::from_millis(30));
    cadence.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut pending_frame = None;
    let mut time_range_filter = VideoTimeRangeFilter::from_args(args);
    let mut eligible_frame_count = 0;

    let mut emit_frame =
        |frame_index: usize,
         timestamp: video_rs::Time,
         image: WrappedRgbImage,
         result: vs_service::service::GetRectanglesSuccess| {
            emit_video_frame(
                args,
                &mut encoder,
                &mut file_writer,
                frame_index,
                timestamp,
                &image,
                result,
            )
        };

    for (frame_index, frame_result) in decoder.decode_iter().enumerate() {
        let (timestamp, frame) = frame_result
            .map_err(|error| format!("failed to decode frame {frame_index}: {error}"))?;
        match time_range_filter.classify_timestamp(timestamp)? {
            FrameTimeRangePosition::Before => continue,
            FrameTimeRangePosition::After => break,
            FrameTimeRangePosition::Inside => eligible_frame_count += 1,
        }
        cadence.tick().await;

        if pending_frame.is_some() {
            match preview.get_frame_calculation_status_async().await? {
                FrameCalculationStatus::InProgress => {
                    eprintln!("skipping frame {frame_index}: preview is still processing");
                    if args.finish_after_two_frames && eligible_frame_count >= 2 {
                        if args.time_range.is_some() {
                            eprintln!(
                                "stopping early after processing two frames in the time range"
                            );
                        } else {
                            eprintln!("stopping early after processing two frames");
                        }
                        break;
                    }
                    continue;
                }
                FrameCalculationStatus::Done => {
                    if let Some(result) = preview.take_completed_result_async().await? {
                        let (pending_index, pending_timestamp, pending_image) =
                            pending_frame.take().expect("pending frame exists");
                        emit_frame(pending_index, pending_timestamp, pending_image, result)?;
                    }
                }
                FrameCalculationStatus::NotStarted => {}
            }
        }

        let image = frame_to_rgb_image(&frame)?;
        let data = image
            .rgb_data()
            .map_err(|error| format!("failed to extract RGB bytes from input frame: {error}"))?;
        if preview
            .try_set_mat_async(image.width(), image.height(), data)
            .await?
        {
            eprintln!("submitted frame {frame_index} at timestamp {timestamp} ms to preview");
            pending_frame = Some((frame_index, timestamp, image));
        } else {
            eprintln!("skipping frame {frame_index}: preview is still processing");
        }

        if args.finish_after_two_frames && eligible_frame_count >= 2 {
            if args.time_range.is_some() {
                eprintln!("stopping early after processing two frames in the time range");
            } else {
                eprintln!("stopping early after processing two frames");
            }
            break;
        }
    }

    if let Some((frame_index, timestamp, image)) = pending_frame.take() {
        while preview.get_frame_calculation_status_async().await?
            == FrameCalculationStatus::InProgress
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        let result = preview
            .take_completed_result_async()
            .await?
            .ok_or("preview completed without returning a frame result")?;
        emit_frame(frame_index, timestamp, image, result)?;
    }
    drop(emit_frame);

    report_empty_time_range(args, eligible_frame_count);
    if let Some(mut encoder) = encoder {
        encoder.finish()?;
        eprintln!(
            "wrote annotated output to {} at {frame_rate:.3} fps",
            args.output
                .as_deref()
                .expect("validated output path")
                .display()
        );
    }
    Ok(())
}

async fn process_image(
    args: &CliArgs,
    service: &mut Service,
    session_id: &str,
) -> Result<(), Box<dyn Error>> {
    let image_path = args
        .image_file
        .as_deref()
        .expect("validated image input path");
    let image_path = path_as_str(image_path)?;
    let image = WrappedRgbImage::from_file(image_path)?;
    let frame_result = get_rectangles(service, session_id, &image).await?;
    match args.output_mode {
        OutputModeArg::Stream => write_frame_record(0, None, frame_result)?,
        OutputModeArg::Same => {
            let output_image = draw_rectangles(&image, &frame_result.mosaics);
            let output_path = args.output.as_deref().expect("validated output path");
            output_image.save_to_file(path_as_str(output_path)?)?;
            eprintln!("wrote annotated image to {}", output_path.display());
        }
        OutputModeArg::FilesPerFrame | OutputModeArg::FilePerFrameWithJson => {
            return Err("per-frame output modes require --input-video".into());
        }
    }
    Ok(())
}

async fn get_rectangles(
    service: &mut Service,
    session_id: &str,
    image: &WrappedRgbImage,
) -> Result<vs_service::service::GetRectanglesSuccess, Box<dyn Error>> {
    match service.get_rectangles(session_id, image.clone()).await {
        GetRectanglesResult::Success(frame_result) => Ok(frame_result),
        GetRectanglesResult::SessionNotFound => {
            Err(format!("session {session_id} not found").into())
        }
        GetRectanglesResult::ComputationFailed(error) => Err(error.into()),
    }
}

fn draw_rectangles(
    image: &WrappedRgbImage,
    mosaics: &[vs_service::service::EnrichedMosaic],
) -> WrappedRgbImage {
    let output_image = image.clone();
    for mosaic in mosaics {
        draw_rectangle(&output_image, &mosaic.bounding_box, &mosaic.color);
    }
    output_image
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FrameEnvelope {
    frame_index: usize,
    timestamp_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    complete_image_ascii: Option<AsciiArtGql>,
    mosaics: Vec<EnrichedMosaicGql>,
}

fn write_frame_record(
    frame_index: usize,
    timestamp_ms: Option<i64>,
    frame_result: vs_service::service::GetRectanglesSuccess,
) -> Result<(), Box<dyn Error>> {
    let output = serialize_frame_record(frame_index, timestamp_ms, frame_result)?;
    writeln!(io::stdout().lock(), "{output}")?;
    Ok(())
}

fn serialize_frame_record(
    frame_index: usize,
    timestamp_ms: Option<i64>,
    frame_result: vs_service::service::GetRectanglesSuccess,
) -> Result<String, serde_json::Error> {
    let envelope = FrameEnvelope {
        frame_index,
        timestamp_ms,
        complete_image_ascii: frame_result.complete_image_ascii.map(Into::into),
        mosaics: frame_result.mosaics.into_iter().map(Into::into).collect(),
    };
    serde_json::to_string(&envelope)
}

fn path_as_str(path: &Path) -> Result<&str, Box<dyn Error>> {
    path.to_str()
        .ok_or_else(|| format!("path is not valid UTF-8: {}", path.display()).into())
}

fn configure_session(service: &mut Service, args: &CliArgs) -> Result<String, Box<dyn Error>> {
    if let Some(config_path) = args.config.as_deref() {
        let mut config = load_session_config(config_path)?;
        if matches!(config, SessionConfig::ThreeDTriangle { .. }) {
            return Err(
                "video-sentinel-exe supports only ordinary, eye, or object RGB sessions".into(),
            );
        }
        if let Some(include_ascii_art) = ascii_art_override(args) {
            set_config_ascii_art(&mut config, include_ascii_art);
        }
        if let Some(include_complete_image_ascii) = args.include_complete_image_ascii {
            set_config_complete_image_ascii(&mut config, include_complete_image_ascii);
        }
        let session_id = config.id().to_owned();
        config.configure_service(service)?;
        return Ok(session_id);
    }

    let session_id = args
        .session_id
        .as_deref()
        .unwrap_or("video-session")
        .to_owned();
    let basic_params = basic_params_input(args);

    let results = match args.results.unwrap_or(ResultModeArg::Absolute) {
        ResultModeArg::Absolute => Results::Absolute,
        ResultModeArg::Relative => Results::Relative,
    };

    match args.session.as_ref().expect("validated session source") {
        SessionArgs::Ordinary => {
            match service.create_ordinary_session(&session_id, basic_params, results) {
                CreateOrdinarySessionResult::Success => Ok(session_id),
                CreateOrdinarySessionResult::SessionAlreadyExists => {
                    Err(format!("session {session_id} already exists").into())
                }
            }
        }
        SessionArgs::Eye(tracking) => {
            let eye_params = to_eye_params_input(tracking);
            match service.create_eye_session(&session_id, basic_params, eye_params, results) {
                CreateEyeSessionResult::Success => Ok(session_id),
                CreateEyeSessionResult::SessionAlreadyExists => {
                    Err(format!("session {session_id} already exists").into())
                }
            }
        }
        SessionArgs::Object(object_args) => {
            if object_args.object_files.len() != object_args.object_rectangles.len() {
                return Err(format!(
                    "--object-file count ({}) must match --object-rectangle count ({})",
                    object_args.object_files.len(),
                    object_args.object_rectangles.len()
                )
                .into());
            }

            let object_ids = object_args
                .object_files
                .iter()
                .enumerate()
                .map(|(index, file)| reference_object_id(file, index))
                .collect::<Vec<_>>();
            let include_biggest_mosaics_numbers = parse_reference_mosaic_limits(
                &object_args.include_biggest_mosaics_numbers,
                &object_ids,
            )?;

            let object_params = to_object_params_input(object_args);
            match service.create_object_session(&session_id, basic_params, object_params, results) {
                CreateObjectSessionResult::Success => {}
                CreateObjectSessionResult::SessionAlreadyExists => {
                    return Err(format!("session {session_id} already exists").into());
                }
            }

            for ((file, rectangle), object_id) in object_args
                .object_files
                .iter()
                .zip(object_args.object_rectangles.iter())
                .zip(object_ids)
            {
                let wrapped_image = WrappedRgbImage::from_file(
                    file.to_str()
                        .ok_or_else(|| format!("non-utf8 path: {}", file.display()))?,
                )?;
                let surrounding_rectangle = parse_rectangle(rectangle)?;
                let include_biggest_mosaics_number =
                    include_biggest_mosaics_numbers.get(&object_id).copied();

                match service.add_object_to_be_detected_as_image(
                    &session_id,
                    &object_id,
                    &wrapped_image,
                    surrounding_rectangle,
                    include_biggest_mosaics_number,
                ) {
                    AddObjectToBeDetectedResult::Success => {}
                    AddObjectToBeDetectedResult::SessionNotFound => {
                        return Err(format!("session {session_id} not found").into())
                    }
                    AddObjectToBeDetectedResult::NoReferenceMosaicsDetected => {
                        return Err("no reference mosaics detected".into())
                    }
                    AddObjectToBeDetectedResult::SessionTypeDoesNotSupportAddingObjectToBeDetected => {
                        return Err("session type does not support object configuration".into())
                    }
                }
            }

            Ok(session_id)
        }
    }
}

fn ascii_art_override(args: &CliArgs) -> Option<bool> {
    if args.no_ascii {
        Some(false)
    } else {
        args.include_ascii_art
    }
}

fn basic_params_input(args: &CliArgs) -> BasicParamsInput {
    BasicParamsInput {
        do_grayscale: args.do_grayscale.unwrap_or(true),
        gradient_threshold: args.gradient_threshold.unwrap_or(15),
        blur_kernel_size: args.blur_kernel_size.unwrap_or(0),
        num_mosaic_expansions: args.num_mosaic_expansions.unwrap_or(1),
        include_ascii_art: ascii_art_override(args).unwrap_or(true),
        include_complete_image_ascii: args.include_complete_image_ascii.unwrap_or(true),
        min_area: args.min_area.unwrap_or(0.0),
    }
}

fn set_config_ascii_art(config: &mut SessionConfig, include_ascii_art: bool) {
    match config {
        SessionConfig::Ordinary { basic_params, .. }
        | SessionConfig::Eye { basic_params, .. }
        | SessionConfig::Object { basic_params, .. } => {
            basic_params.include_ascii_art = include_ascii_art;
        }
        SessionConfig::ThreeDTriangle { .. } => {}
    }
}

fn reference_object_id(file: &Path, index: usize) -> String {
    file.file_stem()
        .and_then(|stem| stem.to_str())
        .map_or_else(|| format!("object-{index}"), ToOwned::to_owned)
}

fn parse_reference_mosaic_limits(
    entries: &[String],
    object_ids: &[String],
) -> Result<HashMap<String, usize>, Box<dyn Error>> {
    let valid_object_ids = object_ids
        .iter()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    let mut limits = HashMap::new();

    for entry in entries {
        let (object_id, count) = entry
            .split_once('=')
            .ok_or_else(|| format!("invalid mosaic limit {entry:?}; expected OBJECT_ID=COUNT"))?;
        if object_id.is_empty() || count.is_empty() {
            return Err(format!("invalid mosaic limit {entry:?}; expected OBJECT_ID=COUNT").into());
        }
        if !valid_object_ids.contains(object_id) {
            return Err(format!("unknown reference object ID in mosaic limit: {object_id}").into());
        }
        let count = count
            .parse::<usize>()
            .map_err(|error| format!("invalid mosaic count for reference {object_id}: {error}"))?;
        if limits.insert(object_id.to_owned(), count).is_some() {
            return Err(
                format!("duplicate mosaic limit for reference object ID: {object_id}").into(),
            );
        }
    }

    Ok(limits)
}

fn to_eye_params_input(args: &TrackingParamsArgs) -> EyeParamsInput {
    EyeParamsInput {
        tile_params: TileParamsInput {
            tile_x: args.tile_x,
            tile_y: args.tile_y,
        },
        bucket_delta: args.bucket_delta,
        trace_params: TraceParamsInput {
            num_skeleton: args.num_skeleton,
        },
        target_similarity: args.target_similarity,
        do_adjust_similarity: args.do_adjust_similarity,
    }
}

fn to_object_params_input(args: &ObjectDetectionArgs) -> ObjectDetectionParamsInput {
    ObjectDetectionParamsInput {
        tile_params: TileParamsInput {
            tile_x: args.tracking.tile_x,
            tile_y: args.tracking.tile_y,
        },
        bucket_delta: args.tracking.bucket_delta,
        trace_params: TraceParamsInput {
            num_skeleton: args.tracking.num_skeleton,
        },
        target_similarity: args.tracking.target_similarity,
        do_adjust_similarity: args.tracking.do_adjust_similarity,
        show_sub_mosaics: args.show_sub_mosaics,
    }
}

fn parse_rectangle(input: &str) -> Result<Rectangle, Box<dyn Error>> {
    let coords = input
        .split(',')
        .map(str::trim)
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()?;

    if coords.len() != 4 {
        return Err(format!("invalid rectangle `{input}`; expected x1,y1,x2,y2").into());
    }

    let (x1, y1, x2, y2) = (coords[0], coords[1], coords[2], coords[3]);
    if x2 < x1 || y2 < y1 {
        return Err(format!("invalid rectangle `{input}`; expected x2>=x1 and y2>=y1").into());
    }

    Ok(Rectangle::new(Vec2D::new(x1, y1), Vec2D::new(x2, y2)))
}

fn draw_rectangle(image: &WrappedRgbImage, rectangle: &Rectangle, color: &Color) {
    let width = i32_from_u32(image.width());
    let height = i32_from_u32(image.height());
    if width == 0 || height == 0 {
        return;
    }

    let x1 = i32_from_f64(rectangle.get_top_left().x.floor());
    let y1 = i32_from_f64(rectangle.get_top_left().y.floor());
    let x2 = i32_from_f64(rectangle.get_bottom_right().x.ceil());
    let y2 = i32_from_f64(rectangle.get_bottom_right().y.ceil());

    let x1 = x1.clamp(0, width - 1);
    let y1 = y1.clamp(0, height - 1);
    let x2 = x2.clamp(0, width - 1);
    let y2 = y2.clamp(0, height - 1);

    if x1 > x2 || y1 > y2 {
        return;
    }

    let pixel = match color {
        Color::Red => [255, 0, 0],
        Color::Green => [0, 255, 0],
        Color::Blue => [0, 0, 255],
    };

    image.draw_rectangle_outline((x1, y1), (x2, y2), pixel);
}

fn frame_to_rgb_image(frame: &video_rs::Frame) -> Result<WrappedRgbImage, Box<dyn Error>> {
    let (height, width, channels) = frame.dim();
    if channels != 3 {
        return Err(format!("expected 3 channels, got {channels}").into());
    }

    let data = if let Some(slice) = frame.as_slice_memory_order() {
        slice.to_vec()
    } else {
        frame.iter().copied().collect()
    };

    WrappedRgbImage::from_rgb_data(u32_from_usize(width), u32_from_usize(height), &data).map_err(
        |error| format!("failed to create RGB image from decoded frame data: {error}").into(),
    )
}

fn rgb_image_to_frame(image: &WrappedRgbImage) -> Result<Frame, Box<dyn Error>> {
    let width = image.width();
    let height = image.height();
    let data = image
        .rgb_data()
        .map_err(|error| format!("failed to extract RGB bytes from image: {error}"))?;
    Frame::from_shape_vec((usize_from_u32(height), usize_from_u32(width), 3), data)
        .map_err(|error| format!("failed to create output frame: {error}").into())
}

#[cfg(test)]
mod tests {
    use super::{
        CliArgs, FrameFileWriter, FrameTimeRangePosition, OutputModeArg, SessionArgs,
        VideoTimeRange, VideoTimeRangeFilter, basic_params_input, parse_reference_mosaic_limits,
        serialize_frame_record, validate_cli_args,
    };
    use clap::Parser;
    use std::collections::HashMap;
    use std::fs;
    use vs_core::slices::WrappedRgbImage;

    #[test]
    fn eye_session_bucket_delta_defaults_to_point_zero_five() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "eye",
        ])
        .expect("default eye CLI args should parse");

        let Some(SessionArgs::Eye(params)) = args.session else {
            panic!("expected eye session");
        };
        assert!((params.bucket_delta - 0.05).abs() < f64::EPSILON);
        assert!(super::to_eye_params_input(&params).do_adjust_similarity);
    }

    #[test]
    fn preview_mode_is_opt_in_and_video_only() {
        let default_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "ordinary",
        ])
        .unwrap();
        assert!(!default_args.use_previews);

        let preview_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "--use-previews",
            "ordinary",
        ])
        .unwrap();
        assert!(preview_args.use_previews);
        validate_cli_args(&preview_args).unwrap();

        assert!(
            CliArgs::try_parse_from([
                "video-sentinel-exe",
                "--image-file",
                "input.png",
                "--output",
                "output.png",
                "--use-previews",
                "ordinary",
            ])
            .is_err()
        );
    }

    #[test]
    fn mosaic_expansions_default_to_one_and_accept_an_explicit_value() {
        let default_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "ordinary",
        ])
        .expect("default CLI args should parse");
        let default_params = basic_params_input(&default_args);
        assert_eq!(default_params.blur_kernel_size, 0);
        assert_eq!(default_params.num_mosaic_expansions, 1);
        assert!(default_params.include_ascii_art);
        assert!(default_params.include_complete_image_ascii);
        assert_eq!(default_params.min_area, 0.0);

        let explicit_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "--blur-kernel-size",
            "5",
            "--num-mosaic-expansions",
            "3",
            "ordinary",
        ])
        .expect("CLI args with explicit expansions should parse");
        assert_eq!(basic_params_input(&explicit_args).blur_kernel_size, 5);
        assert_eq!(basic_params_input(&explicit_args).num_mosaic_expansions, 3);
    }

    #[test]
    fn complete_image_ascii_defaults_on_and_can_be_disabled() {
        let default_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "ordinary",
        ])
        .unwrap();
        assert!(basic_params_input(&default_args).include_complete_image_ascii);

        let disabled_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "--include-complete-image-ascii",
            "false",
            "ordinary",
        ])
        .unwrap();
        assert!(!basic_params_input(&disabled_args).include_complete_image_ascii);
    }

    #[test]
    fn min_area_cli_defaults_to_zero_and_accepts_explicit_value() {
        let default_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "in.mp4",
            "--output",
            "out.mp4",
            "ordinary",
        ])
        .unwrap();
        assert_eq!(basic_params_input(&default_args).min_area, 0.0);
        let explicit_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "in.mp4",
            "--output",
            "out.mp4",
            "--min-area",
            "12.5",
            "ordinary",
        ])
        .unwrap();
        assert_eq!(basic_params_input(&explicit_args).min_area, 12.5);
    }

    #[test]
    fn object_cli_accepts_reference_id_mosaic_limits() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "object",
            "--object-file",
            "target.png",
            "--object-rectangle",
            "0,0,1,1",
            "--include-biggest-mosaics-number",
            "target=3",
        ])
        .expect("object CLI args with a reference limit should parse");

        let Some(SessionArgs::Object(params)) = args.session else {
            panic!("expected object session");
        };
        assert_eq!(
            params.include_biggest_mosaics_numbers,
            vec!["target=3".to_owned()]
        );
    }

    #[test]
    fn object_cli_defaults_to_showing_sub_mosaics_and_accepts_false() {
        let default_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "object",
            "--object-file",
            "target.png",
            "--object-rectangle",
            "0,0,1,1",
        ])
        .expect("object CLI args should parse");
        let Some(SessionArgs::Object(default_object)) = default_args.session else {
            panic!("expected object session");
        };
        assert!(default_object.show_sub_mosaics);

        let disabled_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "object",
            "--object-file",
            "target.png",
            "--object-rectangle",
            "0,0,1,1",
            "--show-sub-mosaics",
            "false",
        ])
        .expect("object CLI args should allow disabling sub-mosaics");
        let Some(SessionArgs::Object(disabled_object)) = disabled_args.session else {
            panic!("expected object session");
        };
        assert!(!disabled_object.show_sub_mosaics);
    }

    #[test]
    fn cli_disables_similarity_adjustment_for_eye_and_object() {
        for session in ["eye", "object"] {
            let mut args = vec![
                "video-sentinel-exe",
                "--input-video",
                "in.mp4",
                "--output",
                "out.mp4",
                session,
                "--do-adjust-similarity",
                "false",
            ];
            if session == "object" {
                args.extend([
                    "--object-file",
                    "target.png",
                    "--object-rectangle",
                    "0,0,1,1",
                ]);
            }
            let parsed = CliArgs::try_parse_from(args).unwrap();
            match parsed.session.unwrap() {
                SessionArgs::Eye(params) => {
                    assert!(!super::to_eye_params_input(&params).do_adjust_similarity);
                }
                SessionArgs::Object(params) => {
                    assert!(!super::to_object_params_input(&params).do_adjust_similarity);
                }
                SessionArgs::Ordinary => panic!("expected detection session"),
            }
        }
    }

    #[test]
    fn reference_mosaic_limit_map_validates_ids_duplicates_and_counts() {
        let ids = vec!["target".to_owned(), "other".to_owned()];
        assert_eq!(
            parse_reference_mosaic_limits(&["target=3".to_owned(), "other=0".to_owned()], &ids,)
                .unwrap(),
            HashMap::from([("target".to_owned(), 3), ("other".to_owned(), 0)])
        );
        let invalid_mappings = [
            vec!["missing=3"],
            vec!["target=1", "target=2"],
            vec!["target=-1"],
            vec!["target="],
            vec!["not-a-mapping"],
        ];
        for invalid in invalid_mappings {
            let entries = invalid
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>();
            assert!(
                parse_reference_mosaic_limits(&entries, &ids).is_err(),
                "expected invalid mappings {invalid:?} to be rejected"
            );
        }
    }

    #[test]
    fn still_image_streaming_and_yaml_session_options_parse() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--image-file",
            "input.webp",
            "--output-mode",
            "stream",
            "--config",
            "session.yaml",
        ])
        .expect("image streaming with YAML config should parse");
        validate_cli_args(&args).expect("image streaming arguments should be valid");

        let no_ascii_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--image-file",
            "input.png",
            "--output",
            "output.png",
            "--no-ascii",
            "ordinary",
        ])
        .expect("still-image output with the ordinary session should parse");
        assert!(!basic_params_input(&no_ascii_args).include_ascii_art);
    }

    #[test]
    fn time_range_requires_video_and_valid_bounds() {
        let valid_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-mode",
            "stream",
            "--time-range",
            "1.25",
            "2.5",
            "--use-previews",
            "--finish-after-two-frames",
            "ordinary",
        ])
        .unwrap();
        validate_cli_args(&valid_args).unwrap();

        let image_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--image-file",
            "input.png",
            "--output-mode",
            "stream",
            "--time-range",
            "0",
            "1",
            "ordinary",
        ])
        .unwrap();
        assert!(validate_cli_args(&image_args).is_err());

        for bounds in [["-1", "2"], ["2", "2"], ["3", "2"], ["NaN", "2"]] {
            let args = CliArgs::try_parse_from([
                "video-sentinel-exe",
                "--input-video",
                "input.mp4",
                "--output-mode",
                "stream",
                "--time-range",
                bounds[0],
                bounds[1],
                "ordinary",
            ])
            .unwrap();
            assert!(validate_cli_args(&args).is_err(), "accepted {bounds:?}");
        }
    }

    #[test]
    fn time_range_is_relative_to_first_timestamp_and_end_exclusive() {
        let mut filter = VideoTimeRangeFilter {
            range: Some(VideoTimeRange {
                start_seconds: 1.0,
                end_seconds: 3.0,
            }),
            origin_seconds: None,
        };

        assert_eq!(
            filter.classify_seconds(10.0),
            FrameTimeRangePosition::Before
        );
        assert_eq!(
            filter.classify_seconds(10.999),
            FrameTimeRangePosition::Before
        );
        assert_eq!(
            filter.classify_seconds(11.0),
            FrameTimeRangePosition::Inside
        );
        assert_eq!(
            filter.classify_seconds(12.999),
            FrameTimeRangePosition::Inside
        );
        assert_eq!(filter.classify_seconds(13.0), FrameTimeRangePosition::After);
    }

    #[test]
    fn per_frame_modes_require_video_and_their_file_options() {
        let missing_options = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-mode",
            "files-per-frame",
            "ordinary",
        ])
        .unwrap();
        assert!(validate_cli_args(&missing_options).is_err());

        let options_outside_file_mode = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output",
            "output.mp4",
            "--frame-width",
            "320",
            "ordinary",
        ])
        .unwrap();
        assert!(validate_cli_args(&options_outside_file_mode).is_err());

        let image_file_mode = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--image-file",
            "input.png",
            "--output-mode",
            "file-per-frame-with-json",
            "--frame-width",
            "320",
            "--max-files",
            "3",
            "--frame-output-filename",
            "frame-{frame_index}.png",
            "ordinary",
        ])
        .unwrap();
        assert!(validate_cli_args(&image_file_mode).is_err());

        let invalid_filename = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-mode",
            "files-per-frame",
            "--frame-width",
            "320",
            "--max-files",
            "3",
            "--frame-output-filename",
            "frame-{frame_index}.jpg",
            "ordinary",
        ])
        .unwrap();
        assert!(validate_cli_args(&invalid_filename).is_err());
    }

    #[test]
    fn png_only_mode_rolls_old_files_without_creating_json() {
        let temp_dir = tempfile::tempdir().unwrap();
        let filename_template = temp_dir
            .path()
            .join("frame-{frame_index}.png")
            .to_string_lossy()
            .into_owned();
        let args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-mode",
            "files-per-frame",
            "--frame-width",
            "2",
            "--max-files",
            "1",
            "--frame-output-filename",
            &filename_template,
            "ordinary",
        ])
        .unwrap();
        validate_cli_args(&args).unwrap();
        let mut writer = FrameFileWriter::from_args(&args).unwrap();
        let source = WrappedRgbImage::new_with_color(4, 2, [10, 20, 30]);

        for frame_index in 0..2 {
            writer
                .write_frame(
                    frame_index,
                    None,
                    &source,
                    vs_service::service::GetRectanglesSuccess {
                        mosaics: Vec::new(),
                        complete_image_ascii: None,
                    },
                )
                .unwrap();
        }

        assert!(!temp_dir.path().join("frame-0.png").exists());
        assert!(temp_dir.path().join("frame-1.png").exists());
        assert!(!temp_dir.path().join("frame-1.json").exists());
    }

    #[test]
    fn paired_frame_outputs_roll_and_json_matches_the_stream_envelope() {
        let temp_dir = tempfile::tempdir().unwrap();
        let filename_template = temp_dir
            .path()
            .join("frame-{frame_index}.png")
            .to_string_lossy()
            .into_owned();
        let args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-mode",
            "file-per-frame-with-json",
            "--frame-width",
            "2",
            "--max-files",
            "2",
            "--frame-output-filename",
            &filename_template,
            "ordinary",
        ])
        .unwrap();
        validate_cli_args(&args).unwrap();
        assert!(matches!(
            args.output_mode,
            OutputModeArg::FilePerFrameWithJson
        ));
        let mut writer = FrameFileWriter::from_args(&args).unwrap();
        let source = WrappedRgbImage::new_with_color(4, 2, [10, 20, 30]);

        for frame_index in 0..3 {
            let frame_result = vs_service::service::GetRectanglesSuccess {
                mosaics: Vec::new(),
                complete_image_ascii: None,
            };
            writer
                .write_frame(
                    frame_index,
                    Some(40 + i64::try_from(frame_index).unwrap()),
                    &source,
                    frame_result,
                )
                .unwrap();
        }

        let output_path = |frame_index: usize, extension: &str| {
            temp_dir
                .path()
                .join(format!("frame-{frame_index}.{extension}"))
        };
        assert!(!output_path(0, "png").exists());
        assert!(!output_path(0, "json").exists());
        assert!(output_path(1, "png").exists());
        assert!(output_path(1, "json").exists());
        assert!(output_path(2, "png").exists());
        let resized = WrappedRgbImage::from_file(output_path(2, "png").to_str().unwrap()).unwrap();
        assert_eq!((resized.width(), resized.height()), (2, 1));

        let json_path = output_path(2, "json");
        let contents = fs::read_to_string(json_path).unwrap();
        let streamed = serialize_frame_record(
            2,
            Some(42),
            vs_service::service::GetRectanglesSuccess {
                mosaics: Vec::new(),
                complete_image_ascii: None,
            },
        )
        .unwrap();
        assert_eq!(contents, streamed);
    }

    #[test]
    fn frame_records_use_camel_case_ndjson_envelopes_with_nullable_timestamps() {
        let json = serialize_frame_record(
            0,
            None,
            vs_service::service::GetRectanglesSuccess {
                mosaics: Vec::new(),
                complete_image_ascii: None,
            },
        )
        .expect("an empty frame record should serialize");
        let value: serde_json::Value =
            serde_json::from_str(&json).expect("frame record should be valid JSON");
        assert_eq!(value["frameIndex"], 0);
        assert!(value["timestampMs"].is_null());
        assert_eq!(value["mosaics"], serde_json::json!([]));
        assert!(value.get("completeImageAscii").is_none());
    }

    #[test]
    fn frame_records_include_complete_image_ascii_when_present() {
        let frame_result = vs_service::service::GetRectanglesSuccess {
            mosaics: Vec::new(),
            complete_image_ascii: Some(vs_service::service::AsciiArt {
                ascii_str: "ab".to_owned(),
                color_map: std::collections::BTreeMap::from([(
                    'a',
                    vs_service::service::RgbColor {
                        red: 12,
                        green: 34,
                        blue: 56,
                    },
                )]),
            }),
        };
        let json = serialize_frame_record(1, Some(100), frame_result)
            .expect("frame record with ASCII should serialize");
        let value: serde_json::Value =
            serde_json::from_str(&json).expect("frame record should be valid JSON");
        assert_eq!(value["completeImageAscii"]["asciiStr"], "ab");
        assert_eq!(value["completeImageAscii"]["colorMap"]["a"]["green"], 34);
    }
}
