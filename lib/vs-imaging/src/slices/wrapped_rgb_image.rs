#![warn(clippy::pedantic)]
#![allow(
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl
)]

use opencv::core::{self, Mat, Scalar, Size, Vec3b, Vector as CvVector};
use opencv::imgcodecs;
use opencv::imgproc;
use opencv::prelude::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use super::{i32_from_u32, point_in_polygon, u32_from_i32, u32_from_usize, usize_from_u32};

#[derive(Clone)]
pub struct WrappedRgbImage {
    image: Arc<Mutex<Mat>>,
}

impl WrappedRgbImage {
    #[must_use]
    pub fn new(image: Mat) -> Self {
        Self {
            image: Arc::new(Mutex::new(image)),
        }
    }

    #[must_use]
    pub fn new_with_color(width: u32, height: u32, color: [u8; 3]) -> Self {
        let image = Mat::new_rows_cols_with_default(
            i32_from_u32(height),
            i32_from_u32(width),
            core::CV_8UC3,
            Scalar::new(
                f64::from(color[0]),
                f64::from(color[1]),
                f64::from(color[2]),
                0.0,
            ),
        )
        .expect("failed to create RGB image");
        Self::new(image)
    }

    pub fn from_rgb_data(width: u32, height: u32, data: &[u8]) -> Result<Self, opencv::Error> {
        let expected_len = usize_from_u32(width) * usize_from_u32(height) * 3;
        if data.len() != expected_len {
            return Err(opencv::Error::new(
                core::StsUnmatchedSizes,
                format!(
                    "expected {expected_len} bytes for a {width}x{height} RGB image, got {}",
                    data.len()
                ),
            ));
        }

        let mut image = Mat::new_rows_cols_with_default(
            i32_from_u32(height),
            i32_from_u32(width),
            core::CV_8UC3,
            Scalar::default(),
        )?;
        image.data_bytes_mut()?.copy_from_slice(data);
        Ok(Self::new(image))
    }

    pub fn resize_to_width(&self, width: u32) -> Result<Self, opencv::Error> {
        if width == 0 {
            return Err(opencv::Error::new(
                core::StsBadArg,
                "target image width must be positive",
            ));
        }

        let source = self.image.lock().unwrap();
        let source_width = u32_from_i32(source.cols());
        let source_height = u32_from_i32(source.rows());
        if source_width == 0 || source_height == 0 {
            return Err(opencv::Error::new(
                core::StsBadArg,
                "source image dimensions must be positive",
            ));
        }
        let target_height = ((u64::from(source_height) * u64::from(width)
            + u64::from(source_width) / 2)
            / u64::from(source_width))
        .max(1);
        let target_width = i32::try_from(width)
            .map_err(|_| opencv::Error::new(core::StsOutOfRange, "target width is too large"))?;
        let target_height = i32::try_from(target_height)
            .map_err(|_| opencv::Error::new(core::StsOutOfRange, "target height is too large"))?;
        let interpolation = if width < source_width {
            imgproc::INTER_AREA
        } else {
            imgproc::INTER_LINEAR
        };
        let mut resized = Mat::default();
        imgproc::resize(
            &*source,
            &mut resized,
            Size::new(target_width, target_height),
            0.0,
            0.0,
            interpolation,
        )?;
        Ok(Self::new(resized))
    }

    pub fn resize_to_fit(&self, max_width: u32, max_height: u32) -> Result<Self, opencv::Error> {
        if max_width == 0 || max_height == 0 {
            return Err(opencv::Error::new(
                core::StsBadArg,
                "maximum image dimensions must be positive",
            ));
        }

        let source = self.image.lock().unwrap();
        let source_width = u32_from_i32(source.cols());
        let source_height = u32_from_i32(source.rows());
        if source_width == 0 || source_height == 0 {
            return Err(opencv::Error::new(
                core::StsBadArg,
                "source image dimensions must be positive",
            ));
        }
        if source_width <= max_width && source_height <= max_height {
            return Ok(self.clone());
        }

        let width_limited = u64::from(max_width) * u64::from(source_height)
            <= u64::from(max_height) * u64::from(source_width);
        let (target_width, target_height) = if width_limited {
            (
                u64::from(max_width),
                ((u64::from(source_height) * u64::from(max_width) + u64::from(source_width) / 2)
                    / u64::from(source_width))
                .clamp(1, u64::from(max_height)),
            )
        } else {
            (
                ((u64::from(source_width) * u64::from(max_height) + u64::from(source_height) / 2)
                    / u64::from(source_height))
                .clamp(1, u64::from(max_width)),
                u64::from(max_height),
            )
        };
        let target_width = i32::try_from(target_width)
            .map_err(|_| opencv::Error::new(core::StsOutOfRange, "target width is too large"))?;
        let target_height = i32::try_from(target_height)
            .map_err(|_| opencv::Error::new(core::StsOutOfRange, "target height is too large"))?;
        let mut resized = Mat::default();
        imgproc::resize(
            &*source,
            &mut resized,
            Size::new(target_width, target_height),
            0.0,
            0.0,
            imgproc::INTER_AREA,
        )?;
        Ok(Self::new(resized))
    }

