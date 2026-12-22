#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use crate::bucketed_mosaics::BucketedMosaics;
use crate::eye::deduce_bucketed_mosaics;
use crate::eye::deduce_rectangles;
use crate::math::AnonymizedCoordinateSystem;
use crate::math::CoordinateSystem2D;
use crate::mosaics::AnonymizedMosaic;
use crate::mosaics::Results;
use crate::mosaics::WrappedObject;
use crate::mosaics::deduce_mosaics;
use crate::object_detection::detect_objects;
use crate::slices;
use crate::slices::BasicParams;
use crate::slices::Color;
use crate::slices::Rectangle;
use crate::slices::WrappedRgbImage;
use crate::slices::calculate_slices;
use crate::slices::find_connected_slices;
use num_traits::ToPrimitive;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use tokio::task::JoinSet;
use vs_core::math::Vec2D;
use vs_math3d::math::Vec3d;

use super::{
    AsciiArt, Circle, ColorFilter, ColoredAnonymizedMosaic, EnrichedMosaic, EyeSession,
    GetRectanglesSuccess, ObjectSession, OrdinarySession, Point, RgbColor, Slice, SliceLine,
    SubEnrichedMosaic,
};

pub(super) fn usize_from_u32(value: u32) -> usize {
    value
        .to_usize()
        .expect("image dimension should fit within usize")
}

pub(super) fn f64_from_usize(value: usize) -> f64 {
    value
        .to_f64()
        .expect("image dimension should fit within f64")
}

pub(super) fn u8_from_f64(value: f64) -> u8 {
    value
        .round()
        .to_u8()
        .expect("average color channel should fit within u8")
}

fn rgb_from_average(average: Vec3d) -> RgbColor {
    RgbColor {
        red: u8_from_f64(average.x),
        green: u8_from_f64(average.y),
        blue: u8_from_f64(average.z),
    }
}

fn pixel_index(coordinate: f64) -> usize {
    coordinate
        .floor()
        .to_usize()
        .expect("slice coordinate should be a non-negative pixel index")
}

fn ascii_glyphs() -> impl Iterator<Item = char> {
    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!@#$%^&*()-_=+[]{};:'\",.<>/?\\|`~"
        .chars()
        .chain((0x00a1..=0xd7ff).filter_map(char::from_u32))
        .chain((0xe000..=0x0010_ffff).filter_map(char::from_u32))
        .filter(|glyph| {
            !glyph.is_control()
                && !glyph.is_whitespace()
                && !matches!(*glyph as u32, 0x0300..=0x036f | 0xfe00..=0xfe0f)
        })
}

fn create_ascii_art(slice_lines: &[SliceLine]) -> AsciiArt {
    let min_x = slice_lines
        .iter()
        .flat_map(|line| line.slices.iter().map(|slice| pixel_index(slice.start.x)))
        .min()
        .expect("a mosaic should contain at least one slice");
    let max_x = slice_lines
        .iter()
        .flat_map(|line| line.slices.iter().map(|slice| pixel_index(slice.end.x)))
        .max()
        .expect("a mosaic should contain at least one slice");
    let min_y = slice_lines
        .iter()
        .filter(|line| !line.slices.is_empty())
        .map(|line| line.line_number)
        .min()
        .expect("a mosaic should contain at least one slice");
    let max_y = slice_lines
        .iter()
        .filter(|line| !line.slices.is_empty())
        .map(|line| line.line_number)
        .max()
        .expect("a mosaic should contain at least one slice");
    let width = max_x - min_x + 1;
    let height = usize::try_from(i64::from(max_y) - i64::from(min_y) + 1)
        .expect("ASCII art row span should fit within usize");
    let mut rows = vec![vec![' '; width]; height];

    let mut glyphs = ascii_glyphs();
    let mut glyph_by_color = BTreeMap::new();
    let mut color_map = BTreeMap::new();
    for slice in slice_lines.iter().flat_map(|line| &line.slices) {
        let average_color = slice
            .average_color
            .expect("ASCII art slices must have their average color calculated");
        let color = [average_color.red, average_color.green, average_color.blue];
        glyph_by_color.entry(color).or_insert_with(|| {
            let glyph = glyphs
                .next()
                .expect("distinct slice colors exceed available Unicode glyphs");
            color_map.insert(glyph, average_color);
            glyph
        });
    }

    for line in slice_lines.iter().filter(|line| !line.slices.is_empty()) {
        let row_offset = usize::try_from(i64::from(line.line_number) - i64::from(min_y))
            .expect("ASCII art row offset should fit within usize");
        let row = &mut rows[row_offset];
        for slice in &line.slices {
            let average_color = slice
                .average_color
                .expect("ASCII art slices must have their average color calculated");
            let color = [average_color.red, average_color.green, average_color.blue];
            let glyph = glyph_by_color[&color];
            let start_x = pixel_index(slice.start.x).max(min_x) - min_x;
            let end_x = pixel_index(slice.end.x).min(max_x) - min_x;
            for pixel in &mut row[start_x..=end_x] {
                *pixel = glyph;
            }
        }
    }

    AsciiArt {
        ascii_str: rows
            .into_iter()
            .map(String::from_iter)
            .collect::<Vec<_>>()
            .join("\n"),
        color_map,
    }
}

