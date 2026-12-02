pub mod brushes;
pub mod fill;
pub mod gradient;
pub mod pen;
pub mod raster;
pub mod retouch;
pub mod shapes;
pub mod text;
pub mod transform;
pub mod vector_logo;
pub mod warp;

use serde::{Deserialize, Serialize};

use crate::engine::{ColorRgba, IntRect, Surface};

pub use brushes::{BrushCategory, BrushPreset, CustomBrushTip, SymmetryMode};
pub use pen::{PenNode, VectorPath};
pub use retouch::LiquifyMode;
pub use transform::PerspectiveTransform;
pub use vector_logo::{BooleanOp, LogoNode, LogoShapeKind, VectorEditMode, VectorLayerData};
pub use warp::MeshWarp;

/// Feature #5: Color Harmony rules for the HSV Color Wheel!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorHarmony {
    None,
    Complementary,
    Analogous,
    Triadic,
    SplitComplementary,
    Tetradic,
}

impl ColorHarmony {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Complementary,
        Self::Analogous,
        Self::Triadic,
        Self::SplitComplementary,
        Self::Tetradic,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "Off",
            Self::Complementary => "Complementary",
            Self::Analogous => "Analogous",
            Self::Triadic => "Triadic",
            Self::SplitComplementary => "Split-Comp",
            Self::Tetradic => "Tetradic",
        }
    }

    pub const fn hue_offsets_deg(self) -> &'static [f32] {
        match self {
            Self::None => &[],
            Self::Complementary => &[180.0],
            Self::Analogous => &[-30.0, 30.0],
            Self::Triadic => &[120.0, 240.0],
            Self::SplitComplementary => &[150.0, 210.0],
            Self::Tetradic => &[90.0, 180.0, 270.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolId {
    RectSelect,
    MoveSelectedPixels,
    LassoSelect,
    MoveSelection,
    EllipseSelect,
    Zoom,
    MagicWand,
    Pan,
    PaintBucket,
    Gradient,
    Paintbrush,
    Eraser,
    Pencil,
    ColorPicker,
    CloneStamp,
    Recolor,
    Text,
    LineCurve,
    Shapes,
    // --- Pro Retouching, Vector & Warp Tools ---
    HealingBrush,
    ContentAwareRemove,
    Smudge,
    Liquify,
    DodgeBurn,
    BlurSharpen,
    PerspectiveWarp,
    VectorPen,
    MeshWarp,
    VectorLogo,
}

impl ToolId {
    pub const ALL: [ToolId; 29] = [
        ToolId::RectSelect,
        ToolId::MoveSelectedPixels,
        ToolId::LassoSelect,
        ToolId::MoveSelection,
        ToolId::EllipseSelect,
        ToolId::Zoom,
        ToolId::MagicWand,
        ToolId::Pan,
        ToolId::PaintBucket,
        ToolId::Gradient,
        ToolId::Paintbrush,
        ToolId::Eraser,
        ToolId::Pencil,
        ToolId::ColorPicker,
        ToolId::CloneStamp,
        ToolId::Recolor,
        ToolId::Text,
        ToolId::LineCurve,
        ToolId::Shapes,
        ToolId::HealingBrush,
        ToolId::ContentAwareRemove,
        ToolId::Smudge,
        ToolId::Liquify,
        ToolId::DodgeBurn,
        ToolId::BlurSharpen,
        ToolId::PerspectiveWarp,
        ToolId::VectorPen,
        ToolId::MeshWarp,
        ToolId::VectorLogo,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::RectSelect => "Rectangle Select",
            Self::MoveSelectedPixels => "Move Selected Pixels",
            Self::LassoSelect => "Lasso Select",
            Self::MoveSelection => "Move Selection",
            Self::EllipseSelect => "Ellipse Select",
            Self::Zoom => "Zoom",
            Self::MagicWand => "Magic Wand",
            Self::Pan => "Pan",
            Self::PaintBucket => "Paint Bucket",
            Self::Gradient => "Gradient",
            Self::Paintbrush => "Brush / Sketch Engine",
            Self::Eraser => "Eraser",
            Self::Pencil => "Pixel Pencil (1px)",
            Self::ColorPicker => "Color Picker",
            Self::CloneStamp => "Clone Stamp",
            Self::Recolor => "Recolor",
            Self::Text => "Text (Editable Layer)",
            Self::LineCurve => "Line / Curve",
            Self::Shapes => "Shapes (Editable Layer)",
            Self::HealingBrush => "Healing Brush",
            Self::ContentAwareRemove => "Content-Aware Remove",
            Self::Smudge => "Smudge",
            Self::Liquify => "Liquify Warp",
            Self::DodgeBurn => "Dodge / Burn",
            Self::BlurSharpen => "Blur / Sharpen Brush",
            Self::PerspectiveWarp => "Perspective Transform",
            Self::VectorPen => "Vector Pen (Bézier Path)",
            Self::MeshWarp => "Mesh Warp (3x3 / 4x4)",
            Self::VectorLogo => "SVG Logo Studio (Booleans & Spline Bend)",
        }
    }

    pub const fn shortcut(self) -> &'static str {
        match self {
            Self::RectSelect => "S",
            Self::MoveSelectedPixels => "M",
            Self::LassoSelect => "S",
            Self::MoveSelection => "M",
            Self::EllipseSelect => "S",
            Self::Zoom => "Z",
            Self::MagicWand => "S",
            Self::Pan => "H",
            Self::PaintBucket => "F",
            Self::Gradient => "G",
            Self::Paintbrush => "B",
            Self::Eraser => "E",
            Self::Pencil => "P",
            Self::ColorPicker => "K",
            Self::CloneStamp => "L",
            Self::Recolor => "R",
            Self::Text => "T",
            Self::LineCurve => "O",
            Self::Shapes => "O",
            Self::HealingBrush => "J",
            Self::ContentAwareRemove => "J",
            Self::Smudge => "U",
            Self::Liquify => "Q",
            Self::DodgeBurn => "W",
            Self::BlurSharpen => "N",
            Self::PerspectiveWarp => "V",
            Self::VectorPen => "A",
            Self::MeshWarp => "D",
            Self::VectorLogo => "Y",
        }
    }

    pub const fn status_hint(self) -> &'static str {
        match self {
            Self::RectSelect => "Drag to select (Shift=Square, Ctrl=Add, Alt=Subtract). Supports Fixed Ratio/Size!",
            Self::MoveSelectedPixels => "Drag inside to move, 8 side/corner nubs to scale (Shift=Keep Aspect), RMB or outside to rotate (Shift=15°), Arrows nudge 1px (Ctrl=10px). Enter commits!",
            Self::LassoSelect => "Drag freehand selection (Ctrl=Add, Alt=Subtract).",
            Self::MoveSelection => "Drag inside to move, 8 side/corner nubs to scale (Shift=Aspect), RMB/outside to rotate (Shift=15°), Arrows nudge! Enter commits.",
            Self::EllipseSelect => "Drag to select ellipse (Shift=Circle, Ctrl=Add, Alt=Subtract).",
            Self::Zoom => "LMB zooms in at cursor, RMB zooms out, Drag draws marquee zoom box!",
            Self::MagicWand => "Click to select similar color (Shift=Global, Ctrl=Add, Alt=Subtract).",
            Self::Pan => "Drag to pan around the image (or hold Space anytime).",
            Self::PaintBucket => "LMB=Primary, RMB=Secondary, Shift+Click=toggle Contiguous/Global! Supports patterns & gap-close.",
            Self::Gradient => "Drag gradient (LMB=Pri->Sec, RMB=Swap, Shift=15° snap, Drag line=Move both). Enter commits!",
            Self::Paintbrush => "26+ pens & brushes! LMB=Primary, RMB=Secondary, Shift+Click=Line, Alt+Click=Pick Color, [ / ]=Size.",
            Self::Eraser => "Vinyl/Kneaded/Sketch/Smart Eraser with Hardness & AA! [ / ] changes size.",
            Self::Pencil => "Crisp 1px pixel-art pencil. LMB=Primary, RMB=Secondary, Shift+Click=Pixel Line, Alt+Click=Pick Color.",
            Self::ColorPicker => "LMB=Primary, RMB=Secondary (1×1 / 3×3 / 5×5 Avg, Layer or Image).",
            Self::CloneStamp => "Ctrl+Click (or Alt+Click) sets source anchor, then paint with live dual-ring cursor!",
            Self::Recolor => "Sampling Once (Paint.NET default) or Secondary Color -> replaces with Primary keeping shading!",
            Self::Text => "Click to place editable Text! Arrow keys/Ctrl+V work, drag bottom-right nub to move, Enter commits.",
            Self::LineCurve => "Drag line (LMB=Pri, RMB=Sec, Shift=15°), drag 4 nubs (LMB=Spline, RMB=Bezier), Ctrl+Drag moves whole curve! Enter commits.",
            Self::Shapes => "Drag shape (LMB=Pri, RMB=Swap, Shift=1:1, Ctrl=Center). 8 side/corner nubs + RMB rotate! Enter commits.",
            Self::HealingBrush => "Ctrl+Click to set clean texture source, then paint to heal seams & blemishes!",
            Self::ContentAwareRemove => "Paint over any unwanted object or watermark; release to seamlessly inpaint!",
            Self::Smudge => "Drag across canvas to smear and blend paint organically.",
            Self::Liquify => "Drag to push, bloat, pinch, or twirl pixels in real time!",
            Self::DodgeBurn => "Left-drag to Dodge (lighten), Right-drag to Burn (darken).",
            Self::BlurSharpen => "Left-drag to locally Blur, Right-drag to locally Sharpen.",
            Self::PerspectiveWarp => "Drag any of the 4 corners independently for true perspective warp! Enter to commit.",
            Self::VectorPen => "Click to add corner nodes, Click+Drag to pull Bezier curve handles! Click node 1 to close, Enter to stroke.",
            Self::MeshWarp => "Drag any lattice control point to smoothly bend and warp the layer! Enter to commit, Esc to cancel.",
            Self::VectorLogo => "SVG Logo Studio: Drag to create/move shapes, bend arrows/shapes with Spline Bend, combine with Union/Subtract/Intersect/XOR!",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloodMode {
    Contiguous,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientKind {
    Linear,
    LinearReflected,
    Diamond,
    Radial,
    Conical,
}

impl GradientKind {
    pub const ALL: [Self; 5] = [
        Self::Linear,
        Self::LinearReflected,
        Self::Diamond,
        Self::Radial,
        Self::Conical,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::LinearReflected => "Linear (Reflected)",
            Self::Diamond => "Diamond",
            Self::Radial => "Radial",
            Self::Conical => "Conical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientMode {
    Color,
    Transparency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeKind {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Triangle,
    RightTriangle,
    Diamond,
    Pentagon,
    Hexagon,
    Star5,
    Arrow,
    Heart,
    Cross,
    Trapezoid,
    Callout,
    Lightning,
}

impl ShapeKind {
    pub const ALL: [Self; 15] = [
        Self::Rectangle,
        Self::RoundedRectangle,
        Self::Ellipse,
        Self::Triangle,
        Self::RightTriangle,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
        Self::Star5,
        Self::Arrow,
        Self::Heart,
        Self::Cross,
        Self::Trapezoid,
        Self::Callout,
        Self::Lightning,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::RoundedRectangle => "Rounded Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Triangle => "Triangle",
            Self::RightTriangle => "Right Triangle",
            Self::Diamond => "Diamond",
            Self::Pentagon => "Pentagon",
            Self::Hexagon => "Hexagon",
            Self::Star5 => "5-Point Star",
            Self::Arrow => "Arrow",
            Self::Heart => "Heart",
            Self::Cross => "Plus / Cross",
            Self::Trapezoid => "Trapezoid",
            Self::Callout => "Speech Callout",
            Self::Lightning => "Lightning Bolt",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShapeDrawMode {
    Outline,
    Filled,
    FilledWithOutline,
}

impl ShapeDrawMode {
    pub const ALL: [Self; 3] = [Self::Outline, Self::Filled, Self::FilledWithOutline];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Outline => "Outline",
            Self::Filled => "Filled",
            Self::FilledWithOutline => "Fill + Outline",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashStyle {
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

impl DashStyle {
    pub const ALL: [Self; 4] = [Self::Solid, Self::Dashed, Self::Dotted, Self::DashDot];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Dashed => "Dashed",
            Self::Dotted => "Dotted",
            Self::DashDot => "Dash-Dot",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerSampleMode {
    Image,
    Layer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerAfterClick {
    DoNotSwitch,
    PreviousTool,
    SwitchToPencil,
}

impl PickerAfterClick {
    pub const ALL: [Self; 3] = [Self::DoNotSwitch, Self::PreviousTool, Self::SwitchToPencil];
    pub const fn name(self) -> &'static str {
        match self {
            Self::DoNotSwitch => "Stay on Picker",
            Self::PreviousTool => "Previous Tool",
            Self::SwitchToPencil => "Switch to Pencil",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransformSampling {
    Bilinear,
    Nearest,
}

impl TransformSampling {
    pub const ALL: [Self; 2] = [Self::Bilinear, Self::Nearest];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bilinear => "Bilinear (Smooth)",
            Self::Nearest => "Nearest (Pixelated)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionConstraint {
    Normal,
    FixedRatio,
    FixedSize,
}

impl SelectionConstraint {
    pub const ALL: [Self; 3] = [Self::Normal, Self::FixedRatio, Self::FixedSize];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::FixedRatio => "Fixed Ratio",
            Self::FixedSize => "Fixed Size",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecolorSamplingMode {
    SamplingOnce,
    SamplingSecondary,
}

impl RecolorSamplingMode {
    pub const ALL: [Self; 2] = [Self::SamplingOnce, Self::SamplingSecondary];
    pub const fn name(self) -> &'static str {
        match self {
            Self::SamplingOnce => "Sampling Once",
            Self::SamplingSecondary => "Secondary Color",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillPattern {
    Solid,
    Horizontal,
    Vertical,
    Diagonal,
    Crosshatch,
    Checkerboard,
    PolkaDots,
}

impl FillPattern {
    pub const ALL: [Self; 7] = [
        Self::Solid,
        Self::Horizontal,
        Self::Vertical,
        Self::Diagonal,
        Self::Crosshatch,
        Self::Checkerboard,
        Self::PolkaDots,
    ];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Horizontal => "Horizontal Stripes",
            Self::Vertical => "Vertical Stripes",
            Self::Diagonal => "Diagonal Hatch",
            Self::Crosshatch => "Crosshatch",
            Self::Checkerboard => "Checkerboard",
            Self::PolkaDots => "Polka Dots",
        }
    }

    #[inline]
    pub fn pick_color(self, x: u32, y: u32, primary: ColorRgba, secondary: ColorRgba) -> ColorRgba {
        let use_pri = match self {
            Self::Solid => true,
            Self::Horizontal => (y % 6) < 3,
            Self::Vertical => (x % 6) < 3,
            Self::Diagonal => ((x + y) % 8) < 3,
            Self::Crosshatch => ((x + y) % 8) < 2 || ((x.wrapping_sub(y)) % 8) < 2,
            Self::Checkerboard => ((x / 6) + (y / 6)) % 2 == 0,
            Self::PolkaDots => {
                let dx = (x % 10) as i32 - 5;
                let dy = (y % 10) as i32 - 5;
                dx * dx + dy * dy <= 7
            }
        };
        if use_pri { primary } else { secondary }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GradientRepeat {
    NoRepeat,
    Mirror,
    Wrap,
}

impl GradientRepeat {
    pub const ALL: [Self; 3] = [Self::NoRepeat, Self::Mirror, Self::Wrap];
    pub const fn name(self) -> &'static str {
        match self {
            Self::NoRepeat => "No Repeat",
            Self::Mirror => "Repeat Reflected",
            Self::Wrap => "Repeat Wrapped",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ToolSettings {
    pub brush_width: f32,
    pub hardness: f32,
    pub brush_opacity: f32, // 0.05..1.0 flow/opacity multiplier for sketching!
    pub brush_preset: BrushPreset,
    pub eraser_preset: BrushPreset,
    pub stabilizer: f32, // 0.0..0.92 lazy-mouse smoothing
    pub velocity_pressure: bool,
    pub symmetry: SymmetryMode,
    pub symmetry_radial_axes: u32, // 3..12
    pub brush_angle_deg: f32,      // For Calligraphy nib & flat brushes
    pub retouch_strength: f32,     // 0.05..1.0 for Smudge/Liquify/DodgeBurn/Blur
    pub liquify_mode: LiquifyMode,
    pub create_smart_layers: bool, // Text & Shapes create editable vector layers by default!
    pub curve_spline_mode: bool,   // Paint.NET smooth 4-point Spline mode (default true!) vs Cubic Bezier
    pub color_harmony: ColorHarmony,
    pub mesh_warp_grid: usize,     // 3 (3x3) or 4 (4x4)
    pub logo_shape_kind: LogoShapeKind,
    pub logo_boolean_op: BooleanOp,
    pub vector_edit_mode: VectorEditMode,

    pub antialiasing: bool,
    pub alpha_blending: bool,
    pub transform_sampling: TransformSampling,
    pub tolerance: f32,
    pub flood_mode: FloodMode,
    pub wand_sample_all: bool,
    pub bucket_sample_all: bool,
    pub bucket_close_gap: u32,
    pub bucket_expand_px: u32,
    pub bucket_pattern: FillPattern,
    pub selection_mode: crate::engine::SelectionCombineMode,
    pub selection_constraint: SelectionConstraint,
    pub selection_fixed_w: f32,
    pub selection_fixed_h: f32,
    pub gradient_kind: GradientKind,
    pub gradient_mode: GradientMode,
    pub gradient_repeat: GradientRepeat,
    pub shape_kind: ShapeKind,
    pub shape_draw_mode: ShapeDrawMode,
    pub corner_radius: f32,
    pub dash_style: DashStyle,
    pub arrow_start: bool,
    pub arrow_end: bool,
    pub picker_sample_mode: PickerSampleMode,
    pub picker_sample_radius: u32, // 0 = 1x1, 1 = 3x3 avg, 2 = 5x5 avg
    pub picker_after_click: PickerAfterClick,
    pub picker_switch_back: bool,
    pub clone_aligned: bool,
    pub clone_sample_all: bool,
    pub recolor_mode: RecolorSamplingMode,
    pub font_family: String,
    pub font_size: f32,
    pub font_bold: bool,
    pub font_italic: bool,
    pub font_underline: bool,
    pub font_strikethrough: bool,
    pub text_align: TextAlign,
}

impl Default for ToolSettings {
    fn default() -> Self {
        Self {
            brush_width: 12.0,
            hardness: 0.75,
            brush_opacity: 1.0,
            brush_preset: BrushPreset::SoftAirbrush,
            eraser_preset: BrushPreset::HardVinylEraser,
            stabilizer: 0.25,
            velocity_pressure: true,
            symmetry: SymmetryMode::Off,
            symmetry_radial_axes: 6,
            brush_angle_deg: 40.0,
            retouch_strength: 0.55,
            liquify_mode: LiquifyMode::Push,
            create_smart_layers: true,
            curve_spline_mode: true,
            color_harmony: ColorHarmony::None,
            mesh_warp_grid: 4,
            logo_shape_kind: LogoShapeKind::Arrow,
            logo_boolean_op: BooleanOp::Normal,
            vector_edit_mode: VectorEditMode::Transform,
            antialiasing: true,
            alpha_blending: true,
            transform_sampling: TransformSampling::Bilinear,
            tolerance: 25.0,
            flood_mode: FloodMode::Contiguous,
            wand_sample_all: false,
            bucket_sample_all: false,
            bucket_close_gap: 0,
            bucket_expand_px: 0,
            bucket_pattern: FillPattern::Solid,
            selection_mode: crate::engine::SelectionCombineMode::Replace,
            selection_constraint: SelectionConstraint::Normal,
            selection_fixed_w: 16.0,
            selection_fixed_h: 9.0,
            gradient_kind: GradientKind::Linear,
            gradient_mode: GradientMode::Color,
            gradient_repeat: GradientRepeat::NoRepeat,
            shape_kind: ShapeKind::Rectangle,
            shape_draw_mode: ShapeDrawMode::FilledWithOutline,
            corner_radius: 16.0,
            dash_style: DashStyle::Solid,
            arrow_start: false,
            arrow_end: false,
            picker_sample_mode: PickerSampleMode::Image,
            picker_sample_radius: 0,
            picker_after_click: PickerAfterClick::DoNotSwitch,
            picker_switch_back: false,
            clone_aligned: true,
            clone_sample_all: false,
            recolor_mode: RecolorSamplingMode::SamplingOnce,
            font_family: "Segoe UI".to_string(),
            font_size: 42.0,
            font_bold: false,
            font_italic: false,
            font_underline: false,
            font_strikethrough: false,
            text_align: TextAlign::Left,
        }
    }
}

/// Shared exact Paint.NET 8-handle rotated box geometry helpers (used by `FloatingPixels`, `FloatingSelection`, and `InteractiveShape`!).
pub fn box_corners_world(center: [f32; 2], size: [f32; 2], angle: f32) -> [[f32; 2]; 4] {
    let hw = size[0] * 0.5;
    let hh = size[1] * 0.5;
    let c = angle.cos();
    let s = angle.sin();
    let local = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    let mut out = [[0.0f32; 2]; 4];
    for (i, (lx, ly)) in local.into_iter().enumerate() {
        out[i] = [center[0] + lx * c - ly * s, center[1] + lx * s + ly * c];
    }
    out
}

/// 4 side-edge midpoints: `0=Top, 1=Right, 2=Bottom, 3=Left`.
pub fn box_edges_world(center: [f32; 2], size: [f32; 2], angle: f32) -> [[f32; 2]; 4] {
    let hw = size[0] * 0.5;
    let hh = size[1] * 0.5;
    let c = angle.cos();
    let s = angle.sin();
    let local = [(0.0, -hh), (hw, 0.0), (0.0, hh), (-hw, 0.0)];
    let mut out = [[0.0f32; 2]; 4];
    for (i, (lx, ly)) in local.into_iter().enumerate() {
        out[i] = [center[0] + lx * c - ly * s, center[1] + lx * s + ly * c];
    }
    out
}

/// Exact Paint.NET opposite-edge anchored 1-axis scale when dragging a side handle (`0=Top, 1=Right, 2=Bottom, 3=Left`).
pub fn apply_box_edge_drag(center: &mut [f32; 2], size: &mut [f32; 2], angle: f32, edge_idx: usize, mouse: [f32; 2]) {
    let c = angle.cos();
    let s = angle.sin();
    let u = [c, s];
    let v = [-s, c];
    let hw = size[0] * 0.5;
    let hh = size[1] * 0.5;
    match edge_idx {
        0 => {
            // Top edge dragged -> Bottom edge stays anchored!
            let anchor = [center[0] + v[0] * hh, center[1] + v[1] * hh];
            let new_h = ((anchor[0] - mouse[0]) * v[0] + (anchor[1] - mouse[1]) * v[1]).max(2.0);
            size[1] = new_h;
            center[0] = anchor[0] - v[0] * (new_h * 0.5);
            center[1] = anchor[1] - v[1] * (new_h * 0.5);
        }
        1 => {
            // Right edge dragged -> Left edge stays anchored!
            let anchor = [center[0] - u[0] * hw, center[1] - u[1] * hw];
            let new_w = ((mouse[0] - anchor[0]) * u[0] + (mouse[1] - anchor[1]) * u[1]).max(2.0);
            size[0] = new_w;
            center[0] = anchor[0] + u[0] * (new_w * 0.5);
            center[1] = anchor[1] + u[1] * (new_w * 0.5);
        }
        2 => {
            // Bottom edge dragged -> Top edge stays anchored!
            let anchor = [center[0] - v[0] * hh, center[1] - v[1] * hh];
            let new_h = ((mouse[0] - anchor[0]) * v[0] + (mouse[1] - anchor[1]) * v[1]).max(2.0);
            size[1] = new_h;
            center[0] = anchor[0] + v[0] * (new_h * 0.5);
            center[1] = anchor[1] + v[1] * (new_h * 0.5);
        }
        _ => {
            // Left edge dragged -> Right edge stays anchored!
            let anchor = [center[0] + u[0] * hw, center[1] + u[1] * hw];
            let new_w = ((anchor[0] - mouse[0]) * u[0] + (anchor[1] - mouse[1]) * u[1]).max(2.0);
            size[0] = new_w;
            center[0] = anchor[0] - u[0] * (new_w * 0.5);
            center[1] = anchor[1] - u[1] * (new_w * 0.5);
        }
    }
}

/// Exact Paint.NET opposite-corner anchored scale (`0=TL, 1=TR, 2=BR, 3=BL`) with optional `Shift` aspect-ratio lock!
pub fn apply_box_corner_drag(
    center: &mut [f32; 2],
    size: &mut [f32; 2],
    angle: f32,
    corner_idx: usize,
    mouse: [f32; 2],
    lock_aspect: bool,
    orig_aspect: f32,
) {
    let (sx, sy) = match corner_idx {
        0 => (-1.0f32, -1.0f32),
        1 => (1.0, -1.0),
        2 => (1.0, 1.0),
        _ => (-1.0, 1.0),
    };
    let c = angle.cos();
    let s = angle.sin();
    let u = [c, s];
    let v = [-s, c];
    let hw = size[0] * 0.5;
    let hh = size[1] * 0.5;
    let anchor = [
        center[0] - u[0] * (sx * hw) - v[0] * (sy * hh),
        center[1] - u[1] * (sx * hw) - v[1] * (sy * hh),
    ];
    let dx = mouse[0] - anchor[0];
    let dy = mouse[1] - anchor[1];
    let mut new_w = ((dx * u[0] + dy * u[1]) * sx).max(2.0);
    let mut new_h = ((dx * v[0] + dy * v[1]) * sy).max(2.0);
    if lock_aspect && orig_aspect > 1e-4 {
        if new_w / orig_aspect >= new_h {
            new_h = (new_w / orig_aspect).max(2.0);
        } else {
            new_w = (new_h * orig_aspect).max(2.0);
        }
    }
    size[0] = new_w;
    size[1] = new_h;
    center[0] = anchor[0] + u[0] * (sx * new_w * 0.5) + v[0] * (sy * new_h * 0.5);
    center[1] = anchor[1] + u[1] * (sx * new_w * 0.5) + v[1] * (sy * new_h * 0.5);
}

/// Rotate box around a custom world pivot `P = center + pivot_offset` while keeping `P` anchored on canvas!
pub fn apply_box_rotate_around_pivot(
    center: &mut [f32; 2],
    pivot_offset: &mut [f32; 2],
    angle: &mut f32,
    new_angle: f32,
) {
    let delta = new_angle - *angle;
    if delta.abs() < 1e-6 {
        return;
    }
    let pivot = [center[0] + pivot_offset[0], center[1] + pivot_offset[1]];
    let rel_x = center[0] - pivot[0];
    let rel_y = center[1] - pivot[1];
    let c = delta.cos();
    let s = delta.sin();
    center[0] = pivot[0] + rel_x * c - rel_y * s;
    center[1] = pivot[1] + rel_x * s + rel_y * c;
    pivot_offset[0] = pivot[0] - center[0];
    pivot_offset[1] = pivot[1] - center[1];
    *angle = new_angle;
}

/// Snap an angle (radians) to the nearest 15° increment when `Shift` is held (Paint.NET exact!).
#[inline]
pub fn snap_angle_15deg(rad: f32) -> f32 {
    let step = 15.0f32.to_radians();
    (rad / step).round() * step
}

#[derive(Clone)]
pub struct FloatingPixels {
    pub pixels: Surface,
    pub orig_bounds: IntRect,
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub angle: f32,
    pub pivot_offset: [f32; 2],
    pub flip_h: bool,
    pub flip_v: bool,
    pub sampling: TransformSampling,
    /// Original lifted selection mask (if any) so live marching ants transform 1:1 with the pixels!
    pub orig_sel_mask: Option<Vec<u8>>,
    pub orig_mask_dims: (u32, u32),
    pub layer_backup: Surface,
    pub layer_index: usize,
    pub is_paste: bool,
    pub is_new_layer_paste: bool,
}

impl FloatingPixels {
    pub fn corners_world(&self) -> [[f32; 2]; 4] {
        box_corners_world(self.center, self.size, self.angle)
    }

    pub fn edges_world(&self) -> [[f32; 2]; 4] {
        box_edges_world(self.center, self.size, self.angle)
    }

    pub fn pivot_world(&self) -> [f32; 2] {
        [self.center[0] + self.pivot_offset[0], self.center[1] + self.pivot_offset[1]]
    }

    pub fn orig_aspect(&self) -> f32 {
        (self.pixels.width.max(1) as f32) / (self.pixels.height.max(1) as f32)
    }

    /// Keep document marching ants synchronized with the transformed floating pixels (exact Paint.NET behavior!).
    pub fn sync_selection(&self, sel: &mut crate::engine::Selection) {
        if let Some(ref mask) = self.orig_sel_mask {
            sel.set_transformed_from_mask(
                mask,
                self.orig_mask_dims.0,
                self.orig_mask_dims.1,
                self.orig_bounds,
                self.center,
                self.size,
                self.angle,
                self.flip_h,
                self.flip_v,
            );
        } else {
            sel.set_transformed_rect(self.center, self.size, self.angle);
        }
    }

    pub fn render_into(&self, dst: &mut Surface) {
        use rayon::prelude::*;
        let half_w = self.size[0] * 0.5;
        let half_h = self.size[1] * 0.5;
        if half_w < 0.5 || half_h < 0.5 {
            return;
        }
        let cos_a = self.angle.cos();
        let sin_a = self.angle.sin();

        let corners = self.corners_world();
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for [rx, ry] in corners {
            min_x = min_x.min(rx);
            min_y = min_y.min(ry);
            max_x = max_x.max(rx);
            max_y = max_y.max(ry);
        }

        let x0 = (min_x.floor() as i32).clamp(0, dst.width as i32) as usize;
        let y0 = (min_y.floor() as i32).clamp(0, dst.height as i32) as usize;
        let x1 = (max_x.ceil() as i32).clamp(0, dst.width as i32) as usize;
        let y1 = (max_y.ceil() as i32).clamp(0, dst.height as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let inv_scale_x = self.pixels.width as f32 / self.size[0];
        let inv_scale_y = self.pixels.height as f32 / self.size[1];
        let pw_f = self.pixels.width as f32;
        let ph_f = self.pixels.height as f32;
        let dw = dst.width as usize;
        let use_nearest = self.sampling == TransformSampling::Nearest;
        let flip_h = self.flip_h;
        let flip_v = self.flip_v;
        let cx = self.center[0];
        let cy = self.center[1];
        let src = &self.pixels;

        dst.data[y0 * dw * 4..y1 * dw * 4]
            .par_chunks_exact_mut(dw * 4)
            .enumerate()
            .for_each(|(dy_i, row)| {
                let y = y0 + dy_i;
                let dy = y as f32 + 0.5 - cy;
                for x in x0..x1 {
                    let dx = x as f32 + 0.5 - cx;
                    let mut lx = dx * cos_a + dy * sin_a;
                    let mut ly = -dx * sin_a + dy * cos_a;
                    if lx.abs() > half_w || ly.abs() > half_h {
                        continue;
                    }
                    if flip_h {
                        lx = -lx;
                    }
                    if flip_v {
                        ly = -ly;
                    }
                    let sx = (lx + half_w) * inv_scale_x - 0.5;
                    let sy = (ly + half_h) * inv_scale_y - 0.5;
                    if sx < -0.5 || sy < -0.5 || sx > pw_f - 0.5 || sy > ph_f - 0.5 {
                        continue;
                    }
                    let px = if use_nearest {
                        src.sample_nearest(sx, sy)
                    } else {
                        src.sample_bilinear(sx, sy)
                    };
                    if px[3] > 0 {
                        let di = x * 4;
                        let out = crate::engine::BlendMode::Normal.composite(
                            [row[di], row[di + 1], row[di + 2], row[di + 3]],
                            px,
                            255,
                        );
                        row[di..di + 4].copy_from_slice(&out);
                    }
                }
            });
    }
}

/// Non-destructive Paint.NET **Move Selection** floating transform (8 resize nubs + RMB rotate + movable pivot + arrow nudge!).
#[derive(Clone)]
pub struct FloatingSelection {
    pub orig_mask: Vec<u8>,
    pub orig_w: u32,
    pub orig_h: u32,
    pub orig_bounds: IntRect,
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub angle: f32,
    pub pivot_offset: [f32; 2],
    pub flip_h: bool,
    pub flip_v: bool,
    pub orig_selection_backup: crate::engine::Selection,
}

impl FloatingSelection {
    pub fn from_selection(sel: &crate::engine::Selection) -> Option<Self> {
        let bounds = sel.bounds?;
        let mask = sel.mask.clone()?;
        Some(Self {
            orig_mask: mask,
            orig_w: sel.width,
            orig_h: sel.height,
            orig_bounds: bounds,
            center: [bounds.x as f32 + bounds.w as f32 * 0.5, bounds.y as f32 + bounds.h as f32 * 0.5],
            size: [bounds.w.max(1) as f32, bounds.h.max(1) as f32],
            angle: 0.0,
            pivot_offset: [0.0, 0.0],
            flip_h: false,
            flip_v: false,
            orig_selection_backup: sel.clone(),
        })
    }

    pub fn corners_world(&self) -> [[f32; 2]; 4] {
        box_corners_world(self.center, self.size, self.angle)
    }

    pub fn edges_world(&self) -> [[f32; 2]; 4] {
        box_edges_world(self.center, self.size, self.angle)
    }

    pub fn pivot_world(&self) -> [f32; 2] {
        [self.center[0] + self.pivot_offset[0], self.center[1] + self.pivot_offset[1]]
    }

    pub fn orig_aspect(&self) -> f32 {
        (self.orig_bounds.w.max(1) as f32) / (self.orig_bounds.h.max(1) as f32)
    }

    pub fn apply_to(&self, sel: &mut crate::engine::Selection) {
        sel.set_transformed_from_mask(
            &self.orig_mask,
            self.orig_w,
            self.orig_h,
            self.orig_bounds,
            self.center,
            self.size,
            self.angle,
            self.flip_h,
            self.flip_v,
        );
    }
}

#[derive(Clone)]
pub struct InteractiveShape {
    pub rect: [f32; 4],
    pub angle: f32,
    pub pivot_offset: [f32; 2],
    pub kind: ShapeKind,
    pub draw_mode: ShapeDrawMode,
    pub stroke_color: ColorRgba,
    pub fill_color: ColorRgba,
    pub stroke_width: f32,
    pub corner_radius: f32,
    pub dash_style: DashStyle,
    pub antialiasing: bool,
    pub alpha_blending: bool,
    pub swapped: bool,
    /// When editing an existing Smart Shape layer, holds its layer index!
    pub editing_layer_idx: Option<usize>,
}

impl InteractiveShape {
    pub fn center(&self) -> [f32; 2] {
        [(self.rect[0] + self.rect[2]) * 0.5, (self.rect[1] + self.rect[3]) * 0.5]
    }
    pub fn size(&self) -> [f32; 2] {
        [(self.rect[2] - self.rect[0]).abs().max(2.0), (self.rect[3] - self.rect[1]).abs().max(2.0)]
    }
    pub fn set_center_size(&mut self, center: [f32; 2], size: [f32; 2]) {
        self.rect = [
            center[0] - size[0] * 0.5,
            center[1] - size[1] * 0.5,
            center[0] + size[0] * 0.5,
            center[1] + size[1] * 0.5,
        ];
    }
    pub fn corners_world(&self) -> [[f32; 2]; 4] {
        box_corners_world(self.center(), self.size(), self.angle)
    }
    pub fn edges_world(&self) -> [[f32; 2]; 4] {
        box_edges_world(self.center(), self.size(), self.angle)
    }
    pub fn pivot_world(&self) -> [f32; 2] {
        let c = self.center();
        [c[0] + self.pivot_offset[0], c[1] + self.pivot_offset[1]]
    }
}

#[derive(Clone)]
pub struct InteractiveCurve {
    pub pts: [[f32; 2]; 4],
    pub color: ColorRgba,
    pub width: f32,
    pub dash: DashStyle,
    pub arrow_start: bool,
    pub arrow_end: bool,
    pub antialiasing: bool,
    pub alpha_blending: bool,
    pub swapped: bool,
    /// When true (default), renders a Paint.NET-style smooth spline passing directly through all 4 nubs!
    pub spline_mode: bool,
}

#[derive(Clone)]
pub struct InteractiveGradient {
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub primary: ColorRgba,
    pub secondary: ColorRgba,
    pub kind: GradientKind,
    pub mode: GradientMode,
    pub repeat: GradientRepeat,
    pub alpha_blending: bool,
    pub swapped: bool,
}

#[derive(Clone)]
pub struct InteractiveText {
    pub pos: [f32; 2],
    pub text: String,
    pub cursor_byte: usize,
    pub color: ColorRgba,
    pub strikethrough: bool,
    pub antialiasing: bool,
    pub alpha_blending: bool,
    pub swapped: bool,
    /// When editing an existing Smart Text layer, holds its layer index!
    pub editing_layer_idx: Option<usize>,
}
