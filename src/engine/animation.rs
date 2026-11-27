use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use super::color::ColorRgba;
use super::compositor::Compositor;
use super::layer::Layer;
use super::surface::Surface;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackMode {
    Loop,
    PingPong,
    Once,
}

impl PlaybackMode {
    pub const ALL: [Self; 3] = [Self::Loop, Self::PingPong, Self::Once];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Loop => "Loop",
            Self::PingPong => "Ping-Pong",
            Self::Once => "Once",
        }
    }
}

/// A single animation frame containing its own full multi-layer stack + optional custom hold duration!
#[derive(Clone)]
pub struct AnimFrame {
    pub name: String,
    pub layers: Vec<Layer>,
    pub active_layer: usize,
    /// Optional per-frame duration override in ms (`None` uses global FPS).
    pub duration_ms: Option<u32>,
    /// Cached composite thumbnail for the timeline filmstrip!
    pub thumb: Surface,
}

impl AnimFrame {
    pub fn from_layers(name: impl Into<String>, layers: Vec<Layer>, active_layer: usize, w: u32, h: u32) -> Self {
        let flat = Compositor::flatten(&layers, w, h);
        let thumb = flat.make_thumbnail(54);
        Self {
            name: name.into(),
            layers,
            active_layer,
            duration_ms: None,
            thumb,
        }
    }

    #[allow(dead_code)]
    pub fn refresh_thumb(&mut self, w: u32, h: u32) {
        let flat = Compositor::flatten(&self.layers, w, h);
        self.thumb = flat.make_thumbnail(54);
    }
}

/// Full Procreate / Aseprite-class Animation Studio Engine with Onion Skinning & Multi-Layer Frames!
#[derive(Clone)]
pub struct AnimationState {
    pub frames: Vec<AnimFrame>,
    pub current_frame: usize,
    pub fps: f32,
    pub playing: bool,
    pub playback_mode: PlaybackMode,
    pub ping_pong_rev: bool,
    pub accum_secs: f64,

    // Onion Skinning settings!
    pub onion_skin: bool,
    pub onion_prev_count: usize, // 1..3
    pub onion_next_count: usize, // 1..3
    pub onion_opacity: f32,      // 0.05..0.65
    pub onion_tint_colors: bool, // Red/Blue tint vs natural colors
    pub revision: u64,
}

impl AnimationState {
    pub fn new(initial_layers: Vec<Layer>, active_layer: usize, w: u32, h: u32) -> Self {
        let f0 = AnimFrame::from_layers("Frame 1", initial_layers, active_layer, w, h);
        Self {
            frames: vec![f0],
            current_frame: 0,
            fps: 12.0,
            playing: false,
            playback_mode: PlaybackMode::Loop,
            ping_pong_rev: false,
            accum_secs: 0.0,
            onion_skin: false,
            onion_prev_count: 2,
            onion_next_count: 1,
            onion_opacity: 0.30,
            onion_tint_colors: true,
            revision: 1,
        }
    }

    pub fn frame_duration_secs(&self, idx: usize) -> f64 {
        if let Some(ms) = self.frames.get(idx).and_then(|f| f.duration_ms) {
            (ms.max(10) as f64) / 1000.0
        } else {
            1.0 / self.fps.clamp(1.0, 60.0) as f64
        }
    }

    /// Advance animation timer; returns `Some(new_frame_idx)` if the frame changed!
    pub fn step_playback(&mut self, dt: f64) -> Option<usize> {
        if !self.playing || self.frames.len() <= 1 {
            return None;
        }
        self.accum_secs += dt;
        let dur = self.frame_duration_secs(self.current_frame);
        if self.accum_secs < dur {
            return None;
        }
        self.accum_secs -= dur;
        let n = self.frames.len();
        let next = match self.playback_mode {
            PlaybackMode::Loop => (self.current_frame + 1) % n,
            PlaybackMode::Once => {
                if self.current_frame + 1 < n {
                    self.current_frame + 1
                } else {
                    self.playing = false;
                    return None;
                }
            }
            PlaybackMode::PingPong => {
                if !self.ping_pong_rev {
                    if self.current_frame + 1 < n {
                        self.current_frame + 1
                    } else {
                        self.ping_pong_rev = true;
                        self.current_frame.saturating_sub(1)
                    }
                } else if self.current_frame > 0 {
                    self.current_frame - 1
                } else {
                    self.ping_pong_rev = false;
                    (self.current_frame + 1).min(n - 1)
                }
            }
        };
        Some(next)
    }