pub(super) fn create_complete_image_ascii(image: &WrappedRgbImage) -> Result<AsciiArt, String> {
    let rgb_data = image
        .rgb_data()
        .map_err(|error| format!("failed to read RGB frame for ASCII art: {error}"))?;
    let width = usize_from_u32(image.width());
    let height = usize_from_u32(image.height());
    let expected_len = width
        .checked_mul(height)
        .and_then(|pixel_count| pixel_count.checked_mul(3))
        .ok_or_else(|| "frame dimensions overflow while creating ASCII art".to_owned())?;
    if rgb_data.len() != expected_len {
        return Err(format!(
            "RGB frame data has {} bytes, expected {expected_len}",
            rgb_data.len()
        ));
    }
    let (pixels, remainder) = rgb_data.as_chunks::<3>();
    if !remainder.is_empty() {
        return Err("RGB frame data does not contain complete pixels".to_owned());
    }
    let colors = pixels.iter().copied().collect::<BTreeSet<_>>();
    let mut glyphs = ascii_glyphs();
    let mut glyph_by_color = BTreeMap::new();
    let mut color_map = BTreeMap::new();
    for color in colors {
        let Some(glyph) = glyphs.next() else {
            return Err("distinct frame colors exceed available Unicode glyphs".to_owned());
        };
        glyph_by_color.insert(color, glyph);
        color_map.insert(
            glyph,
            RgbColor {
                red: color[0],
                green: color[1],
                blue: color[2],
            },
        );
    }

    let mut rows = Vec::with_capacity(height);
    for row_index in 0..height {
        let row_start = row_index * width;
        let row = pixels[row_start..row_start + width]
            .iter()
            .map(|pixel| glyph_by_color[pixel])
            .collect::<String>();
        rows.push(row);
    }
    Ok(AsciiArt {
        ascii_str: rows.join("\n"),
        color_map,
    })
}

fn share_frame_ascii_colors(
    mosaics: &mut [EnrichedMosaic],
    complete_image_ascii: &mut AsciiArt,
) -> Result<(), String> {
    let mut glyph_by_color = complete_image_ascii
        .color_map
        .iter()
        .map(|(glyph, color)| ([color.red, color.green, color.blue], *glyph))
        .collect::<BTreeMap<_, _>>();
    let used_glyphs = glyph_by_color.values().copied().collect::<BTreeSet<_>>();
    let mut mosaic_colors = BTreeSet::new();
    for mosaic in mosaics.iter() {
        collect_ascii_colors(mosaic.ascii_art.as_ref(), &mut mosaic_colors);
        for sub_mosaic in &mosaic.sub_mosaics {
            collect_ascii_colors(sub_mosaic.ascii_art.as_ref(), &mut mosaic_colors);
        }
    }

    let mut glyphs = ascii_glyphs().filter(|glyph| !used_glyphs.contains(glyph));
    for color in mosaic_colors {
        if glyph_by_color.contains_key(&color) {
            continue;
        }
        let Some(glyph) = glyphs.next() else {
            return Err("distinct mosaic colors exceed available Unicode glyphs".to_owned());
        };
        glyph_by_color.insert(color, glyph);
        complete_image_ascii.color_map.insert(
            glyph,
            RgbColor {
                red: color[0],
                green: color[1],
                blue: color[2],
            },
        );
    }

    for mosaic in mosaics {
        remap_ascii_colors(&mut mosaic.ascii_art, &glyph_by_color);
        for sub_mosaic in &mut mosaic.sub_mosaics {
            remap_ascii_colors(&mut sub_mosaic.ascii_art, &glyph_by_color);
        }
    }
    Ok(())
}

