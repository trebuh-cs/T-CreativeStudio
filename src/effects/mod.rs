pub mod adjustments;
pub mod bg_remove;
pub mod filters;
pub mod procedural;
pub mod stylize_pro;

use serde::{Deserialize, Serialize};

use crate::engine::{ColorRgba, Selection, Surface};

pub use stylize_pro::DitherMode;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EffectConfig {
    // --- Adjustments (also usable as Non-Destructive Adjustment Layers!) ---
    BrightnessContrast {
        brightness: f32,
        contrast: f32,
    },
    HueSaturation {
        hue: f32,
        saturation: f32,
        lightness: f32,
    },
    Levels {
        in_black: u8,
        in_white: u8,
        gamma: f32,
        out_black: u8,
        out_white: u8,
    },
    Curves {
        points: Vec<[f32; 2]>,
        channel: CurveChannel,
    },
    Posterize {
        levels: u32,
    },
    TemperatureTint {
        temperature: f32,
        tint: f32,
    },
    ColorBalance {
        shadows: [f32; 3],
        midtones: [f32; 3],
        highlights: [f32; 3],
    },
    ShadowsHighlights {
        shadows_lift: f32,
        highlights_recover: f32,
    },
    SelectiveColor {
        target_hue: f32,
        hue_shift: f32,
        sat_shift: f32,
        light_shift: f32,
    },
    GradientMap {
        dark: ColorRgba,
        mid: ColorRgba,
        light: ColorRgba,
    },
    BlackAndWhite,
    InvertColors,
    Sepia,

    // --- Blurs ---
    GaussianBlur { radius: f32 },
    BoxBlur { radius: u32 },
    MotionBlur { angle: f32, distance: u32 },
    RadialBlur { angle: f32 },
    ZoomBlur { amount: f32 },

    // --- Noise ---
    AddNoise { intensity: f32, saturation: f32, coverage: f32, seed: u32 },
    Median { radius: u32, percentile: f32 },

    // --- Photo ---
    Sharpen { amount: f32 },
    Glow { radius: f32, brightness: f32, contrast: f32 },
    Vignette { radius: f32, density: f32 },
    RemoveBackground { tolerance: f32, edge_softness: f32 },
    CinematicBloom { threshold: f32, intensity: f32, anamorphic_streak: f32 },
    VintageFilm { grain: f32, fade: f32, warmth: f32, seed: u32 },

    // --- Stylize & Retro Pro (Feature #8 — 14 Creative Effects!) ---
    EdgeDetect { angle: f32 },
    Emboss { angle: f32 },
    Outline { thickness: u32, intensity: f32 },
    ChromaticAberration { strength: f32, radial: bool },
    GlitchVhs { intensity: f32, slice_count: u32, rgb_shift: f32, seed: u32 },
    ComicHalftone { dot_size: f32, angle: f32, color_mode: bool },
    CrtScanlines { line_spacing: u32, darkness: f32, curvature: f32 },
    RetroDither { levels: u32, mode: DitherMode },
    Duotone { shadow: ColorRgba, highlight: ColorRgba, contrast: f32 },
    PixelSort { low_thresh: f32, high_thresh: f32, vertical: bool },
    Kuwahara { radius: u32 },
    StainedGlass { cell_size: u32, border_width: f32, seed: u32 },
    AsciiMatrix { cell_size: u32, green_matrix: bool },

    // --- Distort ---
    Pixelate { cell_size: u32 },
    Bulge { amount: f32 },
    Twist { amount: f32, size: f32 },
    FrostedGlass { scatter: u32, seed: u32 },
    Kaleidoscope { segments: u32, rotation: f32 },
    WaveRipple { amplitude: f32, wavelength: f32, phase: f32 },

    // --- Artistic ---
    OilPainting { brush_size: u32, coarseness: u32 },
    PencilSketch { tip_size: u32, range: f32 },

    // --- Render ---
    Clouds { scale: f32, roughness: f32, seed: u32 },
    GridLines { cell_size: u32, line_width: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CurveChannel {
    Rgb,
    Red,
    Green,
    Blue,
}

impl CurveChannel {
    pub const ALL: [Self; 4] = [Self::Rgb, Self::Red, Self::Green, Self::Blue];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Rgb => "RGB (Master)",
            Self::Red => "Red",
            Self::Green => "Green",
            Self::Blue => "Blue",
        }
    }
}

