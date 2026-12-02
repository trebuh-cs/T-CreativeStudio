use std::f32::consts::PI;

use crate::engine::{ColorRgba, IntRect, Layer, Selection, Surface};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrushCategory {
    Pencils,
    Pens,
    Brushes,
    Special,
    Erasers,
}

impl BrushCategory {
    pub const ALL: [Self; 5] = [
        Self::Pencils,
        Self::Pens,
        Self::Brushes,
        Self::Special,
        Self::Erasers,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Pencils => "Pencils",
            Self::Pens => "Pens & Ink",
            Self::Brushes => "Brushes",
            Self::Special => "Special",
            Self::Erasers => "Erasers",
        }
    }
}

/// 26 distinct procedural drawing, sketching, painting, and erasing presets (+ Custom PNG Tip)!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BrushPreset {
    // --- Pencils (5) ---
    HbGraphite,
    Sketch2B,
    Charcoal6B,
    Mechanical05,
    ColoredWax,
    // --- Pens & Inking (6) ---
    Fineliner,
    FountainPen,
    CalligraphyNib,
    MangaGPen,
    FeltMarker,
    Highlighter,
    // --- Brushes & Painting (9) ---
    SoftAirbrush,
    HardRound,
    FlatOilBristle,
    WatercolorWash,
    GouacheMatte,
    DryBrush,
    SprayStipple,
    PaintSplatter,
    PastelChalk,
    // --- Special / Digital (2) ---
    NeonGlow,
    PixelDither,
    // --- Erasers (4) ---
    HardVinylEraser,
    SoftKneadedEraser,
    SketchGrainEraser,
    BackgroundSmartEraser,
    // --- User Custom PNG Tip ---
    CustomTip,
}

impl BrushPreset {
    pub const ALL_DRAW: [Self; 22] = [
        // Pencils
        Self::HbGraphite,
        Self::Sketch2B,
        Self::Charcoal6B,
        Self::Mechanical05,
        Self::ColoredWax,
        // Pens
        Self::Fineliner,
        Self::FountainPen,
        Self::CalligraphyNib,
        Self::MangaGPen,
        Self::FeltMarker,
        Self::Highlighter,
        // Brushes
        Self::SoftAirbrush,
        Self::HardRound,
        Self::FlatOilBristle,
        Self::WatercolorWash,
        Self::GouacheMatte,
        Self::DryBrush,
        Self::SprayStipple,
        Self::PaintSplatter,
        Self::PastelChalk,
        // Special
        Self::NeonGlow,
        Self::PixelDither,
    ];

    pub const ALL_ERASERS: [Self; 4] = [
        Self::HardVinylEraser,
        Self::SoftKneadedEraser,
        Self::SketchGrainEraser,
        Self::BackgroundSmartEraser,
    ];

    pub const ALL: [Self; 26] = [
        Self::HbGraphite,
        Self::Sketch2B,
        Self::Charcoal6B,
        Self::Mechanical05,
        Self::ColoredWax,
        Self::Fineliner,
        Self::FountainPen,
        Self::CalligraphyNib,
        Self::MangaGPen,
        Self::FeltMarker,
        Self::Highlighter,
        Self::SoftAirbrush,
        Self::HardRound,
        Self::FlatOilBristle,
        Self::WatercolorWash,
        Self::GouacheMatte,
        Self::DryBrush,
        Self::SprayStipple,
        Self::PaintSplatter,
        Self::PastelChalk,
        Self::NeonGlow,
        Self::PixelDither,
        Self::HardVinylEraser,
        Self::SoftKneadedEraser,
        Self::SketchGrainEraser,
        Self::BackgroundSmartEraser,
    ];