fn collect_ascii_colors(ascii_art: Option<&AsciiArt>, colors: &mut BTreeSet<[u8; 3]>) {
    if let Some(ascii_art) = ascii_art {
        colors.extend(
            ascii_art
                .color_map
                .values()
                .map(|color| [color.red, color.green, color.blue]),
        );
    }
}

fn remap_ascii_colors(ascii_art: &mut Option<AsciiArt>, glyph_by_color: &BTreeMap<[u8; 3], char>) {
    let Some(ascii_art) = ascii_art else {
        return;
    };
    let old_color_map = std::mem::take(&mut ascii_art.color_map);
    let glyph_by_old_glyph = old_color_map
        .iter()
        .map(|(glyph, color)| {
            (
                *glyph,
                glyph_by_color[&[color.red, color.green, color.blue]],
            )
        })
        .collect::<BTreeMap<_, _>>();
    ascii_art.ascii_str = ascii_art
        .ascii_str
        .chars()
        .map(|glyph| glyph_by_old_glyph.get(&glyph).copied().unwrap_or(glyph))
        .collect();
    ascii_art.color_map = old_color_map
        .into_values()
        .map(|color| (glyph_by_color[&[color.red, color.green, color.blue]], color))
        .collect();
}

pub(super) fn frame_success(
    mut mosaics: Vec<EnrichedMosaic>,
    mut complete_image_ascii: Option<AsciiArt>,
) -> Result<GetRectanglesSuccess, String> {
    if let Some(ascii_art) = &mut complete_image_ascii {
        share_frame_ascii_colors(&mut mosaics, ascii_art)?;
    }
    Ok(GetRectanglesSuccess {
        mosaics,
        complete_image_ascii,
    })
}

pub(super) fn mosaic_matches_color_filters(
    mosaic: &AnonymizedMosaic,
    filters: &[ColorFilter],
) -> bool {
    if filters.is_empty() {
        return true;
    }
    let average = rgb_from_average(mosaic.get_mosaic().get_average_color());
    filters.iter().any(|filter| filter.matches(average))
}

pub(super) fn calculate_ordinary_mosaics(
    basic_params: BasicParams,
    results: Results,
    image: &WrappedRgbImage,
) -> Vec<AnonymizedMosaic> {
    let width = usize_from_u32(image.width());
    let height = usize_from_u32(image.height());
    let rectangle = Rectangle::new(
        Vec2D::new(0.0, 0.0),
        Vec2D::new(f64_from_usize(width), f64_from_usize(height)),
    );
    let slices = calculate_slices(image, rectangle, basic_params);
    let connected_slices = find_connected_slices(&mut slices.clone());
    deduce_mosaics(
        connected_slices.clone(),
        basic_params.min_area(),
        &crate::math::Rectangle2D::new(rectangle.get_top_left(), rectangle.get_bottom_right()),
    )
    .into_iter()
    .map(|wrapped_relative_mosaic| {
        AnonymizedMosaic::new(
            results,
            wrapped_relative_mosaic.get_mosaic(),
            Some(wrapped_relative_mosaic),
        )
    })
    .collect()
}

pub(super) trait EnrichmentSource {
    fn get_uuid(&self) -> uuid::Uuid;
    fn get_mosaic_type(&self) -> super::MosaicType;
    fn get_bounding_box(&self) -> crate::math::CoordinatedRectangle2D;
    fn get_bounding_circle(&self) -> crate::math::CoordinatedCircle2D;
    fn get_center_of_mass(&self) -> crate::math::CoordinatedPoint2D;
    fn get_area(&self) -> f64;
    fn get_slice_matrix(&self) -> crate::slices::SliceMatrix;
    fn get_average_color(&self) -> Vec3d;
}

