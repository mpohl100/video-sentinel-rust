use std::path::Path;

use opencv::prelude::{
    MatTraitConst, MatTraitConstManual, VideoCaptureTrait, VideoCaptureTraitConst,
};
use opencv::{core, imgcodecs, imgproc, videoio};
use vs_imaging::slices::cvt_color;

use crate::model::{CameraDevice, Platform};

pub fn discover_cameras(platform: Platform, camera_index_limit: u32) -> Vec<CameraDevice> {
    let api = platform.backend();
    (0..camera_index_limit)
        .filter_map(|index| i32::try_from(index).ok())
        .filter_map(|index| {
            let capture = videoio::VideoCapture::new(index, api).ok()?;
            if !capture.is_opened().ok()? {
                return None;
            }
            Some(CameraDevice {
                device_id: format!("opencv/{}/{index}", platform.label()),
                name: format!("Camera {index}"),
            })
        })
        .collect()
}

pub fn open_camera(device_id: &str, platform: Platform) -> Result<videoio::VideoCapture, String> {
    let prefix = format!("opencv/{}/", platform.label());
    let index = device_id
        .strip_prefix(&prefix)
        .ok_or_else(|| format!("camera {device_id} does not match the selected platform"))?
        .parse::<i32>()
        .map_err(|error| format!("invalid OpenCV camera index: {error}"))?;

    let capture = videoio::VideoCapture::new(index, platform.backend())
        .map_err(|error| format!("failed to open camera {device_id}: {error}"))?;
    if !capture
        .is_opened()
        .map_err(|error| format!("failed to inspect camera {device_id}: {error}"))?
    {
        return Err(format!("camera {device_id} is not available"));
    }
    Ok(capture)
}

pub fn read_preview_frame(
    capture: &mut videoio::VideoCapture,
    target_width: u32,
    even_dimensions: bool,
) -> Result<Option<core::Mat>, String> {
    let mut source = core::Mat::default();
    let read = capture
        .read(&mut source)
        .map_err(|error| format!("failed to read webcam frame: {error}"))?;
    if !read || source.empty() {
        return Ok(None);
    }

    resize_preview_frame(&source, target_width, even_dimensions).map(Some)
}

pub fn resize_preview_frame(
    source: &core::Mat,
    target_width: u32,
    even_dimensions: bool,
) -> Result<core::Mat, String> {
    let source_width = source.cols();
    let source_height = source.rows();
    if source_width <= 0 || source_height <= 0 {
        return Err("capture source produced a frame with invalid dimensions".to_owned());
    }

    let (width, height) =
        scaled_dimensions(source_width, source_height, target_width, even_dimensions)?;
    let mut resized = core::Mat::default();
    imgproc::resize(
        &source,
        &mut resized,
        core::Size::new(width, height),
        0.0,
        0.0,
        imgproc::INTER_AREA,
    )
    .map_err(|error| format!("failed to resize webcam frame: {error}"))?;
    Ok(resized)
}

fn scaled_dimensions(
    source_width: i32,
    source_height: i32,
    target_width: u32,
    even_dimensions: bool,
) -> Result<(i32, i32), String> {
    let mut width = i32::try_from(target_width)
        .map_err(|error| format!("preview width is out of range: {error}"))?;
    if even_dimensions {
        width -= width % 2;
    }
    let mut height: i32 = ((i64::from(source_height) * i64::from(width)) / i64::from(source_width))
        .try_into()
        .map_err(|error| format!("preview height is out of range: {error}"))?;
    height = height.max(2);
    if even_dimensions {
        height -= height % 2;
    }
    Ok((width, height))
}

pub fn write_png(path: &Path, image: &core::Mat) -> Result<(), String> {
    let path = path
        .to_str()
        .ok_or_else(|| "preview file path is not valid UTF-8".to_owned())?;
    let written = imgcodecs::imwrite(path, image, &core::Vector::new())
        .map_err(|error| format!("failed to write preview PNG: {error}"))?;
    if !written {
        return Err(format!("OpenCV did not write preview PNG {path}"));
    }
    Ok(())
}

pub fn rgb_bytes(image: &core::Mat) -> Result<Vec<u8>, String> {
    let mut rgb = core::Mat::default();
    cvt_color(image, &mut rgb, imgproc::COLOR_BGR2RGB)
        .map_err(|error| format!("failed to convert webcam frame to RGB: {error}"))?;
    rgb.data_bytes()
        .map(<[u8]>::to_vec)
        .map_err(|error| format!("failed to access RGB webcam frame: {error}"))
}

#[cfg(test)]
mod tests {
    use super::scaled_dimensions;

    #[test]
    fn png_width_is_exact_and_webrtc_dimensions_are_even() {
        assert_eq!(scaled_dimensions(640, 480, 321, false).unwrap(), (321, 240));
        assert_eq!(scaled_dimensions(640, 480, 320, true).unwrap(), (320, 240));
    }
}
