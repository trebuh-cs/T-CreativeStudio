pub mod io;
pub mod render;
pub mod streaming;
#[cfg(windows)]
pub mod win_mf;

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::engine::{keyframes::CurveEasing, BlendMode, ColorRgba, Surface};

/// Easing curves for CapCut-style In/Out animations and keyframe interpolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EasingKind {
    Linear,
    EaseOutCubic,
    EaseInOutCubic,
    BackBounce,
    ElasticOut,
}

impl EasingKind {
    pub const ALL: [Self; 5] = [
        Self::Linear,
        Self::EaseOutCubic,
        Self::EaseInOutCubic,
        Self::BackBounce,
        Self::ElasticOut,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::EaseOutCubic => "Smooth Ease Out",
            Self::EaseInOutCubic => "Ease In-Out",
            Self::BackBounce => "Pop Bounce",
            Self::ElasticOut => "Elastic Spring",
        }
    }
    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
                }
            }
            Self::BackBounce => {
                let c1 = 1.70158;
                let c3 = c1 + 1.0;
                1.0 + c3 * (t - 1.0).powi(3) + c1 * (t - 1.0).powi(2)
            }
            Self::ElasticOut => {
                if t <= 0.0 {
                    0.0
                } else if t >= 1.0 {
                    1.0
                } else {
                    2.0f32.powf(-10.0 * t) * ((t * 10.0 - 0.75) * (2.0 * std::f32::consts::PI / 3.0)).sin() + 1.0
                }
            }
        }
    }
}

/// CapCut-style In / Out clip animations (replaces Transitions cleanly!).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipAnimKind {
    None,
    Fade,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    ZoomIn,
    ZoomOut,
    PopBounce,
    Spin,
    WipeLeft,
    WipeRight,
    Blur,
    Glitch,
}

impl ClipAnimKind {
    pub const ALL: [Self; 14] = [
        Self::None,
        Self::Fade,
        Self::SlideLeft,
        Self::SlideRight,
        Self::SlideUp,
        Self::SlideDown,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::PopBounce,
        Self::Spin,
        Self::WipeLeft,
        Self::WipeRight,
        Self::Blur,
        Self::Glitch,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Fade => "Fade",
            Self::SlideLeft => "Slide Left",
            Self::SlideRight => "Slide Right",
            Self::SlideUp => "Slide Up",
            Self::SlideDown => "Slide Down",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::PopBounce => "Pop Bounce",
            Self::Spin => "Spin Swirl",
            Self::WipeLeft => "Wipe Left",
            Self::WipeRight => "Wipe Right",
            Self::Blur => "Blur Dissolve",
            Self::Glitch => "Glitch Cut",
        }
    }
}

/// Text-specific CapCut-style kinetic animations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAnimKind {
    None,
    Fade,
    Typewriter,
    PopBounce,
    SlideUp,
    ZoomStamp,
    Wave,
    Glitch,
}

impl TextAnimKind {
    pub const ALL: [Self; 8] = [
        Self::None,
        Self::Fade,
        Self::Typewriter,
        Self::PopBounce,
        Self::SlideUp,
        Self::ZoomStamp,
        Self::Wave,
        Self::Glitch,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Fade => "Fade",
            Self::Typewriter => "Typewriter",
            Self::PopBounce => "Pop Bounce",
            Self::SlideUp => "Slide Up",
            Self::ZoomStamp => "Zoom Stamp",
            Self::Wave => "Wave Float",
            Self::Glitch => "Cyber Glitch",
        }
    }
}

/// Curated ~24 essential Video Effects (fast, crisp, zero bloat).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoEffectKind {
    None,
    GaussianBlur,
    MotionBlur,
    RadialZoomBlur,
    Pixelate,
    Mosaic,
    GlitchRgb,
    ChromaticAberration,
    VhsCrt,
    FilmGrain,
    Vignette,
    BloomGlow,
    ComicInk,
    Halftone,
    OilPaint,
    Crystallize,
    Sharpen,
    EdgeGlow,
    MirrorSplit,
    Kaleidoscope,
    CameraShake,
    ZoomPulse,
    FlashStrobe,
    Grayscale,
    Invert,
}

impl VideoEffectKind {
    pub const ALL: [Self; 25] = [
        Self::None,
        Self::GaussianBlur,
        Self::MotionBlur,
        Self::RadialZoomBlur,
        Self::Pixelate,
        Self::Mosaic,
        Self::GlitchRgb,
        Self::ChromaticAberration,
        Self::VhsCrt,
        Self::FilmGrain,
        Self::Vignette,
        Self::BloomGlow,
        Self::ComicInk,
        Self::Halftone,
        Self::OilPaint,
        Self::Crystallize,
        Self::Sharpen,
        Self::EdgeGlow,
        Self::MirrorSplit,
        Self::Kaleidoscope,
        Self::CameraShake,
        Self::ZoomPulse,
        Self::FlashStrobe,
        Self::Grayscale,
        Self::Invert,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::GaussianBlur => "Gaussian Blur",
            Self::MotionBlur => "Motion Blur",
            Self::RadialZoomBlur => "Radial Zoom Blur",
            Self::Pixelate => "Pixelate",
            Self::Mosaic => "Mosaic Tiles",
            Self::GlitchRgb => "Glitch RGB",
            Self::ChromaticAberration => "Chromatic Aberration",
            Self::VhsCrt => "VHS / Retro CRT",
            Self::FilmGrain => "Film Grain",
            Self::Vignette => "Cinema Vignette",
            Self::BloomGlow => "Cinematic Bloom",
            Self::ComicInk => "Comic Ink",
            Self::Halftone => "Halftone Dots",
            Self::OilPaint => "Oil Paint",
            Self::Crystallize => "Crystallize",
            Self::Sharpen => "Crisp Sharpen",
            Self::EdgeGlow => "Neon Edge Glow",
            Self::MirrorSplit => "Mirror Split",
            Self::Kaleidoscope => "Kaleidoscope",
            Self::CameraShake => "Camera Shake",
            Self::ZoomPulse => "Beat Zoom Pulse",
            Self::FlashStrobe => "Flash Strobe",
            Self::Grayscale => "B&W Classic",
            Self::Invert => "Negative Invert",
        }
    }
}

/// Curated 12 cinematic Color Filters (with intensity slider).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoFilterKind {
    None,
    TealOrange,
    WarmGolden,
    CoolCyber,
    MoodyNoir,
    VintageFilm,
    VividPop,
    PastelDream,
    EmeraldTpx,
    SunsetGlow,
    BleachBypass,
    CyberpunkNeon,
    MatteFade,
}