    pub const fn category(self) -> BrushCategory {
        match self {
            Self::HbGraphite
            | Self::Sketch2B
            | Self::Charcoal6B
            | Self::Mechanical05
            | Self::ColoredWax => BrushCategory::Pencils,
            Self::Fineliner
            | Self::FountainPen
            | Self::CalligraphyNib
            | Self::MangaGPen
            | Self::FeltMarker
            | Self::Highlighter => BrushCategory::Pens,
            Self::SoftAirbrush
            | Self::HardRound
            | Self::FlatOilBristle
            | Self::WatercolorWash
            | Self::GouacheMatte
            | Self::DryBrush
            | Self::SprayStipple
            | Self::PaintSplatter
            | Self::PastelChalk => BrushCategory::Brushes,
            Self::NeonGlow | Self::PixelDither | Self::CustomTip => BrushCategory::Special,
            Self::HardVinylEraser
            | Self::SoftKneadedEraser
            | Self::SketchGrainEraser
            | Self::BackgroundSmartEraser => BrushCategory::Erasers,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::HbGraphite => "HB Graphite Pencil",
            Self::Sketch2B => "2B Sketch Pencil",
            Self::Charcoal6B => "6B Charcoal Stick",
            Self::Mechanical05 => "Mechanical Pencil 0.5",
            Self::ColoredWax => "Colored Wax Pencil",
            Self::Fineliner => "Fineliner Ink Pen",
            Self::FountainPen => "Fountain Pen",
            Self::CalligraphyNib => "Calligraphy Chisel",
            Self::MangaGPen => "Manga G-Pen",
            Self::FeltMarker => "Felt-Tip Marker",
            Self::Highlighter => "Highlighter Chisel",
            Self::SoftAirbrush => "Soft Airbrush",
            Self::HardRound => "Hard Round Brush",
            Self::FlatOilBristle => "Flat Oil Bristle",
            Self::WatercolorWash => "Watercolor Wet Wash",
            Self::GouacheMatte => "Gouache Opaque",
            Self::DryBrush => "Dry Bristle Brush",
            Self::SprayStipple => "Spray Paint / Stipple",
            Self::PaintSplatter => "Artistic Splatter",
            Self::PastelChalk => "Pastel Chalk",
            Self::NeonGlow => "Neon Glow Pen",
            Self::PixelDither => "Pixel Dither Brush",
            Self::HardVinylEraser => "Hard Vinyl Eraser",
            Self::SoftKneadedEraser => "Soft Kneaded Eraser",
            Self::SketchGrainEraser => "Sketch Grain Eraser",
            Self::BackgroundSmartEraser => "Smart Bg Eraser",
            Self::CustomTip => "Custom PNG Tip",
        }
    }

    pub const fn default_width(self) -> f32 {
        match self {
            Self::Mechanical05 => 2.5,
            Self::Fineliner => 3.5,
            Self::HbGraphite => 5.0,
            Self::MangaGPen => 7.0,
            Self::FountainPen => 8.0,
            Self::Sketch2B => 9.0,
            Self::ColoredWax => 11.0,
            Self::PixelDither => 10.0,
            Self::HardRound => 14.0,
            Self::CalligraphyNib => 18.0,
            Self::NeonGlow => 16.0,
            Self::Charcoal6B => 20.0,
            Self::FeltMarker => 22.0,
            Self::DryBrush => 26.0,
            Self::FlatOilBristle => 28.0,
            Self::GouacheMatte => 24.0,
            Self::PastelChalk => 26.0,
            Self::SoftAirbrush => 32.0,
            Self::Highlighter => 30.0,
            Self::WatercolorWash => 34.0,
            Self::SprayStipple => 38.0,
            Self::PaintSplatter => 40.0,
            Self::HardVinylEraser => 22.0,
            Self::SoftKneadedEraser => 32.0,
            Self::SketchGrainEraser => 18.0,
            Self::BackgroundSmartEraser => 30.0,
            Self::CustomTip => 32.0,
        }
    }

