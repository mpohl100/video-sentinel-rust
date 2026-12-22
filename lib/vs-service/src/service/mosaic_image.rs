use num_traits::ToPrimitive;

use crate::slices::WrappedRgbImage;

use super::SliceLine;

/// Reusable source-pixel access for rendering multiple mosaics from one video frame.
pub struct MosaicRasterizer {
    width: usize,
    height: usize,
    rgb: Vec<u8>,
}

impl MosaicRasterizer {
    /// Reads and validates the source image pixels once for a frame.
    ///
    /// # Errors
    ///
    /// Returns an error if image dimensions overflow, RGB pixels cannot be read, or the pixel
    /// buffer does not match the image dimensions.
    pub fn new(source_image: &WrappedRgbImage) -> Result<Self, String> {
        let source_width = usize::try_from(source_image.width())
            .map_err(|error| format!("invalid source image width: {error}"))?;
        let source_height = usize::try_from(source_image.height())
            .map_err(|error| format!("invalid source image height: {error}"))?;
        let expected_len = source_width
            .checked_mul(source_height)
            .and_then(|pixels| pixels.checked_mul(3))
            .ok_or_else(|| {
                "source image dimensions overflow while rasterizing a mosaic".to_owned()
            })?;
        let source_rgb = source_image
            .rgb_data()
            .map_err(|error| format!("failed to read source RGB pixels: {error}"))?;
        if source_rgb.len() != expected_len {
            return Err(format!(
                "source RGB data has {} bytes, expected {expected_len}",
                source_rgb.len()
            ));
        }
        Ok(Self {
            width: source_width,
            height: source_height,
            rgb: source_rgb,
        })
    }

    /// Renders one mosaic with black pixels outside the mosaic's slice spans.
    ///
    /// # Errors
    ///
    /// Returns an error if the requested dimension is zero, the slice matrix is empty or outside
    /// the source image, image dimensions overflow, or the output image cannot be created/resized.
    pub fn render(
        &self,
        slice_matrix: &[SliceLine],
        max_dimension: u32,
    ) -> Result<WrappedRgbImage, String> {
        if max_dimension == 0 {
            return Err("maximum mosaic image dimension must be positive".to_owned());
        }

        let source_width = self.width;
        let source_height = self.height;

        let mut bounds: Option<(usize, usize, usize, usize)> = None;
        for line in slice_matrix.iter().filter(|line| !line.slices.is_empty()) {
            if line.line_number < 0 {
                return Err(format!("mosaic slice row {} is negative", line.line_number));
            }
            let row_index = usize::try_from(line.line_number)
                .map_err(|error| format!("invalid mosaic slice row: {error}"))?;
            if row_index >= source_height {
                return Err(format!(
                    "mosaic slice row {} is outside source image height {source_height}",
                    line.line_number
                ));
            }
            for slice in &line.slices {
                let start_x = pixel_index(slice.start.x)?;
                let end_x = pixel_index(slice.end.x)?;
                if start_x > end_x || end_x >= source_width {
                    return Err(format!(
                        "mosaic slice x range {start_x}..={end_x} is outside source image width {source_width}"
                    ));
                }
                bounds = Some(match bounds {
                    Some((min_x, max_x, min_y, max_y)) => (
                        min_x.min(start_x),
                        max_x.max(end_x),
                        min_y.min(row_index),
                        max_y.max(row_index),
                    ),
                    None => (start_x, end_x, row_index, row_index),
                });
            }
        }
        let (min_x, max_x, min_y, max_y) =
            bounds.ok_or_else(|| "mosaic has no slice pixels to rasterize".to_owned())?;
        let crop_width = max_x
            .checked_sub(min_x)
            .and_then(|width| width.checked_add(1))
            .ok_or_else(|| "mosaic crop width overflow".to_owned())?;
        let crop_height = max_y
            .checked_sub(min_y)
            .and_then(|height| height.checked_add(1))
            .ok_or_else(|| "mosaic crop height overflow".to_owned())?;
        let crop_len = crop_width
            .checked_mul(crop_height)
            .and_then(|pixels| pixels.checked_mul(3))
            .ok_or_else(|| "mosaic crop dimensions overflow".to_owned())?;
        let mut crop_rgb = vec![0; crop_len];

        for line in slice_matrix.iter().filter(|line| !line.slices.is_empty()) {
            let row_index = usize::try_from(line.line_number)
                .map_err(|error| format!("invalid mosaic slice row: {error}"))?;
            for slice in &line.slices {
                let start_x = pixel_index(slice.start.x)?;
                let end_x = pixel_index(slice.end.x)?;
                let source_start = (row_index * source_width + start_x) * 3;
                let destination_start = ((row_index - min_y) * crop_width + (start_x - min_x)) * 3;
                let byte_len = (end_x - start_x + 1) * 3;
                crop_rgb[destination_start..destination_start + byte_len]
                    .copy_from_slice(&self.rgb[source_start..source_start + byte_len]);
            }
        }

        let crop_width = u32::try_from(crop_width)
            .map_err(|error| format!("mosaic crop width is too large: {error}"))?;
        let crop_height = u32::try_from(crop_height)
            .map_err(|error| format!("mosaic crop height is too large: {error}"))?;
        let image = WrappedRgbImage::from_rgb_data(crop_width, crop_height, &crop_rgb)
            .map_err(|error| format!("failed to create mosaic raster image: {error}"))?;
        image
            .resize_to_fit(max_dimension, max_dimension)
            .map_err(|error| format!("failed to resize mosaic raster image: {error}"))
    }
}

