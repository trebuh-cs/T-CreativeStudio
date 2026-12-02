use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use super::animation::{AnimFrame, AnimationState};
use super::color::ColorRgba;
use super::compositor::{Compositor, FloatingOverlay};
use super::history::{DocumentSnapshot, HistorySettings, HistoryStack};
use super::layer::{Layer, LayerKind, ShapeLayerData, TextLayerData};
use super::selection::Selection;
use super::surface::{IntRect, ResampleMethod, Surface};
use super::timelapse::TimelapseRecorder;
use crate::effects::EffectConfig;

static NEXT_DOC_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideAxis {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy)]
pub struct Guide {
    pub axis: GuideAxis,
    /// Position in canvas pixel coordinates (Y for Horizontal, X for Vertical)
    pub pos: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignKind {
    Left,
    CenterH,
    Right,
    Top,
    CenterV,
    Bottom,
}

#[derive(Clone)]
pub struct ViewportState {
    pub zoom: f32,
    pub pan: [f32; 2],
    /// Smooth animated zoom/pan targets (when `Some`, eases toward target at 60-144Hz then sleeps at 0% CPU!)
    pub target_zoom: Option<f32>,
    pub target_pan: Option<[f32; 2]>,
    pub fit_requested: bool,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: [0.0, 0.0],
            target_zoom: None,
            target_pan: None,
            fit_requested: true,
        }
    }
}

impl ViewportState {
    pub fn animate_to(&mut self, zoom: f32, pan: [f32; 2]) {
        self.target_zoom = Some(zoom.clamp(0.05, 32.0));
        self.target_pan = Some(pan);
    }

    /// Step smooth viewport animation; returns true if still animating (needs repaint).
    pub fn step_animation(&mut self, dt: f32) -> bool {
        let mut moving = false;
        let alpha = (1.0 - (-dt * 18.0).exp()).clamp(0.08, 1.0);
        if let Some(tz) = self.target_zoom {
            if (tz - self.zoom).abs() < 0.002 {
                self.zoom = tz;
                self.target_zoom = None;
            } else {
                self.zoom += (tz - self.zoom) * alpha;
                moving = true;
            }
        }
        if let Some(tp) = self.target_pan {
            let d = (tp[0] - self.pan[0]).hypot(tp[1] - self.pan[1]);
            if d < 0.5 {
                self.pan = tp;
                self.target_pan = None;
            } else {
                self.pan[0] += (tp[0] - self.pan[0]) * alpha;
                self.pan[1] += (tp[1] - self.pan[1]) * alpha;
                moving = true;
            }
        }
        moving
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
    pub history_settings: HistorySettings,
    pub dirty_saved: bool,

    pub composite: Surface,
    /// Optional composite blended with Onion Skin ghosts (kept separate from `composite` so eyedropper/timelapse stay pure!)
    pub onion_composite: Option<Surface>,
    pub dirty_rect: Option<IntRect>,
    pub composite_revision: u64,
    pub overlay: Option<FloatingOverlay>,
    pub viewport: ViewportState,

    /// Draggable ruler guides & smart snapping
    pub guides: Vec<Guide>,
    pub show_guides: bool,
    pub snap_to_guides: bool,

    /// Feature #10: Quick Mask Mode (paint selection mask with ruby-red overlay)
    pub quick_mask_mode: bool,
    /// Feature #12: Seamless Tile / Wrap-Around Mode (3x3 viewport tiling + modulo stroke wrap)
    pub seamless_tile_mode: bool,
    /// Feature #11: Full multi-layer Frame-by-Frame Animation Studio
    pub animation: AnimationState,
    /// Feature #13: Background Timelapse Speedpaint Recorder
    pub timelapse: TimelapseRecorder,
}

impl Document {
    fn build_document(
        title: String,
        width: u32,
        height: u32,
        layers: Vec<Layer>,
        path: Option<PathBuf>,
        init_action: &str,
    ) -> Self {
        let selection = Selection::new(width, height);
        let composite = Compositor::flatten(&layers, width, height);
        let thumb = composite.make_thumbnail(64);
        // Leave `frames[0].layers` empty for single-frame documents so we don't permanently double RGBA RAM!
        // `sync_active_to_frame()` populates it automatically whenever a 2nd frame is added or exported.
        let mut animation = AnimationState::new(Vec::new(), 0, width, height);
        if let Some(f0) = animation.frames.first_mut() {
            f0.thumb = composite.make_thumbnail(54);
        }
        let snapshot = DocumentSnapshot::capture(
            width,
            height,
            0,
            &layers,
            &selection,
            Some(&animation),
            None,
        );
        let history = HistoryStack::new(init_action, snapshot, thumb);
        let mut timelapse = TimelapseRecorder::default();
        timelapse.record(&composite, init_action);

        Self {
            id: NEXT_DOC_ID.fetch_add(1, Ordering::Relaxed),
            title,
            file_path: path,
            width,
            height,
            layers,
            active_layer: 0,
            selection,
            history,
            history_settings: HistorySettings::default(),
            dirty_saved: false,
            composite,
            onion_composite: None,
            dirty_rect: None,
            composite_revision: 1,
            overlay: None,
            viewport: ViewportState::default(),
            guides: Vec::new(),
            show_guides: true,
            snap_to_guides: true,
            quick_mask_mode: false,
            seamless_tile_mode: false,
            animation,
            timelapse,
        }
    }

