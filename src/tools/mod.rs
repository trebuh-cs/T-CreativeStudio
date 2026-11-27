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
            Self::RectSelect => "Drag to select a rectangle. Hold Shift for square.",
            Self::MoveSelectedPixels => "Drag inside to move, corners to scale, outside to rotate. Enter to finish, Esc to cancel.",
            Self::LassoSelect => "Drag to draw a freehand selection.",
            Self::MoveSelection => "Drag to move the selection outline.",
            Self::EllipseSelect => "Drag to select an ellipse. Hold Shift for circle.",
            Self::Zoom => "Left-click zooms in, right-click zooms out.",
            Self::MagicWand => "Click to select pixels of similar color.",
            Self::Pan => "Drag to pan around the image (or hold Space anytime).",
            Self::PaintBucket => "Left-click fills Primary color, right-click fills Secondary color.",
            Self::Gradient => "Drag to draw a gradient. Adjust nubs, Enter to finish.",
            Self::Paintbrush => "Pick from 26+ pens, pencils & brushes in Brush Library! LMB=Primary, RMB=Secondary, [ / ]=Size.",
            Self::Eraser => "Pick Vinyl, Kneaded, Sketch, or Smart Background Eraser! [ / ] changes size.",
            Self::Pencil => "Crisp 1px pixel-art pencil. Left=Primary, Right=Secondary.",
            Self::ColorPicker => "Left-click picks Primary color, right-click picks Secondary.",
            Self::CloneStamp => "Ctrl+Click sets source anchor, then paint to clone.",
            Self::Recolor => "Replaces Secondary color with Primary while keeping shading.",
            Self::Text => "Click to place live editable Text layer! Type, drag handle, Enter to finish.",
            Self::LineCurve => "Drag to draw a line, then drag the 4 nubs to bend smoothly! Enter to commit.",
            Self::Shapes => "Drag to draw a live editable Shape layer (Shift for 1:1). Enter to commit.",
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
    Diamond,
    Pentagon,
    Hexagon,
    Star5,
    Arrow,
}

impl ShapeKind {
    pub const ALL: [Self; 9] = [
        Self::Rectangle,
        Self::RoundedRectangle,
        Self::Ellipse,
        Self::Triangle,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
        Self::Star5,
        Self::Arrow,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::RoundedRectangle => "Rounded Rectangle",
            Self::Ellipse => "Ellipse",
            Self::Triangle => "Triangle",
            Self::Diamond => "Diamond",
            Self::Pentagon => "Pentagon",
            Self::Hexagon => "Hexagon",
            Self::Star5 => "5-Point Star",
            Self::Arrow => "Arrow",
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
    pub tolerance: f32,
    pub flood_mode: FloodMode,
    pub bucket_sample_all: bool,
    pub bucket_close_gap: u32,
    pub bucket_expand_px: u32,
    pub selection_mode: crate::engine::SelectionCombineMode,
    pub gradient_kind: GradientKind,
    pub gradient_mode: GradientMode,
    pub shape_kind: ShapeKind,
    pub shape_draw_mode: ShapeDrawMode,
    pub corner_radius: f32,
    pub dash_style: DashStyle,
    pub arrow_start: bool,
    pub arrow_end: bool,
    pub picker_sample_mode: PickerSampleMode,
    pub picker_switch_back: bool,
    pub font_family: String,
    pub font_size: f32,
    pub font_bold: bool,
    pub font_italic: bool,
    pub font_underline: bool,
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
            tolerance: 25.0,
            flood_mode: FloodMode::Contiguous,
            bucket_sample_all: false,
            bucket_close_gap: 0,
            bucket_expand_px: 0,
            selection_mode: crate::engine::SelectionCombineMode::Replace,
            gradient_kind: GradientKind::Linear,
            gradient_mode: GradientMode::Color,
            shape_kind: ShapeKind::Rectangle,
            shape_draw_mode: ShapeDrawMode::FilledWithOutline,
            corner_radius: 16.0,
            dash_style: DashStyle::Solid,
            arrow_start: false,
            arrow_end: false,
            picker_sample_mode: PickerSampleMode::Image,
            picker_switch_back: false,
            font_family: "Segoe UI".to_string(),
            font_size: 42.0,
            font_bold: false,
            font_italic: false,
            font_underline: false,
            text_align: TextAlign::Left,
        }
    }
}

#[derive(Clone)]
pub struct FloatingPixels {
    pub pixels: Surface,
    #[allow(dead_code)]
    pub orig_bounds: IntRect,
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub angle: f32,
    pub layer_backup: Surface,
    pub layer_index: usize,
    pub is_paste: bool,
}

impl FloatingPixels {
    pub fn render_into(&self, dst: &mut Surface) {
        let half_w = self.size[0] * 0.5;
        let half_h = self.size[1] * 0.5;
        if half_w < 0.5 || half_h < 0.5 {
            return;
        }
        let cos_a = self.angle.cos();
        let sin_a = self.angle.sin();

        let corners = [
            (-half_w, -half_h),
            (half_w, -half_h),
            (half_w, half_h),
            (-half_w, half_h),
        ];
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for (cx, cy) in corners {
            let rx = self.center[0] + cx * cos_a - cy * sin_a;
            let ry = self.center[1] + cx * sin_a + cy * cos_a;
            min_x = min_x.min(rx);
            min_y = min_y.min(ry);
            max_x = max_x.max(rx);
            max_y = max_y.max(ry);
        }

        let x0 = (min_x.floor() as i32).clamp(0, dst.width as i32);
        let y0 = (min_y.floor() as i32).clamp(0, dst.height as i32);
        let x1 = (max_x.ceil() as i32).clamp(0, dst.width as i32);
        let y1 = (max_y.ceil() as i32).clamp(0, dst.height as i32);

        let inv_scale_x = self.pixels.width as f32 / self.size[0];
        let inv_scale_y = self.pixels.height as f32 / self.size[1];

        for y in y0..y1 {
            let dy = y as f32 + 0.5 - self.center[1];
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - self.center[0];
                let lx = dx * cos_a + dy * sin_a;
                let ly = -dx * sin_a + dy * cos_a;
                let sx = (lx + half_w) * inv_scale_x - 0.5;
                let sy = (ly + half_h) * inv_scale_y - 0.5;
                if sx < -0.5
                    || sy < -0.5
                    || sx > self.pixels.width as f32 - 0.5
                    || sy > self.pixels.height as f32 - 0.5
                {
                    continue;
                }
                let px = self.pixels.sample_bilinear(sx, sy);
                if px[3] > 0 {
                    dst.blend_pixel(x as u32, y as u32, px);
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct InteractiveShape {
    pub rect: [f32; 4],
    pub kind: ShapeKind,
    pub draw_mode: ShapeDrawMode,
    pub stroke_color: ColorRgba,
    pub fill_color: ColorRgba,
    pub stroke_width: f32,
    pub corner_radius: f32,
    pub antialiasing: bool,
    /// When editing an existing Smart Shape layer, holds its layer index!
    pub editing_layer_idx: Option<usize>,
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
    pub swapped: bool,
}

#[derive(Clone)]
pub struct InteractiveText {
    pub pos: [f32; 2],
    pub text: String,
    pub color: ColorRgba,
    /// When editing an existing Smart Text layer, holds its layer index!
    pub editing_layer_idx: Option<usize>,
}
