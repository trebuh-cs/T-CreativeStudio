use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use rayon::prelude::*;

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
    pub fn from_layers(
        name: impl Into<String>,
        layers: Vec<Layer>,
        active_layer: usize,
        w: u32,
        h: u32,
    ) -> Self {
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

    pub fn refresh_thumb(&mut self, w: u32, h: u32) {
        let flat = Compositor::flatten(&self.layers, w, h);
        self.thumb = flat.make_thumbnail(54);
    }
}

/// Full Procreate / Aseprite-class Animation Studio Engine with Bulletproof Onion Skinning,
/// Base Image Templates, and Multi-Layer Frames!
#[derive(Clone)]
pub struct AnimationState {
    pub frames: Vec<AnimFrame>,
    pub current_frame: usize,
    pub fps: f32,
    pub playing: bool,
    pub playback_mode: PlaybackMode,
    pub ping_pong_rev: bool,
    pub accum_secs: f64,

    /// Optional **Base Image** (one or more layers) used as the starting point when creating new frames!
    /// Also used as a clean reference plate so Onion Skinning ignores static background pixels!
    pub base_layers: Option<Vec<Layer>>,
    pub base_thumb: Option<Surface>,
    /// When true and `base_layers` is set, `+ Frame` automatically starts from the Base Image + a fresh Ink layer!
    pub new_frame_uses_base: bool,

    // Onion Skinning settings!
    pub onion_skin: bool,
    pub onion_prev_count: usize, // 0..3
    pub onion_next_count: usize, // 0..3
    pub onion_opacity: f32,      // 0.05..0.75
    pub onion_tint_colors: bool, // Cool Blue / Warm Coral tint vs natural colors
    /// Blend onion ghosts semi-transparently ON TOP of the active frame (essential when frame has an opaque background!).
    pub onion_on_top: bool,
    /// Automatically exclude opaque background layers / Base Image / solid corner backdrop from onion ghosts!
    pub onion_skip_bg: bool,