    pub fn new_blank(title: impl Into<String>, width: u32, height: u32, bg: ColorRgba) -> Self {
        let w = width.clamp(1, 16384);
        let h = height.clamp(1, 16384);
        let bg_layer = Layer::new_filled("Background", w, h, bg);
        Self::build_document(title.into(), w, h, vec![bg_layer], None, "New Image")
    }

    pub fn from_surface(title: impl Into<String>, surface: Surface, path: Option<PathBuf>) -> Self {
        let w = surface.width;
        let h = surface.height;
        let bg_layer = Layer::from_surface("Background", surface);
        Self::build_document(title.into(), w, h, vec![bg_layer], path, "Open Image")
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
        Self::build_document(title.into(), width, height, layers, path, "Open Project")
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

    /// Returns the display surface (with Onion Skinning blended when active, or pure `composite`).
    #[inline]
    pub fn display_composite(&self) -> &Surface {
        self.onion_composite.as_ref().unwrap_or(&self.composite)
    }

    pub fn update_composite(&mut self) {
        if self.composite.width != self.width || self.composite.height != self.height {
            self.composite = Surface::new(self.width, self.height);
            self.dirty_rect = Some(IntRect::from_size(self.width, self.height));
        }
        if let Some(rect) = self.dirty_rect.take() {
            // Ensure styled caches are warm before parallel compositing
            let mut style_needed_full = false;
            for l in &mut self.layers {
                if l.visible && l.style.is_active() {
                    let was_cached = l.styled_cache.is_some();
                    l.ensure_styled_surface();
                    if !was_cached {
                        style_needed_full = true;
                    }
                }
            }
            let effective_rect = if style_needed_full {
                IntRect::from_size(self.width, self.height)
            } else {
                rect
            };
            Compositor::composite_region(
                &self.layers,
                &mut self.composite,
                effective_rect,
                self.overlay.as_ref(),
            );
            // Update onion-skin display surface if Onion Skinning is enabled
            if self.animation.onion_skin && self.animation.frames.len() > 1 && !self.animation.playing {
                self.onion_composite = Some(self.animation.blend_onion_skin(
                    &self.composite,
                    self.width,
                    self.height,
                ));
            } else {
                self.onion_composite = None;
            }
            self.composite_revision = self.composite_revision.wrapping_add(1);
        }
    }

    pub fn push_history(&mut self, action_name: impl Into<String>) {
        let name = action_name.into();
        self.update_composite();
        // Only mirror active layers into `animation.frames` for multi-frame animations!
        // Avoids permanently doubling uncompressed layer RAM & cloning every RGBA layer on every brush stroke!
        if self.animation.frames.len() > 1 {
            self.sync_active_to_frame();
        }
        let snap = DocumentSnapshot::capture(
            self.width,
            self.height,
            self.active_layer,
            &self.layers,
            &self.selection,
            Some(&self.animation),
            self.history.current_snapshot(),
        );
        let thumb = self.composite.make_thumbnail(64);
        self.history
            .push_with_settings(&name, snap, thumb, &self.history_settings, false);
        self.timelapse.record(&self.composite, &name);
        self.dirty_saved = true;
    }

    fn apply_snapshot(&mut self, snap: DocumentSnapshot) {
        let (w, h, active, layers, selection, cur_frame, restored_frames, restored_base) = snap.restore();
        self.width = w;
        self.height = h;
        self.active_layer = active;
        self.layers = layers;
        self.selection = selection;
        self.overlay = None;
        self.animation.playing = false;
        if let Some(frames) = restored_frames {
            self.animation.frames = frames;
            self.animation.current_frame = cur_frame.min(self.animation.frames.len().saturating_sub(1));
        } else {
            self.animation.frames = vec![AnimFrame::from_layers(
                "Frame 1",
                Vec::new(),
                self.active_layer,
                w,
                h,
            )];
            self.animation.current_frame = 0;
        }
        if let Some(bl) = restored_base {
            self.animation.set_base_layers(bl, w, h);
        } else {
            self.animation.clear_base_layers();
        }
        self.animation.invalidate_onion_cache();
        self.animation.revision = self.animation.revision.wrapping_add(1);
        self.mark_dirty_all();
        self.update_composite();
        if self.animation.frames.len() > 1 {
            self.sync_active_to_frame();
        }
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

    pub fn jump_history_node(&mut self, node_id: u64) -> bool {
        if let Some(snap) = self.history.jump_to_node(node_id).cloned() {
            self.apply_snapshot(snap);
            true
        } else {
            false
        }
    }

    pub fn fork_branch(&mut self, custom_name: Option<String>) -> u64 {
        self.history
            .fork_manual_branch(custom_name, &self.history_settings)
    }

    // --- Animation Studio Multi-Layer Frame & Base Image Operations ---

    pub fn sync_active_to_frame(&mut self) {
        if let Some(frame) = self.animation.frames.get_mut(self.animation.current_frame) {
            frame.layers = self.layers.clone();
            frame.active_layer = self.active_layer;
            frame.thumb = self.composite.make_thumbnail(54);
            self.animation.revision = self.animation.revision.wrapping_add(1);
        }
    }

    pub fn switch_frame(&mut self, idx: usize) {
        if idx >= self.animation.frames.len() || idx == self.animation.current_frame {
            return;
        }
        self.sync_active_to_frame();
        self.animation.current_frame = idx;
        let frame = &self.animation.frames[idx];
        self.layers = frame.layers.clone();
        self.active_layer = frame.active_layer.min(self.layers.len().saturating_sub(1));
        self.overlay = None;
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.update_composite();
    }

    pub fn set_base_from_current_frame(&mut self) {
        self.sync_active_to_frame();
        let base = self.layers.clone();
        self.animation.set_base_layers(base, self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Set Animation Base Image");
    }

    pub fn set_base_from_active_layer(&mut self) {
        self.sync_active_to_frame();
        let base = vec![self.active_layer_ref().clone()];
        self.animation.set_base_layers(base, self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Set Layer as Base Image");
    }

    pub fn clear_base_image(&mut self) {
        self.animation.clear_base_layers();
        self.mark_dirty_all();
        self.push_history("Clear Base Image");
    }

    /// Add a new animation frame starting from the Base Image (if set) + a clean transparent Ink layer on top!
    pub fn add_frame_from_base(&mut self) {
        self.sync_active_to_frame();
        let num = self.animation.frames.len() + 1;
        let mut layers: Vec<Layer> = if let Some(base) = &self.animation.base_layers {
            base.iter()
                .map(|l| {
                    let mut c = l.clone();
                    c.id = super::layer::next_layer_id();
                    c
                })
                .collect()
        } else {
            vec![Layer::new_filled("Background", self.width, self.height, ColorRgba::WHITE)]
        };
        layers.push(Layer::new(format!("Ink {num}"), self.width, self.height));
        let active_idx = layers.len() - 1;
        let frame = AnimFrame::from_layers(format!("Frame {num}"), layers, active_idx, self.width, self.height);
        let insert_at = (self.animation.current_frame + 1).min(self.animation.frames.len());
        self.animation.frames.insert(insert_at, frame);
        self.animation.current_frame = insert_at;
        self.layers = self.animation.frames[insert_at].layers.clone();
        self.active_layer = active_idx;
        self.overlay = None;
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.push_history("Add Frame from Base");
    }

    /// Add a completely empty transparent animation frame (ideal for sprite sheets & transparent overlays).
    pub fn add_empty_transparent_frame(&mut self) {
        self.sync_active_to_frame();
        let num = self.animation.frames.len() + 1;
        let layers = vec![Layer::new(format!("Layer {num}"), self.width, self.height)];
        let frame = AnimFrame::from_layers(format!("Frame {num}"), layers, 0, self.width, self.height);
        let insert_at = (self.animation.current_frame + 1).min(self.animation.frames.len());
        self.animation.frames.insert(insert_at, frame);
        self.animation.current_frame = insert_at;
        self.layers = self.animation.frames[insert_at].layers.clone();
        self.active_layer = 0;
        self.overlay = None;
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.push_history("Add Blank Frame");
    }

    pub fn add_blank_frame(&mut self) {
        if self.animation.new_frame_uses_base && self.animation.base_layers.is_some() {
            self.add_frame_from_base();
            return;
        }
        self.sync_active_to_frame();
        let num = self.animation.frames.len() + 1;
        let layers = vec![
            Layer::new_filled("Background", self.width, self.height, ColorRgba::WHITE),
            Layer::new(format!("Ink {num}"), self.width, self.height),
        ];
        let frame = AnimFrame::from_layers(format!("Frame {num}"), layers, 1, self.width, self.height);
        let insert_at = (self.animation.current_frame + 1).min(self.animation.frames.len());
        self.animation.frames.insert(insert_at, frame);
        self.animation.current_frame = insert_at;
        self.layers = self.animation.frames[insert_at].layers.clone();
        self.active_layer = 1;
        self.overlay = None;
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.push_history("Add Animation Frame");
    }

    pub fn duplicate_frame(&mut self) {
        self.sync_active_to_frame();
        let num = self.animation.frames.len() + 1;
        let mut dup = self.animation.frames[self.animation.current_frame].clone();
        dup.name = format!("Frame {num}");
        for l in &mut dup.layers {
            l.id = super::layer::next_layer_id();
        }
        let insert_at = self.animation.current_frame + 1;
        self.animation.frames.insert(insert_at, dup);
        self.animation.current_frame = insert_at;
        self.layers = self.animation.frames[insert_at].layers.clone();
        self.active_layer = self.animation.frames[insert_at]
            .active_layer
            .min(self.layers.len().saturating_sub(1));
        self.overlay = None;
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.push_history("Duplicate Frame");
    }

    pub fn delete_frame(&mut self, idx: usize) -> bool {
        if self.animation.frames.len() <= 1 || idx >= self.animation.frames.len() {
            return false;
        }
        self.animation.frames.remove(idx);
        let new_idx = self
            .animation
            .current_frame
            .min(self.animation.frames.len() - 1);
        self.animation.current_frame = new_idx;
        let frame = &self.animation.frames[new_idx];
        self.layers = frame.layers.clone();
        self.active_layer = frame.active_layer.min(self.layers.len().saturating_sub(1));
        self.overlay = None;
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.push_history("Delete Frame");
        true
    }

    pub fn move_frame(&mut self, from: usize, to: usize) {
        let len = self.animation.frames.len();
        if from == to || from >= len || to >= len {
            return;
        }
        self.sync_active_to_frame();
        let f = self.animation.frames.remove(from);
        self.animation.frames.insert(to, f);
        self.animation.current_frame = to;
        // Reload moved frame's layers BEFORE push_history() so sync_active_to_frame() doesn't overwrite it!
        let frame = &self.animation.frames[to];
        self.layers = frame.layers.clone();
        self.active_layer = frame.active_layer.min(self.layers.len().saturating_sub(1));
        self.overlay = None;
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.push_history("Reorder Frame");
    }

    pub fn reverse_frames(&mut self) {
        if self.animation.frames.len() <= 1 {
            return;
        }
        self.sync_active_to_frame();
        self.animation.frames.reverse();
        let len = self.animation.frames.len();
        self.animation.current_frame = len - 1 - self.animation.current_frame;
        let frame = &self.animation.frames[self.animation.current_frame];
        self.layers = frame.layers.clone();
        self.active_layer = frame.active_layer.min(self.layers.len().saturating_sub(1));
        self.animation.invalidate_onion_cache();
        self.mark_dirty_all();
        self.push_history("Reverse Animation Frames");
    }

    /// Step animation playback by `dt` seconds; switches active frame when due. Returns true if playing.
    pub fn step_animation(&mut self, dt: f64) -> bool {
        if let Some(next_idx) = self.animation.step_playback(dt) {
            // Fast switch during playback without re-compressing thumbnails every tick
            if let Some(cur) = self.animation.frames.get_mut(self.animation.current_frame) {
                cur.layers = self.layers.clone();
                cur.active_layer = self.active_layer;
            }
            self.animation.current_frame = next_idx;
            let frame = &self.animation.frames[next_idx];
            self.layers = frame.layers.clone();
            self.active_layer = frame.active_layer.min(self.layers.len().saturating_sub(1));
            self.mark_dirty_all();
            self.update_composite();
        }
        self.animation.playing
    }

    pub fn add_adjustment_layer(&mut self, cfg: EffectConfig) {
        let layer = Layer::new_adjustment_layer(self.width, self.height, cfg);
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, layer);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Add Adjustment Layer");
    }

    // --- Layer operations (including Groups, Masks, Clipping, Smart Layers & Drag Reorder) ---

    pub fn add_layer(&mut self) {
        let count = self.layers.len() + 1;
        let mut new_layer = Layer::new(format!("Layer {count}"), self.width, self.height);
        // Inherit group if active layer is a group or inside one
        let cur = self.active_layer_ref();
        new_layer.group_id = if cur.is_group() {
            Some(cur.id)
        } else {
            cur.group_id
        };
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, new_layer);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Add New Layer");
    }

    pub fn add_group(&mut self) {
        let grp_num = self.layers.iter().filter(|l| l.is_group()).count() + 1;
        let grp = Layer::new_group(format!("Group {grp_num}"), self.width, self.height);
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, grp);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Add Layer Group");
    }

    pub fn add_text_layer(&mut self, data: TextLayerData) {
        let preview_name: String = data.text.lines().next().unwrap_or("Text").chars().take(18).collect();
        let name = if preview_name.is_empty() {
            "Text Layer".to_string()
        } else {
            format!("Text: {preview_name}")
        };
        let layer = Layer::new_text_layer(name, self.width, self.height, data);
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, layer);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Add Text Layer");
    }