impl EnrichmentSource for AnonymizedMosaic {
    fn get_uuid(&self) -> uuid::Uuid {
        AnonymizedMosaic::get_uuid(self)
    }

    fn get_mosaic_type(&self) -> super::MosaicType {
        super::MosaicType::Mosaic
    }

    fn get_bounding_box(&self) -> crate::math::CoordinatedRectangle2D {
        AnonymizedMosaic::get_bounding_box(self)
    }

    fn get_bounding_circle(&self) -> crate::math::CoordinatedCircle2D {
        AnonymizedMosaic::get_bounding_circle(self)
    }

    fn get_center_of_mass(&self) -> crate::math::CoordinatedPoint2D {
        AnonymizedMosaic::get_center_of_mass(self)
    }

    fn get_area(&self) -> f64 {
        AnonymizedMosaic::get_area(self)
    }

    fn get_slice_matrix(&self) -> crate::slices::SliceMatrix {
        self.get_mosaic().get_slice_matrix()
    }

    fn get_average_color(&self) -> Vec3d {
        AnonymizedMosaic::get_average_color(self)
    }
}

impl EnrichmentSource for WrappedObject {
    fn get_uuid(&self) -> uuid::Uuid {
        WrappedObject::get_uuid(self)
    }

    fn get_mosaic_type(&self) -> super::MosaicType {
        super::MosaicType::Object
    }

    fn get_bounding_box(&self) -> crate::math::CoordinatedRectangle2D {
        WrappedObject::get_bounding_box(self)
    }

    fn get_bounding_circle(&self) -> crate::math::CoordinatedCircle2D {
        WrappedObject::get_bounding_circle(self)
    }

    fn get_center_of_mass(&self) -> crate::math::CoordinatedPoint2D {
        WrappedObject::get_center_of_mass(self)
    }

    fn get_area(&self) -> f64 {
        WrappedObject::get_area(self)
    }

    fn get_slice_matrix(&self) -> crate::slices::SliceMatrix {
        WrappedObject::get_slice_matrix(self)
    }

    fn get_average_color(&self) -> Vec3d {
        WrappedObject::get_average_color(self)
    }
}

pub(super) fn deduce_enriched_mosaic<S: EnrichmentSource>(
    source: &S,
    color: Color,
    label: Option<String>,
    results: Results,
) -> EnrichedMosaic {
    let slice_matrix = source.get_slice_matrix();
    let calculate_slice_colors = slice_matrix.include_ascii_art();
    deduce_enriched_mosaic_with_slice_colors(
        source,
        &slice_matrix,
        color,
        label,
        results,
        calculate_slice_colors,
    )
}

fn deduce_enriched_mosaic_with_slice_colors<S: EnrichmentSource>(
    source: &S,
    slice_matrix: &crate::slices::SliceMatrix,
    color: Color,
    label: Option<String>,
    results: Results,
    calculate_slice_colors: bool,
) -> EnrichedMosaic {
    let global_coordinate_system = AnonymizedCoordinateSystem::Direct(CoordinateSystem2D::new(
        Vec2D::new(0.0, 0.0),
        Vec2D::new(1.0, 0.0),
        Vec2D::new(0.0, 1.0),
    ));
    let slice_matrix_output: Vec<SliceLine> = slice_matrix
        .get_slice_lines()
        .into_iter()
        .map(|slice_line| SliceLine {
            line_number: slice_line.get_line_number(),
            slices: slice_line
                .get_slices()
                .iter()
                .map(|slice| Slice {
                    start: Point {
                        x: slice
                            .get_start()
                            .convert_to(global_coordinate_system.clone())
                            .get_x(),
                        y: slice
                            .get_start()
                            .convert_to(global_coordinate_system.clone())
                            .get_y(),
                    },
                    end: Point {
                        x: slice
                            .get_end()
                            .convert_to(global_coordinate_system.clone())
                            .get_x(),
                        y: slice
                            .get_end()
                            .convert_to(global_coordinate_system.clone())
                            .get_y(),
                    },
                    average_color: calculate_slice_colors
                        .then(|| rgb_from_average(slice_matrix.get_average_color_for_slice(slice))),
                })
                .collect(),
        })
        .collect();
    let bounding_box = source.get_bounding_box();
    let bounding_circle = source.get_bounding_circle();
    let area = source.get_area();
    let average_color = rgb_from_average(source.get_average_color());
    let ascii_art = slice_matrix
        .include_ascii_art()
        .then(|| create_ascii_art(&slice_matrix_output));
    let global_bounding_box = bounding_box.to_global_rectangle();
    let global_bounding_circle_center = bounding_circle
        .get_center()
        .convert_to(global_coordinate_system.clone())
        .get_local_point();
    let global_center_of_mass = source
        .get_center_of_mass()
        .convert_to(global_coordinate_system.clone());
    EnrichedMosaic {
        uuid: source.get_uuid(),
        mosaic_type: source.get_mosaic_type(),
        bounding_box: slices::Rectangle::new_from_math_rectangle(&global_bounding_box),
        bounding_circle: Circle {
            center: global_bounding_circle_center,
            radius: bounding_circle.get_radius(),
        },
        color,
        label,
        area,
        center_of_mass: global_center_of_mass.get_local_point(),
        slice_matrix: slice_matrix_output,
        average_color,
        ascii_art,
        results,
        sub_mosaics: Vec::new(),
    }
}

