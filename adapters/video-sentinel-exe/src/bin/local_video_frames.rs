use std::error::Error;
use std::fs;
use std::path::Path;

use video_rs::Decoder;
use vs_core::slices::WrappedRgbImage;

fn main() -> Result<(), Box<dyn Error>> {
    let input = Path::new("video/BillardTakeoff.mp4");
    let output_dir = Path::new(
        "/home/vscode/.copilot/session-state/7eac9186-904b-4afb-8d0e-620d7501d93b/files/local_video_analysis",
    );
    fs::create_dir_all(output_dir)?;

    video_rs::init()?;
    let mut decoder = Decoder::new(input)?;
    let frame_count = decoder.decode_iter().count();
    if frame_count == 0 {
        return Err("video contains no decodable frames".into());
    }

    let mut targets: Vec<usize> = (0..11)
        .map(|sample| sample * (frame_count - 1) / 10)
        .collect();
    targets.dedup();

    let mut decoder = Decoder::new(input)?;
    let mut target_index = 0;
    for (frame_index, frame_result) in decoder.decode_iter().enumerate() {
        let (_, frame) = frame_result?;
        if targets.get(target_index) != Some(&frame_index) {
            continue;
        }

        let (height, width, channels) = frame.dim();
        if channels != 3 {
            return Err(format!("expected 3 channels, got {channels}").into());
        }
        let bytes = if let Some(slice) = frame.as_slice_memory_order() {
            slice.to_vec()
        } else {
            frame.iter().copied().collect()
        };
        let image =
            WrappedRgbImage::from_rgb_data(u32::try_from(width)?, u32::try_from(height)?, &bytes)?;
        let output = output_dir.join(format!("frame_{frame_index:06}.jpg"));
        image.save_to_file(output.to_str().ok_or("invalid output path")?)?;
        println!("{} {}", frame_index, output.display());
        target_index += 1;
    }

    println!("decoded {frame_count} frames; saved {target_index} evenly spaced samples");
    Ok(())
}