    pub const fn is_eraser(self) -> bool {
        matches!(
            self,
            Self::HardVinylEraser
                | Self::SoftKneadedEraser
                | Self::SketchGrainEraser
                | Self::BackgroundSmartEraser
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymmetryMode {
    Off,
    Vertical,
    Horizontal,
    Quad,
    Radial,
}

impl SymmetryMode {
    pub const ALL: [Self; 5] = [
        Self::Off,
        Self::Vertical,
        Self::Horizontal,
        Self::Quad,
        Self::Radial,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Vertical => "Mirror Vertical (|)",
            Self::Horizontal => "Mirror Horizontal (-)",
            Self::Quad => "Quad Mirror (+)",
            Self::Radial => "Radial Mandala (*)",
        }
    }
}

/// User-loaded custom PNG brush stamp tip (8-bit alpha mask).
#[derive(Clone)]
pub struct CustomBrushTip {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub alpha: Vec<u8>,
}

impl CustomBrushTip {
    pub fn from_surface(name: String, surf: &Surface) -> Self {
        // If image has varying alpha, use alpha; otherwise use inverted luminance (black on white tip!)
        let has_alpha = surf.data.chunks_exact(4).any(|p| p[3] < 250);
        let alpha: Vec<u8> = surf
            .data
            .chunks_exact(4)
            .map(|p| {
                if has_alpha {
                    p[3]
                } else {
                    let lum = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    255 - lum
                }
            })
            .collect();
        Self {
            name,
            width: surf.width,
            height: surf.height,
            alpha,
        }
    }

    #[inline]
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        if u < 0.0 || v < 0.0 || u >= 1.0 || v >= 1.0 {
            return 0.0;
        }
        let fx = u * (self.width - 1) as f32;
        let fy = v * (self.height - 1) as f32;
        let x0 = fx.floor() as u32;
        let y0 = fy.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let w = self.width as usize;
        let a00 = self.alpha[y0 as usize * w + x0 as usize] as f32;
        let a10 = self.alpha[y0 as usize * w + x1 as usize] as f32;
        let a01 = self.alpha[y1 as usize * w + x0 as usize] as f32;
        let a11 = self.alpha[y1 as usize * w + x1 as usize] as f32;
        let top = a00 + (a10 - a00) * tx;
        let bot = a01 + (a11 - a01) * tx;
        (top + (bot - top) * ty) / 255.0
    }
}

#[derive(Clone, Copy)]
pub struct StrokeContext<'a> {
    pub preset: BrushPreset,
    pub radius: f32,
    pub hardness: f32,
    pub opacity: f32,
    pub antialiasing: bool,
    pub alpha_blending: bool,
    pub angle_deg: f32,
    pub pressure: f32, // 0.15..1.0
    pub symmetry: SymmetryMode,
    pub radial_axes: u32,
    pub smart_erase_target: Option<[u8; 4]>,
    pub smart_erase_tolerance: f32,
    pub custom_tip: Option<&'a CustomBrushTip>,
    /// Feature #12: Seamless Tile / Wrap-Around Painting Mode!
    pub wrap_tile: bool,
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

#[inline]
fn paper_grain(x: i32, y: i32, scale: i32) -> f32 {
    let gx = x.div_euclid(scale.max(1)) as u32;
    let gy = y.div_euclid(scale.max(1)) as u32;
    let h = hash_u32(gx.wrapping_mul(374761393) ^ gy.wrapping_mul(668265263));
    (h & 0xFFFF) as f32 / 65535.0
}

#[inline]
fn smooth_paper(x: i32, y: i32) -> f32 {
    let a = paper_grain(x, y, 1);
    let b = paper_grain(x, y, 2);
    let c = paper_grain(x, y, 4);
    a * 0.45 + b * 0.35 + c * 0.20
}

/// Generate all mirrored/radial symmetry segment pairs for a stroke segment `[p0, p1]`.
pub fn symmetry_segments(
    p0: [f32; 2],
    p1: [f32; 2],
    canvas_w: f32,
    canvas_h: f32,
    mode: SymmetryMode,
    radial_axes: u32,
) -> Vec<([f32; 2], [f32; 2])> {
    match mode {
        SymmetryMode::Off => vec![(p0, p1)],
        SymmetryMode::Vertical => vec![
            (p0, p1),
            ([canvas_w - p0[0], p0[1]], [canvas_w - p1[0], p1[1]]),
        ],
        SymmetryMode::Horizontal => vec![
            (p0, p1),
            ([p0[0], canvas_h - p0[1]], [p1[0], canvas_h - p1[1]]),
        ],
        SymmetryMode::Quad => vec![
            (p0, p1),
            ([canvas_w - p0[0], p0[1]], [canvas_w - p1[0], p1[1]]),
            ([p0[0], canvas_h - p0[1]], [p1[0], canvas_h - p1[1]]),
            (
                [canvas_w - p0[0], canvas_h - p0[1]],
                [canvas_w - p1[0], canvas_h - p1[1]],
            ),
        ],
        SymmetryMode::Radial => {
            let n = radial_axes.clamp(3, 12);
            let cx = canvas_w * 0.5;
            let cy = canvas_h * 0.5;
            let mut out = Vec::with_capacity(n as usize);
            for i in 0..n {
                let a = (i as f32) * 2.0 * PI / (n as f32);
                let (s, c) = a.sin_cos();
                let rot = |p: [f32; 2]| -> [f32; 2] {
                    let dx = p[0] - cx;
                    let dy = p[1] - cy;
                    [cx + dx * c - dy * s, cy + dx * s + dy * c]
                };
                out.push((rot(p0), rot(p1)));
            }
            out
        }
    }
}

/// Apply a full brush/pencil/pen/eraser stroke segment onto `layer` (automatically routing to `layer.mask` if `layer.editing_mask` is active!).
pub fn stroke_layer_segment(
    layer: &mut Layer,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    color: ColorRgba,
    ctx: StrokeContext<'_>,
) -> IntRect {
    let w = layer.surface.width as f32;
    let h = layer.surface.height as f32;
    let segs = symmetry_segments(p0, p1, w, h, ctx.symmetry, ctx.radial_axes);
    let mut dirty = IntRect::default();

    for (a, b) in segs {
        if layer.editing_mask {
            if let Some(mask) = &mut layer.mask {
                let r = stroke_mask_segment(
                    mask,
                    layer.surface.width,
                    layer.surface.height,
                    selection,
                    a,
                    b,
                    color,
                    ctx,
                );
                dirty = dirty.union(r);
            }
        } else {
            let r = stroke_surface_segment(&mut layer.surface, selection, a, b, color, ctx);
            dirty = dirty.union(r);
        }
    }
    dirty
}

fn stroke_mask_segment(
    mask: &mut [u8],
    width: u32,
    height: u32,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    color: ColorRgba,
    ctx: StrokeContext<'_>,
) -> IntRect {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = dx.hypot(dy);
    let r = (ctx.radius * (0.45 + 0.55 * ctx.pressure)).max(0.6);
    let spacing = (r * 0.25).clamp(0.8, 6.0);
    let steps = (dist / spacing).ceil().max(1.0) as usize;
    let target_val = if ctx.preset.is_eraser() {
        0.0f32
    } else {
        color.luminance()
    };
    let mut dirty = IntRect::default();

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = p0[0] + dx * t;
        let cy = p0[1] + dy * t;
        let pad = r.ceil() as i32 + 2;
        let x0 = (cx.floor() as i32 - pad).clamp(0, width as i32);
        let y0 = (cy.floor() as i32 - pad).clamp(0, height as i32);
        let x1 = (cx.ceil() as i32 + pad).clamp(0, width as i32);
        let y1 = (cy.ceil() as i32 + pad).clamp(0, height as i32);
        let inner = r * ctx.hardness.clamp(0.0, 1.0);
        let feather = (r - inner).max(1.0);

        for y in y0..y1 {
            let ldy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let sa = selection.alpha_at(x as u32, y as u32);
                if sa == 0 {
                    continue;
                }
                let ldx = x as f32 + 0.5 - cx;
                let d = ldx.hypot(ldy);
                if d > r + 0.5 {
                    continue;
                }
                let cov = if d <= inner {
                    1.0
                } else {
                    let u = ((r + 0.5 - d) / (feather + 0.5)).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                };
                let strength = (cov * ctx.opacity * (sa as f32 / 255.0)).clamp(0.0, 1.0);
                let idx = y as usize * width as usize + x as usize;
                let cur = mask[idx] as f32;
                mask[idx] = (cur + (target_val - cur) * strength)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
        dirty = dirty.union(IntRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0)));
    }
    dirty
}

