use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::color::ColorRgba;
use super::compositor::{Compositor, FloatingOverlay};
use super::history::{DocumentSnapshot, HistoryStack};
use super::layer::Layer;
use super::selection::Selection;
use super::surface::{IntRect, ResampleMethod, Surface};

static NEXT_DOC_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
pub struct ViewportState {
    pub zoom: f32,
    pub pan: [f32; 2],
    pub fit_requested: bool,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: [0.0, 0.0],
            fit_requested: true,
        }
    }
}

pub struct Document {
    pub id: u64,
    pub title: String,
    pub file_path: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub layers: Vec<Layer>,
    pub active_layer: usize,
    pub selection: Selection,
    pub history: HistoryStack,
    pub dirty_saved: bool,

    /// Cached composited RGBA buffer matching `width x height`.
    pub composite: Surface,
    /// Bounding rect needing recomposition; `None` if composite is up to date.
    pub dirty_rect: Option<IntRect>,
    /// Monotonic revision bumped whenever `composite` changes (triggers GPU texture upload).
    pub composite_revision: u64,

    /// Optional temporary floating overlay (live preview for shapes, text, curves, gradients, filters, move).
    pub overlay: Option<FloatingOverlay>,

    pub viewport: ViewportState,
}

impl Document {
    pub fn new_blank(title: impl Into<String>, width: u32, height: u32, bg: ColorRgba) -> Self {
        let w = width.clamp(1, 16384);
        let h = height.clamp(1, 16384);
        let bg_layer = Layer::new_filled("Background", w, h, bg);
        let layers = vec![bg_layer];
        let selection = Selection::new(w, h);
        let snapshot = DocumentSnapshot::capture(w, h, 0, &layers, &selection);
        let history = HistoryStack::new("New Image", snapshot);

        let mut doc = Self {
            id: NEXT_DOC_ID.fetch_add(1, Ordering::Relaxed),
            title: title.into(),
            file_path: None,
            width: w,
            height: h,
            layers,
            active_layer: 0,
            selection,
            history,
            dirty_saved: false,
            composite: Surface::new(w, h),
            dirty_rect: Some(IntRect::from_size(w, h)),
            composite_revision: 1,
            overlay: None,
            viewport: ViewportState::default(),
        };
        doc.update_composite();
        doc
    }

    pub fn from_surface(title: impl Into<String>, surface: Surface, path: Option<PathBuf>) -> Self {
        let w = surface.width;
        let h = surface.height;
        let bg_layer = Layer::from_surface("Background", surface);
        let layers = vec![bg_layer];
        let selection = Selection::new(w, h);
        let snapshot = DocumentSnapshot::capture(w, h, 0, &layers, &selection);
        let history = HistoryStack::new("Open Image", snapshot);

        let mut doc = Self {
            id: NEXT_DOC_ID.fetch_add(1, Ordering::Relaxed),
            title: title.into(),
            file_path: path,
            width: w,
            height: h,
            layers,
            active_layer: 0,
            selection,
            history,
            dirty_saved: false,
            composite: Surface::new(w, h),
            dirty_rect: Some(IntRect::from_size(w, h)),
            composite_revision: 1,
            overlay: None,
            viewport: ViewportState::default(),
        };
        doc.update_composite();
        doc
    }

    pub fn from_layers(
        title: impl Into<String>,
        width: u32,
        height: u32,
        layers: Vec<Layer>,
        path: Option<PathBuf>,
    ) -> Self {
        let layers = if layers.is_empty() {
            vec![Layer::new_filled("Background", width, height, ColorRgba::WHITE)]
        } else {
            layers
        };
        let selection = Selection::new(width, height);
        let snapshot = DocumentSnapshot::capture(width, height, 0, &layers, &selection);
        let history = HistoryStack::new("Open Project", snapshot);

        let mut doc = Self {
            id: NEXT_DOC_ID.fetch_add(1, Ordering::Relaxed),
            title: title.into(),
            file_path: path,
            width,
            height,
            layers,
            active_layer: 0,
            selection,
            history,
            dirty_saved: false,
            composite: Surface::new(width, height),
            dirty_rect: Some(IntRect::from_size(width, height)),
            composite_revision: 1,
            overlay: None,
            viewport: ViewportState::default(),
        };
        doc.update_composite();
        doc
    }