impl VideoFilterKind {
    pub const ALL: [Self; 13] = [
        Self::None,
        Self::TealOrange,
        Self::WarmGolden,
        Self::CoolCyber,
        Self::MoodyNoir,
        Self::VintageFilm,
        Self::VividPop,
        Self::PastelDream,
        Self::EmeraldTpx,
        Self::SunsetGlow,
        Self::BleachBypass,
        Self::CyberpunkNeon,
        Self::MatteFade,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::TealOrange => "Cinematic Teal & Orange",
            Self::WarmGolden => "Warm Golden Hour",
            Self::CoolCyber => "Cool Arctic",
            Self::MoodyNoir => "Moody Noir",
            Self::VintageFilm => "Vintage 35mm",
            Self::VividPop => "Vivid Pop",
            Self::PastelDream => "Pastel Dream",
            Self::EmeraldTpx => "TPX Emerald Matrix",
            Self::SunsetGlow => "Sunset Glow",
            Self::BleachBypass => "Bleach Bypass",
            Self::CyberpunkNeon => "Cyberpunk Neon",
            Self::MatteFade => "Matte Film Fade",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClipMaskShape {
    None,
    Rectangle,
    Circle,
    SplitLeft,
    SplitTop,
    Heart,
}

impl ClipMaskShape {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Rectangle,
        Self::Circle,
        Self::SplitLeft,
        Self::SplitTop,
        Self::Heart,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Rectangle => "Rectangle",
            Self::Circle => "Circle / Oval",
            Self::SplitLeft => "Split Left/Right",
            Self::SplitTop => "Split Top/Bottom",
            Self::Heart => "Heart",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VideoAdjustments {
    pub exposure: f32,    // -1.0 .. 1.0
    pub brightness: f32,  // -1.0 .. 1.0
    pub contrast: f32,    // -1.0 .. 1.0
    pub saturation: f32,  // -1.0 .. 1.0
    pub temperature: f32, // -1.0 .. 1.0
    pub tint: f32,        // -1.0 .. 1.0
    pub vignette: f32,    // 0.0 .. 1.0
    pub fade: f32,        // 0.0 .. 1.0
}

impl Default for VideoAdjustments {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            brightness: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            temperature: 0.0,
            tint: 0.0,
            vignette: 0.0,
            fade: 0.0,
        }
    }
}

impl VideoAdjustments {
    pub fn is_identity(&self) -> bool {
        self.exposure.abs() < 0.005
            && self.brightness.abs() < 0.005
            && self.contrast.abs() < 0.005
            && self.saturation.abs() < 0.005
            && self.temperature.abs() < 0.005
            && self.tint.abs() < 0.005
            && self.vignette < 0.005
            && self.fade < 0.005
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ClipKeyframe {
    /// Local time inside the clip (seconds from clip start — strictly sticks to the clip when moved!).
    pub time_secs: f64,
    pub pos_x: f32,      // normalized offset (-1.0 .. 1.0 of project width)
    pub pos_y: f32,      // normalized offset (-1.0 .. 1.0 of project height)
    pub scale: f32,      // 1.0 = fit
    pub rotation_deg: f32,
    pub opacity: f32,    // 0.0 .. 1.0
    /// Full 3D world-space transform for moving/rotating/scaling ANY timeline object (video, image, 2D drawing, text) in 3D space!
    #[serde(default)]
    pub pos_3d: [f32; 3],
    #[serde(default)]
    pub rot_3d_deg: [f32; 3],
    #[serde(default = "default_scale_3d")]
    pub scale_3d: [f32; 3],
    /// Per-segment Cubic-Bezier / preset easing curve from THIS keyframe to the NEXT!
    #[serde(default)]
    pub easing: CurveEasing,
}

fn default_scale_3d() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromaKeySettings {
    pub enabled: bool,
    pub key_color: ColorRgba,
    pub tolerance: f32, // 0.05 .. 0.8
    pub softness: f32,  // 0.0 .. 0.4
    pub spill_suppress: f32,
}

impl Default for ChromaKeySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            key_color: ColorRgba::new(0, 220, 60, 255),
            tolerance: 0.28,
            softness: 0.12,
            spill_suppress: 0.6,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoTextData {
    pub text: String,
    pub font_family: String,
    pub font_size: f32,
    pub color: ColorRgba,
    pub stroke_enabled: bool,
    pub stroke_color: ColorRgba,
    pub stroke_width: f32,
    pub bg_box_enabled: bool,
    pub bg_box_color: ColorRgba,
    pub shadow_enabled: bool,
    pub anim_in: TextAnimKind,
    pub anim_out: TextAnimKind,
}

impl Default for VideoTextData {
    fn default() -> Self {
        Self {
            text: "T-CreativeStudio".into(),
            font_family: "Segoe UI".into(),
            font_size: 64.0,
            color: ColorRgba::WHITE,
            stroke_enabled: true,
            stroke_color: ColorRgba::new(0, 0, 0, 230),
            stroke_width: 4.0,
            bg_box_enabled: false,
            bg_box_color: ColorRgba::new(12, 18, 16, 190),
            shadow_enabled: true,
            anim_in: TextAnimKind::PopBounce,
            anim_out: TextAnimKind::Fade,
        }
    }
}

/// A single transparent (no-background) cel inside a 2D Frame-by-Frame Animation Group!
#[derive(Clone)]
pub struct FrameByFrameCell {
    pub id: u64,
    pub name: String,
    pub surface: Arc<Surface>,
    /// Number of frame ticks to hold this cel (`1` = standard single frame, `2` = on-twos, etc.).
    pub hold_frames: u32,
}

/// A self-contained, transparent **2D Frame-by-Frame Animation Group** living on a `2D Anim (FBF)` track!
/// - Multiple independent FBF groups can exist on one or many FBF tracks!
/// - Each group has its own FPS, onion skin toggle, loop toggle, and full 2D & 3D Transform/Keyframes!
#[derive(Clone)]
pub struct FrameByFrameAnim {
    pub fps: f32,
    pub cells: Vec<FrameByFrameCell>,
    pub onion_skin: bool,
    pub loop_anim: bool,
}

impl FrameByFrameAnim {
    pub fn new_blank(width: u32, height: u32, fps: f32, first_cell_id: u64) -> Self {
        Self {
            fps: fps.clamp(1.0, 120.0),
            cells: vec![FrameByFrameCell {
                id: first_cell_id,
                name: "Cel 1".into(),
                surface: Arc::new(Surface::new(width.max(1), height.max(1))),
                hold_frames: 1,
            }],
            onion_skin: true,
            loop_anim: false,
        }
    }

    pub fn frame_dur_secs(&self) -> f64 {
        (1.0 / self.fps.clamp(1.0, 120.0) as f64).max(1.0 / 120.0)
    }

    pub fn total_frames(&self) -> u32 {
        self.cells.iter().map(|c| c.hold_frames.max(1)).sum::<u32>().max(1)
    }

    pub fn total_duration_secs(&self) -> f64 {
        (self.total_frames() as f64 * self.frame_dur_secs()).max(0.04)
    }

    pub fn cell_index_at(&self, local_t: f64) -> Option<usize> {
        if self.cells.is_empty() {
            return None;
        }
        let total = self.total_duration_secs();
        let t = if self.loop_anim && total > 1e-4 {
            local_t.max(0.0) % total
        } else {
            local_t.clamp(0.0, (total - 1e-6).max(0.0))
        };
        let fd = self.frame_dur_secs();
        let mut acc = 0.0f64;
        for (idx, c) in self.cells.iter().enumerate() {
            let dur = c.hold_frames.max(1) as f64 * fd;
            if t < acc + dur - 1e-6 || idx + 1 == self.cells.len() {
                return Some(idx);
            }
            acc += dur;
        }
        Some(self.cells.len() - 1)
    }

    pub fn cell_time_range(&self, idx: usize) -> Option<(f64, f64)> {
        if idx >= self.cells.len() {
            return None;
        }
        let fd = self.frame_dur_secs();
        let mut acc = 0.0f64;
        for (i, c) in self.cells.iter().enumerate() {
            let dur = c.hold_frames.max(1) as f64 * fd;
            if i == idx {
                return Some((acc, acc + dur));
            }
            acc += dur;
        }
        None
    }

    pub fn surface_at(&self, local_t: f64) -> Option<&Arc<Surface>> {
        let idx = self.cell_index_at(local_t)?;
        self.cells.get(idx).map(|c| &c.surface)
    }

    /// Render the active cel with optional subtle Onion Skin ghosts of previous (red) & next (green) cels!
    pub fn composite_with_onion(&self, active_idx: usize) -> Option<Surface> {
        let cur = self.cells.get(active_idx)?;
        let w = cur.surface.width;
        let h = cur.surface.height;
        if !self.onion_skin || self.cells.len() <= 1 {
            return Some((*cur.surface).clone());
        }
        let mut out = Surface::new(w, h);
        // Previous cel ghost (soft coral red)
        if active_idx > 0 {
            let prev = &self.cells[active_idx - 1].surface;
            if prev.width == w && prev.height == h {
                for (dst, src) in out.data.chunks_exact_mut(4).zip(prev.data.chunks_exact(4)) {
                    let a = (src[3] as f32 * 0.28).round() as u8;
                    if a > 0 {
                        let tinted = [245, 70, 95, a];
                        let blended = ColorRgba::over(tinted, [dst[0], dst[1], dst[2], dst[3]]);
                        dst.copy_from_slice(&blended);
                    }
                }
            }
        }
        // Next cel ghost (soft mint green)
        if active_idx + 1 < self.cells.len() {
            let next = &self.cells[active_idx + 1].surface;
            if next.width == w && next.height == h {
                for (dst, src) in out.data.chunks_exact_mut(4).zip(next.data.chunks_exact(4)) {
                    let a = (src[3] as f32 * 0.24).round() as u8;
                    if a > 0 {
                        let tinted = [55, 225, 145, a];
                        let blended = ColorRgba::over(tinted, [dst[0], dst[1], dst[2], dst[3]]);
                        dst.copy_from_slice(&blended);
                    }
                }
            }
        }
        // Active cel crisp on top!
        for (dst, src) in out.data.chunks_exact_mut(4).zip(cur.surface.data.chunks_exact(4)) {
            if src[3] > 0 {
                let blended = ColorRgba::over([src[0], src[1], src[2], src[3]], [dst[0], dst[1], dst[2], dst[3]]);
                dst.copy_from_slice(&blended);
            }
        }
        Some(out)
    }
}

/// Source media held by a timeline clip (Arc-shared so splits/duplicates cost ZERO extra RAM!).
#[derive(Clone)]
#[allow(dead_code)]
pub enum VideoClipSource {
    /// Still image (imported PNG/JPG/WebP/SVG, or snapshot from 2D Canvas).
    Image(Arc<Surface>),
    /// Transparent no-background 2D Drawing frame/overlay (defaults to 1 frame, pull edges in timeline to hold longer!).
    DrawingOverlay(Arc<Surface>),
    /// Multi-group transparent **2D Frame-by-Frame Animation** cluster living on a dedicated `2D Anim (FBF)` track!
    FrameByFrameGroup(FrameByFrameAnim),
    /// A first-class 2D Frame-by-Frame Animation cel living directly as a movable/stretchable clip on a `2D / Image` track!
    AnimFrame { doc_id: u64, frame_idx: usize },
    /// Ultra-fast on-demand streaming native video (`.mp4`, `.mkv`, `.mov`, `.webm`, `.wmv` — opens in <30ms!).
    StreamingVideo(Arc<streaming::StreamingVideoHandle>),
    /// Sequence of RGBA frames at a given native FPS (short GIF/AVI or baked sequence).
    FrameSequence {
        frames: Arc<Vec<Surface>>,
        source_fps: f32,
    },
    /// Reference to a 3D Scene Object on the unified timeline (only renders during `[start_secs, end_secs)`!).
    Object3DRef { obj_id: u64 },
    /// Live link to an open 2D Document ID (always reflects the latest 2D canvas edits!).
    LiveDocument { doc_id: u64 },
    /// Live link to an open 2D Document's Animation Studio frames!
    LiveAnimation { doc_id: u64 },
    /// Live link to the 3D Studio Scene (renders live at timeline time!).
    Live3DScene,
    /// Animated Rich Text clip.
    Text(VideoTextData),
    /// Standalone Audio clip (detached from video, imported WAV/MP3/OGG, or sent from Audio Studio!).
    AudioOnly {
        samples: Arc<Vec<(f32, f32)>>,
        sample_rate: u32,
        peaks: Arc<Vec<(f32, f32)>>,
    },
}

#[derive(Clone)]
pub struct VideoClip {
    pub id: u64,
    pub name: String,
    pub track_idx: usize,
    pub start_secs: f64,
    pub duration_secs: f64,
    /// Trim offset into the source media (seconds).
    pub source_in_secs: f64,
    pub speed: f32,
    pub reversed: bool,
    pub source: VideoClipSource,
    /// Optional embedded audio attached to a video clip (can be detached onto an Audio track!).
    pub embedded_audio: Option<(Arc<Vec<(f32, f32)>>, u32)>,
    pub audio_muted: bool,
    pub audio_volume: f32, // 0.0 .. 4.0 (1.0 = 100%)
    pub audio_fade_in: f32,
    pub audio_fade_out: f32,

    // Visual transform & blend
    pub pos_x: f32,
    pub pos_y: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub blend_mode: BlendMode,
    /// When false (default), 2D/Video/Image layers stay distortion-free (Z only orders front/back & 3D occlusion!).
    /// When checked (`true`), or when moved/rotated/scaled in 3D space, renders as a full 3D plane!
    pub perspective_3d: bool,
    /// Fine Z offset relative to this clip's track base Z (+Z = closer/front, -Z = further/back).
    pub z_offset: f32,
    /// Full 3D World-Space Position `[x, y, z]` (adds on top of track base Z!) so ANY timeline object moves freely in 3D!
    pub pos_3d: [f32; 3],
    /// Full 3D World-Space Euler Rotation `[pitch_x, yaw_y, roll_z]` in degrees!
    pub rot_3d_deg: [f32; 3],
    /// Full 3D World-Space Scale `[sx, sy, sz]` (`[1, 1, 1]` default)!
    pub scale_3d: [f32; 3],

    // In / Out animations (user's preferred replacement for Transitions!)
    pub anim_in: ClipAnimKind,
    pub anim_in_secs: f32,
    pub anim_out: ClipAnimKind,
    pub anim_out_secs: f32,
    pub anim_easing: EasingKind,

    // Mask & Chroma Key
    pub mask_shape: ClipMaskShape,
    pub mask_feather: f32,
    pub mask_invert: bool,
    pub chroma_key: ChromaKeySettings,

    // Effects & Color Grading
    pub effect: VideoEffectKind,
    pub effect_intensity: f32,
    pub filter: VideoFilterKind,
    pub filter_intensity: f32,
    pub adjustments: VideoAdjustments,

    // Keyframes (sorted by `time_secs` — strictly relative to `clip.start_secs`!)
    pub keyframes: Vec<ClipKeyframe>,
    pub color_rgb: [u8; 3],
}

impl VideoClip {
    pub fn new(
        id: u64,
        name: impl Into<String>,
        track_idx: usize,
        start_secs: f64,
        duration_secs: f64,
        source: VideoClipSource,
    ) -> Self {
        let color_rgb = match &source {
            VideoClipSource::AudioOnly { .. } => [73, 236, 193],
            VideoClipSource::Text(_) => [255, 185, 65],
            VideoClipSource::Live3DScene | VideoClipSource::Object3DRef { .. } => [205, 120, 255],
            VideoClipSource::FrameByFrameGroup(_) => [48, 228, 210],
            VideoClipSource::DrawingOverlay(_)
            | VideoClipSource::AnimFrame { .. }
            | VideoClipSource::Image(_)
            | VideoClipSource::LiveDocument { .. }
            | VideoClipSource::LiveAnimation { .. } => [30, 238, 118],
            _ => [95, 175, 255],
        };
        Self {
            id,
            name: name.into(),
            track_idx,
            start_secs: start_secs.max(0.0),
            duration_secs: duration_secs.max(0.02),
            source_in_secs: 0.0,
            speed: 1.0,
            reversed: false,
            source,
            embedded_audio: None,
            audio_muted: false,
            audio_volume: 1.0,
            audio_fade_in: 0.0,
            audio_fade_out: 0.0,
            pos_x: 0.0,
            pos_y: 0.0,
            scale: 1.0,
            rotation_deg: 0.0,
            opacity: 1.0,
            flip_h: false,
            flip_v: false,
            blend_mode: BlendMode::Normal,
            perspective_3d: false,
            z_offset: 0.0,
            pos_3d: [0.0, 0.0, 0.0],
            rot_3d_deg: [0.0, 0.0, 0.0],
            scale_3d: [1.0, 1.0, 1.0],
            anim_in: ClipAnimKind::None,
            anim_in_secs: 0.5,
            anim_out: ClipAnimKind::None,
            anim_out_secs: 0.5,
            anim_easing: EasingKind::EaseOutCubic,
            mask_shape: ClipMaskShape::None,
            mask_feather: 0.04,
            mask_invert: false,
            chroma_key: ChromaKeySettings::default(),
            effect: VideoEffectKind::None,
            effect_intensity: 0.65,
            filter: VideoFilterKind::None,
            filter_intensity: 0.8,
            adjustments: VideoAdjustments::default(),
            keyframes: Vec::new(),
            color_rgb,
        }
    }

    pub fn end_secs(&self) -> f64 {
        self.start_secs + self.duration_secs
    }

    pub fn is_audio_only(&self) -> bool {
        matches!(self.source, VideoClipSource::AudioOnly { .. })
    }

    pub fn is_3d_object_ref(&self) -> Option<u64> {
        match self.source {
            VideoClipSource::Object3DRef { obj_id } => Some(obj_id),
            _ => None,
        }
    }

    pub fn is_drawing_overlay(&self) -> bool {
        matches!(self.source, VideoClipSource::DrawingOverlay(_))
    }

    pub fn is_fbf_group(&self) -> bool {
        matches!(self.source, VideoClipSource::FrameByFrameGroup(_))
    }

    pub fn fbf_group(&self) -> Option<&FrameByFrameAnim> {
        match &self.source {
            VideoClipSource::FrameByFrameGroup(g) => Some(g),
            _ => None,
        }
    }

    pub fn fbf_group_mut(&mut self) -> Option<&mut FrameByFrameAnim> {
        match &mut self.source {
            VideoClipSource::FrameByFrameGroup(g) => Some(g),
            _ => None,
        }
    }

    pub fn sync_fbf_duration(&mut self) {
        if let VideoClipSource::FrameByFrameGroup(ref g) = self.source {
            self.duration_secs = g.total_duration_secs().max(0.04);
        }
    }

    pub fn is_anim_frame(&self) -> Option<(u64, usize)> {
        match self.source {
            VideoClipSource::AnimFrame { doc_id, frame_idx } => Some((doc_id, frame_idx)),
            _ => None,
        }
    }

    /// The canonical track kind for this clip (used when dragging between tracks or spawning a new track!).
    pub fn preferred_track_kind(&self) -> VideoTrackKind {
        match &self.source {
            VideoClipSource::AudioOnly { .. } => VideoTrackKind::Audio,
            VideoClipSource::Object3DRef { .. } => VideoTrackKind::Object3D,
            VideoClipSource::Text(_) => VideoTrackKind::Text,
            VideoClipSource::FrameByFrameGroup(_) => VideoTrackKind::FrameByFrame2D,
            VideoClipSource::DrawingOverlay(_)
            | VideoClipSource::AnimFrame { .. }
            | VideoClipSource::Image(_)
            | VideoClipSource::LiveDocument { .. }
            | VideoClipSource::LiveAnimation { .. } => VideoTrackKind::Drawing2D,
            _ => VideoTrackKind::Video,
        }
    }

    /// Evaluate animated 3D world transform `(pos_3d, rot_3d_deg, scale_3d)` at `local_t` (sticks to clip!).
    pub fn eval_transform_3d(&self, local_t: f64) -> ([f32; 3], [f32; 3], [f32; 3]) {
        if self.keyframes.is_empty() {
            return (self.pos_3d, self.rot_3d_deg, self.scale_3d);
        }
        if self.keyframes.len() == 1 || local_t <= self.keyframes[0].time_secs {
            let k = &self.keyframes[0];
            return (k.pos_3d, k.rot_3d_deg, k.scale_3d);
        }
        let last = self.keyframes.last().unwrap();
        if local_t >= last.time_secs {
            return (last.pos_3d, last.rot_3d_deg, last.scale_3d);
        }
        for w in self.keyframes.windows(2) {
            if local_t >= w[0].time_secs && local_t <= w[1].time_secs {
                let span = (w[1].time_secs - w[0].time_secs).max(1e-6);
                let u = w[0].easing.eval(((local_t - w[0].time_secs) / span) as f32);
                let l3 = |a: [f32; 3], b: [f32; 3]| [
                    a[0] + (b[0] - a[0]) * u,
                    a[1] + (b[1] - a[1]) * u,
                    a[2] + (b[2] - a[2]) * u,
                ];
                return (
                    l3(w[0].pos_3d, w[1].pos_3d),
                    l3(w[0].rot_3d_deg, w[1].rot_3d_deg),
                    l3(w[0].scale_3d, w[1].scale_3d),
                );
            }
        }
        (self.pos_3d, self.rot_3d_deg, self.scale_3d)
    }

    /// Auto-Keyframe rule: if this clip ALREADY has at least 1 keyframe, editing it automatically
    /// records/updates a keyframe at the current playhead!
    pub fn auto_keyframe_if_animated(&mut self, playhead_secs: f64, easing: CurveEasing) {
        if !self.keyframes.is_empty() {
            let local_t = (playhead_secs - self.start_secs).clamp(0.0, self.duration_secs);
            self.add_or_update_keyframe_with_easing(local_t, easing);
        }
    }

    /// Evaluate animated transform at `local_t` seconds (interpolating keyframes if present!).
    pub fn eval_transform(&self, local_t: f64) -> (f32, f32, f32, f32, f32) {
        if self.keyframes.is_empty() {
            return (self.pos_x, self.pos_y, self.scale, self.rotation_deg, self.opacity);
        }
        if self.keyframes.len() == 1 || local_t <= self.keyframes[0].time_secs {
            let k = &self.keyframes[0];
            return (k.pos_x, k.pos_y, k.scale, k.rotation_deg, k.opacity);
        }
        let last = self.keyframes.last().unwrap();
        if local_t >= last.time_secs {
            return (last.pos_x, last.pos_y, last.scale, last.rotation_deg, last.opacity);
        }
        for w in self.keyframes.windows(2) {
            if local_t >= w[0].time_secs && local_t <= w[1].time_secs {
                let span = (w[1].time_secs - w[0].time_secs).max(1e-6);
                let u = w[0].easing.eval(((local_t - w[0].time_secs) / span) as f32);
                let lerp = |a: f32, b: f32| a + (b - a) * u;
                return (
                    lerp(w[0].pos_x, w[1].pos_x),
                    lerp(w[0].pos_y, w[1].pos_y),
                    lerp(w[0].scale, w[1].scale),
                    lerp(w[0].rotation_deg, w[1].rotation_deg),
                    lerp(w[0].opacity, w[1].opacity),
                );
            }
        }
        (self.pos_x, self.pos_y, self.scale, self.rotation_deg, self.opacity)
    }

    #[allow(dead_code)]
    pub fn add_or_update_keyframe(&mut self, local_t: f64) {
        self.add_or_update_keyframe_with_easing(local_t, CurveEasing::EaseInOut);
    }

    pub fn add_or_update_keyframe_with_easing(&mut self, local_t: f64, easing: CurveEasing) {
        let t = local_t.clamp(0.0, self.duration_secs);
        let kf = ClipKeyframe {
            time_secs: t,
            pos_x: self.pos_x,
            pos_y: self.pos_y,
            scale: self.scale,
            rotation_deg: self.rotation_deg,
            opacity: self.opacity,
            pos_3d: self.pos_3d,
            rot_3d_deg: self.rot_3d_deg,
            scale_3d: self.scale_3d,
            easing,
        };
        if let Some(existing) = self.keyframes.iter_mut().find(|k| (k.time_secs - t).abs() < 0.04) {
            *existing = kf;
        } else {
            self.keyframes.push(kf);
            self.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
        }
    }

    pub fn remove_keyframe_near(&mut self, local_t: f64) -> bool {
        if let Some(pos) = self.keyframes.iter().position(|k| (k.time_secs - local_t).abs() < 0.08) {
            self.keyframes.remove(pos);
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoTrackKind {
    Video,
    Drawing2D,
    FrameByFrame2D,
    Object3D,
    Text,
    Audio,
}

#[derive(Clone)]
pub struct VideoTrack {
    #[allow(dead_code)]
    pub id: u64,
    pub name: String,
    pub kind: VideoTrackKind,
    pub visible: bool,
    pub muted: bool,
    #[allow(dead_code)]
    pub locked: bool,
}

/// Complete Unified Multi-Track Timeline Project!
/// - Starts clean with ZERO clutter tracks (only tracks you add or media you drop!).
/// - Every track type (`Video`, `Drawing2D`, `Object3D`, `Text`, `Audio`) can be reordered above/below ANY other track!
/// - Track order strictly determines starting **Z-depth** (top = front `+Z`, bottom = back `-Z`)!
/// - Enforces **NO same-track time overlaps** automatically!
#[allow(dead_code)]
pub struct VideoProject {
    pub width: u32,
    pub height: u32,
    pub fps: f32,
    pub bg_color: ColorRgba,
    pub tracks: Vec<VideoTrack>,
    pub clips: Vec<VideoClip>,
    pub selected_clip_id: Option<u64>,
    pub selected_keyframe_idx: Option<usize>,
    pub playhead_secs: f64,
    pub playing: bool,
    pub snap_enabled: bool,
    pub zoom_px_per_sec: f32,
    pub scroll_secs: f64,
    pub next_id: u64,
    pub revision: u64,
    undo_stack: Vec<(Vec<VideoTrack>, Vec<VideoClip>)>,
    redo_stack: Vec<(Vec<VideoTrack>, Vec<VideoClip>)>,
}

impl Default for VideoProject {
    fn default() -> Self {
        Self::new(1280, 720, 30.0)
    }
}

#[allow(dead_code)]
impl VideoProject {
    /// Lightweight snapshot for background video export (shares Arc media handles, skips undo/redo stacks!).
    pub fn clone_for_export(&self) -> Self {
        Self {
            width: self.width,
            height: self.height,
            fps: self.fps,
            bg_color: self.bg_color,
            tracks: self.tracks.clone(),
            clips: self.clips.clone(),
            selected_clip_id: self.selected_clip_id,
            selected_keyframe_idx: self.selected_keyframe_idx,
            playhead_secs: self.playhead_secs,
            playing: false,
            snap_enabled: self.snap_enabled,
            zoom_px_per_sec: self.zoom_px_per_sec,
            scroll_secs: self.scroll_secs,
            next_id: self.next_id,
            revision: self.revision,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn new(width: u32, height: u32, fps: f32) -> Self {
        Self {
            width,
            height,
            fps,
            bg_color: ColorRgba::new(10, 12, 16, 255),
            // Start clean: NO hardcoded "Video 1 (Main)" clutter! Tracks appear as you add media/drawings/3D objects!
            tracks: Vec::new(),
            clips: Vec::new(),
            selected_clip_id: None,
            selected_keyframe_idx: None,
            playhead_secs: 0.0,
            playing: false,
            snap_enabled: true,
            zoom_px_per_sec: 85.0,
            scroll_secs: 0.0,
            next_id: 10,
            revision: 1,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// Starting Z position for track `track_idx` (Track 0 = frontmost `+Z`, lower tracks = further `-Z`).
    pub fn track_base_z(&self, track_idx: usize) -> f32 {
        let visual_count = self.tracks.iter().filter(|t| t.kind != VideoTrackKind::Audio).count().max(1);
        let visual_pos = self
            .tracks
            .iter()
            .take(track_idx)
            .filter(|t| t.kind != VideoTrackKind::Audio)
            .count();
        let center = (visual_count as f32 - 1.0) * 0.5;
        // Track 0 -> positive Z (closer to camera), bottom track -> negative Z (further back)
        (center - visual_pos as f32) * 0.35
    }

    /// Check if `[start, end)` overlaps ANY existing clip on `track_idx` (ignoring `ignore_clip_id`).
    pub fn has_overlap(&self, track_idx: usize, start: f64, end: f64, ignore_clip_id: u64) -> bool {
        const EPS: f64 = 1e-4;
        self.clips.iter().any(|c| {
            c.track_idx == track_idx
                && c.id != ignore_clip_id
                && start < c.end_secs() - EPS
                && end > c.start_secs + EPS
        })
    }

    /// Find an existing track of `kind` that has NO time overlap at `[start, end)`,
    /// OR automatically spawn a brand-new track at the top/appropriate slot!
    pub fn find_non_overlapping_track(
        &mut self,
        kind: VideoTrackKind,
        start: f64,
        end: f64,
        ignore_clip_id: u64,
    ) -> usize {
        for (i, t) in self.tracks.iter().enumerate() {
            if t.kind == kind && !self.has_overlap(i, start, end, ignore_clip_id) {
                return i;
            }
        }
        self.add_track(kind, None)
    }

    /// Given a desired `(track_idx, desired_start, duration)`, prevent overlapping another clip on the same track
    /// by snapping cleanly against the nearest free edge (or returning `None` if blocked on both sides).
    pub fn resolve_non_overlapping_start(
        &self,
        track_idx: usize,
        desired_start: f64,
        duration: f64,
        ignore_clip_id: u64,
    ) -> Option<f64> {
        let s = desired_start.max(0.0);
        if !self.has_overlap(track_idx, s, s + duration, ignore_clip_id) {
            return Some(s);
        }
        // Try snapping right after or right before the colliding clip
        let mut best: Option<(f64, f64)> = None;
        for c in &self.clips {
            if c.track_idx != track_idx || c.id == ignore_clip_id {
                continue;
            }
            for cand in [c.end_secs(), (c.start_secs - duration).max(0.0)] {
                if !self.has_overlap(track_idx, cand, cand + duration, ignore_clip_id) {
                    let dist = (cand - s).abs();
                    if best.map(|(bd, _)| dist < bd).unwrap_or(true) {
                        best = Some((dist, cand));
                    }
                }
            }
        }
        best.map(|(_, cand)| cand)
    }

    /// Insert a new track of ANY kind at an EXACT stack position `index` (`0..=tracks.len()`),
    /// shifting all existing clips on tracks `>= index` down cleanly!
    pub fn insert_track_at(
        &mut self,
        index: usize,
        kind: VideoTrackKind,
        name: Option<String>,
    ) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let same_count = self.tracks.iter().filter(|t| t.kind == kind).count() + 1;
        let label = name.unwrap_or_else(|| match kind {
            VideoTrackKind::Video => format!("Video {same_count}"),
            VideoTrackKind::Drawing2D => format!("2D / Image {same_count}"),
            VideoTrackKind::FrameByFrame2D => format!("2D Anim {same_count}"),
            VideoTrackKind::Object3D => format!("3D Track {same_count}"),
            VideoTrackKind::Text => format!("Text {same_count}"),
            VideoTrackKind::Audio => format!("Audio {same_count}"),
        });
        let track = VideoTrack {
            id,
            name: label,
            kind,
            visible: true,
            muted: false,
            locked: false,
        };
        let insert_idx = index.min(self.tracks.len());
        for c in &mut self.clips {
            if c.track_idx >= insert_idx {
                c.track_idx += 1;
            }
        }
        self.tracks.insert(insert_idx, track);
        self.revision = self.revision.wrapping_add(1);
        insert_idx
    }

    /// Add an effectively unlimited number of stacked tracks of ANY type!
    pub fn add_track(&mut self, kind: VideoTrackKind, name: Option<String>) -> usize {
        let insert_idx = match kind {
            VideoTrackKind::Audio => self.tracks.len(),
            _ => 0,
        };
        self.insert_track_at(insert_idx, kind, name)
    }

    /// CapCut-style universal drag-and-drop between tracks OR into empty/in-between space (auto-creates a matching track!).
    /// Returns the clip's final `(track_idx, start_secs)` if moved!
    pub fn move_clip_to_track_or_insert(
        &mut self,
        clip_id: u64,
        insert_new_at: Option<usize>,
        target_track: Option<usize>,
        desired_start: f64,
    ) -> bool {
        let Some((pref_kind, dur, old_ti)) = self
            .clips
            .iter()
            .find(|c| c.id == clip_id)
            .map(|c| (c.preferred_track_kind(), c.duration_secs, c.track_idx))
        else {
            return false;
        };
        let start = desired_start.max(0.0);

        if let Some(ins_idx) = insert_new_at {
            let new_ti = self.insert_track_at(ins_idx, pref_kind, None);
            if let Some(c) = self.clips.iter_mut().find(|c| c.id == clip_id) {
                c.track_idx = new_ti;
                c.start_secs = start;
                self.revision = self.revision.wrapping_add(1);
                return true;
            }
            return false;
        }

        if let Some(ti) = target_track {
            if ti < self.tracks.len() {
                let same_kind = self.tracks[ti].kind == pref_kind;
                if same_kind {
                    if let Some(valid_s) = self.resolve_non_overlapping_start(ti, start, dur, clip_id) {
                        if let Some(c) = self.clips.iter_mut().find(|c| c.id == clip_id) {
                            c.track_idx = ti;
                            c.start_secs = valid_s;
                            self.revision = self.revision.wrapping_add(1);
                            return true;
                        }
                    } else if ti != old_ti {
                        // Track was completely blocked at desired time -> spawn a fresh track right above it!
                        let new_ti = self.insert_track_at(ti, pref_kind, None);
                        if let Some(c) = self.clips.iter_mut().find(|c| c.id == clip_id) {
                            c.track_idx = new_ti;
                            c.start_secs = start;
                            self.revision = self.revision.wrapping_add(1);
                            return true;
                        }
                    }
                } else {
                    // Incompatible track type (e.g. dragging 3D onto Video or Video onto Audio) -> create a matching track right there!
                    let new_ti = self.insert_track_at(ti, pref_kind, None);
                    if let Some(c) = self.clips.iter_mut().find(|c| c.id == clip_id) {
                        c.track_idx = new_ti;
                        c.start_secs = start;
                        self.revision = self.revision.wrapping_add(1);
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Paste a cloned clip onto the Unified Timeline at the current `playhead_secs` without overlapping!
    /// If the original track is blocked at the playhead, automatically spawns a matching track above it.
    pub fn paste_clip_at_playhead(&mut self, template: &VideoClip, override_3d_obj_id: Option<u64>) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut clip = template.clone();
        clip.id = id;
        if let Some(oid) = override_3d_obj_id {
            clip.source = VideoClipSource::Object3DRef { obj_id: oid };
        }
        if !clip.name.ends_with(" Copy") {
            clip.name = format!("{} Copy", clip.name);
        }
        let pref_kind = clip.preferred_track_kind();
        let desired = self.playhead_secs.max(0.0);
        let dur = clip.duration_secs.max(0.02);

        let target_track = if clip.track_idx < self.tracks.len()
            && self.tracks[clip.track_idx].kind == pref_kind
        {
            clip.track_idx
        } else if let Some(idx) = self.tracks.iter().position(|t| t.kind == pref_kind) {
            idx
        } else {
            self.add_track(pref_kind, None)
        };

        let overlaps_at_playhead = self.clips.iter().any(|c| {
            c.track_idx == target_track
                && c.start_secs < desired + dur - 1e-4
                && c.end_secs() > desired + 1e-4
        });
        if overlaps_at_playhead {
            let new_ti = self.insert_track_at(target_track, pref_kind, None);
            clip.track_idx = new_ti;
            clip.start_secs = desired;
        } else {
            clip.track_idx = target_track;
            clip.start_secs = desired;
        }
        self.clips.push(clip);
        self.selected_clip_id = Some(id);
        self.selected_keyframe_idx = None;
        self.revision = self.revision.wrapping_add(1);
        id
    }

    /// Return the clip's `start_secs` for a 3D Object (so 3D keyframes strictly stick to the clip!).
    pub fn clip_start_for_3d_object(&self, obj_id: u64) -> f64 {
        self.clips
            .iter()
            .find(|c| c.is_3d_object_ref() == Some(obj_id))
            .map(|c| c.start_secs)
            .unwrap_or(0.0)
    }

    /// Return the clip's `duration_secs` for a 3D Object.
    pub fn clip_duration_for_3d_object(&self, obj_id: u64) -> f64 {
        self.clips
            .iter()
            .find(|c| c.is_3d_object_ref() == Some(obj_id))
            .map(|c| c.duration_secs)
            .unwrap_or(6.0)
    }

    /// Ensure every 2D Animation frame (`0..num_frames`) exists as a real clip object on a `2D / Image` track!
    pub fn ensure_anim_frame_clips(&mut self, doc_id: u64, num_frames: usize, anim_fps: f32) {
        let frame_dur = (1.0 / anim_fps.max(1.0) as f64).max(0.04);
        // Remove any stale AnimFrame clips beyond num_frames
        self.clips.retain(|c| match c.source {
            VideoClipSource::AnimFrame { doc_id: d, frame_idx } if d == doc_id => frame_idx < num_frames,
            _ => true,
        });
        for fi in 0..num_frames {
            let exists = self.clips.iter().any(|c| {
                matches!(c.source, VideoClipSource::AnimFrame { doc_id: d, frame_idx } if d == doc_id && frame_idx == fi)
            });
            if !exists {
                // Place right after the last AnimFrame clip (or at fi * frame_dur)
                let start = self
                    .clips
                    .iter()
                    .filter(|c| matches!(c.source, VideoClipSource::AnimFrame { doc_id: d, .. } if d == doc_id))
                    .map(|c| c.end_secs())
                    .fold(0.0f64, f64::max)
                    .max(if fi == 0 { 0.0 } else { fi as f64 * frame_dur });
                let tr = self.find_non_overlapping_track(
                    VideoTrackKind::Drawing2D,
                    start,
                    start + frame_dur,
                    0,
                );
                let clip = VideoClip::new(
                    0,
                    format!("Frame {}", fi + 1),
                    tr,
                    start,
                    frame_dur,
                    VideoClipSource::AnimFrame {
                        doc_id,
                        frame_idx: fi,
                    },
                );
                self.add_clip(clip);
            }
        }
    }

    pub fn remove_track(&mut self, idx: usize) -> bool {
        if idx >= self.tracks.len() {
            return false;
        }
        self.push_undo();
        self.clips.retain(|c| c.track_idx != idx);
        for c in &mut self.clips {
            if c.track_idx > idx {
                c.track_idx -= 1;
            }
        }
        self.tracks.remove(idx);
        if let Some(sel_id) = self.selected_clip_id {
            if !self.clips.iter().any(|c| c.id == sel_id) {
                self.selected_clip_id = self.clips.last().map(|c| c.id);
                self.selected_keyframe_idx = None;
            }
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Move ANY track above or below ANY other track (strictly updates Z-order front/back!).
    pub fn move_track(&mut self, from: usize, to: usize) {
        if from == to || from >= self.tracks.len() || to >= self.tracks.len() {
            return;
        }
        self.push_undo();
        self.tracks.swap(from, to);
        for c in &mut self.clips {
            if c.track_idx == from {
                c.track_idx = to;
            } else if c.track_idx == to {
                c.track_idx = from;
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Poll background-decoded audio from any `StreamingVideo` clip and attach automatically!
    pub fn poll_streaming_audio(&mut self) -> bool {
        let mut any = false;
        for c in &mut self.clips {
            if c.embedded_audio.is_none() {
                if let VideoClipSource::StreamingVideo(h) = &c.source {
                    if let Some(aud) = h.audio_if_ready() {
                        c.embedded_audio = Some(aud);
                        any = true;
                    }
                }
            }
        }
        if any {
            self.revision = self.revision.wrapping_add(1);
        }
        any
    }

    /// Check if any streaming video clip is currently decoding a newly scrubbed frame in the background.
    pub fn has_pending_streaming_frames(&self) -> bool {
        self.clips.iter().any(|c| match &c.source {
            VideoClipSource::StreamingVideo(h) => h.has_pending_frame(),
            _ => false,
        })
    }

    /// Ensure a 3D Object has a timeline clip stretch on a `Object3D` track (non-overlapping!).
    pub fn ensure_3d_object_clip(&mut self, obj_id: u64, name: String, start_secs: f64, duration_secs: f64) -> u64 {
        if let Some(existing) = self.clips.iter().find(|c| c.is_3d_object_ref() == Some(obj_id)) {
            return existing.id;
        }
        let dur = duration_secs.max(0.5);
        let tr = self.find_non_overlapping_track(VideoTrackKind::Object3D, start_secs, start_secs + dur, 0);
        let clip = VideoClip::new(0, name, tr, start_secs, dur, VideoClipSource::Object3DRef { obj_id });
        self.add_clip(clip)
    }

    /// Returns whether 3D Object `obj_id` is currently active at `playhead_secs` AND its track base Z!
    /// (If no timeline clip exists for `obj_id` yet, returns `Some(0.35)` so standalone 3D still renders!)
    pub fn eval_3d_object_visibility_and_base_z(&self, obj_id: u64, playhead_secs: f64) -> Option<f32> {
        let mut found_any = false;
        for c in &self.clips {
            if c.is_3d_object_ref() == Some(obj_id) {
                found_any = true;
                let vis = self.tracks.get(c.track_idx).map(|t| t.visible).unwrap_or(false);
                if vis && playhead_secs >= c.start_secs - 1e-4 && playhead_secs < c.end_secs() + 1e-4 {
                    return Some(self.track_base_z(c.track_idx) + c.z_offset);
                }
            }
        }
        if found_any {
            None
        } else {
            Some(0.35)
        }
    }

    /// Magnetic snapping helper: snaps `candidate_secs` to playhead or nearby clip start/end edges!
    pub fn snap_time(&self, candidate_secs: f64, ignore_clip_id: u64) -> f64 {
        if !self.snap_enabled {
            return candidate_secs.max(0.0);
        }
        let tol = (10.0 / self.zoom_px_per_sec.max(20.0)) as f64;
        let mut best = candidate_secs.max(0.0);
        let mut best_dist = tol;

        let check = |target: f64, best: &mut f64, best_dist: &mut f64| {
            let d = (candidate_secs - target).abs();
            if d < *best_dist {
                *best_dist = d;
                *best = target;
            }
        };
        check(0.0, &mut best, &mut best_dist);
        check(self.playhead_secs, &mut best, &mut best_dist);
        for c in &self.clips {
            if c.id == ignore_clip_id {
                continue;
            }
            check(c.start_secs, &mut best, &mut best_dist);
            check(c.end_secs(), &mut best, &mut best_dist);
        }
        best.max(0.0)
    }

    pub fn push_undo(&mut self) {
        self.undo_stack.push((self.tracks.clone(), self.clips.clone()));
        if self.undo_stack.len() > 30 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn undo(&mut self) -> bool {
        if let Some((prev_tracks, prev_clips)) = self.undo_stack.pop() {
            let cur_tracks = std::mem::replace(&mut self.tracks, prev_tracks);
            let cur_clips = std::mem::replace(&mut self.clips, prev_clips);
            self.redo_stack.push((cur_tracks, cur_clips));
            if let Some(sel_id) = self.selected_clip_id {
                if !self.clips.iter().any(|c| c.id == sel_id) {
                    self.selected_clip_id = self.clips.last().map(|c| c.id);
                    self.selected_keyframe_idx = None;
                }
            }
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some((next_tracks, next_clips)) = self.redo_stack.pop() {
            let cur_tracks = std::mem::replace(&mut self.tracks, next_tracks);
            let cur_clips = std::mem::replace(&mut self.clips, next_clips);
            self.undo_stack.push((cur_tracks, cur_clips));
            if let Some(sel_id) = self.selected_clip_id {
                if !self.clips.iter().any(|c| c.id == sel_id) {
                    self.selected_clip_id = self.clips.last().map(|c| c.id);
                    self.selected_keyframe_idx = None;
                }
            }
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn total_duration_secs(&self) -> f64 {
        self.clips
            .iter()
            .map(|c| c.end_secs())
            .fold(0.0f64, f64::max)
    }

    pub fn find_track_idx(&mut self, kind: VideoTrackKind, prefer_last: bool) -> usize {
        let found = if prefer_last {
            self.tracks.iter().rposition(|t| t.kind == kind)
        } else {
            self.tracks.iter().position(|t| t.kind == kind)
        };
        found.unwrap_or_else(|| self.add_track(kind, None))
    }

    pub fn add_clip(&mut self, mut clip: VideoClip) -> u64 {
        self.push_undo();
        let id = self.next_id;
        self.next_id += 1;
        clip.id = id;
        self.clips.push(clip);
        self.selected_clip_id = Some(id);
        id
    }

    pub fn selected_clip(&self) -> Option<&VideoClip> {
        let id = self.selected_clip_id?;
        self.clips.iter().find(|c| c.id == id)
    }

    pub fn selected_clip_mut(&mut self) -> Option<&mut VideoClip> {
        let id = self.selected_clip_id?;
        self.clips.iter_mut().find(|c| c.id == id)
    }

    /// Create a brand-new transparent (no-background) **2D Frame-by-Frame Animation Group** on a `2D Anim (FBF)` track!
    pub fn create_fbf_group(
        &mut self,
        name: Option<String>,
        width: u32,
        height: u32,
        fps: f32,
        start_secs: f64,
    ) -> u64 {
        let cell_id = self.next_id;
        self.next_id += 1;
        let fbf = FrameByFrameAnim::new_blank(width, height, fps, cell_id);
        let dur = fbf.total_duration_secs();
        let start = start_secs.max(0.0);
        let tr = self.find_non_overlapping_track(VideoTrackKind::FrameByFrame2D, start, start + dur, 0);
        let count = self.clips.iter().filter(|c| c.is_fbf_group()).count() + 1;
        let label = name.unwrap_or_else(|| format!("2D Anim {count}"));
        let clip = VideoClip::new(0, label, tr, start, dur, VideoClipSource::FrameByFrameGroup(fbf));
        self.add_clip(clip)
    }

    /// Add a new blank transparent cel right after `after_idx` inside an FBF group.
    /// Returns `(new_cell_idx, abs_start_secs)` so the caller can immediately jump playhead & paint on it!
    pub fn fbf_add_blank_cell(
        &mut self,
        clip_id: u64,
        after_idx: usize,
        width: u32,
        height: u32,
    ) -> Option<(usize, f64)> {
        self.push_undo();
        let cell_id = self.next_id;
        self.next_id += 1;
        let clip = self.clips.iter_mut().find(|c| c.id == clip_id)?;
        let fbf = clip.fbf_group_mut()?;
        let ins = (after_idx + 1).min(fbf.cells.len());
        let num = fbf.cells.len() + 1;
        fbf.cells.insert(
            ins,
            FrameByFrameCell {
                id: cell_id,
                name: format!("Cel {num}"),
                surface: Arc::new(Surface::new(width.max(1), height.max(1))),
                hold_frames: 1,
            },
        );
        let rel_start = fbf.cell_time_range(ins).map(|(s, _)| s).unwrap_or(0.0);
        clip.sync_fbf_duration();
        let abs_start = clip.start_secs + rel_start;
        self.revision = self.revision.wrapping_add(1);
        Some((ins, abs_start))
    }

    /// Duplicate cel `idx` right after itself inside an FBF group.
    pub fn fbf_duplicate_cell(&mut self, clip_id: u64, idx: usize) -> Option<(usize, f64)> {
        self.push_undo();
        let cell_id = self.next_id;
        self.next_id += 1;
        let clip = self.clips.iter_mut().find(|c| c.id == clip_id)?;
        let fbf = clip.fbf_group_mut()?;
        let src = fbf.cells.get(idx)?.clone();
        let ins = (idx + 1).min(fbf.cells.len());
        fbf.cells.insert(
            ins,
            FrameByFrameCell {
                id: cell_id,
                name: format!("Cel {}", fbf.cells.len() + 1),
                surface: Arc::new((*src.surface).clone()),
                hold_frames: src.hold_frames,
            },
        );
        let rel_start = fbf.cell_time_range(ins).map(|(s, _)| s).unwrap_or(0.0);
        clip.sync_fbf_duration();
        let abs_start = clip.start_secs + rel_start;
        self.revision = self.revision.wrapping_add(1);
        Some((ins, abs_start))
    }

    /// Insert one or more `FrameByFrameCell`s into an FBF group at `at_idx` (powers Image -> FBF and FBF -> FBF paste!).
    pub fn fbf_insert_cells(
        &mut self,
        clip_id: u64,
        at_idx: usize,
        mut cells: Vec<FrameByFrameCell>,
    ) -> Option<(usize, f64)> {
        if cells.is_empty() {
            return None;
        }
        self.push_undo();
        for c in &mut cells {
            c.id = self.next_id;
            self.next_id += 1;
        }
        let clip = self.clips.iter_mut().find(|c| c.id == clip_id)?;
        let fbf = clip.fbf_group_mut()?;
        let ins = at_idx.min(fbf.cells.len());
        for (off, c) in cells.into_iter().enumerate() {
            fbf.cells.insert(ins + off, c);
        }
        let rel_start = fbf.cell_time_range(ins).map(|(s, _)| s).unwrap_or(0.0);
        clip.sync_fbf_duration();
        let abs_start = clip.start_secs + rel_start;
        self.revision = self.revision.wrapping_add(1);
        Some((ins, abs_start))
    }

    /// Delete one or more cels from an FBF group (`Del`/`Entf`!).
    /// Returns `(changed, group_deleted)` — if all cels are deleted, cleanly removes the FBF group!
    pub fn fbf_delete_cells(&mut self, clip_id: u64, indices: &[usize]) -> (bool, bool) {
        if indices.is_empty() {
            return (false, false);
        }
        let Some(pos) = self.clips.iter().position(|c| c.id == clip_id) else {
            return (false, false);
        };
        if !self.clips[pos].is_fbf_group() {
            return (false, false);
        }
        self.push_undo();
        let mut sorted: Vec<usize> = indices.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let mut deleted_any = false;
        let mut now_empty = false;
        if let Some(fbf) = self.clips[pos].fbf_group_mut() {
            for &idx in sorted.iter().rev() {
                if idx < fbf.cells.len() {
                    fbf.cells.remove(idx);
                    deleted_any = true;
                }
            }
            now_empty = fbf.cells.is_empty();
        }
        if !deleted_any {
            return (false, false);
        }
        if now_empty {
            self.clips.remove(pos);
            if self.selected_clip_id == Some(clip_id) {
                self.selected_clip_id = self.clips.last().map(|c| c.id);
            }
            self.revision = self.revision.wrapping_add(1);
            return (true, true);
        }
        self.clips[pos].sync_fbf_duration();
        self.revision = self.revision.wrapping_add(1);
        (true, false)
    }

    /// Update the per-group FPS of an FBF animation and immediately rescale its timeline duration!
    pub fn fbf_set_fps(&mut self, clip_id: u64, fps: f32) {
        if let Some(clip) = self.clips.iter_mut().find(|c| c.id == clip_id) {
            if let Some(fbf) = clip.fbf_group_mut() {
                fbf.fps = fps.clamp(1.0, 120.0);
            }
            clip.sync_fbf_duration();
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Pull one or more cels OUT of an FBF group into independent `Image` clips on a `2D / Image` track!
    pub fn fbf_extract_cells_to_image_clips(
        &mut self,
        clip_id: u64,
        indices: &[usize],
        remove_from_group: bool,
    ) -> Vec<u64> {
        let extracted: Vec<(String, Surface, f64)> = {
            let Some(clip) = self.clips.iter().find(|c| c.id == clip_id) else {
                return Vec::new();
            };
            let Some(fbf) = clip.fbf_group() else {
                return Vec::new();
            };
            let fd = fbf.frame_dur_secs();
            let mut sorted = indices.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            sorted
                .into_iter()
                .filter_map(|i| {
                    fbf.cells.get(i).map(|cell| {
                        (
                            format!("{} - {}", clip.name, cell.name),
                            (*cell.surface).clone(),
                            (cell.hold_frames.max(1) as f64 * fd).max(0.04),
                        )
                    })
                })
                .collect()
        };
        if extracted.is_empty() {
            return Vec::new();
        }
        if remove_from_group {
            self.fbf_delete_cells(clip_id, indices);
        }
        let mut cursor = self.playhead_secs.max(0.0);
        let mut ids = Vec::with_capacity(extracted.len());
        for (name, surf, dur) in extracted {
            let tr = self.find_non_overlapping_track(VideoTrackKind::Drawing2D, cursor, cursor + dur, 0);
            let c = VideoClip::new(0, name, tr, cursor, dur, VideoClipSource::Image(Arc::new(surf)));
            let id = self.add_clip(c);
            ids.push(id);
            cursor += dur;
        }
        ids
    }

    /// Pull an existing `Image` or `DrawingOverlay` clip IN to an FBF group as a new cel!
    pub fn fbf_absorb_image_clip(
        &mut self,
        fbf_clip_id: u64,
        img_clip_id: u64,
        target_idx: Option<usize>,
    ) -> Option<(usize, f64)> {
        if fbf_clip_id == img_clip_id {
            return None;
        }
        let (img_name, img_surf) = {
            let img_clip = self.clips.iter().find(|c| c.id == img_clip_id)?;
            let s = match &img_clip.source {
                VideoClipSource::Image(s) | VideoClipSource::DrawingOverlay(s) => (**s).clone(),
                _ => return None,
            };
            (img_clip.name.clone(), s)
        };
        let (target_w, target_h, cur_len) = {
            let fbf_clip = self.clips.iter().find(|c| c.id == fbf_clip_id)?;
            let fbf = fbf_clip.fbf_group()?;
            let (w, h) = fbf
                .cells
                .first()
                .map(|c| (c.surface.width, c.surface.height))
                .unwrap_or((self.width, self.height));
            (w, h, fbf.cells.len())
        };
        let fitted = if img_surf.width != target_w || img_surf.height != target_h {
            // Center-blit cleanly onto a transparent canvas of the FBF group's dimensions!
            let mut canvas = Surface::new(target_w, target_h);
            let ox = (target_w as i32 - img_surf.width as i32) / 2;
            let oy = (target_h as i32 - img_surf.height as i32) / 2;
            canvas.blit_overwrite(&img_surf, ox, oy);
            canvas
        } else {
            img_surf
        };
        let cell = FrameByFrameCell {
            id: 0,
            name: img_name,
            surface: Arc::new(fitted),
            hold_frames: 1,
        };
        let ins_at = target_idx.unwrap_or(cur_len);
        let res = self.fbf_insert_cells(fbf_clip_id, ins_at, vec![cell])?;
        self.clips.retain(|c| c.id != img_clip_id);
        self.selected_clip_id = Some(fbf_clip_id);
        self.revision = self.revision.wrapping_add(1);
        Some(res)
    }

    /// Paste one or more RGBA surfaces as independent `Image` clips sequentially at `playhead_secs` on a `2D / Image` track!
    pub fn paste_surfaces_as_image_clips(
        &mut self,
        items: Vec<(String, Surface)>,
        dur_each: f64,
    ) -> Vec<u64> {
        let mut cursor = self.playhead_secs.max(0.0);
        let dur = dur_each.max(0.04);
        let mut ids = Vec::with_capacity(items.len());
        for (name, surf) in items {
            let tr = self.find_non_overlapping_track(VideoTrackKind::Drawing2D, cursor, cursor + dur, 0);
            let clip = VideoClip::new(0, name, tr, cursor, dur, VideoClipSource::Image(Arc::new(surf)));
            let id = self.add_clip(clip);
            ids.push(id);
            cursor += dur;
        }
        ids
    }

    /// Split the selected clip (or any clip under playhead) cleanly at `playhead_secs`!
    /// For `FrameByFrameGroup` animations, splits the cel list cleanly into TWO independent FBF groups!
    pub fn split_at_playhead(&mut self) -> bool {
        let ph = self.playhead_secs;
        let target_idx = if let Some(sel_id) = self.selected_clip_id {
            self.clips
                .iter()
                .position(|c| c.id == sel_id && ph > c.start_secs + 0.01 && ph < c.end_secs() - 0.01)
        } else {
            None
        }
        .or_else(|| {
            self.clips
                .iter()
                .position(|c| ph > c.start_secs + 0.01 && ph < c.end_secs() - 0.01)
        });

        let Some(idx) = target_idx else {
            return false;
        };

        // Special clean cel-boundary split for 2D Frame-by-Frame Animation Groups!
        if self.clips[idx].is_fbf_group() {
            let left_t = (ph - self.clips[idx].start_secs).max(0.0);
            let split_cell_idx = {
                let Some(fbf) = self.clips[idx].fbf_group() else {
                    return false;
                };
                if fbf.cells.len() < 2 {
                    return false;
                }
                let ci = fbf.cell_index_at(left_t).unwrap_or(1);
                ci.clamp(1, fbf.cells.len() - 1)
            };
            self.push_undo();
            let mut right = self.clips[idx].clone();
            let new_id = self.next_id;
            self.next_id += 1;
            right.id = new_id;
            let split_offset_secs = {
                let left_fbf = self.clips[idx].fbf_group_mut().unwrap();
                let right_cells = left_fbf.cells.split_off(split_cell_idx);
                let left_dur = left_fbf.total_duration_secs();
                if let Some(right_fbf) = right.fbf_group_mut() {
                    right_fbf.cells = right_cells;
                }
                left_dur
            };
            self.clips[idx].sync_fbf_duration();
            right.start_secs = self.clips[idx].start_secs + split_offset_secs;
            right.sync_fbf_duration();
            right.name = format!("{} (2)", right.name);
            right.keyframes = right
                .keyframes
                .into_iter()
                .filter(|k| k.time_secs >= split_offset_secs)
                .map(|mut k| {
                    k.time_secs -= split_offset_secs;
                    k
                })
                .collect();
            self.clips[idx].keyframes.retain(|k| k.time_secs <= split_offset_secs);
            self.clips.push(right);
            self.selected_clip_id = Some(new_id);
            self.revision = self.revision.wrapping_add(1);
            return true;
        }

        if ph <= self.clips[idx].start_secs + 0.05 || ph >= self.clips[idx].end_secs() - 0.05 {
            return false;
        }

        self.push_undo();
        let left_dur = ph - self.clips[idx].start_secs;
        let right_dur = self.clips[idx].duration_secs - left_dur;
        let speed = self.clips[idx].speed.max(0.1) as f64;
        let is_rev = self.clips[idx].reversed;
        let orig_src_in = self.clips[idx].source_in_secs;
        let mut right = self.clips[idx].clone();
        let new_id = self.next_id;
        self.next_id += 1;
        right.id = new_id;
        right.start_secs = ph;
        right.duration_secs = right_dur;
        if is_rev {
            // Reversed clip plays from high src_t -> low src_t:
            // Left half plays the LATER source segment, right half plays the EARLIER source segment!
            self.clips[idx].source_in_secs = orig_src_in + right_dur * speed;
            right.source_in_secs = orig_src_in;
        } else {
            right.source_in_secs = orig_src_in + left_dur * speed;
        }
        right.name = format!("{} (2)", right.name);
        right.anim_in = ClipAnimKind::None;
        // Shift keyframes into right half
        right.keyframes = right
            .keyframes
            .into_iter()
            .filter(|k| k.time_secs >= left_dur)
            .map(|mut k| {
                k.time_secs -= left_dur;
                k
            })
            .collect();

        self.clips[idx].duration_secs = left_dur;
        self.clips[idx].anim_out = ClipAnimKind::None;
        self.clips[idx].keyframes.retain(|k| k.time_secs <= left_dur);

        self.clips.push(right);
        self.selected_clip_id = Some(new_id);
        true
    }

    /// Delete selected clip (with optional ripple shift on that track).
    pub fn delete_selected_clip(&mut self, ripple: bool) -> bool {
        let Some(sel_id) = self.selected_clip_id else {
            return false;
        };
        let Some(pos) = self.clips.iter().position(|c| c.id == sel_id) else {
            return false;
        };
        self.push_undo();
        let removed = self.clips.remove(pos);
        if ripple {
            for c in &mut self.clips {
                if c.track_idx == removed.track_idx && c.start_secs >= removed.start_secs {
                    c.start_secs = (c.start_secs - removed.duration_secs).max(0.0);
                }
            }
        }
        self.selected_clip_id = self.clips.last().map(|c| c.id);
        self.selected_keyframe_idx = None;
        true
    }

    /// Duplicate selected clip right after its end (never overlapping existing clips on that track)!
    pub fn duplicate_selected_clip(&mut self) -> bool {
        let Some(orig) = self.selected_clip().cloned() else {
            return false;
        };
        let mut copy = orig;
        copy.start_secs = copy.end_secs();
        copy.name = format!("{} Copy", copy.name);
        if self.has_overlap(copy.track_idx, copy.start_secs, copy.end_secs(), 0) {
            let kind = copy.preferred_track_kind();
            copy.track_idx = self.find_non_overlapping_track(kind, copy.start_secs, copy.end_secs(), 0);
        }
        self.add_clip(copy);
        true
    }

    /// Separate Audio from Video ("Detach Audio" — exact CapCut signature feature!).
    pub fn detach_audio_from_selected(&mut self) -> Result<u64, String> {
        let Some(sel_id) = self.selected_clip_id else {
            return Err("Select a video clip first.".into());
        };
        let Some(idx) = self.clips.iter().position(|c| c.id == sel_id) else {
            return Err("Clip not found.".into());
        };
        let Some((samples, sr)) = self.clips[idx].embedded_audio.clone() else {
            return Err("Selected clip has no embedded audio track to separate.".into());
        };

        self.push_undo();
        let start = self.clips[idx].start_secs;
        let dur = self.clips[idx].duration_secs;
        let src_in = self.clips[idx].source_in_secs;
        let name = format!("{} (Audio)", self.clips[idx].name);
        self.clips[idx].audio_muted = true;
        self.clips[idx].embedded_audio = None;

        let audio_track = self.find_non_overlapping_track(VideoTrackKind::Audio, start, start + dur, 0);
        let peaks = Arc::new(crate::audio::AudioClip::build_peaks(&samples));
        let new_id = self.next_id;
        self.next_id += 1;
        let mut aclip = VideoClip::new(
            new_id,
            name,
            audio_track,
            start,
            dur,
            VideoClipSource::AudioOnly {
                samples,
                sample_rate: sr,
                peaks,
            },
        );
        aclip.source_in_secs = src_in;
        self.clips.push(aclip);
        self.selected_clip_id = Some(new_id);
        self.revision = self.revision.wrapping_add(1);
        Ok(new_id)
    }

    /// Mix down all audible timeline audio (AudioOnly clips + non-muted embedded video audio) over `[start_secs, end_secs]`.
    pub fn mixdown_audio(&self, start_secs: f64, end_secs: f64, target_sr: u32) -> Vec<(f32, f32)> {
        let sr = target_sr as f64;
        let start_s = (start_secs.max(0.0) * sr).round() as usize;
        let end_s = (end_secs.max(start_secs) * sr).round() as usize;
        let len = end_s.saturating_sub(start_s);
        if len == 0 {
            return Vec::new();
        }
        let mut out = vec![(0.0f32, 0.0f32); len];

        for clip in &self.clips {
            if clip.audio_muted || clip.audio_volume <= 0.001 {
                continue;
            }
            let Some(tr) = self.tracks.get(clip.track_idx) else {
                continue;
            };
            if tr.muted {
                continue;
            }
            let (samples_arc, clip_sr) = match &clip.source {
                VideoClipSource::AudioOnly { samples, sample_rate, .. } => (samples, *sample_rate),
                _ => match &clip.embedded_audio {
                    Some((s, sr0)) => (s, *sr0),
                    None => continue,
                },
            };
            if samples_arc.is_empty() {
                continue;
            }

            let lo = start_secs.max(clip.start_secs);
            let hi = end_secs.min(clip.end_secs());
            if hi <= lo {
                continue;
            }
            let i0 = ((lo - start_secs) * sr).round() as usize;
            let i1 = (((hi - start_secs) * sr).round() as usize).min(len);
            let speed = clip.speed.clamp(0.1, 16.0) as f64;
            let src_len = samples_arc.len();

            for i in i0..i1 {
                let timeline_t = start_secs + i as f64 / sr;
                let local_t = (timeline_t - clip.start_secs).max(0.0);
                let mut g = clip.audio_volume;
                if clip.audio_fade_in > 0.005 && local_t < clip.audio_fade_in as f64 {
                    g *= (local_t / clip.audio_fade_in as f64).clamp(0.0, 1.0) as f32;
                }
                let rem = (clip.duration_secs - local_t).max(0.0);
                if clip.audio_fade_out > 0.005 && rem < clip.audio_fade_out as f64 {
                    g *= (rem / clip.audio_fade_out as f64).clamp(0.0, 1.0) as f32;
                }
                let src_t = if clip.reversed {
                    (clip.source_in_secs + ((clip.duration_secs - local_t) * speed - 1e-4).max(0.0)).max(0.0)
                } else {
                    (clip.source_in_secs + local_t * speed).max(0.0)
                };
                let src_idx = (src_t * clip_sr as f64).round() as isize;
                if src_idx >= 0 && (src_idx as usize) < src_len {
                    let s = samples_arc[src_idx as usize];
                    out[i].0 += s.0 * g;
                    out[i].1 += s.1 * g;
                }
            }
        }

        for s in &mut out {
            s.0 = s.0.clamp(-1.0, 1.0);
            s.1 = s.1.clamp(-1.0, 1.0);
        }
        out
    }
}