    /// Composite Onion Skinning overlay (previous frames in cool Blue/Cyan, next frames in warm Coral/Emerald)
    /// underneath/blended onto `base_composite`!
    pub fn blend_onion_skin(&self, active_comp: &Surface, w: u32, h: u32) -> Surface {
        if !self.onion_skin || self.frames.len() <= 1 || self.playing {
            return active_comp.clone();
        }
        let mut out = Surface::new(w, h);

        // Draw previous frames (furthest first, tinted cool Blue/Cyan)
        for step in (1..=self.onion_prev_count.min(3)).rev() {
            if self.current_frame >= step {
                let idx = self.current_frame - step;
                let flat = Compositor::flatten(&self.frames[idx].layers, w, h);
                let op = (self.onion_opacity / step as f32).clamp(0.05, 0.7);
                blend_tinted_ghost(&mut out, &flat, op, if self.onion_tint_colors { Some([70, 170, 255]) } else { None });
            }
        }
        // Draw next frames (tinted warm Coral/Red)
        for step in (1..=self.onion_next_count.min(3)).rev() {
            let idx = self.current_frame + step;
            if idx < self.frames.len() {
                let flat = Compositor::flatten(&self.frames[idx].layers, w, h);
                let op = (self.onion_opacity / step as f32).clamp(0.05, 0.7);
                blend_tinted_ghost(&mut out, &flat, op, if self.onion_tint_colors { Some([255, 95, 115]) } else { None });
            }
        }

        // Composite active frame cleanly on top!
        for (dst, src) in out.data.chunks_exact_mut(4).zip(active_comp.data.chunks_exact(4)) {
            if src[3] > 0 {
                let d = [dst[0], dst[1], dst[2], dst[3]];
                let s = [src[0], src[1], src[2], src[3]];
                dst.copy_from_slice(&ColorRgba::over(s, d));
            }
        }
        out
    }

    /// Export all animation frames as an **Animated GIF** with exact per-frame timing!
    pub fn export_gif(&self, path: &Path, w: u32, h: u32) -> Result<usize, String> {
        let file = File::create(path).map_err(|e| format!("Failed to create GIF: {e}"))?;
        let writer = BufWriter::new(file);
        let mut encoder = image::codecs::gif::GifEncoder::new_with_speed(writer, 10);
        encoder
            .set_repeat(image::codecs::gif::Repeat::Infinite)
            .map_err(|e| e.to_string())?;

        for (idx, frame) in self.frames.iter().enumerate() {
            let flat = Compositor::flatten(&frame.layers, w, h);
            let delay_ms = (self.frame_duration_secs(idx) * 1000.0).round() as u32;
            let gif_frame = image::Frame::from_parts(
                flat.to_rgba_image(),
                0,
                0,
                image::Delay::from_numer_denom_ms(delay_ms.max(16), 1),
            );
            encoder.encode_frame(gif_frame).map_err(|e| e.to_string())?;
        }
        drop(encoder);
        let len = std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
        Ok(len)
    }

    /// Export all animation frames packed into a **Game Sprite Sheet PNG** (configurable columns & padding)!
    pub fn export_spritesheet(&self, path: &Path, w: u32, h: u32, cols: u32, pad: u32) -> Result<(u32, u32), String> {
        let n = self.frames.len().max(1) as u32;
        let c = cols.clamp(1, n);
        let rows = n.div_ceil(c);
        let sheet_w = c * w + pad * c.saturating_sub(1);
        let sheet_h = rows * h + pad * rows.saturating_sub(1);
        let mut sheet = Surface::new(sheet_w, sheet_h);

        for (idx, frame) in self.frames.iter().enumerate() {
            let flat = Compositor::flatten(&frame.layers, w, h);
            let col = (idx as u32) % c;
            let row = (idx as u32) / c;
            let ox = (col * (w + pad)) as i32;
            let oy = (row * (h + pad)) as i32;
            sheet.blit_overwrite(&flat, ox, oy);
        }
        sheet.to_rgba_image().save(path).map_err(|e| e.to_string())?;
        Ok((sheet_w, sheet_h))
    }

    /// Export each frame as a numbered PNG sequence (`frame_0001.png`, ...).
    pub fn export_png_sequence(&self, dir: &Path, w: u32, h: u32) -> Result<usize, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        for (idx, frame) in self.frames.iter().enumerate() {
            let flat = Compositor::flatten(&frame.layers, w, h);
            let p = dir.join(format!("frame_{:04}.png", idx + 1));
            flat.to_rgba_image().save(&p).map_err(|e| e.to_string())?;
        }
        Ok(self.frames.len())
    }
}

fn blend_tinted_ghost(dst: &mut Surface, src: &Surface, opacity: f32, tint: Option<[u8; 3]>) {
    for (d, s) in dst.data.chunks_exact_mut(4).zip(src.data.chunks_exact(4)) {
        if s[3] == 0 {
            continue;
        }
        // Skip pure-white opaque background pixels so onion skinning reveals drawn ink/strokes cleanly!
        if s[3] == 255 && s[0] >= 250 && s[1] >= 250 && s[2] >= 250 {
            continue;
        }
        let a = (s[3] as f32 * opacity).round().clamp(0.0, 255.0) as u8;
        let px = if let Some(t) = tint {
            [
                ((s[0] as u16 + t[0] as u16 * 2) / 3) as u8,
                ((s[1] as u16 + t[1] as u16 * 2) / 3) as u8,
                ((s[2] as u16 + t[2] as u16 * 2) / 3) as u8,
                a,
            ]
        } else {
            [s[0], s[1], s[2], a]
        };
        let cur = [d[0], d[1], d[2], d[3]];
        d.copy_from_slice(&ColorRgba::over(px, cur));
    }
}