    pub revision: u64,
    /// Cached pre-composited onion-skin ghost overlay `(cache_key, ghost_surface)` so painting with Onion Skin stays 144 FPS!
    onion_ghost_cache: Option<(u64, Surface)>,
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
            base_layers: None,
            base_thumb: None,
            new_frame_uses_base: true,
            onion_skin: false,
            onion_prev_count: 2,
            onion_next_count: 1,
            onion_opacity: 0.35,
            onion_tint_colors: true,
            onion_on_top: true,
            onion_skip_bg: true,
            revision: 1,
            onion_ghost_cache: None,
        }
    }

    pub fn invalidate_onion_cache(&mut self) {
        self.onion_ghost_cache = None;
    }

    pub fn set_base_layers(&mut self, layers: Vec<Layer>, w: u32, h: u32) {
        let flat = Compositor::flatten(&layers, w, h);
        self.base_thumb = Some(flat.make_thumbnail(40));
        self.base_layers = Some(layers);
        self.new_frame_uses_base = true;
        self.onion_ghost_cache = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn clear_base_layers(&mut self) {
        self.base_layers = None;
        self.base_thumb = None;
        self.onion_ghost_cache = None;
        self.revision = self.revision.wrapping_add(1);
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
        self.accum_secs = (self.accum_secs - dur).min(dur);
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

    fn onion_cache_key(&self, w: u32, h: u32) -> u64 {
        // Key depends on neighbor frame content/settings (NOT active frame's live strokes!)
        let mut k = (self.current_frame as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        k ^= (self.frames.len() as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        k ^= ((self.onion_prev_count as u64) << 8)
            | ((self.onion_next_count as u64) << 12)
            | ((self.onion_tint_colors as u64) << 16)
            | ((self.onion_skip_bg as u64) << 17)
            | (((self.onion_opacity * 100.0).round() as u64) << 20);
        k ^= ((w as u64) << 32) | (h as u64);
        k ^= (self.base_layers.is_some() as u64) << 63;

        // Mix in layer revisions of ONLY the neighboring frames used by onion skinning
        for step in 1..=self.onion_prev_count.min(3) {
            if self.current_frame >= step {
                if let Some(f) = self.frames.get(self.current_frame - step) {
                    for l in &f.layers {
                        k = k.rotate_left(7) ^ l.revision ^ (l.visible as u64) ^ ((l.opacity as u64) << 4);
                    }
                }
            }
        }
        for step in 1..=self.onion_next_count.min(3) {
            if let Some(f) = self.frames.get(self.current_frame + step) {
                for l in &f.layers {
                    k = k.rotate_left(11) ^ l.revision ^ (l.visible as u64) ^ ((l.opacity as u64) << 4);
                }
            }
        }
        k
    }

    /// Build or fetch cached onion-skin ghost overlay for the current frame.
    /// Automatically skips static background layers / Base Image / solid backdrops so onion skin NEVER turns
    /// into an unreadable color wash or vanishes behind an opaque background layer!
    fn ensure_onion_ghost(&mut self, w: u32, h: u32) -> &Surface {
        let key = self.onion_cache_key(w, h);
        let valid = self
            .onion_ghost_cache
            .as_ref()
            .map(|(k, s)| *k == key && s.width == w && s.height == h)
            .unwrap_or(false);
        if valid {
            return &self.onion_ghost_cache.as_ref().unwrap().1;
        }

        let base_flat = if self.onion_skip_bg {
            self.base_layers
                .as_ref()
                .map(|bl| Compositor::flatten(bl, w, h))
        } else {
            None
        };

        let mut ghost = Surface::new(w, h);

        // Previous frames (furthest first, tinted cool Cyan-Blue)
        for step in (1..=self.onion_prev_count.min(3)).rev() {
            if self.current_frame >= step {
                let idx = self.current_frame - step;
                let fg = extract_foreground_for_onion(
                    &self.frames[idx],
                    base_flat.as_ref(),
                    w,
                    h,
                    self.onion_skip_bg,
                );
                let op = (self.onion_opacity / (0.65 + 0.35 * step as f32)).clamp(0.06, 0.78);
                let tint = if self.onion_tint_colors {
                    Some([50, 165, 255])
                } else {
                    None
                };
                blend_tinted_ghost(&mut ghost, &fg, op, tint);
            }
        }

        // Next frames (tinted warm Coral-Red)
        for step in (1..=self.onion_next_count.min(3)).rev() {
            let idx = self.current_frame + step;
            if idx < self.frames.len() {
                let fg = extract_foreground_for_onion(
                    &self.frames[idx],
                    base_flat.as_ref(),
                    w,
                    h,
                    self.onion_skip_bg,
                );
                let op = (self.onion_opacity / (0.65 + 0.35 * step as f32)).clamp(0.06, 0.78);
                let tint = if self.onion_tint_colors {
                    Some([255, 85, 115])
                } else {
                    None
                };
                blend_tinted_ghost(&mut ghost, &fg, op, tint);
            }
        }

        self.onion_ghost_cache = Some((key, ghost));
        &self.onion_ghost_cache.as_ref().unwrap().1
    }

    /// Composite cached Onion Skinning overlay onto `active_comp` using multi-threaded rayon rows (<0.5ms!).
    pub fn blend_onion_skin(&mut self, active_comp: &Surface, w: u32, h: u32) -> Surface {
        if !self.onion_skin || self.frames.len() <= 1 || self.playing {
            return active_comp.clone();
        }
        let on_top = self.onion_on_top;
        let ghost = self.ensure_onion_ghost(w, h);
        let mut out = Surface::new(w, h);

        if on_top {
            // Active frame first, then translucent Blue/Coral onion ghosts cleanly ON TOP!
            // Works even when the active frame has a completely opaque white/dark/painted background!
            out.data.copy_from_slice(&active_comp.data);
            out.data
                .par_chunks_exact_mut(4)
                .zip(ghost.data.par_chunks_exact(4))
                .for_each(|(dst, g)| {
                    if g[3] > 0 {
                        let d = [dst[0], dst[1], dst[2], dst[3]];
                        let s = [g[0], g[1], g[2], g[3]];
                        dst.copy_from_slice(&ColorRgba::over(s, d));
                    }
                });
        } else {
            // Behind mode (best for transparent sprites with no opaque background)
            out.data.copy_from_slice(&ghost.data);
            out.data
                .par_chunks_exact_mut(4)
                .zip(active_comp.data.par_chunks_exact(4))
                .for_each(|(dst, a)| {
                    if a[3] > 0 {
                        let d = [dst[0], dst[1], dst[2], dst[3]];
                        let s = [a[0], a[1], a[2], a[3]];
                        dst.copy_from_slice(&ColorRgba::over(s, d));
                    }
                });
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
    pub fn export_spritesheet(
        &self,
        path: &Path,
        w: u32,
        h: u32,
        cols: u32,
        pad: u32,
    ) -> Result<(u32, u32), String> {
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

/// Detect whether layer 0 is an opaque background plate (solid color or opaque photo covering >=95% of sampled pixels).
fn is_opaque_background_layer(layer: &Layer) -> bool {
    if !layer.visible || layer.is_group() || layer.is_adjustment() || layer.mask.is_some() {
        return false;
    }
    let w = layer.surface.width;
    let h = layer.surface.height;
    if w == 0 || h == 0 {
        return false;
    }
    let step_x = (w / 12).max(1);
    let step_y = (h / 12).max(1);
    let mut total = 0u32;
    let mut opaque = 0u32;
    let mut y = 0;
    while y < h {
        let mut x = 0;
        while x < w {
            total += 1;
            if layer.surface.get_pixel(x, y)[3] >= 250 {
                opaque += 1;
            }
            x += step_x;
        }
        y += step_y;
    }
    total > 0 && opaque * 100 >= total * 95
}

/// Extract ONLY the moving foreground content of a neighbor frame for crisp Onion Skinning!
fn extract_foreground_for_onion(
    frame: &AnimFrame,
    base_flat: Option<&Surface>,
    w: u32,
    h: u32,
    skip_bg: bool,
) -> Surface {
    if !skip_bg {
        return Compositor::flatten(&frame.layers, w, h);
    }

    // Case 1: Multi-layer frame whose bottom layer is an opaque Background -> flatten ONLY foreground layers above it!
    // (Unless a Base Image was set with multiple layers, in which case diffing against base_flat handles everything!)
    if base_flat.is_none() && frame.layers.len() > 1 && is_opaque_background_layer(&frame.layers[0]) {
        return Compositor::flatten(&frame.layers[1..], w, h);
    }

    let mut flat = Compositor::flatten(&frame.layers, w, h);

    // Case 2: Base Image set -> subtract static pixels matching the Base Image!
    if let Some(base) = base_flat {
        if base.width == w && base.height == h {
            flat.data
                .par_chunks_exact_mut(4)
                .zip(base.data.par_chunks_exact(4))
                .for_each(|(p, b)| {
                    if p[3] == 0 {
                        return;
                    }
                    let dr = (p[0] as i16 - b[0] as i16).abs();
                    let dg = (p[1] as i16 - b[1] as i16).abs();
                    let db = (p[2] as i16 - b[2] as i16).abs();
                    let da = (p[3] as i16 - b[3] as i16).abs();
                    if dr <= 8 && dg <= 8 && db <= 8 && da <= 8 {
                        p[3] = 0;
                    }
                });
            return flat;
        }
    }

    // Case 3: Single-layer frame with solid opaque backdrop (white, black, gray, green-screen, etc.)
    // Detect solid corner color if at least 3 corners match!
    let corners = [
        flat.get_pixel(0, 0),
        flat.get_pixel(w.saturating_sub(1), 0),
        flat.get_pixel(0, h.saturating_sub(1)),
        flat.get_pixel(w.saturating_sub(1), h.saturating_sub(1)),
    ];
    let bg_ref = corners[0];
    if bg_ref[3] >= 250 {
        let matches = corners
            .iter()
            .filter(|c| {
                c[3] >= 250
                    && (c[0] as i16 - bg_ref[0] as i16).abs() <= 8
                    && (c[1] as i16 - bg_ref[1] as i16).abs() <= 8
                    && (c[2] as i16 - bg_ref[2] as i16).abs() <= 8
            })
            .count();
        if matches >= 3 {
            flat.data.par_chunks_exact_mut(4).for_each(|p| {
                if p[3] >= 250
                    && (p[0] as i16 - bg_ref[0] as i16).abs() <= 10
                    && (p[1] as i16 - bg_ref[1] as i16).abs() <= 10
                    && (p[2] as i16 - bg_ref[2] as i16).abs() <= 10
                {
                    p[3] = 0;
                }
            });
        }
    }

    flat
}

fn blend_tinted_ghost(dst: &mut Surface, src: &Surface, opacity: f32, tint: Option<[u8; 3]>) {
    dst.data
        .par_chunks_exact_mut(4)
        .zip(src.data.par_chunks_exact(4))
        .for_each(|(d, s)| {
            if s[3] == 0 {
                return;
            }
            let a = (s[3] as f32 * opacity).round().clamp(0.0, 255.0) as u8;
            if a == 0 {
                return;
            }
            let px = if let Some(t) = tint {
                [
                    ((s[0] as u16 + t[0] as u16 * 3) / 4) as u8,
                    ((s[1] as u16 + t[1] as u16 * 3) / 4) as u8,
                    ((s[2] as u16 + t[2] as u16 * 3) / 4) as u8,
                    a,
                ]
            } else {
                [s[0], s[1], s[2], a]
            };
            let cur = [d[0], d[1], d[2], d[3]];
            d.copy_from_slice(&ColorRgba::over(px, cur));
        });
}
