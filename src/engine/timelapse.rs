use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::Path;

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use super::surface::Surface;

#[derive(Clone)]
struct CompressedFrame {
    width: u32,
    height: u32,
    action_label: String,
    compressed_rgba: Vec<u8>,
}

/// Feature #13: Background Timelapse Recorder (Procreate-style)!
/// Automatically captures compact downscaled zlib-compressed snapshots after each committed action
/// so you can scrub, play back, or export a smooth speedpaint GIF / PNG sequence anytime!
#[derive(Clone)]
pub struct TimelapseRecorder {
    pub enabled: bool,
    pub max_dim: u32,
    pub max_frames: usize,
    frames: Vec<CompressedFrame>,
}

/// Maximum total compressed bytes kept in RAM per document for background timelapse (~24 MB cap).
const MAX_TIMELAPSE_BYTES: usize = 24 * 1024 * 1024;

impl Default for TimelapseRecorder {
    fn default() -> Self {
        Self {
            enabled: true,
            max_dim: 480,
            max_frames: 300,
            frames: Vec::new(),
        }
    }
}

impl TimelapseRecorder {
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn total_bytes(&self) -> usize {
        self.frames.iter().map(|f| f.compressed_rgba.len()).sum()
    }

    pub fn clear(&mut self) {
        self.frames.clear();
        self.frames.shrink_to_fit();
    }

    pub fn record(&mut self, composite: &Surface, action_label: impl Into<String>) {
        if !self.enabled {
            return;
        }
        let thumb = composite.make_thumbnail(self.max_dim);
        let mut enc = ZlibEncoder::new(Vec::with_capacity(thumb.data.len() / 5), Compression::fast());
        let _ = enc.write_all(&thumb.data);
        let compressed_rgba = enc.finish().unwrap_or_else(|_| thumb.data.clone());
        self.frames.push(CompressedFrame {
            width: thumb.width,
            height: thumb.height,
            action_label: action_label.into(),
            compressed_rgba,
        });
        while self.frames.len() > self.max_frames
            || (self.frames.len() > 16 && self.total_bytes() > MAX_TIMELAPSE_BYTES)
        {
            // Decimate odd frames to preserve the entire artwork history from stroke 1 to finish within RAM budget!
            let mut thinned = Vec::with_capacity(self.frames.len() / 2 + 2);
            for (i, f) in self.frames.drain(..).enumerate() {
                if i == 0 || i % 2 == 0 {
                    thinned.push(f);
                }
            }
            self.frames = thinned;
        }
    }

    pub fn decode_frame(&self, idx: usize) -> Option<(Surface, &str)> {
        let cf = self.frames.get(idx)?;
        let expected = (cf.width as usize) * (cf.height as usize) * 4;
        let mut dec = ZlibDecoder::new(&cf.compressed_rgba[..]);
        let mut raw = Vec::with_capacity(expected);
        if dec.read_to_end(&mut raw).is_ok() && raw.len() == expected {
            Some((Surface::from_rgba_vec(cf.width, cf.height, raw), &cf.action_label))
        } else {
            None
        }
    }

    pub fn export_gif(&self, path: &Path, fps: f32) -> Result<usize, String> {
        if self.frames.is_empty() {
            return Err("No timelapse frames recorded yet".to_string());
        }
        let file = File::create(path).map_err(|e| format!("Failed to create GIF: {e}"))?;
        let writer = BufWriter::new(file);
        let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(writer, 10);
        encoder
            .set_repeat(image::codecs::gif::Repeat::Infinite)
            .map_err(|e| e.to_string())?;
        let delay_ms = (1000.0 / fps.clamp(1.0, 30.0)).round() as u32;

        // Normalize all frames to the last frame's dimensions
        let (target_w, target_h) = self
            .frames
            .last()
            .map(|f| (f.width, f.height))
            .unwrap_or((640, 360));

        for idx in 0..self.frames.len() {
            if let Some((surf, _)) = self.decode_frame(idx) {
                let final_surf = if surf.width == target_w && surf.height == target_h {
                    surf
                } else {
                    surf.resize(target_w, target_h, super::surface::ResampleMethod::Bilinear)
                };
                // Hold the final finished artwork slightly longer (1.2s) for satisfying speedpaint replay!
                let d_ms = if idx + 1 == self.frames.len() {
                    1200
                } else {
                    delay_ms.max(25)
                };
                let frame = image::Frame::from_parts(
                    final_surf.to_rgba_image(),
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(d_ms, 1),
                );
                encoder.encode_frame(frame).map_err(|e| e.to_string())?;
            }
        }
        drop(encoder);
        let len = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
        Ok(len)
    }
}