    #[inline]
    pub fn active_layer_ref(&self) -> &Layer {
        &self.layers[self.active_layer.min(self.layers.len() - 1)]
    }

    #[inline]
    pub fn active_layer_mut(&mut self) -> &mut Layer {
        let idx = self.active_layer.min(self.layers.len() - 1);
        &mut self.layers[idx]
    }

    pub fn mark_dirty_all(&mut self) {
        self.dirty_rect = Some(IntRect::from_size(self.width, self.height));
    }

    pub fn mark_dirty_rect(&mut self, rect: IntRect) {
        let clamped = rect.clamp_to(self.width, self.height);
        if clamped.is_empty() {
            return;
        }
        self.dirty_rect = Some(match self.dirty_rect {
            Some(prev) => prev.union(clamped),
            None => clamped,
        });
    }

    pub fn set_overlay(&mut self, overlay: Option<FloatingOverlay>) {
        self.overlay = overlay;
        self.mark_dirty_all();
    }

    /// Re-composite only the dirty region into `self.composite`.
    pub fn update_composite(&mut self) {
        if self.composite.width != self.width || self.composite.height != self.height {
            self.composite = Surface::new(self.width, self.height);
            self.dirty_rect = Some(IntRect::from_size(self.width, self.height));
        }
        if let Some(rect) = self.dirty_rect.take() {
            Compositor::composite_region(
                &self.layers,
                &mut self.composite,
                rect,
                self.overlay.as_ref(),
            );
            self.composite_revision = self.composite_revision.wrapping_add(1);
        }
    }

    pub fn push_history(&mut self, action_name: impl Into<String>) {
        let snap = DocumentSnapshot::capture(
            self.width,
            self.height,
            self.active_layer,
            &self.layers,
            &self.selection,
        );
        self.history.push(action_name, snap);
        self.dirty_saved = true;
    }

    fn apply_snapshot(&mut self, snap: DocumentSnapshot) {
        let (w, h, active, layers, selection) = snap.restore();
        self.width = w;
        self.height = h;
        self.active_layer = active;
        self.layers = layers;
        self.selection = selection;
        self.overlay = None;
        self.mark_dirty_all();
        self.update_composite();
        self.dirty_saved = true;
    }

    pub fn undo(&mut self) -> bool {
        if let Some(snap) = self.history.undo().cloned() {
            self.apply_snapshot(snap);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(snap) = self.history.redo().cloned() {
            self.apply_snapshot(snap);
            true
        } else {
            false
        }
    }

    pub fn jump_history(&mut self, index: usize) -> bool {
        if let Some(snap) = self.history.jump_to(index).cloned() {
            self.apply_snapshot(snap);
            true
        } else {
            false
        }
    }

    // --- Layer operations ---

    pub fn add_layer(&mut self) {
        let count = self.layers.len() + 1;
        let new_layer = Layer::new(format!("Layer {count}"), self.width, self.height);
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, new_layer);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Add New Layer");
    }

