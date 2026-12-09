#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand, ValueEnum};
use num_traits::ToPrimitive;
use video_rs::{Decoder, Encoder, Frame};

use vs_core::math::Vec2D;
use vs_core::mosaics::Results;
use vs_core::slices::{Color, Rectangle, WrappedRgbImage};
use vs_service::service::{
    AddObjectToBeDetectedResult, BasicParamsInput, CreateEyeSessionResult,
    CreateObjectSessionResult, CreateOrdinarySessionResult, EyeParamsInput, GetRectanglesResult,
    ObjectDetectionParamsInput, Service, TileParamsInput, TraceParamsInput,
};

#[derive(Parser)]
#[command(name = "video-sentinel-exe")]
struct CliArgs {
    #[arg(long)]
    input_video: PathBuf,

    #[arg(long)]
    output_video: PathBuf,

    #[arg(long, default_value = "video-session")]
    session_id: String,

    #[arg(long, default_value_t = true)]
    do_grayscale: bool,

    #[arg(long, default_value_t = 15)]
    gradient_threshold: u8,

    #[arg(long, default_value_t = 1)]
    num_mosaic_expansions: u32,

    #[arg(long, default_value_t = true, action = clap::ArgAction::Set)]
    include_ascii_art: bool,

    #[arg(long, value_enum, default_value_t = ResultModeArg::Absolute)]
    results: ResultModeArg,

    #[arg(long)]
    finish_after_two_frames: bool,

    #[command(subcommand)]
    session: SessionArgs,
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
}

#[derive(clap::Args, Clone)]
struct ObjectDetectionArgs {
    #[command(flatten)]
    tracking: TrackingParamsArgs,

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

    video_rs::init()?;

    let mut decoder = Decoder::new(args.input_video.as_path())?;
    let (width, height) = decoder.size_out();
    let frame_rate = decoder.frame_rate();
    let settings = video_rs::encode::Settings::preset_h264_yuv420p(
        usize_from_u32(width),
        usize_from_u32(height),
        false,
    );
    let mut encoder = Encoder::new(args.output_video.as_path(), settings)?;

    let mut service = Service::new();
    configure_session(&mut service, &args)?;

    for (frame_index, frame_result) in decoder.decode_iter().enumerate() {
        let (timestamp, frame) = match frame_result {
            Ok(frame) => frame,
            Err(error) => {
                eprintln!("stopping after frame {frame_index}: {error}");
                break;
            }
        };

        println!("processing frame {frame_index} at timestamp {timestamp} ms");
        let wrapped_rgb_image = frame_to_rgb_image(&frame)?;

        let enriched_mosaics = match service
            .get_rectangles(&args.session_id, wrapped_rgb_image.clone())
            .await
        {
            GetRectanglesResult::Success(mosaics) => mosaics,
            GetRectanglesResult::SessionNotFound => {
                return Err(format!("session {} not found", args.session_id).into());
            }
            GetRectanglesResult::ComputationFailed(error) => return Err(error.into()),
        };

        let output_image = wrapped_rgb_image.clone();
        for mosaic in enriched_mosaics {
            draw_rectangle(&output_image, &mosaic.bounding_box, &mosaic.color);
        }

        let output_frame = rgb_image_to_frame(&output_image)?;
        encoder.encode(&output_frame, timestamp)?;

        if args.finish_after_two_frames && frame_index >= 1 {
            println!("stopping early after processing two frames");
            break;
        }
    }

    encoder.finish()?;

    println!(
        "wrote annotated output to {} at {frame_rate:.3} fps",
        args.output_video.display()
    );

    Ok(())
}