    pub fn add_shape_layer(&mut self, data: ShapeLayerData) {
        let name = format!("Shape: {}", data.kind.name());
        let layer = Layer::new_shape_layer(name, self.width, self.height, data);
        let insert_at = (self.active_layer + 1).min(self.layers.len());
        self.layers.insert(insert_at, layer);
        self.active_layer = insert_at;
        self.mark_dirty_all();
        self.push_history("Add Shape Layer");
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
        let removed_id = self.layers[self.active_layer].id;
        let was_group = self.layers[self.active_layer].is_group();
        self.layers.remove(self.active_layer);
        if was_group {
            for l in &mut self.layers {
                if l.group_id == Some(removed_id) {
                    l.group_id = None;
                }
            }
        }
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
        let up = &self.layers[self.active_layer];
        let lo = &self.layers[self.active_layer - 1];
        if up.is_group() || lo.is_group() || up.is_scene3d() || lo.is_scene3d() || up.is_video() || lo.is_video() {
            return false;
        }
        let mut upper = self.layers.remove(self.active_layer);
        let lower_idx = self.active_layer - 1;
        let lower = &mut self.layers[lower_idx];
        lower.ensure_styled_surface();
        upper.ensure_styled_surface();
        let mut merged = Surface::new(self.width, self.height);
        let pair = [lower.clone(), upper];
        Compositor::composite_region(&pair, &mut merged, IntRect::from_size(self.width, self.height), None);
        lower.surface = merged;
        lower.opacity = 255;
        lower.kind = LayerKind::Raster;
        lower.style = Default::default();
        lower.mask = None;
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

    /// Drag-and-drop reorder layer from `from_idx` to `to_idx`.
    pub fn move_layer_to(&mut self, from_idx: usize, to_idx: usize) {
        if from_idx == to_idx || from_idx >= self.layers.len() || to_idx >= self.layers.len() {
            return;
        }
        let layer = self.layers.remove(from_idx);
        let insert_idx = to_idx.min(self.layers.len());
        self.layers.insert(insert_idx, layer);
        self.active_layer = insert_idx;
        self.mark_dirty_all();
        self.push_history("Reorder Layer");
    }

    pub fn flatten(&mut self) {
        if self.layers.len() <= 1 && !self.layers[0].style.is_active() && self.layers[0].mask.is_none() {
            return;
        }
        let flat = Compositor::flatten(&self.layers, self.width, self.height);
        self.layers = vec![Layer::from_surface("Background", flat)];
        self.active_layer = 0;
        self.mark_dirty_all();
        self.push_history("Flatten");
    }

    /// Feature #10: Smart Align active layer content (or smart text/shape) within canvas!
    pub fn align_active_layer(&mut self, align: AlignKind) {
        let w = self.width as i32;
        let h = self.height as i32;
        let layer = self.active_layer_mut();
        if layer.is_group() {
            return;
        }
        // Compute tight non-transparent bounding box of active layer
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = -1i32;
        let mut max_y = -1i32;
        for y in 0..layer.surface.height as i32 {
            for x in 0..layer.surface.width as i32 {
                if layer.surface.get_pixel(x as u32, y as u32)[3] > 0 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }
        if max_x < min_x || max_y < min_y {
            return;
        }
        let bw = max_x - min_x + 1;
        let bh = max_y - min_y + 1;
        let (dx, dy) = match align {
            AlignKind::Left => (-min_x, 0),
            AlignKind::CenterH => ((w - bw) / 2 - min_x, 0),
            AlignKind::Right => (w - bw - min_x, 0),
            AlignKind::Top => (0, -min_y),
            AlignKind::CenterV => (0, (h - bh) / 2 - min_y),
            AlignKind::Bottom => (0, h - bh - min_y),
        };
        if dx == 0 && dy == 0 {
            return;
        }
        match &mut layer.kind {
            LayerKind::Text(td) => {
                td.pos[0] += dx as f32;
                td.pos[1] += dy as f32;
                layer.rerender_smart();
            }
            LayerKind::Shape(sd) => {
                sd.rect[0] += dx as f32;
                sd.rect[1] += dy as f32;
                sd.rect[2] += dx as f32;
                sd.rect[3] += dy as f32;
                layer.rerender_smart();
            }
            _ => {
                let mut shifted = Surface::new(layer.surface.width, layer.surface.height);
                shifted.blit_overwrite(&layer.surface, dx, dy);
                layer.surface = shifted;
                layer.mark_modified();
            }
        }
        self.mark_dirty_all();
        self.push_history("Align Layer");
    }

    // --- Image-wide geometry operations (applied consistently across ALL animation frames & Base Image!) ---

    fn transform_other_frames_and_base<F>(&mut self, mut f: F, new_w: u32, new_h: u32)
    where
        F: FnMut(&mut [Layer]),
    {
        let cur = self.animation.current_frame;
        for (idx, frame) in self.animation.frames.iter_mut().enumerate() {
            if idx != cur {
                f(&mut frame.layers);
                frame.refresh_thumb(new_w, new_h);
            }
        }
        if let Some(base) = &mut self.animation.base_layers {
            f(base);
            let flat = Compositor::flatten(base, new_w, new_h);
            self.animation.base_thumb = Some(flat.make_thumbnail(40));
        }
        self.animation.invalidate_onion_cache();
        self.animation.revision = self.animation.revision.wrapping_add(1);
    }

    pub fn crop_to_selection(&mut self) -> bool {
        let Some(bounds) = self.selection.bounds else {
            return false;
        };
        let r = bounds.clamp_to(self.width, self.height);
        if r.is_empty() {
            return false;
        }
        let old_w = self.width as usize;
        let crop_layers = |layers: &mut [Layer]| {
            for layer in layers {
                layer.surface = layer.surface.copy_rect(r);
                if let Some(m) = &layer.mask {
                    let mut nm = vec![0u8; (r.w as usize) * (r.h as usize)];
                    for dy in 0..r.h as usize {
                        let src_start = (r.y as usize + dy) * old_w + r.x as usize;
                        let dst_start = dy * (r.w as usize);
                        nm[dst_start..dst_start + r.w as usize]
                            .copy_from_slice(&m[src_start..src_start + r.w as usize]);
                    }
                    layer.mask = Some(nm);
                }
                layer.rasterize();
                layer.mark_modified();
            }
        };
        crop_layers(&mut self.layers);
        let nw = r.w as u32;
        let nh = r.h as u32;
        self.transform_other_frames_and_base(crop_layers, nw, nh);
        self.width = nw;
        self.height = nh;
        // Offset ruler guides by (-r.x, -r.y) and drop guides outside the cropped region!
        for g in &mut self.guides {
            match g.axis {
                GuideAxis::Vertical => g.pos -= r.x as f32,
                GuideAxis::Horizontal => g.pos -= r.y as f32,
            }
        }
        self.guides.retain(|g| match g.axis {
            GuideAxis::Vertical => g.pos >= 0.0 && g.pos <= nw as f32,
            GuideAxis::Horizontal => g.pos >= 0.0 && g.pos <= nh as f32,
        });
        self.selection.resize_empty(self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Crop to Selection");
        true
    }

    pub fn resize_image(&mut self, new_w: u32, new_h: u32, method: ResampleMethod) {
        let w = new_w.clamp(1, 16384);
        let h = new_h.clamp(1, 16384);
        let old_w = self.width;
        let old_h = self.height;
        let resize_layers = |layers: &mut [Layer]| {
            for layer in layers {
                layer.surface = layer.surface.resize(w, h, method);
                if let Some(m) = &layer.mask {
                    let mut mask_surf = Surface::new(old_w, old_h);
                    for (i, &v) in m.iter().enumerate() {
                        mask_surf.data[i * 4 + 3] = v;
                    }
                    let resized = mask_surf.resize(w, h, method);
                    layer.mask = Some(resized.data.chunks_exact(4).map(|p| p[3]).collect());
                }
                layer.rasterize();
                layer.mark_modified();
            }
        };
        resize_layers(&mut self.layers);
        self.transform_other_frames_and_base(resize_layers, w, h);
        self.width = w;
        self.height = h;
        self.selection.resize_empty(w, h);
        self.mark_dirty_all();
        self.push_history("Resize Image");
    }

    pub fn resize_canvas(&mut self, new_w: u32, new_h: u32, anchor_x: i32, anchor_y: i32, bg: ColorRgba) {
        let w = new_w.clamp(1, 16384);
        let h = new_h.clamp(1, 16384);
        let old_w = self.width;
        let old_h = self.height;
        let ox = match anchor_x {
            -1 => 0,
            1 => w as i32 - old_w as i32,
            _ => (w as i32 - old_w as i32) / 2,
        };
        let oy = match anchor_y {
            -1 => 0,
            1 => h as i32 - old_h as i32,
            _ => (h as i32 - old_h as i32) / 2,
        };
        let canvas_layers = |layers: &mut [Layer]| {
            for (idx, layer) in layers.iter_mut().enumerate() {
                let fill = if idx == 0 { bg } else { ColorRgba::TRANSPARENT };
                layer.surface = layer.surface.resize_canvas(w, h, ox, oy, fill);
                if let Some(m) = &layer.mask {
                    let mut nm = vec![255u8; (w as usize) * (h as usize)];
                    for sy in 0..old_h as i32 {
                        let dy = sy + oy;
                        if dy < 0 || dy >= h as i32 {
                            continue;
                        }
                        for sx in 0..old_w as i32 {
                            let dx = sx + ox;
                            if dx >= 0 && dx < w as i32 {
                                nm[dy as usize * w as usize + dx as usize] =
                                    m[sy as usize * old_w as usize + sx as usize];
                            }
                        }
                    }
                    layer.mask = Some(nm);
                }
                layer.rasterize();
                layer.mark_modified();
            }
        };
        canvas_layers(&mut self.layers);
        self.transform_other_frames_and_base(canvas_layers, w, h);
        self.width = w;
        self.height = h;
        self.selection.resize_empty(w, h);
        self.mark_dirty_all();
        self.push_history("Canvas Size");
    }

    pub fn flip_horizontal(&mut self) {
        let op = |layers: &mut [Layer]| {
            for layer in layers {
                layer.surface.flip_horizontal();
                layer.rasterize();
                layer.mark_modified();
            }
        };
        op(&mut self.layers);
        self.transform_other_frames_and_base(op, self.width, self.height);
        self.selection.clear();
        self.mark_dirty_all();
        self.push_history("Flip Horizontal");
    }

    pub fn flip_vertical(&mut self) {
        let op = |layers: &mut [Layer]| {
            for layer in layers {
                layer.surface.flip_vertical();
                layer.rasterize();
                layer.mark_modified();
            }
        };
        op(&mut self.layers);
        self.transform_other_frames_and_base(op, self.width, self.height);
        self.selection.clear();
        self.mark_dirty_all();
        self.push_history("Flip Vertical");
    }

    pub fn rotate_90_cw(&mut self) {
        let op = |layers: &mut [Layer]| {
            for layer in layers {
                layer.surface = layer.surface.rotate_90_cw();
                layer.mask = None;
                layer.rasterize();
                layer.mark_modified();
            }
        };
        op(&mut self.layers);
        std::mem::swap(&mut self.width, &mut self.height);
        self.transform_other_frames_and_base(op, self.width, self.height);
        self.selection.resize_empty(self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Rotate 90° Clockwise");
    }

    pub fn rotate_90_ccw(&mut self) {
        let op = |layers: &mut [Layer]| {
            for layer in layers {
                layer.surface = layer.surface.rotate_90_ccw();
                layer.mask = None;
                layer.rasterize();
                layer.mark_modified();
            }
        };
        op(&mut self.layers);
        std::mem::swap(&mut self.width, &mut self.height);
        self.transform_other_frames_and_base(op, self.width, self.height);
        self.selection.resize_empty(self.width, self.height);
        self.mark_dirty_all();
        self.push_history("Rotate 90° Counter-Clockwise");
    }

    pub fn rotate_180(&mut self) {
        let op = |layers: &mut [Layer]| {
            for layer in layers {
                layer.surface = layer.surface.rotate_180();
                layer.rasterize();
                layer.mark_modified();
            }
        };
        op(&mut self.layers);
        self.transform_other_frames_and_base(op, self.width, self.height);
        self.selection.clear();
        self.mark_dirty_all();
        self.push_history("Rotate 180°");
    }

    /// Erase selected pixels (honors soft feathered selection alpha!)
    pub fn erase_selection(&mut self) {
        let sel = self.selection.clone();
        let layer = self.active_layer_mut();
        layer.rasterize();
        if let Some(mask) = &sel.mask {
            for y in 0..layer.surface.height {
                let row = (y as usize) * (layer.surface.width as usize);
                for x in 0..layer.surface.width {
                    let s = mask[row + x as usize];
                    if s == 255 {
                        layer.surface.set_pixel(x, y, [0, 0, 0, 0]);
                    } else if s > 0 {
                        let mut px = layer.surface.get_pixel(x, y);
                        px[3] = ((px[3] as u32 * (255 - s) as u32 + 127) / 255) as u8;
                        layer.surface.set_pixel(x, y, px);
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

    /// Fill selected pixels (honors soft feathered selection alpha!)
    pub fn fill_selection(&mut self, color: ColorRgba) {
        let sel = self.selection.clone();
        let px = color.to_array();
        let layer = self.active_layer_mut();
        layer.rasterize();
        if let Some(mask) = &sel.mask {
            for y in 0..layer.surface.height {
                let row = (y as usize) * (layer.surface.width as usize);
                for x in 0..layer.surface.width {
                    let s = mask[row + x as usize];
                    if s == 255 {
                        layer.surface.set_pixel(x, y, px);
                    } else if s > 0 {
                        let a = ((px[3] as u32 * s as u32 + 127) / 255) as u8;
                        layer.surface.blend_pixel(x, y, [px[0], px[1], px[2], a]);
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
                let s = self.selection.alpha_at(sx, sy);
                if s > 0 {
                    let mut p = src.get_pixel(sx, sy);
                    if s < 255 {
                        p[3] = ((p[3] as u32 * s as u32 + 127) / 255) as u8;
                    }
                    out.set_pixel(dx, dy, p);
                }
            }
        }
        (out, bounds)
    }

    /// Snap a canvas coordinate to active guides & canvas edges/center if `snap_to_guides` is enabled.
    pub fn snap_point(&self, pt: [f32; 2], threshold_px: f32) -> ([f32; 2], Option<f32>, Option<f32>) {
        if !self.snap_to_guides {
            return (pt, None, None);
        }
        let mut out = pt;
        let mut snapped_x: Option<f32> = None;
        let mut snapped_y: Option<f32> = None;

        // Canvas edges + center + user guides
        let mut xs = vec![0.0, self.width as f32 * 0.5, self.width as f32];
        let mut ys = vec![0.0, self.height as f32 * 0.5, self.height as f32];
        if self.show_guides {
            for g in &self.guides {
                match g.axis {
                    GuideAxis::Vertical => xs.push(g.pos),
                    GuideAxis::Horizontal => ys.push(g.pos),
                }
            }
        }

        let mut best_dx = threshold_px;
        for gx in xs {
            let d = (pt[0] - gx).abs();
            if d < best_dx {
                best_dx = d;
                out[0] = gx;
                snapped_x = Some(gx);
            }
        }
        let mut best_dy = threshold_px;
        for gy in ys {
            let d = (pt[1] - gy).abs();
            if d < best_dy {
                best_dy = d;
                out[1] = gy;
                snapped_y = Some(gy);
            }
        }
        (out, snapped_x, snapped_y)
    }
}