    pub fn from_file(path: &str) -> Result<Self, opencv::Error> {
        let bgr = imgcodecs::imread(path, imgcodecs::IMREAD_COLOR)?;
        let mut rgb = Mat::default();
        imgproc::cvt_color(&bgr, &mut rgb, imgproc::COLOR_BGR2RGB, 0)?;
        Ok(Self::new(rgb))
    }

    pub fn save_to_file(&self, path: &str) -> Result<(), opencv::Error> {
        let mut bgr = Mat::default();
        imgproc::cvt_color(
            &*self.image.lock().unwrap(),
            &mut bgr,
            imgproc::COLOR_RGB2BGR,
            0,
        )?;
        if !imgcodecs::imwrite(path, &bgr, &CvVector::<i32>::new())? {
            return Err(opencv::Error::new(
                core::StsError,
                format!("OpenCV could not write image to `{path}`"),
            ));
        }
        Ok(())
    }

    pub fn from_jpeg_bytes(bytes: &[u8]) -> Result<Self, opencv::Error> {
        let compressed = CvVector::<u8>::from_slice(bytes);
        let bgr = imgcodecs::imdecode(&compressed, imgcodecs::IMREAD_COLOR)?;
        let mut rgb = Mat::default();
        imgproc::cvt_color(&bgr, &mut rgb, imgproc::COLOR_BGR2RGB, 0)?;
        Ok(Self::new(rgb))
    }

    #[must_use]
    pub fn new_from_ascii_art(ascii_art: &str) -> Self {
        Self::new_from_ascii_art_with_colors(ascii_art, &BTreeMap::new())
    }

    #[must_use]
    pub fn new_from_ascii_art_with_colors(
        ascii_art: &str,
        colors: &BTreeMap<char, [u8; 3]>,
    ) -> Self {
        let lines: Vec<&str> = ascii_art.lines().collect();
        let height = u32_from_usize(lines.len());
        let width = u32_from_usize(lines.iter().map(|line| line.len()).max().unwrap_or(0));
        let image = WrappedRgbImage::new_with_color(width, height, [0, 0, 0]);
        for (y, line) in lines.iter().enumerate() {
            for (x, char) in line.chars().enumerate() {
                let color = colors.get(&char).copied().unwrap_or_else(|| {
                    let pixel_value = if char == '#' { 255 } else { 0 };
                    [pixel_value, pixel_value, pixel_value]
                });
                image.set_pixel(u32_from_usize(x), u32_from_usize(y), color);
            }
        }
        image
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        u32_from_i32(self.image.lock().unwrap().cols())
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        u32_from_i32(self.image.lock().unwrap().rows())
    }

