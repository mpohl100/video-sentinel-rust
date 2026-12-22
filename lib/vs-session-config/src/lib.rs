//! Shared YAML configuration for Video Sentinel service sessions.

#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines
)]

use serde::Deserialize;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use vs_core::math::Vec2D;
use vs_core::mosaics::Results;
use vs_core::slices::{Rectangle, WrappedRgbImage};
use vs_service::service::{
    AddColorFilterResult, AddObjectToBeDetectedResult, BasicParamsInput, CreateEyeSessionResult,
    CreateObjectSessionResult, CreateOrdinarySessionResult, CreateThreeDTriangleSessionResult,
    EyeParamsInput, ObjectDetectionParamsInput, Service, TileParamsInput, TraceParamsInput,
};

fn default_do_grayscale() -> bool {
    true
}

fn default_gradient_threshold() -> u8 {
    15
}

fn default_blur_kernel_size() -> u32 {
    0
}

fn default_num_mosaic_expansions() -> u32 {
    1
}

fn default_include_ascii_art() -> bool {
    true
}

fn default_include_complete_image_ascii() -> bool {
    true
}

fn default_min_area() -> f64 {
    0.0
}

fn default_relative_slice_tile() -> f64 {
    1.0
}

fn default_tile_fraction() -> f64 {
    0.1
}

fn default_num_skeleton() -> usize {
    18
}

fn default_bucket_delta() -> f64 {
    0.05
}

fn default_target_similarity() -> f64 {
    0.7
}

fn default_do_adjust_similarity() -> bool {
    true
}

fn default_show_sub_mosaics() -> bool {
    true
}

fn default_frame_max_time_difference_ms() -> u64 {
    30
}

