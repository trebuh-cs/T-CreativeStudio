use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use super::blend::BlendMode;
use super::color::ColorRgba;
use super::selection::Selection;
use super::styles::LayerStyle;
use super::surface::Surface;
use crate::tools::{InteractiveShape, ShapeDrawMode, ShapeKind, TextAlign};

static NEXT_LAYER_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_layer_id() -> u64 {
    NEXT_LAYER_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextLayerData {
    pub text: String,
    pub pos: [f32; 2],
    pub color: ColorRgba,
    pub font_family: String,
    pub font_size: f32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    #[serde(default)]
    pub strikethrough: bool,
    pub align: TextAlign,
    pub antialiasing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeLayerData {
    pub rect: [f32; 4],
    #[serde(default)]
    pub angle: f32,
    pub kind: ShapeKind,
    pub draw_mode: ShapeDrawMode,
    pub stroke_color: ColorRgba,
    pub fill_color: ColorRgba,
    pub stroke_width: f32,
    pub corner_radius: f32,
    pub antialiasing: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub enum LayerKind {
    #[default]
    Raster,
    Text(TextLayerData),
    Shape(ShapeLayerData),
    /// Live SVG Vector Logo Layer with dynamic Boolean interactions & Spline-Bendable deformable shapes!
    Vector(crate::tools::VectorLayerData),
    /// Live Video / Kinetic Text Clip Layer (composited directly between 2D & 3D layers in the unified canvas!)
    Video { clip_id: u64 },
    /// Live Transparent 3D Scene Layer (spinning 3D cubes & video-mapped meshes right in the layer stack!)
    Scene3D,
    /// Feature #6: Non-Destructive Adjustment Layer continuously re-grading layers below!
    Adjustment(crate::effects::EffectConfig),
    Group {
        collapsed: bool,
    },
}

#[derive(Clone)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: BlendMode,
    pub surface: Surface,
    pub revision: u64,

    /// Feature #1: Optional non-destructive grayscale mask (`width * height`), 255 = reveal, 0 = hide.
    pub mask: Option<Vec<u8>>,
    pub mask_enabled: bool,
    pub editing_mask: bool,
    /// Feature #1: Clip alpha to the non-clipped base layer below.
    pub clipped: bool,

    /// Feature #2: Non-destructive Layer Styles (Drop Shadow, Outer Glow, Stroke, Bevel).
    pub style: LayerStyle,
    /// Cached styled surface keyed by `(revision, style_rev)` for instant recompositing!
    pub style_revision: u64,
    pub styled_cache: Option<(u64, u64, Surface)>,

    /// Feature #3 & #4: Vector/Smart Text & Shape Layers + Layer Groups.
    pub kind: LayerKind,
    pub group_id: Option<u64>,
}

impl Layer {
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            id: next_layer_id(),
            name: name.into(),
            visible: true,
            opacity: 255,
            blend_mode: BlendMode::Normal,
            surface: Surface::new(width, height),
            revision: 1,
            mask: None,
            mask_enabled: true,
            editing_mask: false,
            clipped: false,
            style: LayerStyle::default(),
            style_revision: 0,
            styled_cache: None,
            kind: LayerKind::Raster,
            group_id: None,
        }
    }

    pub fn new_filled(name: impl Into<String>, width: u32, height: u32, color: ColorRgba) -> Self {
        let mut l = Self::new(name, width, height);
        l.surface = Surface::filled(width, height, color);
        l
    }

    pub fn from_surface(name: impl Into<String>, surface: Surface) -> Self {
        let (w, h) = (surface.width, surface.height);
        let mut l = Self::new(name, w, h);
        l.surface = surface;
        l
    }

    pub fn new_group(name: impl Into<String>, _width: u32, _height: u32) -> Self {
        // Group folders never store pixel data — allocate 1×1 (4 bytes instead of 8–33 MB!).
        let mut l = Self::new(name, 1, 1);
        l.kind = LayerKind::Group { collapsed: false };
        l
    }

    pub fn new_text_layer(name: impl Into<String>, width: u32, height: u32, data: TextLayerData) -> Self {
        let mut l = Self::new(name, width, height);
        l.kind = LayerKind::Text(data);
        l.rerender_smart();
        l
    }

    pub fn new_shape_layer(name: impl Into<String>, width: u32, height: u32, data: ShapeLayerData) -> Self {
        let mut l = Self::new(name, width, height);
        l.kind = LayerKind::Shape(data);
        l.rerender_smart();
        l
    }

    pub fn new_vector_layer(
        name: impl Into<String>,
        width: u32,
        height: u32,
        data: crate::tools::VectorLayerData,
    ) -> Self {
        let mut l = Self::new(name, width, height);
        l.kind = LayerKind::Vector(data);
        l.rerender_smart();
        l
    }

    pub fn new_adjustment_layer(
        width: u32,
        height: u32,
        config: crate::effects::EffectConfig,
    ) -> Self {
        let name = format!("Adj: {}", config.name());
        let mut l = Self::new(name, width, height);
        l.kind = LayerKind::Adjustment(config);
        l
    }

    pub fn new_video_layer(name: impl Into<String>, width: u32, height: u32, clip_id: u64) -> Self {
        let mut l = Self::new(name, width, height);
        l.kind = LayerKind::Video { clip_id };
        l
    }

    pub fn new_scene3d_layer(name: impl Into<String>, width: u32, height: u32) -> Self {
        let mut l = Self::new(name, width, height);
        l.kind = LayerKind::Scene3D;
        l
    }

    pub fn is_group(&self) -> bool {
        matches!(self.kind, LayerKind::Group { .. })
    }

    pub fn is_video(&self) -> bool {
        matches!(self.kind, LayerKind::Video { .. })
    }

    pub fn is_scene3d(&self) -> bool {
        matches!(self.kind, LayerKind::Scene3D)
    }

    pub fn is_adjustment(&self) -> bool {
        matches!(self.kind, LayerKind::Adjustment(_))
    }

    pub fn is_vector(&self) -> bool {
        matches!(self.kind, LayerKind::Vector(_))
    }

    pub fn is_smart(&self) -> bool {
        matches!(
            self.kind,
            LayerKind::Text(_)
                | LayerKind::Shape(_)
                | LayerKind::Vector(_)
                | LayerKind::Adjustment(_)
        )
    }

    pub fn kind_badge(&self) -> &'static str {
        match &self.kind {
            LayerKind::Raster => "",
            LayerKind::Text(_) => "T",
            LayerKind::Shape(_) => "S",
            LayerKind::Vector(_) => "SVG",
            LayerKind::Video { .. } => "VID",
            LayerKind::Scene3D => "3D",
            LayerKind::Adjustment(_) => "ADJ",
            LayerKind::Group { .. } => "GRP",
        }
    }

    /// Re-render editable Text or Shape layer cleanly into `self.surface`.
    pub fn rerender_smart(&mut self) {
        let w = self.surface.width;
        let h = self.surface.height;
        let full_sel = Selection::new(w, h);
        match self.kind.clone() {
            LayerKind::Text(td) => {
                self.surface.clear();
                crate::tools::text::render_text_ex(
                    &mut self.surface,
                    &full_sel,
                    &td.text,
                    td.pos,
                    td.color,
                    &td.font_family,
                    td.font_size,
                    td.bold,
                    td.italic,
                    td.underline,
                    td.strikethrough,
                    td.align,
                    td.antialiasing,
                    true,
                );
                self.mark_modified();
            }
            LayerKind::Shape(sd) => {
                self.surface.clear();
                let ish = InteractiveShape {
                    rect: sd.rect,
                    angle: sd.angle,
                    pivot_offset: [0.0, 0.0],
                    kind: sd.kind,
                    draw_mode: sd.draw_mode,
                    stroke_color: sd.stroke_color,
                    fill_color: sd.fill_color,
                    stroke_width: sd.stroke_width,
                    corner_radius: sd.corner_radius,
                    dash_style: crate::tools::DashStyle::Solid,
                    antialiasing: sd.antialiasing,
                    alpha_blending: true,
                    swapped: false,
                    editing_layer_idx: None,
                };
                crate::tools::shapes::render_shape(&mut self.surface, &full_sel, &ish);
                self.mark_modified();
            }
            LayerKind::Vector(vdata) => {
                crate::tools::vector_logo::render_vector_layer(&mut self.surface, &vdata);
                self.mark_modified();
            }
            _ => {}
        }
    }

    pub fn rasterize(&mut self) {
        if self.is_smart() {
            self.kind = LayerKind::Raster;
            self.mark_modified();
        }
    }

    pub fn duplicate(&self) -> Self {
        Self {
            id: next_layer_id(),
            name: format!("{} (Copy)", self.name),
            visible: self.visible,
            opacity: self.opacity,
            blend_mode: self.blend_mode,
            surface: self.surface.clone(),
            revision: 1,
            mask: self.mask.clone(),
            mask_enabled: self.mask_enabled,
            editing_mask: false,
            clipped: self.clipped,
            style: self.style.clone(),
            style_revision: self.style_revision,
            styled_cache: None,
            kind: self.kind.clone(),
            group_id: self.group_id,
        }
    }

    #[inline]
    pub fn mark_modified(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.styled_cache = None;
    }

    #[inline]
    pub fn mark_style_modified(&mut self) {
        self.style_revision = self.style_revision.wrapping_add(1);
        self.styled_cache = None;
    }

    // --- Mask Operations ---
    pub fn add_mask(&mut self, reveal_all: bool) {
        let len = (self.surface.width as usize) * (self.surface.height as usize);
        self.mask = Some(vec![if reveal_all { 255 } else { 0 }; len]);
        self.mask_enabled = true;
        self.editing_mask = true;
        self.mark_modified();
    }

    pub fn remove_mask(&mut self) {
        self.mask = None;
        self.editing_mask = false;
        self.mark_modified();
    }

    pub fn invert_mask(&mut self) {
        if let Some(m) = &mut self.mask {
            for v in m.iter_mut() {
                *v = 255 - *v;
            }
            self.mark_modified();
        }
    }

    /// Permanently bake the mask into layer alpha and remove the mask.
    pub fn apply_mask(&mut self) {
        if let Some(m) = self.mask.take() {
            for (idx, px) in self.surface.data.chunks_exact_mut(4).enumerate() {
                let a = ((px[3] as u32 * m[idx] as u32 + 127) / 255) as u8;
                px[3] = a;
                if a == 0 {
                    px[0] = 0;
                    px[1] = 0;
                    px[2] = 0;
                }
            }
            self.editing_mask = false;
            self.mark_modified();
        }
    }

    /// Ensure `styled_cache` is up to date when `self.style.is_active()` and return the effective render surface.
    pub fn ensure_styled_surface(&mut self) {
        if !self.style.is_active() || self.is_group() {
            self.styled_cache = None;
            return;
        }
        let valid = self
            .styled_cache
            .as_ref()
            .map(|(r, sr, s)| {
                *r == self.revision
                    && *sr == self.style_revision
                    && s.width == self.surface.width
                    && s.height == self.surface.height
            })
            .unwrap_or(false);
        if !valid {
            let rendered = self.style.render(&self.surface);
            self.styled_cache = Some((self.revision, self.style_revision, rendered));
        }
    }

    #[inline]
    pub fn render_surface(&self) -> &Surface {
        if self.style.is_active() {
            if let Some((_, _, ref s)) = self.styled_cache {
                return s;
            }
        }
        &self.surface
    }
}