impl EffectConfig {
    pub fn name(&self) -> &'static str {
        match self {
            Self::BrightnessContrast { .. } => "Brightness / Contrast",
            Self::HueSaturation { .. } => "Hue / Saturation",
            Self::Levels { .. } => "Levels",
            Self::Curves { .. } => "Curves",
            Self::Posterize { .. } => "Posterize",
            Self::TemperatureTint { .. } => "Temperature / Tint",
            Self::ColorBalance { .. } => "Color Balance",
            Self::ShadowsHighlights { .. } => "Shadows / Highlights",
            Self::SelectiveColor { .. } => "Selective Color",
            Self::GradientMap { .. } => "Gradient Map",
            Self::BlackAndWhite => "Black & White",
            Self::InvertColors => "Invert Colors",
            Self::Sepia => "Sepia",
            Self::GaussianBlur { .. } => "Gaussian Blur",
            Self::BoxBlur { .. } => "Box Blur",
            Self::MotionBlur { .. } => "Motion Blur",
            Self::RadialBlur { .. } => "Radial Blur",
            Self::ZoomBlur { .. } => "Zoom Blur",
            Self::AddNoise { .. } => "Add Noise",
            Self::Median { .. } => "Median",
            Self::Sharpen { .. } => "Sharpen",
            Self::Glow { .. } => "Glow",
            Self::Vignette { .. } => "Vignette",
            Self::RemoveBackground { .. } => "Remove Background",
            Self::CinematicBloom { .. } => "Cinematic Bloom / Anamorphic",
            Self::VintageFilm { .. } => "Vintage 35mm Film",
            Self::EdgeDetect { .. } => "Edge Detect",
            Self::Emboss { .. } => "Emboss",
            Self::Outline { .. } => "Outline",
            Self::ChromaticAberration { .. } => "Chromatic Aberration",
            Self::GlitchVhs { .. } => "Glitch / VHS RGB Split",
            Self::ComicHalftone { .. } => "Comic Halftone Screen",
            Self::CrtScanlines { .. } => "CRT / Retro Scanlines",
            Self::RetroDither { .. } => "Retro Dithering (Bayer/FS)",
            Self::Duotone { .. } => "Duotone Colorizer",
            Self::PixelSort { .. } => "Pixel Sort Glitch",
            Self::Kuwahara { .. } => "Kuwahara Painterly",
            Self::StainedGlass { .. } => "Stained Glass (Voronoi)",
            Self::AsciiMatrix { .. } => "ASCII / Matrix Art",
            Self::Pixelate { .. } => "Pixelate",
            Self::Bulge { .. } => "Bulge / Pinch",
            Self::Twist { .. } => "Twist",
            Self::FrostedGlass { .. } => "Frosted Glass",
            Self::Kaleidoscope { .. } => "Kaleidoscope Mirror",
            Self::WaveRipple { .. } => "Wave / Water Ripple",
            Self::OilPainting { .. } => "Oil Painting",
            Self::PencilSketch { .. } => "Pencil Sketch",
            Self::Clouds { .. } => "Clouds",
            Self::GridLines { .. } => "Grid / Checkerboard",
        }
    }

    pub fn apply(
        &self,
        src: &Surface,
        selection: &Selection,
        primary: ColorRgba,
        secondary: ColorRgba,
    ) -> Surface {
        match self {
            Self::BrightnessContrast { brightness, contrast } => {
                adjustments::brightness_contrast(src, selection, *brightness, *contrast)
            }
            Self::HueSaturation { hue, saturation, lightness } => {
                adjustments::hue_saturation(src, selection, *hue, *saturation, *lightness)
            }
            Self::Levels { in_black, in_white, gamma, out_black, out_white } => {
                adjustments::levels(src, selection, *in_black, *in_white, *gamma, *out_black, *out_white)
            }
            Self::Curves { points, channel } => adjustments::curves(src, selection, points, *channel),
            Self::Posterize { levels } => adjustments::posterize(src, selection, *levels),
            Self::TemperatureTint { temperature, tint } => {
                adjustments::temperature_tint(src, selection, *temperature, *tint)
            }
            Self::ColorBalance { shadows, midtones, highlights } => {
                adjustments::color_balance(src, selection, *shadows, *midtones, *highlights)
            }
            Self::ShadowsHighlights { shadows_lift, highlights_recover } => {
                adjustments::shadows_highlights(src, selection, *shadows_lift, *highlights_recover)
            }
            Self::SelectiveColor { target_hue, hue_shift, sat_shift, light_shift } => {
                adjustments::selective_color(src, selection, *target_hue, *hue_shift, *sat_shift, *light_shift)
            }
            Self::GradientMap { dark, mid, light } => {
                adjustments::gradient_map(src, selection, *dark, *mid, *light)
            }
            Self::BlackAndWhite => adjustments::black_and_white(src, selection),
            Self::InvertColors => adjustments::invert_colors(src, selection),
            Self::Sepia => adjustments::sepia(src, selection),
            Self::GaussianBlur { radius } => filters::gaussian_blur(src, selection, *radius),
            Self::BoxBlur { radius } => filters::box_blur(src, selection, *radius),
            Self::MotionBlur { angle, distance } => filters::motion_blur(src, selection, *angle, *distance),
            Self::RadialBlur { angle } => filters::radial_blur(src, selection, *angle),
            Self::ZoomBlur { amount } => filters::zoom_blur(src, selection, *amount),
            Self::AddNoise { intensity, saturation, coverage, seed } => {
                filters::add_noise(src, selection, *intensity, *saturation, *coverage, *seed)
            }
            Self::Median { radius, percentile } => filters::median(src, selection, *radius, *percentile),
            Self::Sharpen { amount } => filters::sharpen(src, selection, *amount),
            Self::Glow { radius, brightness, contrast } => {
                filters::glow(src, selection, *radius, *brightness, *contrast)
            }
            Self::Vignette { radius, density } => filters::vignette(src, selection, *radius, *density),
            Self::RemoveBackground { tolerance, edge_softness } => {
                bg_remove::remove_background(src, *tolerance, *edge_softness)
            }
            Self::CinematicBloom { threshold, intensity, anamorphic_streak } => {
                stylize_pro::cinematic_bloom(src, selection, *threshold, *intensity, *anamorphic_streak)
            }
            Self::VintageFilm { grain, fade, warmth, seed } => {
                stylize_pro::vintage_film(src, selection, *grain, *fade, *warmth, *seed)
            }
            Self::EdgeDetect { angle } => filters::edge_detect(src, selection, *angle),
            Self::Emboss { angle } => filters::emboss(src, selection, *angle),
            Self::Outline { thickness, intensity } => filters::outline(src, selection, *thickness, *intensity),
            Self::ChromaticAberration { strength, radial } => {
                stylize_pro::chromatic_aberration(src, selection, *strength, *radial)
            }
            Self::GlitchVhs { intensity, slice_count, rgb_shift, seed } => {
                stylize_pro::glitch_vhs(src, selection, *intensity, *slice_count, *rgb_shift, *seed)
            }
            Self::ComicHalftone { dot_size, angle, color_mode } => {
                stylize_pro::comic_halftone(src, selection, *dot_size, *angle, *color_mode)
            }
            Self::CrtScanlines { line_spacing, darkness, curvature } => {
                stylize_pro::crt_scanlines(src, selection, *line_spacing, *darkness, *curvature)
            }
            Self::RetroDither { levels, mode } => stylize_pro::retro_dither(src, selection, *levels, *mode),
            Self::Duotone { shadow, highlight, contrast } => {
                stylize_pro::duotone(src, selection, *shadow, *highlight, *contrast)
            }
            Self::PixelSort { low_thresh, high_thresh, vertical } => {
                stylize_pro::pixel_sort(src, selection, *low_thresh, *high_thresh, *vertical)
            }
            Self::Kuwahara { radius } => stylize_pro::kuwahara(src, selection, *radius),
            Self::StainedGlass { cell_size, border_width, seed } => {
                stylize_pro::stained_glass(src, selection, *cell_size, *border_width, *seed)
            }
            Self::AsciiMatrix { cell_size, green_matrix } => {
                stylize_pro::ascii_matrix(src, selection, *cell_size, *green_matrix)
            }
            Self::Pixelate { cell_size } => filters::pixelate(src, selection, *cell_size),
            Self::Bulge { amount } => filters::bulge(src, selection, *amount),
            Self::Twist { amount, size } => filters::twist(src, selection, *amount, *size),
            Self::FrostedGlass { scatter, seed } => filters::frosted_glass(src, selection, *scatter, *seed),
            Self::Kaleidoscope { segments, rotation } => {
                stylize_pro::kaleidoscope(src, selection, *segments, *rotation)
            }
            Self::WaveRipple { amplitude, wavelength, phase } => {
                stylize_pro::wave_ripple(src, selection, *amplitude, *wavelength, *phase)
            }
            Self::OilPainting { brush_size, coarseness } => {
                filters::oil_painting(src, selection, *brush_size, *coarseness)
            }
            Self::PencilSketch { tip_size, range } => filters::pencil_sketch(src, selection, *tip_size, *range),
            Self::Clouds { scale, roughness, seed } => {
                filters::clouds(src, selection, primary, secondary, *scale, *roughness, *seed)
            }
            Self::GridLines { cell_size, line_width } => {
                filters::grid_lines(src, selection, primary, *cell_size, *line_width)
            }
        }
    }
}