fn pixel_index(coordinate: f64) -> Result<usize, String> {
    coordinate
        .floor()
        .to_usize()
        .ok_or_else(|| format!("invalid mosaic slice coordinate {coordinate}"))
}

#[cfg(test)]
mod tests {
    use super::MosaicRasterizer;
    use crate::service::SliceLine;
    use crate::service::{Point, Slice};
    use crate::slices::WrappedRgbImage;

    fn slice(start_x: f64, end_x: f64, y: f64) -> Slice {
        Slice {
            start: Point { x: start_x, y },
            end: Point { x: end_x, y },
            average_color: None,
        }
    }

    #[test]
    fn rasterizes_inclusive_source_spans_and_bounds_output_dimensions() {
        let image = WrappedRgbImage::new_with_color(4, 3, [0, 0, 0]);
        image.set_pixel(1, 1, [200, 10, 20]);
        image.set_pixel(2, 1, [30, 210, 40]);
        let lines = vec![SliceLine {
            line_number: 1,
            slices: vec![slice(1.0, 2.0, 1.0)],
        }];
        let rasterizer = MosaicRasterizer::new(&image).unwrap();

        let mosaic = rasterizer.render(&lines, 2).unwrap();

        assert_eq!((mosaic.width(), mosaic.height()), (2, 1));
        assert_eq!(mosaic.get_pixel(0, 0), [200, 10, 20]);
        assert_eq!(mosaic.get_pixel(1, 0), [30, 210, 40]);
    }

    #[test]
    fn rejects_empty_or_out_of_bounds_mosaics() {
        let image = WrappedRgbImage::new_with_color(2, 2, [0, 0, 0]);
        let rasterizer = MosaicRasterizer::new(&image).unwrap();
        assert!(rasterizer.render(&[], 2).is_err());
        assert!(
            rasterizer
                .render(
                    &[SliceLine {
                        line_number: -1,
                        slices: vec![slice(0.0, 0.0, -1.0)],
                    }],
                    2,
                )
                .is_err()
        );
        assert!(
            rasterizer
                .render(
                    &[SliceLine {
                        line_number: 2,
                        slices: vec![slice(0.0, 0.0, 2.0)],
                    }],
                    2,
                )
                .is_err()
        );
    }

    #[test]
    fn rasterizer_reuses_source_pixels_for_multiple_mosaics() {
        let image = WrappedRgbImage::new_with_color(2, 1, [1, 2, 3]);
        let rasterizer = MosaicRasterizer::new(&image).unwrap();
        let line = [SliceLine {
            line_number: 0,
            slices: vec![slice(1.0, 1.0, 0.0)],
        }];

        let first = rasterizer.render(&line, 1).unwrap();
        let second = rasterizer.render(&line, 1).unwrap();

        assert_eq!(first.get_pixel(0, 0), [1, 2, 3]);
        assert_eq!(second.get_pixel(0, 0), [1, 2, 3]);
    }
}
