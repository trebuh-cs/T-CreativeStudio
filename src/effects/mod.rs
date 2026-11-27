pub mod adjustments;
pub mod bg_remove;
pub mod filters;

use crate::engine::{ColorRgba, Selection, Surface};

/// Unified effect / adjustment operation descriptor.
/// Designed for clean extensibility: adding a new feature only requires adding a variant
/// (or implementing a custom processor) and registering its UI parameters.
#[derive(Debug, Clone)]
pub enum EffectConfig {
    // --- Adjustments ---
    BrightnessContrast {
        brightness: f32, // -100..100
        contrast: f32,   // -100..100
    },
    HueSaturation {
        hue: f32,        // -180..180
        saturation: f32, // 0..200 (100 = unchanged)
        lightness: f32,  // -100..100
    },
    Levels {
        in_black: u8,
        in_white: u8,
        gamma: f32, // 0.1..5.0
        out_black: u8,
        out_white: u8,
    },
    Curves {
        /// Control points in [0.0, 1.0] x [0.0, 1.0]
        points: Vec<[f32; 2]>,
        channel: CurveChannel,
    },
    Posterize {
        levels: u32, // 2..64
    },
    TemperatureTint {
        temperature: f32, // -100..100
        tint: f32,        // -100..100
    },

    // --- Blurs ---
    GaussianBlur {
        radius: f32, // 0..100
    },
    BoxBlur {
        radius: u32, // 1..60
    },
    MotionBlur {
        angle: f32,    // 0..360
        distance: u32, // 1..100
    },
    RadialBlur {
        angle: f32, // 1..45 deg
    },
    ZoomBlur {
        amount: f32, // 1..100
    },

    // --- Noise ---
    AddNoise {
        intensity: f32,  // 0..100
        saturation: f32, // 0..400 (0 = monochrome)
        coverage: f32,   // 0..100
        seed: u32,
    },
    Median {
        radius: u32,     // 1..12
        percentile: f32, // 0..100
    },

    // --- Photo ---
    Sharpen {
        amount: f32, // 0..20
    },
    Glow {
        radius: f32,     // 1..20
        brightness: f32, // -100..100
        contrast: f32,   // -100..100
    },
    Vignette {
        radius: f32,  // 0.1..1.5
        density: f32, // 0.0..1.0
    },

    // --- Stylize ---
    EdgeDetect {
        angle: f32, // 0..360
    },
    Emboss {
        angle: f32, // 0..360
    },
    Outline {
        thickness: u32, // 1..12
        intensity: f32, // 0..100
    },

    // --- Distort ---
    Pixelate {
        cell_size: u32, // 2..100
    },
    Bulge {
        amount: f32, // -100..100
    },
    Twist {
        amount: f32, // -180..180
        size: f32,   // 0.1..2.0
    },
    FrostedGlass {
        scatter: u32, // 1..30
        seed: u32,
    },

    // --- Artistic ---
    OilPainting {
        brush_size: u32, // 1..8
        coarseness: u32, // 3..64
    },
    PencilSketch {
        tip_size: u32, // 1..15
        range: f32,    // -20..20
    },

    // --- Render ---
    Clouds {
        scale: f32,     // 10..400
        roughness: f32, // 0.1..0.95
        seed: u32,
    },
    GridLines {
        cell_size: u32,
        line_width: u32,
    },
    RemoveBackground {
        tolerance: f32,     // 2..75
        edge_softness: f32, // 0..6
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
            Self::EdgeDetect { .. } => "Edge Detect",
            Self::Emboss { .. } => "Emboss",
            Self::Outline { .. } => "Outline",
            Self::Pixelate { .. } => "Pixelate",
            Self::Bulge { .. } => "Bulge / Pinch",
            Self::Twist { .. } => "Twist",
            Self::FrostedGlass { .. } => "Frosted Glass",
            Self::OilPainting { .. } => "Oil Painting",
            Self::PencilSketch { .. } => "Pencil Sketch",
            Self::Clouds { .. } => "Clouds",
            Self::GridLines { .. } => "Grid / Checkerboard",
            Self::RemoveBackground { .. } => "Remove Background (Smart Cutout)",
        }
    }

    /// Execute the effect on `src` honoring `selection`, producing a fresh output Surface.
    pub fn apply(
        &self,
        src: &Surface,
        selection: &Selection,
        primary: ColorRgba,
        secondary: ColorRgba,
    ) -> Surface {
        match self {
            Self::BrightnessContrast {
                brightness,
                contrast,
            } => adjustments::brightness_contrast(src, selection, *brightness, *contrast),
            Self::HueSaturation {
                hue,
                saturation,
                lightness,
            } => adjustments::hue_saturation(src, selection, *hue, *saturation, *lightness),
            Self::Levels {
                in_black,
                in_white,
                gamma,
                out_black,
                out_white,
            } => adjustments::levels(
                src, selection, *in_black, *in_white, *gamma, *out_black, *out_white,
            ),
            Self::Curves { points, channel } => {
                adjustments::curves(src, selection, points, *channel)
            }
            Self::Posterize { levels } => adjustments::posterize(src, selection, *levels),
            Self::TemperatureTint { temperature, tint } => {
                adjustments::temperature_tint(src, selection, *temperature, *tint)
            }
            Self::GaussianBlur { radius } => filters::gaussian_blur(src, selection, *radius),
            Self::BoxBlur { radius } => filters::box_blur(src, selection, *radius),
            Self::MotionBlur { angle, distance } => {
                filters::motion_blur(src, selection, *angle, *distance)
            }
            Self::RadialBlur { angle } => filters::radial_blur(src, selection, *angle),
            Self::ZoomBlur { amount } => filters::zoom_blur(src, selection, *amount),
            Self::AddNoise {
                intensity,
                saturation,
                coverage,
                seed,
            } => filters::add_noise(src, selection, *intensity, *saturation, *coverage, *seed),
            Self::Median { radius, percentile } => {
                filters::median(src, selection, *radius, *percentile)
            }
            Self::Sharpen { amount } => filters::sharpen(src, selection, *amount),
            Self::Glow {
                radius,
                brightness,
                contrast,
            } => filters::glow(src, selection, *radius, *brightness, *contrast),
            Self::Vignette { radius, density } => {
                filters::vignette(src, selection, *radius, *density)
            }
            Self::EdgeDetect { angle } => filters::edge_detect(src, selection, *angle),
            Self::Emboss { angle } => filters::emboss(src, selection, *angle),
            Self::Outline {
                thickness,
                intensity,
            } => filters::outline(src, selection, *thickness, *intensity),
            Self::Pixelate { cell_size } => filters::pixelate(src, selection, *cell_size),
            Self::Bulge { amount } => filters::bulge(src, selection, *amount),
            Self::Twist { amount, size } => filters::twist(src, selection, *amount, *size),
            Self::FrostedGlass { scatter, seed } => {
                filters::frosted_glass(src, selection, *scatter, *seed)
            }
            Self::OilPainting {
                brush_size,
                coarseness,
            } => filters::oil_painting(src, selection, *brush_size, *coarseness),
            Self::PencilSketch { tip_size, range } => {
                filters::pencil_sketch(src, selection, *tip_size, *range)
            }
            Self::Clouds {
                scale,
                roughness,
                seed,
            } => filters::clouds(src, selection, primary, secondary, *scale, *roughness, *seed),
            Self::GridLines {
                cell_size,
                line_width,
            } => filters::grid_lines(src, selection, primary, *cell_size, *line_width),
            Self::RemoveBackground {
                tolerance,
                edge_softness,
            } => bg_remove::remove_background(src, *tolerance, *edge_softness),
        }
    }
}