pub(super) fn deduce_enriched_object(
    mosaics: &[AnonymizedMosaic],
    _color: &Color,
    label: Option<&String>,
    results: Results,
    show_sub_mosaics: bool,
) -> Result<Vec<EnrichedMosaic>, String> {
    let object = WrappedObject::new(mosaics.to_vec())?;
    let object_slice_matrix = object.get_slice_matrix();
    let mut enriched = deduce_enriched_mosaic_with_slice_colors(
        &object,
        &object_slice_matrix,
        Color::Green,
        label.cloned(),
        results,
        true,
    );
    let child_mosaics = mosaics
        .iter()
        .map(|mosaic| {
            let slice_matrix = mosaic.get_mosaic().get_slice_matrix();
            deduce_enriched_mosaic_with_slice_colors(
                mosaic,
                &slice_matrix,
                Color::Blue,
                label.cloned(),
                results,
                true,
            )
        })
        .collect::<Vec<_>>();
    enriched.sub_mosaics = child_mosaics
        .iter()
        .cloned()
        .map(SubEnrichedMosaic::from)
        .collect();

    let mut enriched_mosaics = vec![enriched];
    if show_sub_mosaics {
        enriched_mosaics.extend(child_mosaics);
    }
    Ok(enriched_mosaics)
}

pub(super) fn calculate_ordinary(
    ordinary_session: &OrdinarySession,
    image: &WrappedRgbImage,
) -> Vec<ColoredAnonymizedMosaic> {
    let mosaics = calculate_ordinary_mosaics(
        ordinary_session.basic_params,
        ordinary_session.results,
        image,
    );
    mosaics
        .into_iter()
        .map(|mosaic| ColoredAnonymizedMosaic::new(Color::Green, None, mosaic.clone()))
        .collect()
}

pub(super) async fn calculate_eye(
    eye_session: &EyeSession,
    image: WrappedRgbImage,
) -> Result<(Vec<ColoredAnonymizedMosaic>, BucketedMosaics), String> {
    let image_width = f64::from(image.width());
    let image_height = f64::from(image.height());
    let surrounding_rectangle =
        Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(image_width, image_height));
    let basic_params = eye_session.basic_params;
    let results = eye_session.results;
    let current_mosaics = tokio::task::spawn_blocking(move || {
        calculate_ordinary_mosaics(basic_params, results, &image)
    })
    .await
    .map_err(|error| format!("failed to calculate eye frame mosaics: {error}"))?;
    let current_bucketed_mosaics = deduce_bucketed_mosaics(
        current_mosaics.clone(),
        surrounding_rectangle,
        eye_session.eye_params.tile_params,
        eye_session.eye_params.bucket_delta,
        eye_session.eye_params.trace_params,
    )
    .await?;
    let Some(previous_bucketed_mosaics) = eye_session.cached_previous_mosaics.clone() else {
        return Ok((
            current_mosaics
                .into_iter()
                .map(|mosaic| ColoredAnonymizedMosaic::new(Color::Red, None, mosaic))
                .collect(),
            current_bucketed_mosaics,
        ));
    };
    let rectangles = deduce_rectangles(
        previous_bucketed_mosaics,
        current_mosaics,
        eye_session.eye_params,
        surrounding_rectangle,
    )
    .await?;
    Ok((
        rectangles
            .into_iter()
            .map(|colored_rectangle| {
                ColoredAnonymizedMosaic::new(
                    colored_rectangle.get_color(),
                    None,
                    colored_rectangle.get_mosaics()[0].clone(),
                )
            })
            .collect(),
        current_bucketed_mosaics,
    ))
}