    pub fn add_layer_from_surface(&mut self, name: impl Into<String>, surface: Surface) {
        let mut layer_surf = Surface::new(self.width, self.height);
        let ox = ((self.width as i32 - surface.width as i32) / 2).max(0);
        let oy = ((self.height as i32 - surface.height as i32) / 2).max(0);
        layer_surf.blit_overwrite(&surface, ox, oy);
        let new_layer = Layer::from_surface(name, layer_surf);
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, new_layer);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Import Layer");
    }

    pub fn delete_active_layer(&mut self) -> bool {
        if self.layers.len() <= 1 {
            return false;
        }
        self.layers.remove(self.active_layer);
        self.active_layer = self.active_layer.saturating_sub(1);
        self.mark_dirty_all();
        self.push_history("Delete Layer");
        true
    }

    pub fn duplicate_active_layer(&mut self) {
        let dup = self.layers[self.active_layer].duplicate();
        let insert_at = self.active_layer + 1;
        self.layers.insert(insert_at, dup);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Duplicate Layer");
    }

    pub fn merge_layer_down(&mut self) -> bool {
        if self.active_layer == 0 || self.layers.len() <= 1 {
            return false;
        }
        let upper = self.layers.remove(self.active_layer);
        let lower_idx = self.active_layer - 1;
        let lower = &mut self.layers[lower_idx];
        let mut merged = Surface::new(self.width, self.height);
        let pair = [lower.clone(), upper];
        Compositor::composite_region(&pair, &mut merged, IntRect::from_size(self.width, self.height), None);
        lower.surface = merged;
        lower.opacity = 255;
        lower.mark_modified();
        self.active_layer = lower_idx;
        self.mark_dirty_all();
        self.push_history("Merge Layer Down");
        true
    }

    pub fn move_layer_up(&mut self) -> bool {
        if self.active_layer + 1 >= self.layers.len() {
            return false;
        }
        self.layers.swap(self.active_layer, self.active_layer + 1);
        self.active_layer += 1;
        self.mark_dirty_all();
        self.push_history("Move Layer Up");
        true
    }

    pub fn move_layer_down(&mut self) -> bool {
        if self.active_layer == 0 {
            return false;
        }
        self.layers.swap(self.active_layer, self.active_layer - 1);
        self.active_layer -= 1;
        self.mark_dirty_all();
        self.push_history("Move Layer Down");
        true
    }

    pub fn flatten(&mut self) {
        if self.layers.len() <= 1 {
            return;
        }
        let flat = Compositor::flatten(&self.layers, self.width, self.height);
        self.layers = vec![Layer::from_surface("Background", flat)];
        self.active_layer = 0;
        self.mark_dirty_all();
        self.push_history("Flatten");
    }

    // --- Image-wide geometry operations ---

    pub fn crop_to_selection(&mut self) -> bool {
        let Some(bounds) = self.selection.bounds else {
            return false;
        };
        let r = bounds.clamp_to(self.width, self.height);
        if r.is_empty() {
            return false;
        }
        for layer in &mut self.layers {
            layer.surface = layer.surface.copy_rect(r);
            layer.mark_modified();
        }
        self.width = r.w as u32;
        self.height = r.h as u32;
        self.selection.resize_empty(self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Crop to Selection");
        true
    }

    pub fn resize_image(&mut self, new_w: u32, new_h: u32, method: ResampleMethod) {
        let w = new_w.clamp(1, 16384);
        let h = new_h.clamp(1, 16384);
        for layer in &mut self.layers {
            layer.surface = layer.surface.resize(w, h, method);
            layer.mark_modified();
        }
        self.width = w;
        self.height = h;
        self.selection.resize_empty(w, h);
        self.mark_dirty_all();
        self.push_history("Resize Image");
    }

    pub fn resize_canvas(&mut self, new_w: u32, new_h: u32, anchor_x: i32, anchor_y: i32, bg: ColorRgba) {
        // anchor_x/y in {-1, 0, 1}
        let w = new_w.clamp(1, 16384);
        let h = new_h.clamp(1, 16384);
        let ox = match anchor_x {
            -1 => 0,
            1 => w as i32 - self.width as i32,
            _ => (w as i32 - self.width as i32) / 2,
        };
        let oy = match anchor_y {
            -1 => 0,
            1 => h as i32 - self.height as i32,
            _ => (h as i32 - self.height as i32) / 2,
        };
        for (idx, layer) in self.layers.iter_mut().enumerate() {
            let fill = if idx == 0 { bg } else { ColorRgba::TRANSPARENT };
            layer.surface = layer.surface.resize_canvas(w, h, ox, oy, fill);
            layer.mark_modified();
        }
        self.width = w;
        self.height = h;
        self.selection.resize_empty(w, h);
        self.mark_dirty_all();
        self.push_history("Canvas Size");
    }

    pub fn flip_horizontal(&mut self) {
        for layer in &mut self.layers {
            layer.surface.flip_horizontal();
            layer.mark_modified();
        }
        self.selection.clear();
        self.mark_dirty_all();
        self.push_history("Flip Horizontal");
    }

    pub fn flip_vertical(&mut self) {
        for layer in &mut self.layers {
            layer.surface.flip_vertical();
            layer.mark_modified();
        }
        self.selection.clear();
        self.mark_dirty_all();
        self.push_history("Flip Vertical");
    }

    pub fn rotate_90_cw(&mut self) {
        for layer in &mut self.layers {
            layer.surface = layer.surface.rotate_90_cw();
            layer.mark_modified();
        }
        std::mem::swap(&mut self.width, &mut self.height);
        self.selection.resize_empty(self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Rotate 90° Clockwise");
    }

    pub fn rotate_90_ccw(&mut self) {
        for layer in &mut self.layers {
            layer.surface = layer.surface.rotate_90_ccw();
            layer.mark_modified();
        }
        std::mem::swap(&mut self.width, &mut self.height);
        self.selection.resize_empty(self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Rotate 90° Counter-Clockwise");
    }

    pub fn rotate_180(&mut self) {
        for layer in &mut self.layers {
            layer.surface = layer.surface.rotate_180();
            layer.mark_modified();
        }
        self.selection.clear();
        self.mark_dirty_all();
        self.push_history("Rotate 180°");
    }

    /// Erase selected pixels (or entire active layer if no selection) to transparent.
    pub fn erase_selection(&mut self) {
        let sel = self.selection.clone();
        let layer = self.active_layer_mut();
        if let Some(mask) = &sel.mask {
            for y in 0..layer.surface.height {
                let row = (y as usize) * (layer.surface.width as usize);
                for x in 0..layer.surface.width {
                    if mask[row + x as usize] > 0 {
                        layer.surface.set_pixel(x, y, [0, 0, 0, 0]);
                    }
                }
            }
        } else {
            layer.surface.clear();
        }
        layer.mark_modified();
        self.mark_dirty_all();
        self.push_history("Erase Selection");
    }

    /// Fill selected pixels (or entire active layer) with a solid color.
    pub fn fill_selection(&mut self, color: ColorRgba) {
        let sel = self.selection.clone();
        let px = color.to_array();
        let layer = self.active_layer_mut();
        if let Some(mask) = &sel.mask {
            for y in 0..layer.surface.height {
                let row = (y as usize) * (layer.surface.width as usize);
                for x in 0..layer.surface.width {
                    if mask[row + x as usize] > 0 {
                        layer.surface.set_pixel(x, y, px);
                    }
                }
            }
        } else {
            layer.surface.fill(color);
        }
        layer.mark_modified();
        self.mark_dirty_all();
        self.push_history("Fill Selection");
    }

    /// Extract selected pixels (or full layer/composite) into a tight Surface for clipboard copy/cut.
    pub fn extract_selected_surface(&self, merged: bool) -> (Surface, IntRect) {
        let src = if merged {
            &self.composite
        } else {
            &self.active_layer_ref().surface
        };
        let bounds = self
            .selection
            .bounds
            .unwrap_or_else(|| IntRect::from_size(self.width, self.height))
            .clamp_to(self.width, self.height);
        if bounds.is_empty() {
            return (Surface::new(1, 1), IntRect::new(0, 0, 1, 1));
        }
        let mut out = Surface::new(bounds.w as u32, bounds.h as u32);
        for dy in 0..bounds.h as u32 {
            for dx in 0..bounds.w as u32 {
                let sx = bounds.x as u32 + dx;
                let sy = bounds.y as u32 + dy;
                if self.selection.contains(sx, sy) {
                    out.set_pixel(dx, dy, src.get_pixel(sx, sy));
                }
            }
        }
        (out, bounds)
    }
}
