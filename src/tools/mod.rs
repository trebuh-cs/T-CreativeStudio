pub mod fill;
pub mod gradient;
pub mod raster;
pub mod shapes;
pub mod text;

use crate::engine::{ColorRgba, IntRect, SelectionCombineMode, Surface};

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
}

impl ToolId {
    /// Ordered in classic Paint.NET 2-column Tools grid layout.
    pub const ALL: [ToolId; 19] = [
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
            Self::Paintbrush => "Paintbrush",
            Self::Eraser => "Eraser",
            Self::Pencil => "Pencil",
            Self::ColorPicker => "Color Picker",
            Self::CloneStamp => "Clone Stamp",
            Self::Recolor => "Recolor",
            Self::Text => "Text",
            Self::LineCurve => "Line / Curve",
            Self::Shapes => "Shapes",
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
        }
    }

    pub const fn status_hint(self) -> &'static str {
        match self {
            Self::RectSelect => "Click and drag to select a rectangular region. Hold Shift for square.",
            Self::MoveSelectedPixels => "Drag inside selection to move, handles to scale, outside to rotate. Enter to finish, Esc to cancel.",
            Self::LassoSelect => "Click and drag to draw a freehand selection region.",
            Self::MoveSelection => "Click and drag to move the selection outline.",
            Self::EllipseSelect => "Click and drag to select an elliptical region. Hold Shift for circle.",
            Self::Zoom => "Left-click to zoom in, right-click to zoom out.",
            Self::MagicWand => "Click to select pixels of similar color. Adjust Tolerance in toolbar.",
            Self::Pan => "Click and drag to pan around the image (or hold Space anytime).",
            Self::PaintBucket => "Left-click to fill with Primary color, right-click with Secondary color.",
            Self::Gradient => "Click and drag to draw a gradient. Drag nubs to adjust, Enter to finish.",
            Self::Paintbrush => "Left-click draws Primary color, right-click draws Secondary color. [ / ] changes brush size.",
            Self::Eraser => "Click and drag to erase pixels to transparent. [ / ] changes brush size.",
            Self::Pencil => "Click and drag to draw crisp 1px pixels. Left = Primary, Right = Secondary.",
            Self::ColorPicker => "Left-click picks Primary color, right-click picks Secondary color.",
            Self::CloneStamp => "Ctrl+Click to set anchor source, then paint to clone pixels.",
            Self::Recolor => "Paint to replace Secondary color with Primary color while preserving shading.",
            Self::Text => "Click on canvas to place text, type, drag anchor handle to move, Enter/click Finish to commit.",
            Self::LineCurve => "Drag to create a line, then drag the 4 control nubs to bend into a curve. Enter to commit.",
            Self::Shapes => "Drag to draw a shape (Shift for 1:1). Adjust bounds, then Enter to commit.",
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    pub hardness: f32, // 0.0 .. 1.0
    pub antialiasing: bool,
    pub alpha_blending: bool, // true = Normal Over, false = Overwrite
    pub tolerance: f32, // 0.0 .. 100.0
    pub flood_mode: FloodMode,
    pub selection_mode: SelectionCombineMode,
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
            antialiasing: true,
            alpha_blending: true,
            tolerance: 25.0,
            flood_mode: FloodMode::Contiguous,
            selection_mode: SelectionCombineMode::Replace,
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
            font_size: 36.0,
            font_bold: false,
            font_italic: false,
            font_underline: false,
            text_align: TextAlign::Left,
        }
    }
}

/// Interactive floating pixel transform session (used by Move Selected Pixels & Paste).
#[derive(Clone)]
pub struct FloatingPixels {
    pub pixels: Surface,
    #[allow(dead_code)]
    pub orig_bounds: IntRect,
    /// Center position in canvas coords
    pub center: [f32; 2],
    /// Current rendered width and height
    pub size: [f32; 2],
    /// Rotation angle in radians
    pub angle: f32,
    /// Snapshot of layer before lifting pixels (for Esc cancel)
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

        // Compute transformed AABB in canvas space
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
                // Inverse rotation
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
    pub rect: [f32; 4], // x0, y0, x1, y1
    pub kind: ShapeKind,
    pub draw_mode: ShapeDrawMode,
    pub stroke_color: ColorRgba,
    pub fill_color: ColorRgba,
    pub stroke_width: f32,
    pub corner_radius: f32,
    pub antialiasing: bool,
}

#[derive(Clone)]
pub struct InteractiveCurve {
    /// 4 cubic Bézier control points: p0 (start), p1, p2, p3 (end)
    pub pts: [[f32; 2]; 4],
    pub color: ColorRgba,
    pub width: f32,
    pub dash: DashStyle,
    pub arrow_start: bool,
    pub arrow_end: bool,
    pub antialiasing: bool,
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
}