    pub fn get_mat(&self) -> MutexGuard<'_, Mat> {
        self.image.lock().unwrap()
    }

    #[must_use]
    pub fn shares_identity_with(&self, other: &WrappedRgbImage) -> bool {
        Arc::ptr_eq(&self.image, &other.image)
    }

    #[must_use]
    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let image = self.image.lock().unwrap();
        let pixel = image
            .at_2d::<Vec3b>(i32_from_u32(y), i32_from_u32(x))
            .expect("failed to read RGB pixel");
        [pixel[0], pixel[1], pixel[2]]
    }

    pub fn set_pixel(&self, x: u32, y: u32, color: [u8; 3]) {
        let mut image = self.image.lock().unwrap();
        let pixel = image
            .at_2d_mut::<Vec3b>(i32_from_u32(y), i32_from_u32(x))
            .expect("failed to write RGB pixel");
        *pixel = Vec3b::from(color);
    }

    pub fn rgb_data(&self) -> Result<Vec<u8>, opencv::Error> {
        let image = self.image.lock().unwrap();
        Ok(image.data_bytes()?.to_vec())
    }

    pub fn fill_polygon(&self, points: &[(i32, i32)], color: [u8; 3]) {
        if points.len() < 3 {
            return;
        }
        let min_x = u32_from_i32(points.iter().map(|(x, _)| *x).min().unwrap().max(0));
        let min_y = u32_from_i32(points.iter().map(|(_, y)| *y).min().unwrap().max(0));
        let max_x = points
            .iter()
            .map(|(x, _)| *x)
            .max()
            .unwrap()
            .min(i32_from_u32(self.width()) - 1);
        let max_y = points
            .iter()
            .map(|(_, y)| *y)
            .max()
            .unwrap()
            .min(i32_from_u32(self.height()) - 1);
        let max_x = u32_from_i32(max_x);
        let max_y = u32_from_i32(max_y);

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if point_in_polygon((f64::from(x), f64::from(y)), points) {
                    self.set_pixel(x, y, color);
                }
            }
        }
    }

    pub fn fill_circle(&self, center: (i32, i32), radius: i32, color: [u8; 3]) {
        let min_x = u32_from_i32((center.0 - radius).max(0));
        let min_y = u32_from_i32((center.1 - radius).max(0));
        let max_x = u32_from_i32((center.0 + radius).min(i32_from_u32(self.width()) - 1));
        let max_y = u32_from_i32((center.1 + radius).min(i32_from_u32(self.height()) - 1));
        let radius_squared = f64::from(radius * radius);

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let dx = f64::from(x) - f64::from(center.0);
                let dy = f64::from(y) - f64::from(center.1);
                if dx * dx + dy * dy <= radius_squared {
                    self.set_pixel(x, y, color);
                }
            }
        }
    }

    pub fn draw_rectangle_outline(
        &self,
        top_left: (i32, i32),
        bottom_right: (i32, i32),
        color: [u8; 3],
    ) {
        if self.width() == 0 || self.height() == 0 {
            return;
        }

        let min_x = u32_from_i32(top_left.0.clamp(0, i32_from_u32(self.width()) - 1));
        let min_y = u32_from_i32(top_left.1.clamp(0, i32_from_u32(self.height()) - 1));
        let max_x = u32_from_i32(bottom_right.0.clamp(0, i32_from_u32(self.width()) - 1));
        let max_y = u32_from_i32(bottom_right.1.clamp(0, i32_from_u32(self.height()) - 1));
        if min_x > max_x || min_y > max_y {
            return;
        }

        for x in min_x..=max_x {
            self.set_pixel(x, min_y, color);
            self.set_pixel(x, max_y, color);
        }
        for y in min_y..=max_y {
            self.set_pixel(min_x, y, color);
            self.set_pixel(max_x, y, color);
        }
    }

    pub fn grayscale_mat(&self) -> Result<Mat, opencv::Error> {
        let image = self.image.lock().unwrap();
        let mut gray = Mat::default();
        imgproc::cvt_color(&*image, &mut gray, imgproc::COLOR_RGB2GRAY, 0)?;
        Ok(gray)
    }
}

#[cfg(test)]
mod tests {
    use super::WrappedRgbImage;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn image_file_round_trip_preserves_rgb_channels() {
        let unique_id = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock should be after Unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "video-sentinel-image-round-trip-{}-{unique_id}.png",
            std::process::id()
        ));
        let image = WrappedRgbImage::from_rgb_data(2, 1, &[255, 0, 0, 0, 255, 0]).unwrap();

        image.save_to_file(path.to_str().unwrap()).unwrap();
        let loaded = WrappedRgbImage::from_file(path.to_str().unwrap()).unwrap();

        assert_eq!(loaded.get_pixel(0, 0), [255, 0, 0]);
        assert_eq!(loaded.get_pixel(1, 0), [0, 255, 0]);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn resize_to_fit_bounds_both_landscape_and_portrait_images() {
        let landscape = WrappedRgbImage::new_with_color(4, 3, [0, 0, 0])
            .resize_to_fit(2, 2)
            .unwrap();
        let portrait = WrappedRgbImage::new_with_color(1, 1000, [0, 0, 0])
            .resize_to_fit(320, 320)
            .unwrap();

        assert_eq!((landscape.width(), landscape.height()), (2, 2));
        assert_eq!((portrait.width(), portrait.height()), (1, 320));
    }
}