fn default_max_pending_messages() -> usize {
    10
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct BasicParamsYaml {
    #[serde(default = "default_do_grayscale")]
    pub do_grayscale: bool,
    #[serde(default = "default_gradient_threshold")]
    pub gradient_threshold: u8,
    #[serde(default = "default_blur_kernel_size")]
    pub blur_kernel_size: u32,
    #[serde(default = "default_num_mosaic_expansions")]
    pub num_mosaic_expansions: u32,
    #[serde(default = "default_include_ascii_art")]
    pub include_ascii_art: bool,
    #[serde(default = "default_include_complete_image_ascii")]
    pub include_complete_image_ascii: bool,
    #[serde(default = "default_min_area")]
    pub min_area: f64,
    #[serde(default = "default_relative_slice_tile")]
    pub relative_slice_tile_x: f64,
    #[serde(default = "default_relative_slice_tile")]
    pub relative_slice_tile_y: f64,
}

impl Default for BasicParamsYaml {
    fn default() -> Self {
        Self {
            do_grayscale: default_do_grayscale(),
            gradient_threshold: default_gradient_threshold(),
            blur_kernel_size: default_blur_kernel_size(),
            num_mosaic_expansions: default_num_mosaic_expansions(),
            include_ascii_art: default_include_ascii_art(),
            include_complete_image_ascii: default_include_complete_image_ascii(),
            min_area: default_min_area(),
            relative_slice_tile_x: default_relative_slice_tile(),
            relative_slice_tile_y: default_relative_slice_tile(),
        }
    }
}

impl BasicParamsYaml {
    fn into_input(self) -> BasicParamsInput {
        BasicParamsInput {
            do_grayscale: self.do_grayscale,
            gradient_threshold: self.gradient_threshold,
            blur_kernel_size: self.blur_kernel_size,
            num_mosaic_expansions: self.num_mosaic_expansions,
            include_ascii_art: self.include_ascii_art,
            include_complete_image_ascii: self.include_complete_image_ascii,
            min_area: self.min_area,
            relative_slice_tile_x: self.relative_slice_tile_x,
            relative_slice_tile_y: self.relative_slice_tile_y,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct TileParamsYaml {
    #[serde(default = "default_tile_fraction")]
    pub tile_x: f64,
    #[serde(default = "default_tile_fraction")]
    pub tile_y: f64,
}

impl Default for TileParamsYaml {
    fn default() -> Self {
        Self {
            tile_x: default_tile_fraction(),
            tile_y: default_tile_fraction(),
        }
    }
}

impl TileParamsYaml {
    fn into_input(self) -> TileParamsInput {
        TileParamsInput {
            tile_x: self.tile_x,
            tile_y: self.tile_y,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct TraceParamsYaml {
    #[serde(default = "default_num_skeleton")]
    pub num_skeleton: usize,
}

impl Default for TraceParamsYaml {
    fn default() -> Self {
        Self {
            num_skeleton: default_num_skeleton(),
        }
    }
}

impl TraceParamsYaml {
    fn into_input(self) -> TraceParamsInput {
        TraceParamsInput {
            num_skeleton: self.num_skeleton,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct EyeParamsYaml {
    #[serde(default)]
    pub tile_params: TileParamsYaml,
    #[serde(default = "default_bucket_delta")]
    pub bucket_delta: f64,
    #[serde(default)]
    pub trace_params: TraceParamsYaml,
    #[serde(default = "default_target_similarity")]
    pub target_similarity: f64,
    #[serde(default = "default_do_adjust_similarity")]
    pub do_adjust_similarity: bool,
}

impl Default for EyeParamsYaml {
    fn default() -> Self {
        Self {
            tile_params: TileParamsYaml::default(),
            bucket_delta: default_bucket_delta(),
            trace_params: TraceParamsYaml::default(),
            target_similarity: default_target_similarity(),
            do_adjust_similarity: default_do_adjust_similarity(),
        }
    }
}

impl EyeParamsYaml {
    fn into_input(self) -> EyeParamsInput {
        EyeParamsInput {
            tile_params: self.tile_params.into_input(),
            bucket_delta: self.bucket_delta,
            trace_params: self.trace_params.into_input(),
            target_similarity: self.target_similarity,
            do_adjust_similarity: self.do_adjust_similarity,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ObjectDetectionParamsYaml {
    #[serde(default)]
    pub tile_params: TileParamsYaml,
    #[serde(default = "default_bucket_delta")]
    pub bucket_delta: f64,
    #[serde(default)]
    pub trace_params: TraceParamsYaml,
    #[serde(default = "default_target_similarity")]
    pub target_similarity: f64,
    #[serde(default = "default_do_adjust_similarity")]
    pub do_adjust_similarity: bool,
    #[serde(default = "default_show_sub_mosaics")]
    pub show_sub_mosaics: bool,
}

impl Default for ObjectDetectionParamsYaml {
    fn default() -> Self {
        Self {
            tile_params: TileParamsYaml::default(),
            bucket_delta: default_bucket_delta(),
            trace_params: TraceParamsYaml::default(),
            target_similarity: default_target_similarity(),
            do_adjust_similarity: default_do_adjust_similarity(),
            show_sub_mosaics: default_show_sub_mosaics(),
        }
    }
}

impl ObjectDetectionParamsYaml {
    fn into_input(self) -> ObjectDetectionParamsInput {
        ObjectDetectionParamsInput {
            tile_params: self.tile_params.into_input(),
            bucket_delta: self.bucket_delta,
            trace_params: self.trace_params.into_input(),
            target_similarity: self.target_similarity,
            do_adjust_similarity: self.do_adjust_similarity,
            show_sub_mosaics: self.show_sub_mosaics,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultsModeYaml {
    #[default]
    Absolute,
    Relative,
}

impl ResultsModeYaml {
    fn into_results(self) -> Results {
        match self {
            Self::Absolute => Results::Absolute,
            Self::Relative => Results::Relative,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct RgbColorYaml {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl From<RgbColorYaml> for vs_service::service::RgbColor {
    fn from(value: RgbColorYaml) -> Self {
        Self {
            red: value.red,
            green: value.green,
            blue: value.blue,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ColorFilterYaml {
    pub color: RgbColorYaml,
    pub threshold_for_color: RgbColorYaml,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Point2Yaml {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct RectangleYaml {
    pub top_left: Point2Yaml,
    pub bottom_right: Point2Yaml,
}

impl RectangleYaml {
    fn into_rectangle(self) -> Rectangle {
        Rectangle::new(
            Vec2D::new(self.top_left.x, self.top_left.y),
            Vec2D::new(self.bottom_right.x, self.bottom_right.y),
        )
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum ReferenceObjectYaml {
    ImagePath {
        object_id: String,
        image_path: PathBuf,
        surrounding_rectangle: RectangleYaml,
        #[serde(default)]
        include_biggest_mosaics_number: Option<usize>,
    },
    AsciiArt {
        object_id: String,
        ascii_art: String,
        #[serde(default)]
        include_biggest_mosaics_number: Option<usize>,
        #[serde(default)]
        color_map: Option<BTreeMap<char, RgbColorYaml>>,
    },
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionConfig {
    Ordinary {
        id: String,
        #[serde(default)]
        basic_params: BasicParamsYaml,
        #[serde(default)]
        results: ResultsModeYaml,
        #[serde(default)]
        color_filters: Vec<ColorFilterYaml>,
    },
    Eye {
        id: String,
        #[serde(default)]
        basic_params: BasicParamsYaml,
        #[serde(default)]
        results: ResultsModeYaml,
        #[serde(default)]
        eye_params: EyeParamsYaml,
    },
    Object {
        id: String,
        #[serde(default)]
        basic_params: BasicParamsYaml,
        #[serde(default)]
        results: ResultsModeYaml,
        #[serde(default)]
        color_filters: Vec<ColorFilterYaml>,
        #[serde(default)]
        object_detection_params: ObjectDetectionParamsYaml,
        #[serde(default)]
        reference_objects: Vec<ReferenceObjectYaml>,
    },
    ThreeDTriangle {
        id: String,
        #[serde(
            default = "default_frame_max_time_difference_ms",
            alias = "max_timestamp_difference_ms"
        )]
        frame_max_time_difference_ms: u64,
        #[serde(default = "default_max_pending_messages")]
        max_pending_messages: usize,
    },
}

impl SessionConfig {
    #[must_use]
    pub fn id(&self) -> &str {
        match self {
            Self::Ordinary { id, .. }
            | Self::Eye { id, .. }
            | Self::Object { id, .. }
            | Self::ThreeDTriangle { id, .. } => id,
        }
    }

    #[must_use]
    pub fn results(&self) -> ResultsModeYaml {
        match self {
            Self::Ordinary { results, .. }
            | Self::Eye { results, .. }
            | Self::Object { results, .. } => *results,
            Self::ThreeDTriangle { .. } => ResultsModeYaml::Absolute,
        }
    }

    pub fn resolve_paths(&mut self, yaml_path: &Path) {
        let Some(base_dir) = yaml_path.parent() else {
            return;
        };
        self.resolve_paths_relative_to(base_dir);
    }

    pub fn resolve_paths_relative_to(&mut self, base_dir: &Path) {
        if let Self::Object {
            reference_objects, ..
        } = self
        {
            for reference in reference_objects {
                if let ReferenceObjectYaml::ImagePath { image_path, .. } = reference
                    && image_path.is_relative()
                {
                    *image_path = base_dir.join(&*image_path);
                }
            }
        }
    }

    pub fn validate_reference_objects(&self) -> Result<(), Box<dyn Error>> {
        if let Self::Object {
            reference_objects, ..
        } = self
        {
            for reference in reference_objects {
                match reference {
                    ReferenceObjectYaml::ImagePath { image_path, .. } => {
                        if !image_path.exists() {
                            return Err(format!(
                                "reference image `{}` does not exist",
                                image_path.display()
                            )
                            .into());
                        }
                    }
                    ReferenceObjectYaml::AsciiArt {
                        object_id,
                        ascii_art,
                        color_map,
                        ..
                    } => {
                        if ascii_art.trim().is_empty() {
                            return Err(format!(
                                "ASCII-art reference object `{object_id}` must not be empty"
                            )
                            .into());
                        }
                        if let Some(color_map) = color_map
                            && let Some(character) = ascii_art.chars().find(|character| {
                                !character.is_whitespace() && !color_map.contains_key(character)
                            })
                        {
                            return Err(format!(
                                "ASCII-art reference object `{object_id}` has no RGB color mapping for character {character:?}"
                            )
                            .into());
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn configure_service(&self, service: &mut Service) -> Result<(), Box<dyn Error>> {
        self.validate_reference_objects()?;
        match self {
            Self::Ordinary {
                id,
                basic_params,
                results,
                color_filters,
            } => {
                match service.create_ordinary_session(
                    id,
                    basic_params.into_input(),
                    results.into_results(),
                ) {
                    CreateOrdinarySessionResult::Success => {}
                    CreateOrdinarySessionResult::SessionAlreadyExists => {
                        return Err(format!("session {id} already exists").into());
                    }
                }
                configure_color_filters(service, id, color_filters)
            }
            Self::Eye {
                id,
                basic_params,
                results,
                eye_params,
            } => match service.create_eye_session(
                id,
                basic_params.into_input(),
                eye_params.into_input(),
                results.into_results(),
            ) {
                CreateEyeSessionResult::Success => Ok(()),
                CreateEyeSessionResult::SessionAlreadyExists => {
                    Err(format!("session {id} already exists").into())
                }
            },
            Self::Object {
                id,
                basic_params,
                results,
                color_filters,
                object_detection_params,
                reference_objects,
            } => {
                match service.create_object_session(
                    id,
                    basic_params.into_input(),
                    object_detection_params.into_input(),
                    results.into_results(),
                ) {
                    CreateObjectSessionResult::Success => {}
                    CreateObjectSessionResult::SessionAlreadyExists => {
                        return Err(format!("session {id} already exists").into());
                    }
                }

                configure_color_filters(service, id, color_filters)?;
                for reference in reference_objects {
                    add_reference_object(service, id, reference)?;
                }
                Ok(())
            }
            Self::ThreeDTriangle { id, .. } => {
                match service.create_three_d_triangle_session(id, None) {
                    CreateThreeDTriangleSessionResult::Success => Ok(()),
                    CreateThreeDTriangleSessionResult::SessionAlreadyExists => {
                        Err(format!("session {id} already exists").into())
                    }
                    CreateThreeDTriangleSessionResult::InvalidInput(error) => {
                        Err(format!("invalid 3D triangle session calibration: {error}").into())
                    }
                }
            }
        }
    }
}

fn configure_color_filters(
    service: &mut Service,
    session_id: &str,
    filters: &[ColorFilterYaml],
) -> Result<(), Box<dyn Error>> {
    for filter in filters {
        match service.add_color_filter(
            session_id,
            filter.color.into(),
            filter.threshold_for_color.into(),
        ) {
            AddColorFilterResult::Success => {}
            AddColorFilterResult::SessionNotFound => {
                return Err(
                    format!("session {session_id} not found while adding color filter").into(),
                );
            }
            AddColorFilterResult::SessionTypeDoesNotSupportColorFilters => {
                return Err(format!("session {session_id} does not support color filters").into());
            }
        }
    }
    Ok(())
}

fn add_reference_object(
    service: &mut Service,
    session_id: &str,
    reference: &ReferenceObjectYaml,
) -> Result<(), Box<dyn Error>> {
    let result = match reference {
        ReferenceObjectYaml::ImagePath {
            object_id,
            image_path,
            surrounding_rectangle,
            include_biggest_mosaics_number,
        } => {
            let path = image_path.to_str().ok_or_else(|| {
                format!(
                    "reference image path is not valid UTF-8: {}",
                    image_path.display()
                )
            })?;
            let image = WrappedRgbImage::from_file(path)?;
            service.add_object_to_be_detected_as_image(
                session_id,
                object_id,
                &image,
                surrounding_rectangle.into_rectangle(),
                *include_biggest_mosaics_number,
            )
        }
        ReferenceObjectYaml::AsciiArt {
            object_id,
            ascii_art,
            include_biggest_mosaics_number,
            color_map,
        } => {
            if let Some(color_map) = color_map {
                let colors = color_map
                    .iter()
                    .map(|(character, color)| (*character, [color.red, color.green, color.blue]))
                    .collect();
                service.add_object_to_be_detected_as_ascii_art_with_colors(
                    session_id,
                    object_id,
                    ascii_art,
                    &colors,
                    *include_biggest_mosaics_number,
                )
            } else {
                service.add_object_to_be_detected_as_ascii_art(
                    session_id,
                    object_id,
                    ascii_art,
                    *include_biggest_mosaics_number,
                )
            }
        }
    };

    match result {
        AddObjectToBeDetectedResult::Success => Ok(()),
        AddObjectToBeDetectedResult::SessionNotFound => {
            Err(format!("session {session_id} not found while loading reference object").into())
        }
        AddObjectToBeDetectedResult::NoReferenceMosaicsDetected => match reference {
            ReferenceObjectYaml::ImagePath { image_path, .. } => Err(format!(
                "reference image {} did not produce any reference mosaics matching the configured rectangle and color filters",
                image_path.display()
            )
            .into()),
            ReferenceObjectYaml::AsciiArt { object_id, .. } => Err(format!(
                "ASCII-art reference object `{object_id}` did not produce any reference mosaics matching the configured color filters"
            )
            .into()),
        },
        AddObjectToBeDetectedResult::SessionTypeDoesNotSupportAddingObjectToBeDetected => {
            Err(format!("session {session_id} does not support reference objects").into())
        }
        AddObjectToBeDetectedResult::CalculationFailed(error) => Err(format!(
            "failed to calculate reference image mosaics for session {session_id}: {error}"
        )
        .into()),
    }
}

pub fn load_session_config(path: &Path) -> Result<SessionConfig, Box<dyn Error>> {
    let contents = fs::read_to_string(path)?;
    let mut config = parse_session_config(&contents)?;
    config.resolve_paths(path);
    config.validate_reference_objects()?;
    Ok(config)
}

pub fn load_session_config_from_str(
    contents: &str,
    base_dir: &Path,
) -> Result<SessionConfig, Box<dyn Error>> {
    let mut config = parse_session_config(contents)?;
    config.resolve_paths_relative_to(base_dir);
    config.validate_reference_objects()?;
    Ok(config)
}

fn parse_session_config(contents: &str) -> Result<SessionConfig, serde_yaml::Error> {
    let document: serde_yaml::Value = serde_yaml::from_str(contents)?;
    let session = document.get("session").cloned().unwrap_or(document);
    serde_yaml::from_value(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn inline_yaml_resolves_reference_paths_from_the_supplied_base_directory() {
        let unique_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        let base_dir = std::env::temp_dir().join(format!(
            "video-sentinel-inline-config-{}-{unique_id}",
            std::process::id()
        ));
        fs::create_dir(&base_dir).unwrap();
        fs::write(base_dir.join("reference.png"), []).unwrap();

        let yaml = r"
type: object
id: inline-object
reference_objects:
  - source: image_path
    object_id: reference
    image_path: reference.png
    surrounding_rectangle:
      top_left: { x: 0.0, y: 0.0 }
      bottom_right: { x: 1.0, y: 1.0 }
";
        let config = load_session_config_from_str(yaml, &base_dir).unwrap();
        let SessionConfig::Object {
            reference_objects, ..
        } = config
        else {
            panic!("expected object session");
        };
        let ReferenceObjectYaml::ImagePath { image_path, .. } = &reference_objects[0] else {
            panic!("expected image-path reference");
        };
        assert_eq!(image_path, &base_dir.join("reference.png"));
        fs::remove_dir_all(base_dir).unwrap();
    }

    #[test]
    fn inline_yaml_rejects_malformed_and_invalid_configs() {
        assert!(load_session_config_from_str("type: not-a-session", Path::new(".")).is_err());
        assert!(load_session_config_from_str("type: ordinary", Path::new(".")).is_err());
    }

    #[test]
    fn yaml_defaults_match_existing_ros_session_defaults() {
        let session: SessionConfig = serde_yaml::from_str("type: eye\nid: eye-session\n").unwrap();
        let SessionConfig::Eye {
            basic_params,
            eye_params,
            ..
        } = session
        else {
            panic!("expected eye session");
        };

        assert!(basic_params.do_grayscale);
        assert_eq!(basic_params.gradient_threshold, 15);
        assert_eq!(basic_params.blur_kernel_size, 0);
        assert_eq!(basic_params.num_mosaic_expansions, 1);
        assert!(basic_params.include_ascii_art);
        assert!(basic_params.include_complete_image_ascii);
        assert_eq!(basic_params.min_area, 0.0);
        assert_eq!(basic_params.relative_slice_tile_x, 1.0);
        assert_eq!(basic_params.relative_slice_tile_y, 1.0);
        assert!((eye_params.tile_params.tile_x - 0.1).abs() < f64::EPSILON);
        assert!((eye_params.bucket_delta - 0.05).abs() < f64::EPSILON);
        assert_eq!(eye_params.trace_params.num_skeleton, 18);
        assert!((eye_params.target_similarity - 0.7).abs() < f64::EPSILON);
        assert!(eye_params.do_adjust_similarity);
    }

    #[test]
    fn basic_min_area_yaml_defaults_and_accepts_explicit_value() {
        let defaults: BasicParamsYaml = serde_yaml::from_str("{}").unwrap();
        assert_eq!(defaults.into_input().min_area, 0.0);

        let explicit: BasicParamsYaml = serde_yaml::from_str("min_area: 12.5").unwrap();
        assert_eq!(explicit.into_input().min_area, 12.5);
    }

    #[test]
    fn relative_slice_tile_yaml_defaults_to_one_and_accepts_quarter_tiles() {
        let defaults: BasicParamsYaml = serde_yaml::from_str("{}").unwrap();
        let default_input = defaults.into_input();
        assert_eq!(default_input.relative_slice_tile_x, 1.0);
        assert_eq!(default_input.relative_slice_tile_y, 1.0);

        let explicit: BasicParamsYaml =
            serde_yaml::from_str("relative_slice_tile_x: 0.25\nrelative_slice_tile_y: 0.25\n")
                .unwrap();
        let explicit_input = explicit.into_input();
        assert_eq!(explicit_input.relative_slice_tile_x, 0.25);
        assert_eq!(explicit_input.relative_slice_tile_y, 0.25);
    }

    #[test]
    fn complete_image_ascii_yaml_defaults_to_true_and_accepts_false() {
        let defaults: BasicParamsYaml = serde_yaml::from_str("{}").unwrap();
        assert!(defaults.into_input().include_complete_image_ascii);

        let explicit: BasicParamsYaml =
            serde_yaml::from_str("include_complete_image_ascii: false").unwrap();
        assert!(!explicit.into_input().include_complete_image_ascii);
    }

    #[test]
    fn object_show_sub_mosaics_defaults_to_true_and_accepts_false() {
        let default_config: SessionConfig =
            serde_yaml::from_str("type: object\nid: default-object\n").unwrap();
        let SessionConfig::Object {
            object_detection_params,
            ..
        } = default_config
        else {
            panic!("expected object session");
        };
        assert!(object_detection_params.show_sub_mosaics);
        assert!(object_detection_params.do_adjust_similarity);

        let disabled_config: SessionConfig = serde_yaml::from_str(
            "type: object\nid: disabled-object\nobject_detection_params:\n  show_sub_mosaics: false\n",
        )
        .unwrap();
        let SessionConfig::Object {
            object_detection_params,
            ..
        } = disabled_config
        else {
            panic!("expected object session");
        };
        assert!(!object_detection_params.show_sub_mosaics);
    }

    #[test]
    fn similarity_adjustment_yaml_accepts_false_for_both_session_types() {
        let eye: EyeParamsYaml = serde_yaml::from_str("do_adjust_similarity: false").unwrap();
        let object: ObjectDetectionParamsYaml =
            serde_yaml::from_str("do_adjust_similarity: false").unwrap();
        assert!(!eye.into_input().do_adjust_similarity);
        assert!(!object.into_input().do_adjust_similarity);
    }

    #[test]
    fn session_config_loader_accepts_ros2_wrapped_and_top_level_documents() {
        let session = parse_session_config(
            "node:\n  name: example\ntopics:\n  image: /camera/image\nsession:\n  type: ordinary\n  id: wrapped-session\n",
        )
        .unwrap();
        assert_eq!(session.id(), "wrapped-session");

        let session = parse_session_config("type: ordinary\nid: direct-session\n").unwrap();
        assert_eq!(session.id(), "direct-session");
    }

    #[test]
    fn basic_params_yaml_explicit_mosaic_expansion_count_reaches_service() {
        let session: SessionConfig = serde_yaml::from_str(
            "type: ordinary\nid: ordinary-session\nbasic_params:\n  num_mosaic_expansions: 3\n  blur_kernel_size: 5\n",
        )
        .unwrap();
        let mut service = Service::new();
        session.configure_service(&mut service).unwrap();
        assert_eq!(
            service
                .get_basic_params("ordinary-session")
                .unwrap()
                .num_mosaic_expansions(),
            3
        );
        assert_eq!(
            service
                .get_basic_params("ordinary-session")
                .unwrap()
                .blur_kernel_size(),
            5
        );
    }

    #[test]
    fn reference_image_paths_resolve_relative_to_yaml_file() {
        let mut session: SessionConfig = serde_yaml::from_str(
            "type: object\nid: objects\nreference_objects:\n  - source: image_path\n    object_id: target\n    image_path: refs/target.png\n    surrounding_rectangle:\n      top_left: { x: 0.0, y: 0.0 }\n      bottom_right: { x: 1.0, y: 1.0 }\n",
        )
        .unwrap();
        session.resolve_paths(Path::new("/tmp/config/session.yaml"));

        let SessionConfig::Object {
            reference_objects, ..
        } = session
        else {
            panic!("expected object session");
        };
        let ReferenceObjectYaml::ImagePath { image_path, .. } = &reference_objects[0] else {
            panic!("expected image reference");
        };
        assert_eq!(image_path, Path::new("/tmp/config/refs/target.png"));
    }

    #[test]
    fn reference_mosaic_limit_is_optional_per_reference_source() {
        let session: SessionConfig = serde_yaml::from_str(
            "type: object\nid: objects\nreference_objects:\n  - source: image_path\n    object_id: image\n    image_path: image.png\n    surrounding_rectangle:\n      top_left: { x: 0.0, y: 0.0 }\n      bottom_right: { x: 10.0, y: 10.0 }\n    include_biggest_mosaics_number: 3\n  - source: ascii_art\n    object_id: limited-ascii\n    ascii_art: '###'\n    include_biggest_mosaics_number: 5\n  - source: ascii_art\n    object_id: unlimited-ascii\n    ascii_art: '###'\n",
        )
        .unwrap();
        let SessionConfig::Object {
            reference_objects, ..
        } = session
        else {
            panic!("expected object session");
        };
        assert!(matches!(
            &reference_objects[0],
            ReferenceObjectYaml::ImagePath {
                include_biggest_mosaics_number: Some(3),
                ..
            }
        ));
        assert!(matches!(
            &reference_objects[1],
            ReferenceObjectYaml::AsciiArt {
                include_biggest_mosaics_number: Some(5),
                ..
            }
        ));
        assert!(matches!(
            &reference_objects[2],
            ReferenceObjectYaml::AsciiArt {
                include_biggest_mosaics_number: None,
                ..
            }
        ));
    }

    #[test]
    fn ascii_art_color_map_requires_every_non_whitespace_character() {
        let config: SessionConfig = serde_yaml::from_str(
            "type: object\nid: objects\nreference_objects:\n  - source: ascii_art\n    object_id: colored\n    ascii_art: 'R R'\n    color_map:\n      R: { red: 255, green: 0, blue: 0 }\n",
        )
        .unwrap();
        assert!(config.validate_reference_objects().is_ok());
        let SessionConfig::Object {
            reference_objects, ..
        } = &config
        else {
            panic!("expected object session");
        };
        let ReferenceObjectYaml::AsciiArt {
            color_map: Some(color_map),
            ..
        } = &reference_objects[0]
        else {
            panic!("expected ASCII-art color map");
        };
        assert_eq!(color_map[&'R'].red, 255);
        assert_eq!(color_map[&'R'].green, 0);
        assert_eq!(color_map[&'R'].blue, 0);

        let config: SessionConfig = serde_yaml::from_str(
            "type: object\nid: objects\nreference_objects:\n  - source: ascii_art\n    object_id: incomplete\n    ascii_art: 'RG'\n    color_map:\n      R: { red: 255, green: 0, blue: 0 }\n",
        )
        .unwrap();
        let mut service = Service::new();
        let error = config
            .configure_service(&mut service)
            .expect_err("unmapped ASCII-art characters should be rejected");
        assert!(error.to_string().contains("'G'"));
        assert!(service.get_object_session("objects").is_none());
    }

    #[test]
    fn ascii_art_color_map_is_used_when_configuring_service() {
        let config: SessionConfig = serde_yaml::from_str(
            r"
type: object
id: objects
basic_params:
  do_grayscale: false
color_filters:
  - color: { red: 255, green: 0, blue: 0 }
    threshold_for_color: { red: 5, green: 5, blue: 5 }
reference_objects:
  - source: ascii_art
    object_id: red-shape
    ascii_art: |
      RRRRRRR
      RRRRRRR
      RRRRRRR
      RRRRRRR
      RRRRRRR
      RRRRRRR
      RRRRRRR
    color_map:
      R: { red: 255, green: 0, blue: 0 }
",
        )
        .unwrap();
        let mut service = Service::new();
        config
            .configure_service(&mut service)
            .expect("mapped ASCII-art reference should configure successfully");

        let object_session = service
            .get_object_session("objects")
            .expect("object session should be configured");
        let mosaic = object_session.objects_to_be_detected[0]
            .get_mosaics(1)
            .into_iter()
            .next()
            .expect("colored reference should produce a mosaic");
        let color = mosaic
            .get_relative_mosaic()
            .get_mosaic()
            .get_average_color();
        assert!(color.x > 250.0 && color.y < 5.0 && color.z < 5.0);
    }

    #[test]
    fn triangle_config_keeps_legacy_timestamp_alias_and_defaults() {
        let config: SessionConfig = serde_yaml::from_str(
            "type: three_d_triangle\nid: triangles\nmax_timestamp_difference_ms: 7\n",
        )
        .unwrap();
        assert!(matches!(
            config,
            SessionConfig::ThreeDTriangle {
                frame_max_time_difference_ms: 7,
                max_pending_messages: 10,
                ..
            }
        ));
    }
}