/// Paint directly onto a `Selection` mask when Quick Mask Mode is active (LMB/White = select, Eraser/Black = deselect)!
pub fn stroke_quick_mask_segment(
    selection: &mut Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    select_value: u8,
    ctx: StrokeContext<'_>,
) -> IntRect {
    let w = selection.width;
    let h = selection.height;
    let mask = selection
        .mask
        .get_or_insert_with(|| vec![0u8; (w as usize) * (h as usize)]);
    let dummy_sel = Selection::new(w, h);
    let col = ColorRgba::from_rgb(select_value, select_value, select_value);
    let segs = symmetry_segments(p0, p1, w as f32, h as f32, ctx.symmetry, ctx.radial_axes);
    let mut dirty = IntRect::default();
    for (a, b) in segs {
        let r = stroke_mask_segment(mask, w, h, &dummy_sel, a, b, col, ctx);
        dirty = dirty.union(r);
    }
    dirty
}

pub fn stroke_surface_segment(
    surface: &mut Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    color: ColorRgba,
    ctx: StrokeContext<'_>,
) -> IntRect {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = dx.hypot(dy);
    let dir_angle = if dist > 0.01 {
        dy.atan2(dx)
    } else {
        ctx.angle_deg.to_radians()
    };

    // Dynamic pressure radius/opacity modulation per brush character
    let p_scale = match ctx.preset {
        BrushPreset::MangaGPen => (0.20 + 0.95 * ctx.pressure).clamp(0.18, 1.15),
        BrushPreset::FountainPen => (0.45 + 0.65 * ctx.pressure).clamp(0.35, 1.1),
        BrushPreset::HbGraphite | BrushPreset::Sketch2B | BrushPreset::Charcoal6B => {
            (0.75 + 0.30 * ctx.pressure).clamp(0.7, 1.05)
        }
        BrushPreset::Mechanical05 | BrushPreset::Fineliner | BrushPreset::PixelDither => 1.0,
        _ => (0.65 + 0.40 * ctx.pressure).clamp(0.5, 1.05),
    };
    let eff_r = (ctx.radius * p_scale).max(0.5);

    let spacing_mult = match ctx.preset {
        BrushPreset::PaintSplatter => 0.85,
        BrushPreset::SprayStipple => 0.45,
        BrushPreset::WatercolorWash | BrushPreset::FeltMarker | BrushPreset::Highlighter => 0.28,
        BrushPreset::NeonGlow => 0.30,
        BrushPreset::CustomTip => 0.35,
        _ => 0.20,
    };
    let spacing = (eff_r * spacing_mult).clamp(0.65, 12.0);
    let steps = (dist / spacing).ceil().max(1.0) as usize;

    let sw = surface.width as f32;
    let sh = surface.height as f32;
    let margin = eff_r * 2.2 + 4.0;
    let mut dirty = IntRect::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let mut cx = p0[0] + dx * t;
        let mut cy = p0[1] + dy * t;
        let seed = ((cx * 13.0) as i32 as u32)
            .wrapping_mul(2654435761)
            ^ ((cy * 17.0) as i32 as u32).wrapping_mul(2246822519)
            ^ (i as u32);
        if ctx.wrap_tile && sw > 0.0 && sh > 0.0 {
            cx = cx.rem_euclid(sw);
            cy = cy.rem_euclid(sh);
            for oy in [-sh, 0.0, sh] {
                let wy = cy + oy;
                if wy + margin < 0.0 || wy - margin > sh {
                    continue;
                }
                for ox in [-sw, 0.0, sw] {
                    let wx = cx + ox;
                    if wx + margin < 0.0 || wx - margin > sw {
                        continue;
                    }
                    let r = stamp_procedural_dab(surface, selection, wx, wy, eff_r, dir_angle, seed, color, ctx);
                    dirty = dirty.union(r);
                }
            }
        } else {
            let r = stamp_procedural_dab(surface, selection, cx, cy, eff_r, dir_angle, seed, color, ctx);
            dirty = dirty.union(r);
        }
    }
    dirty
}