fn configure_session(service: &mut Service, args: &CliArgs) -> Result<(), Box<dyn Error>> {
    let basic_params = BasicParamsInput {
        do_grayscale: args.do_grayscale,
        gradient_threshold: args.gradient_threshold,
        num_mosaic_expansions: args.num_mosaic_expansions,
        include_ascii_art: args.include_ascii_art,
    };

    let results = match args.results {
        ResultModeArg::Absolute => Results::Absolute,
        ResultModeArg::Relative => Results::Relative,
    };

    match &args.session {
        SessionArgs::Ordinary => {
            match service.create_ordinary_session(&args.session_id, basic_params, results) {
                CreateOrdinarySessionResult::Success => Ok(()),
                CreateOrdinarySessionResult::SessionAlreadyExists => {
                    Err(format!("session {} already exists", args.session_id).into())
                }
            }
        }
        SessionArgs::Eye(tracking) => {
            let eye_params = to_eye_params_input(tracking);
            match service.create_eye_session(&args.session_id, basic_params, eye_params, results) {
                CreateEyeSessionResult::Success => Ok(()),
                CreateEyeSessionResult::SessionAlreadyExists => {
                    Err(format!("session {} already exists", args.session_id).into())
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

            let object_params = to_object_params_input(&object_args.tracking);
            match service.create_object_session(
                &args.session_id,
                basic_params,
                object_params,
                results,
            ) {
                CreateObjectSessionResult::Success => {}
                CreateObjectSessionResult::SessionAlreadyExists => {
                    return Err(format!("session {} already exists", args.session_id).into());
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
                    &args.session_id,
                    &object_id,
                    &wrapped_image,
                    surrounding_rectangle,
                    include_biggest_mosaics_number,
                ) {
                    AddObjectToBeDetectedResult::Success => {}
                    AddObjectToBeDetectedResult::SessionNotFound => {
                        return Err(format!("session {} not found", args.session_id).into())
                    }
                    AddObjectToBeDetectedResult::NoReferenceMosaicsDetected => {
                        return Err("no reference mosaics detected".into())
                    }
                    AddObjectToBeDetectedResult::SessionTypeDoesNotSupportAddingObjectToBeDetected => {
                        return Err("session type does not support object configuration".into())
                    }
                }
            }

            Ok(())
        }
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
    }
}

fn to_object_params_input(args: &TrackingParamsArgs) -> ObjectDetectionParamsInput {
    ObjectDetectionParamsInput {
        tile_params: TileParamsInput {
            tile_x: args.tile_x,
            tile_y: args.tile_y,
        },
        bucket_delta: args.bucket_delta,
        trace_params: TraceParamsInput {
            num_skeleton: args.num_skeleton,
        },
        target_similarity: args.target_similarity,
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
    use super::{CliArgs, SessionArgs, parse_reference_mosaic_limits};
    use clap::Parser;
    use std::collections::HashMap;

    #[test]
    fn eye_session_bucket_delta_defaults_to_point_zero_five() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-video",
            "output.mp4",
            "eye",
        ])
        .expect("default eye CLI args should parse");

        let SessionArgs::Eye(params) = args.session else {
            panic!("expected eye session");
        };
        assert!((params.bucket_delta - 0.05).abs() < f64::EPSILON);
    }

    #[test]
    fn mosaic_expansions_default_to_one_and_accept_an_explicit_value() {
        let default_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-video",
            "output.mp4",
            "ordinary",
        ])
        .expect("default CLI args should parse");
        assert_eq!(default_args.num_mosaic_expansions, 1);
        assert!(default_args.include_ascii_art);

        let explicit_args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-video",
            "output.mp4",
            "--num-mosaic-expansions",
            "3",
            "ordinary",
        ])
        .expect("CLI args with explicit expansions should parse");
        assert_eq!(explicit_args.num_mosaic_expansions, 3);
    }

    #[test]
    fn object_cli_accepts_reference_id_mosaic_limits() {
        let args = CliArgs::try_parse_from([
            "video-sentinel-exe",
            "--input-video",
            "input.mp4",
            "--output-video",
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

        let SessionArgs::Object(params) = args.session else {
            panic!("expected object session");
        };
        assert_eq!(
            params.include_biggest_mosaics_numbers,
            vec!["target=3".to_owned()]
        );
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
}