pub(super) async fn calculate_object(
    object_session: &ObjectSession,
    image: WrappedRgbImage,
) -> Result<Vec<ColoredAnonymizedMosaic>, String> {
    let image_width = f64::from(image.width());
    let image_height = f64::from(image.height());
    let surrounding_rectangle =
        Rectangle::new(Vec2D::new(0.0, 0.0), Vec2D::new(image_width, image_height));
    let basic_params = object_session.basic_params;
    let results = object_session.results;
    let color_filters = object_session.color_filters.clone();
    let current_mosaics = tokio::task::spawn_blocking(move || {
        let mut mosaics = calculate_ordinary_mosaics(basic_params, results, &image);
        if !color_filters.is_empty() {
            mosaics.retain(|mosaic| mosaic_matches_color_filters(mosaic, &color_filters));
        }
        mosaics
    })
    .await
    .map_err(|error| format!("failed to calculate object frame mosaics: {error}"))?;
    let bucketed_mosaics = Arc::new(
        deduce_bucketed_mosaics(
            current_mosaics,
            surrounding_rectangle,
            object_session.object_detection_params.tile_params,
            object_session.object_detection_params.bucket_delta,
            object_session.object_detection_params.trace_params,
        )
        .await?,
    );
    let object_detection_params = Arc::new(object_session.object_detection_params);
    let reference_objects = object_session.objects_to_be_detected.clone();
    let mut join_set = JoinSet::new();

    for (index, reference_object) in reference_objects.into_iter().enumerate() {
        let bucketed_mosaics = Arc::clone(&bucketed_mosaics);
        let object_detection_params = Arc::clone(&object_detection_params);
        let results = object_session.results;
        let object_id = reference_object.get_id();
        join_set.spawn_blocking(move || {
            (
                index,
                object_id,
                detect_objects(
                    &reference_object,
                    bucketed_mosaics.as_ref(),
                    *object_detection_params.as_ref(),
                    surrounding_rectangle,
                    results,
                ),
            )
        });
    }

    let mut indexed_rectangles = Vec::new();
    while let Some(joined_result) = join_set.join_next().await {
        let indexed_group = joined_result
            .map_err(|error| format!("failed to join object detection task: {error}"))?;
        indexed_rectangles.push(indexed_group);
    }
    indexed_rectangles.sort_by_key(|(index, _, _)| *index);

    let rectangles: Vec<_> = indexed_rectangles
        .into_iter()
        .flat_map(|(_, object_id, rectangles)| {
            rectangles
                .into_iter()
                .map(move |colored_rectangle| (object_id.clone(), colored_rectangle))
        })
        .collect();
    Ok(rectangles
        .into_iter()
        .map(|(object_id, colored_rectangle)| {
            ColoredAnonymizedMosaic::with_mosaics(
                colored_rectangle.get_color(),
                Some(object_id),
                colored_rectangle.get_mosaics(),
            )
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_art_assigns_distinct_unicode_glyphs_when_ascii_palette_is_exhausted() {
        let slices = (0..100)
            .map(|index| Slice {
                start: Point {
                    x: f64::from(index * 2),
                    y: 0.0,
                },
                end: Point {
                    x: f64::from(index * 2),
                    y: 0.0,
                },
                average_color: Some(RgbColor {
                    red: index,
                    green: 0,
                    blue: 0,
                }),
            })
            .collect();
        let art = create_ascii_art(&[SliceLine {
            line_number: 0,
            slices,
        }]);

        assert_eq!(art.color_map.len(), 100);
        assert!(art.color_map.keys().any(|glyph| !glyph.is_ascii()));
        assert!(!art.ascii_str.is_ascii());
    }
}