#[allow(clippy::too_many_arguments)]
fn stamp_procedural_dab(
    surface: &mut Surface,
    selection: &Selection,
    cx: f32,
    cy: f32,
    r: f32,
    dir_angle: f32,
    seed: u32,
    color: ColorRgba,
    ctx: StrokeContext<'_>,
) -> IntRect {
    let preset = ctx.preset;

    // Special scatter splatter stamps multiple micro-droplets around (cx, cy)!
    if preset == BrushPreset::PaintSplatter {
        let mut dirty = IntRect::default();
        let drops = 7u32;
        for d in 0..drops {
            let h1 = hash_u32(seed ^ d.wrapping_mul(9187));
            let h2 = hash_u32(seed ^ d.wrapping_mul(31337));
            let h3 = hash_u32(seed ^ d.wrapping_mul(7919));
            let ang = ((h1 & 0xFFFF) as f32 / 65535.0) * 2.0 * PI;
            let rad_off = (((h2 & 0xFFFF) as f32 / 65535.0).powf(0.75)) * r * 1.45;
            let dr = (((h3 & 0xFFFF) as f32 / 65535.0) * 0.42 + 0.12) * r;
            let dx = cx + ang.cos() * rad_off;
            let dy = cy + ang.sin() * rad_off;
            let sub_ctx = StrokeContext {
                preset: BrushPreset::HardRound,
                hardness: 0.9,
                ..ctx
            };
            dirty = dirty.union(stamp_procedural_dab(
                surface,
                selection,
                dx,
                dy,
                dr.max(0.8),
                dir_angle,
                seed ^ d,
                color,
                sub_ctx,
            ));
        }
        return dirty;
    }

    let bound_r = match preset {
        BrushPreset::NeonGlow => r * 2.1,
        BrushPreset::SprayStipple => r * 1.25,
        _ => r,
    };
    let pad = bound_r.ceil() as i32 + 2;
    let x0 = (cx.floor() as i32 - pad).clamp(0, surface.width as i32);
    let y0 = (cy.floor() as i32 - pad).clamp(0, surface.height as i32);
    let x1 = (cx.ceil() as i32 + pad).clamp(0, surface.width as i32);
    let y1 = (cy.ceil() as i32 + pad).clamp(0, surface.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return IntRect::default();
    }

    let nib_rad = match preset {
        BrushPreset::FlatOilBristle | BrushPreset::DryBrush => dir_angle,
        BrushPreset::CalligraphyNib | BrushPreset::FeltMarker | BrushPreset::Highlighter => {
            ctx.angle_deg.to_radians()
        }
        BrushPreset::FountainPen => (ctx.angle_deg * 0.6).to_radians(),
        _ => 0.0,
    };
    let (sin_a, cos_a) = nib_rad.sin_cos();

    let base_op = ctx.opacity.clamp(0.02, 1.0);
    let press_op = (0.45 + 0.55 * ctx.pressure).clamp(0.25, 1.0);
    let is_erase = preset.is_eraser();

    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            let sel_a = selection.alpha_at(x as u32, y as u32);
            if sel_a == 0 {
                continue;
            }
            let dx = x as f32 + 0.5 - cx;
            let dist = dx.hypot(dy);
            if dist > bound_r + 0.8 {
                continue;
            }

            // Rotated local coords for nib / bristle brushes
            let lx = dx * cos_a + dy * sin_a;
            let ly = -dx * sin_a + dy * cos_a;

            let (cov, draw_col) = match preset {
                BrushPreset::HbGraphite => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / (r * 0.45).max(1.0)).clamp(0.0, 1.0);
                    let grain = smooth_paper(x, y);
                    let tooth = if grain > 0.34 { (grain - 0.34) / 0.66 } else { 0.0 };
                    (edge * tooth * 0.62 * press_op, color)
                }
                BrushPreset::Sketch2B => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / (r * 0.55).max(1.0)).clamp(0.0, 1.0);
                    let grain = smooth_paper(x, y);
                    let tooth = (grain * 1.15 - 0.15).clamp(0.0, 1.0);
                    (edge * edge * tooth * 0.82 * press_op, color)
                }
                BrushPreset::Charcoal6B => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let n = paper_grain(x, y, 2) * 0.6 + paper_grain(x, y, 1) * 0.4;
                    let ragged_r = r * (0.72 + 0.35 * n);
                    let edge = ((ragged_r + 0.5 - dist) / (r * 0.35).max(1.0)).clamp(0.0, 1.0);
                    let grain = (n * 1.3 - 0.28).clamp(0.0, 1.0);
                    (edge * grain * 0.92 * press_op, color)
                }
                BrushPreset::Mechanical05 => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / 0.9).clamp(0.0, 1.0);
                    let subtle = 0.78 + 0.22 * paper_grain(x, y, 1);
                    (edge * subtle * 0.88, color)
                }
                BrushPreset::ColoredWax => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / (r * 0.35).max(1.0)).clamp(0.0, 1.0);
                    let wax = paper_grain(x, y, 2) * 0.7 + paper_grain(x, y, 3) * 0.3;
                    let c = if wax > 0.25 { (wax - 0.25) / 0.75 } else { 0.05 };
                    (edge * c * 0.72 * press_op, color)
                }
                BrushPreset::Fineliner | BrushPreset::MangaGPen => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let aa = if ctx.antialiasing { 0.85 } else { 0.01 };
                    let edge = ((r + 0.5 - dist) / aa).clamp(0.0, 1.0);
                    (edge, color)
                }
                BrushPreset::FountainPen => {
                    // Subtle italic 1 : 0.65 elliptical nib
                    let ex = lx / r.max(0.5);
                    let ey = ly / (r * 0.62).max(0.5);
                    let ed = ex.hypot(ey);
                    let edge = ((1.0 + 0.8 / r.max(1.0) - ed) * r.max(1.0)).clamp(0.0, 1.0);
                    (edge * 0.95, color)
                }
                BrushPreset::CalligraphyNib => {
                    // Classic sharp 1 : 0.22 chisel nib
                    let ex = lx / r.max(0.5);
                    let ey = ly / (r * 0.22).max(0.8);
                    let ed = ex.hypot(ey);
                    let edge = ((1.0 + 0.9 / r.max(1.0) - ed) * r.max(1.0)).clamp(0.0, 1.0);
                    (edge, color)
                }
                BrushPreset::FeltMarker => {
                    // Rounded flat rectangle chisel with semi-transparent Copic layering
                    let hx = r * 0.95;
                    let hy = (r * 0.38).max(1.2);
                    let qx = lx.abs() - hx;
                    let qy = ly.abs() - hy;
                    let sd = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0);
                    let edge = ((0.6 - sd) / 1.1).clamp(0.0, 1.0);
                    (edge * 0.28, color)
                }
                BrushPreset::Highlighter => {
                    let hx = r * 1.0;
                    let hy = (r * 0.26).max(1.5);
                    let qx = lx.abs() - hx;
                    let qy = ly.abs() - hy;
                    let sd = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0);
                    let edge = ((0.5 - sd) / 1.0).clamp(0.0, 1.0);
                    (edge * 0.16, color)
                }
                BrushPreset::SoftAirbrush => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let inner = r * ctx.hardness.min(0.65);
                    let feather = (r - inner).max(1.0);
                    let t = ((r + 0.5 - dist) / (feather + 0.5)).clamp(0.0, 1.0);
                    let smooth = t * t * (3.0 - 2.0 * t);
                    (smooth * 0.55 * press_op, color)
                }
                BrushPreset::HardRound => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let inner = r * ctx.hardness.clamp(0.0, 1.0);
                    let feather = (r - inner).max(if ctx.antialiasing { 1.0 } else { 0.01 });
                    let cov = if dist <= inner {
                        1.0
                    } else {
                        let t = ((r + 0.5 - dist) / (feather + 0.5)).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    (cov, color)
                }
                BrushPreset::FlatOilBristle => {
                    // Multi-bristle rectangular brush oriented along stroke!
                    let hx = (r * 0.35).max(1.5);
                    let hy = r;
                    if lx.abs() > hx + 1.0 || ly.abs() > hy + 1.0 {
                        continue;
                    }
                    let ex = ((hx + 0.5 - lx.abs()) / 1.2).clamp(0.0, 1.0);
                    let ey = ((hy + 0.5 - ly.abs()) / 1.5).clamp(0.0, 1.0);
                    let bristle = ((ly * 1.45).sin() * 0.5 + 0.5) * 0.55 + 0.45 * paper_grain(x, y, 1);
                    (ex * ey * bristle * 0.78, color)
                }
                BrushPreset::WatercolorWash => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let norm = dist / r.max(1.0);
                    // Wet pigment ring concentrates slightly near edge!
                    let edge_ring = if norm > 0.72 { 1.35 } else { 0.85 };
                    let falloff = ((1.0 - norm) * 3.0).clamp(0.0, 1.0);
                    let paper = 0.72 + 0.28 * smooth_paper(x, y);
                    (falloff * edge_ring * paper * 0.16, color)
                }
                BrushPreset::GouacheMatte => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / (r * 0.22).max(1.0)).clamp(0.0, 1.0);
                    let tex = 0.78 + 0.22 * smooth_paper(x, y);
                    (edge * tex * 0.88, color)
                }
                BrushPreset::DryBrush => {
                    let hx = (r * 0.42).max(1.5);
                    let hy = r;
                    if lx.abs() > hx + 1.0 || ly.abs() > hy + 1.0 {
                        continue;
                    }
                    let b_idx = ((ly + hy) * 0.85).floor() as i32;
                    let streak = paper_grain(b_idx, 7, 1);
                    if streak < 0.38 {
                        continue;
                    }
                    let grain = paper_grain(x, y, 1);
                    let c = ((streak - 0.38) / 0.62) * (0.45 + 0.55 * grain);
                    let ex = ((hx + 0.5 - lx.abs()) / 1.5).clamp(0.0, 1.0);
                    (ex * c * 0.75, color)
                }
                BrushPreset::SprayStipple => {
                    if dist > bound_r {
                        continue;
                    }
                    let prob = (1.0 - dist / bound_r).powf(1.5) * 0.38;
                    let rnd = (hash_u32(
                        (x as u32).wrapping_mul(73856093)
                            ^ (y as u32).wrapping_mul(19349663)
                            ^ seed,
                    ) & 0xFFFF) as f32
                        / 65535.0;
                    if rnd > prob {
                        continue;
                    }
                    (0.75 * press_op, color)
                }
                BrushPreset::PastelChalk => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / (r * 0.35).max(1.0)).clamp(0.0, 1.0);
                    let chalk = paper_grain(x, y, 1) * 0.5 + paper_grain(x, y, 3) * 0.5;
                    let c = if chalk > 0.3 { (chalk - 0.3) / 0.7 } else { 0.0 };
                    (edge * c * 0.84 * press_op, color)
                }
                BrushPreset::NeonGlow => {
                    let core_r = r * 0.45;
                    if dist <= core_r {
                        // White-hot bright inner core
                        let bright = ColorRgba::new(
                            color.r.saturating_add((((255 - color.r as u16) * 3) / 4) as u8),
                            color.g.saturating_add((((255 - color.g as u16) * 3) / 4) as u8),
                            color.b.saturating_add((((255 - color.b as u16) * 3) / 4) as u8),
                            color.a,
                        );
                        (1.0, bright)
                    } else {
                        let t = ((bound_r - dist) / (bound_r - core_r).max(1.0)).clamp(0.0, 1.0);
                        (t * t * t * 0.42, color)
                    }
                }
                BrushPreset::PixelDither => {
                    if dist > r {
                        continue;
                    }
                    // 2x2 Bayer ordered dither when opacity < 0.9, crisp square/circle pixels otherwise
                    let bayer = match ((x & 1), (y & 1)) {
                        (0, 0) => 0.15,
                        (1, 1) => 0.40,
                        (1, 0) => 0.65,
                        _ => 0.90,
                    };
                    let d_norm = 1.0 - (dist / r.max(1.0));
                    if d_norm < bayer * 0.55 {
                        continue;
                    }
                    (1.0, color)
                }
                BrushPreset::CustomTip => {
                    if let Some(tip) = ctx.custom_tip {
                        let u = (lx / (r * 2.0)) + 0.5;
                        let v = (ly / (r * 2.0)) + 0.5;
                        (tip.sample(u, v), color)
                    } else {
                        let edge = ((r + 0.5 - dist) / 1.0).clamp(0.0, 1.0);
                        (edge, color)
                    }
                }
                BrushPreset::HardVinylEraser => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = if !ctx.antialiasing {
                        if dist <= r { 1.0 } else { 0.0 }
                    } else {
                        let inner_r = r * ctx.hardness.clamp(0.0, 1.0);
                        let feather = (r - inner_r).max(0.9);
                        if dist <= inner_r {
                            1.0
                        } else {
                            let u = ((r + 0.5 - dist) / (feather + 0.5)).clamp(0.0, 1.0);
                            u * u * (3.0 - 2.0 * u)
                        }
                    };
                    (edge, color)
                }
                BrushPreset::SoftKneadedEraser => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let inner_r = r * (ctx.hardness.clamp(0.0, 1.0) * 0.5);
                    let t = ((r + 0.5 - dist) / (r + 0.5 - inner_r).max(0.5)).clamp(0.0, 1.0);
                    (t * t * 0.45 * press_op, color)
                }
                BrushPreset::SketchGrainEraser => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / (r * 0.4).max(1.0)).clamp(0.0, 1.0);
                    let g = smooth_paper(x, y);
                    (edge * g * 0.65, color)
                }
                BrushPreset::BackgroundSmartEraser => {
                    if dist > r + 0.5 {
                        continue;
                    }
                    let edge = ((r + 0.5 - dist) / 1.2).clamp(0.0, 1.0);
                    if let Some(target) = ctx.smart_erase_target {
                        let cur = surface.get_pixel(x as u32, y as u32);
                        let cd = ColorRgba::paintnet_distance(cur, target);
                        if cd > ctx.smart_erase_tolerance {
                            continue;
                        }
                        let match_w = (1.0 - cd / (ctx.smart_erase_tolerance + 1.0)).clamp(0.15, 1.0);
                        (edge * match_w, color)
                    } else {
                        (edge, color)
                    }
                }
                BrushPreset::PaintSplatter => (0.0, color),
            };

            let final_cov = (cov * base_op * (sel_a as f32 / 255.0)).clamp(0.0, 1.0);
            if final_cov <= 0.002 {
                continue;
            }

            let idx = surface.idx(x as u32, y as u32);
            if is_erase {
                let cur_a = surface.data[idx + 3] as f32;
                let next_a = (cur_a * (1.0 - final_cov)).round().clamp(0.0, 255.0) as u8;
                surface.data[idx + 3] = next_a;
                if next_a == 0 {
                    surface.data[idx] = 0;
                    surface.data[idx + 1] = 0;
                    surface.data[idx + 2] = 0;
                }
            } else {
                let eff_a = (final_cov * draw_col.a as f32).round().clamp(0.0, 255.0) as u8;
                if eff_a == 0 {
                    continue;
                }
                let src_px = [draw_col.r, draw_col.g, draw_col.b, eff_a];
                if ctx.alpha_blending {
                    let dst_px = [
                        surface.data[idx],
                        surface.data[idx + 1],
                        surface.data[idx + 2],
                        surface.data[idx + 3],
                    ];
                    let out = ColorRgba::over(src_px, dst_px);
                    surface.data[idx..idx + 4].copy_from_slice(&out);
                } else {
                    surface.data[idx..idx + 4].copy_from_slice(&src_px);
                }
            }
        }
    }

    IntRect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Generate a crisp miniature live stroke preview (96x24 RGBA) for any BrushPreset to show in the Brush Library UI!
