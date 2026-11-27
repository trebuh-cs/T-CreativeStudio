pub mod io;
pub mod render;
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
    /// Local time inside the clip (seconds from clip start).
    pub time_secs: f64,
    pub pos_x: f32,      // normalized offset (-1.0 .. 1.0 of project width)
    pub pos_y: f32,      // normalized offset (-1.0 .. 1.0 of project height)
    pub scale: f32,      // 1.0 = fit
    pub rotation_deg: f32,
    pub opacity: f32,    // 0.0 .. 1.0
    /// Per-segment Cubic-Bezier / preset easing curve from THIS keyframe to the NEXT!
    #[serde(default)]
    pub easing: CurveEasing,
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

/// Source media held by a timeline clip (Arc-shared so splits/duplicates cost ZERO extra RAM!).
#[derive(Clone)]
#[allow(dead_code)]
pub enum VideoClipSource {
    /// Still image (imported PNG/JPG/WebP/SVG, or snapshot from 2D Canvas).
    Image(Arc<Surface>),
    /// Sequence of RGBA frames at a given native FPS (imported Video/AVI/GIF, 2D Animation Studio, or baked 3D Physics!).
    FrameSequence {
        frames: Arc<Vec<Surface>>,
        source_fps: f32,
    },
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

    // Keyframes (sorted by `time_secs`)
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
            VideoClipSource::Live3DScene => [205, 120, 255],
            VideoClipSource::LiveDocument { .. } | VideoClipSource::LiveAnimation { .. } => [30, 238, 118],
            _ => [95, 175, 255],
        };
        Self {
            id,
            name: name.into(),
            track_idx,
            start_secs: start_secs.max(0.0),
            duration_secs: duration_secs.max(0.1),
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

/// Complete CapCut-3.x-Style Integrated Non-Linear Video Project!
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
    undo_stack: Vec<Vec<VideoClip>>,
    redo_stack: Vec<Vec<VideoClip>>,
}

impl Default for VideoProject {
    fn default() -> Self {
        Self::new(1280, 720, 30.0)
    }
}

#[allow(dead_code)]
impl VideoProject {
    pub fn new(width: u32, height: u32, fps: f32) -> Self {
        Self {
            width,
            height,
            fps,
            bg_color: ColorRgba::new(10, 12, 16, 255),
            tracks: vec![
                VideoTrack { id: 1, name: "Text 1".into(), kind: VideoTrackKind::Text, visible: true, muted: false, locked: false },
                VideoTrack { id: 2, name: "Video 2 (Overlay)".into(), kind: VideoTrackKind::Video, visible: true, muted: false, locked: false },
                VideoTrack { id: 3, name: "Video 1 (Main)".into(), kind: VideoTrackKind::Video, visible: true, muted: false, locked: false },
                VideoTrack { id: 4, name: "Audio 1".into(), kind: VideoTrackKind::Audio, visible: true, muted: false, locked: false },
            ],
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

    /// Add an effectively unlimited number of stacked Video, Text, or Audio timeline tracks!
    pub fn add_track(&mut self, kind: VideoTrackKind, name: Option<String>) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let same_count = self.tracks.iter().filter(|t| t.kind == kind).count() + 1;
        let label = name.unwrap_or_else(|| match kind {
            VideoTrackKind::Video => format!("Video {same_count}"),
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
        // Insert Text/Video tracks near the top (above Audio tracks), Audio tracks at the bottom!
        let insert_idx = match kind {
            VideoTrackKind::Audio => self.tracks.len(),
            VideoTrackKind::Text => 0,
            VideoTrackKind::Video => self
                .tracks
                .iter()
                .position(|t| t.kind == VideoTrackKind::Video)
                .unwrap_or_else(|| {
                    self.tracks
                        .iter()
                        .position(|t| t.kind == VideoTrackKind::Audio)
                        .unwrap_or(self.tracks.len())
                }),
        };
        for c in &mut self.clips {
            if c.track_idx >= insert_idx {
                c.track_idx += 1;
            }
        }
        self.tracks.insert(insert_idx, track);
        self.revision = self.revision.wrapping_add(1);
        insert_idx
    }

    pub fn remove_track(&mut self, idx: usize) -> bool {
        if self.tracks.len() <= 1 || idx >= self.tracks.len() {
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
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn move_track(&mut self, from: usize, to: usize) {
        if from == to || from >= self.tracks.len() || to >= self.tracks.len() {
            return;
        }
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
        self.undo_stack.push(self.clips.clone());
        if self.undo_stack.len() > 30 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(std::mem::replace(&mut self.clips, prev));
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(std::mem::replace(&mut self.clips, next));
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

    pub fn find_track_idx(&self, kind: VideoTrackKind, prefer_last: bool) -> usize {
        if prefer_last {
            self.tracks
                .iter()
                .rposition(|t| t.kind == kind)
                .unwrap_or(0)
        } else {
            self.tracks
                .iter()
                .position(|t| t.kind == kind)
                .unwrap_or(0)
        }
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

    /// Split the selected clip (or any clip under playhead) cleanly at `playhead_secs`!
    pub fn split_at_playhead(&mut self) -> bool {
        let ph = self.playhead_secs;
        let target_idx = if let Some(sel_id) = self.selected_clip_id {
            self.clips
                .iter()
                .position(|c| c.id == sel_id && ph > c.start_secs + 0.05 && ph < c.end_secs() - 0.05)
        } else {
            None
        }
        .or_else(|| {
            self.clips
                .iter()
                .position(|c| ph > c.start_secs + 0.05 && ph < c.end_secs() - 0.05)
        });

        let Some(idx) = target_idx else {
            return false;
        };

        self.push_undo();
        let left_dur = ph - self.clips[idx].start_secs;
        let right_dur = self.clips[idx].duration_secs - left_dur;
        let mut right = self.clips[idx].clone();
        let new_id = self.next_id;
        self.next_id += 1;
        right.id = new_id;
        right.start_secs = ph;
        right.duration_secs = right_dur;
        right.source_in_secs += left_dur * right.speed.max(0.1) as f64;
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
        true
    }

    /// Duplicate selected clip right after its end!
    pub fn duplicate_selected_clip(&mut self) -> bool {
        let Some(orig) = self.selected_clip().cloned() else {
            return false;
        };
        let mut copy = orig;
        copy.start_secs = copy.end_secs();
        copy.name = format!("{} Copy", copy.name);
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

        let audio_track = self.find_track_idx(VideoTrackKind::Audio, false);
        let peaks = Arc::new(crate::audio::AudioClip::build_peaks(&samples));
        let mut aclip = VideoClip::new(
            0,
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
        let new_id = self.add_clip(aclip);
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
            if let Some(tr) = self.tracks.get(clip.track_idx) {
                if tr.muted {
                    continue;
                }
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
                let local_t = timeline_t - clip.start_secs;
                let mut g = clip.audio_volume;
                if clip.audio_fade_in > 0.005 && local_t < clip.audio_fade_in as f64 {
                    g *= (local_t / clip.audio_fade_in as f64) as f32;
                }
                let rem = clip.duration_secs - local_t;
                if clip.audio_fade_out > 0.005 && rem < clip.audio_fade_out as f64 {
                    g *= (rem / clip.audio_fade_out as f64).max(0.0) as f32;
                }
                let src_t = if clip.reversed {
                    clip.source_in_secs + (clip.duration_secs - local_t) * speed
                } else {
                    clip.source_in_secs + local_t * speed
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