pub fn render_brush_preview(preset: BrushPreset, dark_mode: bool, custom_tip: Option<&CustomBrushTip>) -> Surface {
    let w = 96u32;
    let h = 24u32;
    let mut surf = if preset.is_eraser() {
        // Show dark/light checkered stripe being erased cleanly in the middle!
        let mut s = Surface::filled(
            w,
            h,
            if dark_mode {
                ColorRgba::from_rgb(72, 160, 118)
            } else {
                ColorRgba::from_rgb(45, 130, 88)
            },
        );
        for y in 0..h {
            for x in 0..w {
                if ((x / 6) + (y / 6)) % 2 == 1 {
                    s.set_pixel(
                        x,
                        y,
                        if dark_mode {
                            [52, 128, 92, 255]
                        } else {
                            [32, 108, 70, 255]
                        },
                    );
                }
            }
        }
        s
    } else {
        Surface::new(w, h)
    };

    let sel = Selection::new(w, h);
    let col = if preset == BrushPreset::NeonGlow {
        ColorRgba::TPX_EMERALD
    } else if dark_mode {
        ColorRgba::from_rgb(235, 244, 240)
    } else {
        ColorRgba::from_rgb(28, 34, 40)
    };

    let base_r = (preset.default_width() * 0.32).clamp(1.6, 6.5);
    let mut prev = [8.0f32, 12.0f32];
    for step in 1..=20 {
        let t = step as f32 / 20.0;
        let x = 8.0 + t * 80.0;
        let y = 12.0 + (t * 2.0 * PI).sin() * 6.0;
        let pressure = (t * PI).sin().clamp(0.25, 1.0);
        let ctx = StrokeContext {
            preset,
            radius: base_r,
            hardness: 0.75,
            opacity: 1.0,
            antialiasing: true,
            alpha_blending: true,
            angle_deg: 40.0,
            pressure,
            symmetry: SymmetryMode::Off,
            radial_axes: 6,
            smart_erase_target: if preset == BrushPreset::BackgroundSmartEraser {
                Some(surf.get_pixel(8, 12))
            } else {
                None
            },
            smart_erase_tolerance: 30.0,
            custom_tip,
            wrap_tile: false,
        };
        stroke_surface_segment(&mut surf, &sel, prev, [x, y], col, ctx);
        prev = [x, y];
    }
    surf
}
