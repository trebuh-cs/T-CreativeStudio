use egui::{pos2, vec2, Color32, ColorImage, ComboBox, Pos2, RichText, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, Window};

use crate::app::{AppAction, PaintItApp};
use crate::effects::{adjustments, CurveChannel, DitherMode, EffectConfig};
use crate::engine::{BlendMode, ColorRgba, Compositor, FloatingOverlay, LayerKind, LayerStyle, ResampleMethod, Selection, SelectionCombineMode, Surface};
use crate::io::{self, ExportFormat};

use super::{TPX_EMERALD, TPX_MINT};

#[derive(Clone)]
pub struct NewImageDialog {
    pub width: u32,
    pub height: u32,
    pub bg_mode: NewBgMode,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum NewBgMode {
    White,
    Transparent,
    Black,
    Primary,
    Secondary,
}

#[derive(Clone)]
pub struct ResizeDialog {
    pub width: u32,
    pub height: u32,
    pub orig_w: u32,
    pub orig_h: u32,
    pub maintain_aspect: bool,
    pub by_percent: bool,
    pub percent: f32,
    pub method: ResampleMethod,
}

#[derive(Clone)]
pub struct CanvasSizeDialog {
    pub width: u32,
    pub height: u32,
    pub anchor_x: i32,
    pub anchor_y: i32,
    pub bg_mode: NewBgMode,
}

#[derive(Clone)]
pub struct LayerPropsDialog {
    pub layer_index: usize,
    pub name: String,
    pub visible: bool,
    pub blend_mode: BlendMode,
    pub opacity: u8,
    pub orig_name: String,
    pub orig_visible: bool,
    pub orig_blend_mode: BlendMode,
    pub orig_opacity: u8,
}

/// Feature #2: Non-Destructive Layer Styles Dialog (Drop Shadow, Outer Glow, Stroke, Bevel)
#[derive(Clone)]
pub struct LayerStylesDialog {
    pub layer_index: usize,
    pub style: LayerStyle,
    pub orig_style: LayerStyle,
}

/// Feature #5: Refine Selection Dialog (Feather, Expand/Contract, Smooth, Border)
#[derive(Clone)]
pub struct RefineSelectionDialog {
    pub feather: f32,
    pub expand_contract: i32,
    pub smooth: u32,
    pub border_width: u32,
    pub orig_selection: Selection,
}

/// Feature #13: Smart Export Dialog with Live File-Size Estimation & Scale Multiplier
#[derive(Clone)]
pub struct ExportDialog {
    pub format: ExportFormat,
    pub quality: u8,
    pub scale: f32,
    pub estimated_bytes: Option<usize>,
    pub dirty_estimate: bool,
}

/// Feature #12: Live-Preview Adjustments & Effects Dialog with Split-Screen Before/After!
/// Also supports live non-destructive editing of `LayerKind::Adjustment` layers!
#[derive(Clone)]
pub struct EffectDialogState {
    pub config: EffectConfig,
    pub initial_config: EffectConfig,
    pub source_surface: Surface,
    pub target_layer_index: usize,
    pub editing_adjustment_layer: bool,
    pub histogram: [f32; 256],
    pub split_preview: bool,
    pub split_ratio: f32,
    pub dirty_preview: bool,
}

/// Feature #10: Color Range Selection Dialog!
#[derive(Clone)]
pub struct ColorRangeDialog {
    pub target_color: ColorRgba,
    pub fuzziness: f32,
    pub invert: bool,
    pub orig_selection: Selection,
    pub dirty: bool,
}

/// Feature #13: Timelapse Speedpaint Player & GIF Export Dialog!
pub struct TimelapseDialog {
    pub frame_idx: usize,
    pub playing: bool,
    pub fps: f32,
    pub accum: f64,
    pub preview_tex: Option<(usize, TextureHandle, String)>,
}

/// Feature #11: Game Sprite Sheet PNG Export Dialog!
#[derive(Clone)]
pub struct SpriteSheetDialog {
    pub columns: u32,
    pub padding: u32,
}

#[derive(Clone)]
pub struct JpegQualityDialog {
    pub path: std::path::PathBuf,
    pub quality: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoExportFormat {
    Mp4,
    Avi,
    Gif,
}

impl VideoExportFormat {
    pub const ALL: [Self; 3] = [Self::Mp4, Self::Avi, Self::Gif];
    pub fn name(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4 (Native H.264 + AAC)",
            Self::Avi => "AVI (Pure Rust MJPEG)",
            Self::Gif => "Animated GIF",
        }
    }
    pub fn ext(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Avi => "avi",
            Self::Gif => "gif",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoExportPreset {
    DraftFast,
    Balanced,
    HighCrisp,
    UltraStudio,
}

impl VideoExportPreset {
    pub const ALL: [Self; 4] = [
        Self::DraftFast,
        Self::Balanced,
        Self::HighCrisp,
        Self::UltraStudio,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::DraftFast => "Draft (Fastest)",
            Self::Balanced => "Balanced",
            Self::HighCrisp => "High (Crisp)",
            Self::UltraStudio => "Ultra (2x2 SSAA)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoExportRes {
    MatchCanvas,
    P720,
    P1080,
    P1440,
    Uhd4K,
}

impl VideoExportRes {
    pub const ALL: [Self; 5] = [
        Self::MatchCanvas,
        Self::P720,
        Self::P1080,
        Self::P1440,
        Self::Uhd4K,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::MatchCanvas => "Match Canvas",
            Self::P720 => "720p HD (1280x720)",
            Self::P1080 => "1080p Full HD (1920x1080)",
            Self::P1440 => "1440p QHD (2560x1440)",
            Self::Uhd4K => "4K UHD (3840x2160)",
        }
    }
    pub fn resolve(self, canvas_w: u32, canvas_h: u32) -> (u32, u32) {
        let (w, h) = match self {
            Self::MatchCanvas => (canvas_w, canvas_h),
            Self::P720 => (1280, 720),
            Self::P1080 => (1920, 1080),
            Self::P1440 => (2560, 1440),
            Self::Uhd4K => (3840, 2160),
        };
        // H.264 requires even dimensions
        ((w & !1).max(32), (h & !1).max(32))
    }
}

/// Interactive Video Export Settings Menu (Quality presets, Bitrate slider, Resolution, FPS, 3D SSAA!).
#[derive(Clone)]
pub struct VideoExportDialog {
    pub format: VideoExportFormat,
    pub preset: VideoExportPreset,
    pub resolution: VideoExportRes,
    pub fps: u32,
    pub quality: u8,
    pub aa_3d: u8,
    pub include_audio: bool,
}

impl Default for VideoExportDialog {
    fn default() -> Self {
        Self {
            format: VideoExportFormat::Mp4,
            preset: VideoExportPreset::HighCrisp,
            resolution: VideoExportRes::MatchCanvas,
            fps: 30,
            quality: 88,
            aa_3d: 1,
            include_audio: true,
        }
    }
}

impl VideoExportDialog {
    pub fn apply_preset(&mut self, p: VideoExportPreset) {
        self.preset = p;
        match p {
            VideoExportPreset::DraftFast => {
                self.resolution = VideoExportRes::P720;
                self.fps = 24;
                self.quality = 55;
                self.aa_3d = 0;
            }
            VideoExportPreset::Balanced => {
                self.resolution = VideoExportRes::MatchCanvas;
                self.fps = 30;
                self.quality = 75;
                self.aa_3d = 0;
            }
            VideoExportPreset::HighCrisp => {
                self.resolution = VideoExportRes::MatchCanvas;
                self.fps = 30;
                self.quality = 88;
                self.aa_3d = 1;
            }
            VideoExportPreset::UltraStudio => {
                self.resolution = VideoExportRes::P1080;
                self.fps = 30;
                self.quality = 96;
                self.aa_3d = 2;
            }
        }
    }

    pub fn computed_bitrate_bps(&self, w: u32, h: u32) -> u32 {
        let pixels = (w as f64) * (h as f64);
        let q = (self.quality.clamp(20, 100) as f64) / 100.0;
        let fps_scale = (self.fps.max(12) as f64 / 30.0).clamp(0.5, 2.0);
        // Smooth perceptual curve: ~2.5 Mbps @ 720p Draft -> ~14 Mbps @ 1080p High -> ~32 Mbps @ 4K Ultra
        let bps = pixels * (1.8 + 11.5 * q * q) * fps_scale;
        (bps as u32).clamp(1_000_000, 45_000_000)
    }
}

pub fn render_dialogs(ctx: &egui::Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    render_new_image_dialog(ctx, app, actions);
    render_resize_dialog(ctx, app);
    render_canvas_size_dialog(ctx, app);
    render_layer_props_dialog(ctx, app);
    render_layer_styles_dialog(ctx, app);
    render_refine_selection_dialog(ctx, app);
    render_color_range_dialog(ctx, app);
    render_export_dialog(ctx, app);
    render_video_export_dialog_and_progress(ctx, app);
    render_timelapse_dialog(ctx, app);
    render_spritesheet_dialog(ctx, app);
    render_effect_dialog(ctx, app);
    render_jpeg_dialog(ctx, app);
    render_about_dialog(ctx, app);
    render_paste_expand_dialog(ctx, app);
    render_quit_confirm_dialog(ctx, app);
}

/// Classic Paint.NET "Image is larger than canvas" Paste prompt (`Expand Canvas` / `Keep Canvas Size` / `Cancel`)!
fn render_paste_expand_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some((surf, into_new_layer)) = app.paste_expand_dialog.take() else {
        return;
    };
    let (doc_w, doc_h) = app
        .active_doc()
        .map(|d| (d.width, d.height))
        .unwrap_or((1280, 720));
    let (pw, ph) = (surf.width, surf.height);
    let mut choice: Option<u8> = None; // 1 = Expand, 2 = Keep, 3 = Cancel
    let mut open = true;

    Window::new("Paste — Image Larger Than Canvas")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(370.0);
            ui.label(
                RichText::new(format!(
                    "The clipboard image ({pw} × {ph} px) is larger than the current canvas ({doc_w} × {doc_h} px)."
                ))
                .strong(),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "In both modes, you can immediately scale, move, and rotate the pasted image with 8 side/corner handles!",
                )
                .size(11.0)
                .color(TPX_MINT),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Expand Canvas")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    choice = Some(1);
                }
                if ui.button(RichText::new("Keep Canvas Size").strong()).clicked() {
                    choice = Some(2);
                }
                if ui.button("Cancel").clicked() {
                    choice = Some(3);
                }
            });
        });

    if !open {
        choice = Some(3);
    }
    match choice {
        Some(1) => app.start_paste_surface(surf, into_new_layer, true),
        Some(2) => app.start_paste_surface(surf, into_new_layer, false),
        None => app.paste_expand_dialog = Some((surf, into_new_layer)),
        Some(_) => {}
    }
}

fn bg_mode_color(mode: NewBgMode, primary: ColorRgba, secondary: ColorRgba) -> ColorRgba {
    match mode {
        NewBgMode::White => ColorRgba::WHITE,
        NewBgMode::Transparent => ColorRgba::TRANSPARENT,
        NewBgMode::Black => ColorRgba::BLACK,
        NewBgMode::Primary => primary,
        NewBgMode::Secondary => secondary,
    }
}

fn color_rgb_picker(ui: &mut Ui, label: &str, col: &mut ColorRgba) -> bool {
    let mut c32 = Color32::from_rgb(col.r, col.g, col.b);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        if ui.color_edit_button_srgba(&mut c32).changed() {
            col.r = c32.r();
            col.g = c32.g();
            col.b = c32.b();
            changed = true;
        }
    });
    changed
}

fn render_new_image_dialog(ctx: &egui::Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    let Some(mut dlg) = app.new_image_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut create = false;
    let mut cancel = false;

    Window::new("New Image — T-CreativeStudio")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(RichText::new("Quick Presets:").weak());
            ui.horizontal_wrapped(|ui| {
                for (lbl, w, h) in [
                    ("800×600", 800, 600),
                    ("1280×720", 1280, 720),
                    ("1920×1080", 1920, 1080),
                    ("1024×1024", 1024, 1024),
                    ("2560×1440", 2560, 1440),
                ] {
                    if ui.small_button(lbl).clicked() {
                        dlg.width = w;
                        dlg.height = h;
                    }
                }
            });
            ui.separator();
            egui::Grid::new("new_img_grid").num_columns(2).show(ui, |ui| {
                ui.label("Width (px):");
                ui.add(egui::DragValue::new(&mut dlg.width).range(1..=16384));
                ui.end_row();
                ui.label("Height (px):");
                ui.add(egui::DragValue::new(&mut dlg.height).range(1..=16384));
                ui.end_row();
                ui.label("Background:");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut dlg.bg_mode, NewBgMode::White, "White");
                    ui.selectable_value(&mut dlg.bg_mode, NewBgMode::Transparent, "Transparent");
                    ui.selectable_value(&mut dlg.bg_mode, NewBgMode::Black, "Black");
                    ui.selectable_value(&mut dlg.bg_mode, NewBgMode::Primary, "Primary");
                });
                ui.end_row();
            });

            let mb = (dlg.width as f64 * dlg.height as f64 * 4.0) / (1024.0 * 1024.0);
            ui.label(RichText::new(format!("Uncompressed layer size: {mb:.2} MB")).weak().size(11.0));
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Create").strong().color(TPX_EMERALD)).clicked() {
                    create = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if create {
        let bg = bg_mode_color(dlg.bg_mode, app.primary_color, app.secondary_color);
        actions.push(AppAction::CreateNewDoc(dlg.width, dlg.height, bg));
        app.new_image_dialog = None;
    } else if !open || cancel {
        app.new_image_dialog = None;
    } else {
        app.new_image_dialog = Some(dlg);
    }
}

fn render_resize_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.resize_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;

    Window::new("Resize Image")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut dlg.by_percent, false, "By Absolute Size");
                ui.selectable_value(&mut dlg.by_percent, true, "By Percentage");
            });
            ui.separator();

            if dlg.by_percent {
                if ui.add(egui::Slider::new(&mut dlg.percent, 5.0..=500.0).suffix("%").text("Scale")).changed() {
                    dlg.width = ((dlg.orig_w as f32 * dlg.percent / 100.0).round() as u32).max(1);
                    dlg.height = ((dlg.orig_h as f32 * dlg.percent / 100.0).round() as u32).max(1);
                }
                ui.label(RichText::new(format!("Result: {} × {} px", dlg.width, dlg.height)).weak());
            } else {
                ui.checkbox(&mut dlg.maintain_aspect, "Maintain aspect ratio");
                egui::Grid::new("resize_grid").num_columns(2).show(ui, |ui| {
                    ui.label("Width:");
                    if ui.add(egui::DragValue::new(&mut dlg.width).range(1..=16384)).changed() && dlg.maintain_aspect {
                        let ratio = dlg.orig_h as f64 / dlg.orig_w.max(1) as f64;
                        dlg.height = ((dlg.width as f64 * ratio).round() as u32).max(1);
                    }
                    ui.end_row();
                    ui.label("Height:");
                    if ui.add(egui::DragValue::new(&mut dlg.height).range(1..=16384)).changed() && dlg.maintain_aspect {
                        let ratio = dlg.orig_w as f64 / dlg.orig_h.max(1) as f64;
                        dlg.width = ((dlg.height as f64 * ratio).round() as u32).max(1);
                    }
                    ui.end_row();
                });
            }

            ui.horizontal(|ui| {
                ui.label("Resampling:");
                ComboBox::from_id_salt("resize_method")
                    .selected_text(dlg.method.name())
                    .show_ui(ui, |ui| {
                        for m in ResampleMethod::ALL {
                            ui.selectable_value(&mut dlg.method, m, m.name());
                        }
                    });
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("OK").strong().color(TPX_EMERALD)).clicked() {
                    apply = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if apply {
        if let Some(doc) = app.active_doc_mut() {
            doc.resize_image(dlg.width, dlg.height, dlg.method);
            doc.viewport.fit_requested = true;
        }
        app.resize_dialog = None;
    } else if !open || cancel {
        app.resize_dialog = None;
    } else {
        app.resize_dialog = Some(dlg);
    }
}

fn render_canvas_size_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.canvas_size_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut apply = false;
    let mut cancel = false;

    Window::new("Canvas Size")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("canvas_sz_grid").num_columns(2).show(ui, |ui| {
                ui.label("New Width:");
                ui.add(egui::DragValue::new(&mut dlg.width).range(1..=16384));
                ui.end_row();
                ui.label("New Height:");
                ui.add(egui::DragValue::new(&mut dlg.height).range(1..=16384));
                ui.end_row();
            });
            ui.add_space(6.0);
            ui.label("Anchor:");
            egui::Grid::new("anchor_grid").spacing(vec2(3.0, 3.0)).show(ui, |ui| {
                let labels = [["TL", "T", "TR"], ["L", "C", "R"], ["BL", "B", "BR"]];
                for (ry, ay) in [-1, 0, 1].into_iter().enumerate() {
                    for (rx, ax) in [-1, 0, 1].into_iter().enumerate() {
                        let sel = dlg.anchor_x == ax && dlg.anchor_y == ay;
                        if ui.selectable_label(sel, labels[ry][rx]).clicked() {
                            dlg.anchor_x = ax;
                            dlg.anchor_y = ay;
                        }
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label("Fill:");
                ui.selectable_value(&mut dlg.bg_mode, NewBgMode::Transparent, "Transparent");
                ui.selectable_value(&mut dlg.bg_mode, NewBgMode::Secondary, "Secondary");
                ui.selectable_value(&mut dlg.bg_mode, NewBgMode::White, "White");
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("OK").strong().color(TPX_EMERALD)).clicked() {
                    apply = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if apply {
        let fill = bg_mode_color(dlg.bg_mode, app.primary_color, app.secondary_color);
        if let Some(doc) = app.active_doc_mut() {
            doc.resize_canvas(dlg.width, dlg.height, dlg.anchor_x, dlg.anchor_y, fill);
        }
        app.canvas_size_dialog = None;
    } else if !open || cancel {
        app.canvas_size_dialog = None;
    } else {
        app.canvas_size_dialog = Some(dlg);
    }
}

fn render_layer_props_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.layer_props_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut ok = false;
    let mut cancel = false;
    let mut changed = false;

    Window::new("Layer Properties")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            egui::Grid::new("layer_props_grid").num_columns(2).show(ui, |ui| {
                ui.label("Name:");
                if ui.text_edit_singleline(&mut dlg.name).changed() {
                    changed = true;
                }
                ui.end_row();
                ui.label("Visible:");
                if ui.checkbox(&mut dlg.visible, "").changed() {
                    changed = true;
                }
                ui.end_row();
                ui.label("Blend Mode:");
                ComboBox::from_id_salt("layer_props_blend")
                    .selected_text(dlg.blend_mode.name())
                    .show_ui(ui, |ui| {
                        for bm in BlendMode::ALL {
                            if ui.selectable_value(&mut dlg.blend_mode, bm, bm.name()).changed() {
                                changed = true;
                            }
                        }
                    });
                ui.end_row();
                ui.label("Opacity:");
                if ui.add(egui::Slider::new(&mut dlg.opacity, 0..=255)).changed() {
                    changed = true;
                }
                ui.end_row();
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("OK").strong().color(TPX_EMERALD)).clicked() {
                    ok = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if changed {
        if let Some(doc) = app.active_doc_mut() {
            if let Some(l) = doc.layers.get_mut(dlg.layer_index) {
                l.name = dlg.name.clone();
                l.visible = dlg.visible;
                l.blend_mode = dlg.blend_mode;
                l.opacity = dlg.opacity;
                doc.mark_dirty_all();
            }
        }
    }

    if ok {
        if let Some(doc) = app.active_doc_mut() {
            doc.push_history("Layer Properties");
        }
        app.layer_props_dialog = None;
    } else if cancel || !open {
        if let Some(doc) = app.active_doc_mut() {
            if let Some(l) = doc.layers.get_mut(dlg.layer_index) {
                l.name = dlg.orig_name;
                l.visible = dlg.orig_visible;
                l.blend_mode = dlg.orig_blend_mode;
                l.opacity = dlg.orig_opacity;
                doc.mark_dirty_all();
            }
        }
        app.layer_props_dialog = None;
    } else {
        app.layer_props_dialog = Some(dlg);
    }
}

/// Feature #2: Non-Destructive Layer Styles Dialog with real-time live preview!
fn render_layer_styles_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.layer_styles_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut ok = false;
    let mut cancel = false;
    let mut changed = false;

    Window::new("Layer Styles (Non-Destructive fx)")
        .collapsible(false)
        .resizable(false)
        .default_pos(pos2(310.0, 110.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(310.0);

            // Drop Shadow
            changed |= ui
                .checkbox(&mut dlg.style.drop_shadow.enabled, RichText::new("Drop Shadow").strong())
                .changed();
            if dlg.style.drop_shadow.enabled {
                ui.indent("ds_ind", |ui| {
                    changed |= color_rgb_picker(ui, "Color:", &mut dlg.style.drop_shadow.color);
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.drop_shadow.offset_x, -60..=60).text("Offset X")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.drop_shadow.offset_y, -60..=60).text("Offset Y")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.drop_shadow.blur_radius, 0.0..=50.0).text("Blur")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.drop_shadow.opacity, 0..=255).text("Opacity")).changed();
                });
            }
            ui.separator();

            // Outer Glow
            changed |= ui
                .checkbox(&mut dlg.style.outer_glow.enabled, RichText::new("Outer Glow").strong())
                .changed();
            if dlg.style.outer_glow.enabled {
                ui.indent("og_ind", |ui| {
                    changed |= color_rgb_picker(ui, "Color:", &mut dlg.style.outer_glow.color);
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.outer_glow.blur_radius, 1.0..=50.0).text("Radius")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.outer_glow.spread, 0.0..=1.0).text("Spread")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.outer_glow.opacity, 0..=255).text("Opacity")).changed();
                });
            }
            ui.separator();

            // Outer Stroke
            changed |= ui
                .checkbox(&mut dlg.style.stroke.enabled, RichText::new("Stroke / Outline").strong())
                .changed();
            if dlg.style.stroke.enabled {
                ui.indent("st_ind", |ui| {
                    changed |= color_rgb_picker(ui, "Color:", &mut dlg.style.stroke.color);
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.stroke.size, 1..=32).text("Size px")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.stroke.opacity, 0..=255).text("Opacity")).changed();
                });
            }
            ui.separator();

            // Bevel & Emboss
            changed |= ui
                .checkbox(&mut dlg.style.bevel.enabled, RichText::new("Bevel & Emboss").strong())
                .changed();
            if dlg.style.bevel.enabled {
                ui.indent("bv_ind", |ui| {
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.bevel.depth, 1..=20).text("Depth")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.bevel.angle, 0.0..=360.0).suffix("°").text("Light Angle")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.bevel.highlight_opacity, 0..=255).text("Highlight")).changed();
                    changed |= ui.add(egui::Slider::new(&mut dlg.style.bevel.shadow_opacity, 0..=255).text("Shadow")).changed();
                });
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("OK").strong().color(TPX_EMERALD)).clicked() {
                    ok = true;
                }
                if ui.button("Clear All").clicked() {
                    dlg.style = LayerStyle::default();
                    changed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if changed {
        if let Some(doc) = app.active_doc_mut() {
            if let Some(l) = doc.layers.get_mut(dlg.layer_index) {
                l.style = dlg.style.clone();
                l.mark_style_modified();
                doc.mark_dirty_all();
            }
        }
    }

    if ok {
        if let Some(doc) = app.active_doc_mut() {
            doc.push_history("Layer Styles");
        }
        app.layer_styles_dialog = None;
    } else if cancel || !open {
        if let Some(doc) = app.active_doc_mut() {
            if let Some(l) = doc.layers.get_mut(dlg.layer_index) {
                l.style = dlg.orig_style;
                l.mark_style_modified();
                doc.mark_dirty_all();
            }
        }
        app.layer_styles_dialog = None;
    } else {
        app.layer_styles_dialog = Some(dlg);
    }
}

/// Feature #5: Refine Selection Dialog (Feather, Expand/Contract, Smooth, Border)
fn render_refine_selection_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.refine_sel_dialog.take() else {
        return;
    };
    let mut open = true;
    let mut ok = false;
    let mut cancel = false;
    let mut changed = false;

    Window::new("Refine Selection")
        .collapsible(false)
        .resizable(false)
        .default_pos(pos2(320.0, 140.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(280.0);
            changed |= ui.add(egui::Slider::new(&mut dlg.expand_contract, -50..=50).suffix(" px").text("Expand / Contract")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.smooth, 0..=20).text("Smooth")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.border_width, 0..=40).suffix(" px").text("Border Ring")).changed();
            changed |= ui.add(egui::Slider::new(&mut dlg.feather, 0.0..=60.0).suffix(" px").text("Feather (Soft Edge)")).changed();
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Apply").strong().color(TPX_EMERALD)).clicked() {
                    ok = true;
                }
                if ui.button("Reset").clicked() {
                    dlg.feather = 0.0;
                    dlg.expand_contract = 0;
                    dlg.smooth = 0;
                    dlg.border_width = 0;
                    changed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if changed {
        let mut next = dlg.orig_selection.clone();
        if dlg.expand_contract != 0 {
            next.expand_or_contract(dlg.expand_contract);
        }
        if dlg.smooth > 0 {
            next.smooth(dlg.smooth);
        }
        if dlg.border_width > 0 {
            next.border(dlg.border_width);
        }
        if dlg.feather > 0.2 {
            next.feather(dlg.feather);
        }
        if let Some(doc) = app.active_doc_mut() {
            doc.selection = next;
        }
    }

    if ok {
        if let Some(doc) = app.active_doc_mut() {
            doc.push_history("Refine Selection");
        }
        app.refine_sel_dialog = None;
    } else if cancel || !open {
        if let Some(doc) = app.active_doc_mut() {
            doc.selection = dlg.orig_selection;
        }
        app.refine_sel_dialog = None;
    } else {
        app.refine_sel_dialog = Some(dlg);
    }
}

/// Feature #13: Smart Export Dialog with Live File-Size Preview & Scale Multiplier!
fn render_export_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.export_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut do_export = false;
    let mut cancel = false;

    let (doc_w, doc_h, doc_title) = match app.active_doc() {
        Some(d) => (d.width, d.height, d.title.clone()),
        None => {
            app.export_dialog = None;
            return;
        }
    };

    // Recompute live file-size estimate whenever format/quality/scale changes
    if dlg.dirty_estimate {
        if let Some(doc) = app.active_doc() {
            if dlg.format == ExportFormat::Pit {
                let raw_est = (doc.width as usize * doc.height as usize * 4 * doc.layers.len()) / 4;
                dlg.estimated_bytes = Some(raw_est);
            } else if dlg.format == ExportFormat::Svg {
                let svg = crate::tools::vector_logo::export_layers_to_svg(doc.width, doc.height, &doc.layers);
                dlg.estimated_bytes = Some(svg.len());
            } else {
                let mut flat = Compositor::flatten(&doc.layers, doc.width, doc.height);
                if (dlg.scale - 1.0).abs() > 0.01 {
                    let nw = ((flat.width as f32 * dlg.scale).round() as u32).clamp(1, 8192);
                    let nh = ((flat.height as f32 * dlg.scale).round() as u32).clamp(1, 8192);
                    flat = flat.resize(nw, nh, ResampleMethod::Bilinear);
                }
                dlg.estimated_bytes = io::encode_surface_to_bytes(&flat, dlg.format, dlg.quality)
                    .ok()
                    .map(|b| b.len());
            }
        }
        dlg.dirty_estimate = false;
    }

    Window::new("Smart Export — T-CreativeStudio")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(320.0);
            ui.horizontal(|ui| {
                ui.label("Format:");
                ComboBox::from_id_salt("export_fmt_combo")
                    .width(220.0)
                    .selected_text(dlg.format.name())
                    .show_ui(ui, |ui| {
                        for f in ExportFormat::ALL {
                            if ui.selectable_value(&mut dlg.format, f, f.name()).changed() {
                                dlg.dirty_estimate = true;
                            }
                        }
                    });
            });

            if dlg.format == ExportFormat::Jpeg {
                if ui.add(egui::Slider::new(&mut dlg.quality, 10..=100).text("JPEG Quality")).changed() {
                    dlg.dirty_estimate = true;
                }
            }

            if dlg.format != ExportFormat::Pit {
                ui.horizontal(|ui| {
                    ui.label("Scale:");
                    for (lbl, s) in [("0.5x", 0.5f32), ("1x", 1.0), ("2x", 2.0), ("3x", 3.0)] {
                        if ui.selectable_label((dlg.scale - s).abs() < 0.05, lbl).clicked() {
                            dlg.scale = s;
                            dlg.dirty_estimate = true;
                        }
                    }
                });
            }

            let out_w = ((doc_w as f32 * dlg.scale).round() as u32).max(1);
            let out_h = ((doc_h as f32 * dlg.scale).round() as u32).max(1);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Output: {} × {} px", out_w, out_h)).monospace());
                ui.separator();
                if let Some(bytes) = dlg.estimated_bytes {
                    let size_str = if bytes >= 1024 * 1024 {
                        format!("{:.2} MB", bytes as f64 / (1024.0 * 1024.0))
                    } else {
                        format!("{:.1} KB", bytes as f64 / 1024.0)
                    };
                    ui.label(RichText::new(format!("Est. Size: {size_str}")).strong().color(TPX_EMERALD));
                }
            });

            ui.separator();
            let mut do_export_video = false;
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Export Image...").strong().color(TPX_EMERALD)).clicked() {
                    do_export = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Export Video (MP4 / AVI / GIF)...")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    do_export_video = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
            if do_export_video {
                app.export_dialog = None;
                app.export_unified_video();
                return;
            }
        });

    if do_export {
        let stem = doc_title.split('.').next().unwrap_or("Export");
        let default_name = format!("{}.{}", stem, dlg.format.ext());
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Export Image — T-CreativeStudio")
            .set_file_name(&default_name)
            .add_filter(dlg.format.name(), &[dlg.format.ext()])
            .save_file()
        {
            let res = app
                .active_doc()
                .map(|d| io::export_document(d, &path, dlg.format, dlg.quality, dlg.scale));
            match res {
                Some(Ok(bytes)) => {
                    app.set_toast(format!(
                        "Exported {} ({:.1} KB)",
                        path.file_name().and_then(|s| s.to_str()).unwrap_or("file"),
                        bytes as f64 / 1024.0
                    ));
                }
                Some(Err(e)) => app.set_toast(format!("Export failed: {e}")),
                None => {}
            }
        }
        app.export_dialog = None;
    } else if !open || cancel {
        app.export_dialog = None;
    } else {
        app.export_dialog = Some(dlg);
    }
}

fn render_effect_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.effect_dialog.take() else {
        return;
    };

    let mut open = true;
    let mut commit = false;
    let mut cancel = false;
    let mut param_changed = false;

    Window::new(dlg.config.name())
        .collapsible(false)
        .resizable(false)
        .default_pos(pos2(300.0, 120.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(310.0);
            param_changed |= render_effect_controls(ui, &mut dlg.config, &dlg.histogram);
            ui.separator();

            // Feature #12: Live Split-Screen Before/After Preview Controls!
            ui.horizontal(|ui| {
                if ui.checkbox(&mut dlg.split_preview, RichText::new("Split-Screen Before / After").color(TPX_MINT)).changed() {
                    param_changed = true;
                }
            });
            if dlg.split_preview {
                if ui
                    .add(
                        egui::Slider::new(&mut dlg.split_ratio, 0.0..=1.0)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                            .text("Divider (or drag on canvas)"),
                    )
                    .changed()
                {
                    param_changed = true;
                }
            }

            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("OK").strong().color(TPX_EMERALD)).clicked() {
                    commit = true;
                }
                if ui.button("Reset").clicked() {
                    dlg.config = dlg.initial_config.clone();
                    param_changed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if param_changed {
        dlg.dirty_preview = true;
    }

    if dlg.dirty_preview {
        let pri = app.primary_color;
        let sec = app.secondary_color;
        if let Some(doc) = app.active_doc_mut() {
            if dlg.editing_adjustment_layer {
                if let Some(layer) = doc.layers.get_mut(dlg.target_layer_index) {
                    layer.kind = LayerKind::Adjustment(dlg.config.clone());
                    layer.mark_modified();
                }
                if dlg.split_preview {
                    let empty_sel = Selection::new(dlg.source_surface.width, dlg.source_surface.height);
                    let preview = dlg.config.apply(&dlg.source_surface, &empty_sel, pri, sec);
                    doc.set_overlay(Some(FloatingOverlay {
                        target_layer_index: dlg.target_layer_index,
                        replace_layer: true,
                        surface: preview,
                        split_x: Some(doc.width as f32 * dlg.split_ratio),
                    }));
                } else {
                    doc.set_overlay(None);
                    doc.mark_dirty_all();
                }
            } else {
                let preview = dlg.config.apply(&dlg.source_surface, &doc.selection, pri, sec);
                let split_x = if dlg.split_preview {
                    Some(doc.width as f32 * dlg.split_ratio)
                } else {
                    None
                };
                doc.set_overlay(Some(FloatingOverlay {
                    target_layer_index: dlg.target_layer_index,
                    replace_layer: true,
                    surface: preview,
                    split_x,
                }));
            }
        }
        dlg.dirty_preview = false;
    }

    if commit {
        let pri = app.primary_color;
        let sec = app.secondary_color;
        let eff_name = dlg.config.name();
        app.last_effect = Some(dlg.config.clone());
        if let Some(doc) = app.active_doc_mut() {
            if dlg.editing_adjustment_layer {
                if let Some(layer) = doc.layers.get_mut(dlg.target_layer_index) {
                    layer.kind = LayerKind::Adjustment(dlg.config.clone());
                    layer.name = format!("Adj: {eff_name}");
                    layer.mark_modified();
                }
                doc.set_overlay(None);
                doc.mark_dirty_all();
                doc.push_history(format!("Edit Adjustment: {eff_name}"));
            } else {
                let final_surf = dlg.config.apply(&dlg.source_surface, &doc.selection, pri, sec);
                if let Some(layer) = doc.layers.get_mut(dlg.target_layer_index) {
                    layer.surface = final_surf;
                    layer.rasterize();
                    layer.mark_modified();
                }
                doc.set_overlay(None);
                doc.push_history(eff_name);
            }
        }
        app.effect_dialog = None;
    } else if cancel || !open {
        if let Some(doc) = app.active_doc_mut() {
            if dlg.editing_adjustment_layer {
                if let Some(layer) = doc.layers.get_mut(dlg.target_layer_index) {
                    layer.kind = LayerKind::Adjustment(dlg.initial_config);
                    layer.mark_modified();
                }
                doc.mark_dirty_all();
            }
            doc.set_overlay(None);
        }
        app.effect_dialog = None;
    } else {
        app.effect_dialog = Some(dlg);
    }
}

fn render_effect_controls(ui: &mut Ui, cfg: &mut EffectConfig, histogram: &[f32; 256]) -> bool {
    let mut c = false;
    match cfg {
        EffectConfig::BrightnessContrast { brightness, contrast } => {
            c |= ui.add(egui::Slider::new(brightness, -100.0..=100.0).text("Brightness")).changed();
            c |= ui.add(egui::Slider::new(contrast, -100.0..=100.0).text("Contrast")).changed();
        }
        EffectConfig::HueSaturation { hue, saturation, lightness } => {
            c |= ui.add(egui::Slider::new(hue, -180.0..=180.0).suffix("°").text("Hue")).changed();
            c |= ui.add(egui::Slider::new(saturation, 0.0..=200.0).suffix("%").text("Saturation")).changed();
            c |= ui.add(egui::Slider::new(lightness, -100.0..=100.0).text("Lightness")).changed();
        }
        EffectConfig::Levels { in_black, in_white, gamma, out_black, out_white } => {
            let (rect, _) = ui.allocate_exact_size(vec2(280.0, 82.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, 3.0, Color32::from_rgb(18, 21, 25));
            for (i, &val) in histogram.iter().enumerate() {
                let x = rect.min.x + (i as f32 / 255.0) * rect.width();
                let h = val * (rect.height() - 4.0);
                p.line_segment(
                    [pos2(x, rect.max.y - 2.0), pos2(x, rect.max.y - 2.0 - h)],
                    Stroke::new(1.2, Color32::from_rgba_unmultiplied(73, 236, 193, 190)),
                );
            }
            let bx = rect.min.x + (*in_black as f32 / 255.0) * rect.width();
            let wx = rect.min.x + (*in_white as f32 / 255.0) * rect.width();
            p.line_segment([pos2(bx, rect.min.y), pos2(bx, rect.max.y)], Stroke::new(1.5, TPX_EMERALD));
            p.line_segment([pos2(wx, rect.min.y), pos2(wx, rect.max.y)], Stroke::new(1.5, Color32::WHITE));
            p.rect_stroke(rect, 3.0, Stroke::new(1.0, Color32::from_gray(70)), egui::StrokeKind::Inside);

            ui.add_space(4.0);
            c |= ui.add(egui::Slider::new(in_black, 0..=254).text("Input Black")).changed();
            c |= ui.add(egui::Slider::new(in_white, 1..=255).text("Input White")).changed();
            if *in_black >= *in_white {
                *in_white = (*in_black + 1).min(255);
            }
            c |= ui.add(egui::Slider::new(gamma, 0.1..=4.0).logarithmic(true).text("Gamma")).changed();
            c |= ui.add(egui::Slider::new(out_black, 0..=255).text("Output Black")).changed();
            c |= ui.add(egui::Slider::new(out_white, 0..=255).text("Output White")).changed();
        }
        EffectConfig::Curves { points, channel } => {
            ui.horizontal(|ui| {
                ui.label("Channel:");
                ComboBox::from_id_salt("curves_channel")
                    .selected_text(channel.name())
                    .show_ui(ui, |ui| {
                        for ch in CurveChannel::ALL {
                            if ui.selectable_value(channel, ch, ch.name()).changed() {
                                c = true;
                            }
                        }
                    });
                if ui.small_button("Reset Curve").clicked() {
                    *points = vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]];
                    c = true;
                }
            });
            ui.label(RichText::new("Drag points or click to add · Right-click to remove").weak().size(10.5));

            let (rect, resp) = ui.allocate_exact_size(vec2(260.0, 220.0), Sense::click_and_drag());
            let p = ui.painter();
            p.rect_filled(rect, 4.0, Color32::from_rgb(18, 21, 25));

            for i in 1..4 {
                let t = i as f32 / 4.0;
                let gx = rect.min.x + rect.width() * t;
                let gy = rect.min.y + rect.height() * t;
                p.line_segment([pos2(gx, rect.min.y), pos2(gx, rect.max.y)], Stroke::new(0.8, Color32::from_gray(42)));
                p.line_segment([pos2(rect.min.x, gy), pos2(rect.max.x, gy)], Stroke::new(0.8, Color32::from_gray(42)));
            }
            p.line_segment([pos2(rect.min.x, rect.max.y), pos2(rect.max.x, rect.min.y)], Stroke::new(0.8, Color32::from_gray(58)));

            if let Some(mp) = resp.interact_pointer_pos() {
                let nx = ((mp.x - rect.min.x) / rect.width()).clamp(0.0, 1.0);
                let ny = (1.0 - (mp.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
                let nearest = points
                    .iter()
                    .enumerate()
                    .min_by(|(_, a), (_, b)| {
                        let da = (a[0] - nx).hypot(a[1] - ny);
                        let db = (b[0] - nx).hypot(b[1] - ny);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(i, pt)| (i, (pt[0] - nx).hypot(pt[1] - ny)));

                if resp.secondary_clicked() {
                    if let Some((idx, d)) = nearest {
                        if d < 0.08 && points.len() > 2 && idx != 0 && idx != points.len() - 1 {
                            points.remove(idx);
                            c = true;
                        }
                    }
                } else if resp.dragged() || resp.clicked() {
                    if let Some((idx, d)) = nearest {
                        if d < 0.09 || resp.dragged() {
                            if idx == 0 || idx == points.len() - 1 {
                                points[idx][1] = ny;
                            } else {
                                points[idx] = [nx.clamp(0.02, 0.98), ny];
                            }
                            c = true;
                        } else if resp.clicked() && points.len() < 12 {
                            points.push([nx, ny]);
                            points.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
                            c = true;
                        }
                    }
                }
            }

            let lut = adjustments::build_curve_lut(points);
            let curve_col = match channel {
                CurveChannel::Rgb => TPX_EMERALD,
                CurveChannel::Red => Color32::from_rgb(255, 85, 85),
                CurveChannel::Green => Color32::from_rgb(80, 245, 110),
                CurveChannel::Blue => Color32::from_rgb(90, 165, 255),
            };
            let curve_pts: Vec<Pos2> = (0..=255)
                .step_by(3)
                .map(|i| {
                    let x = rect.min.x + (i as f32 / 255.0) * rect.width();
                    let y = rect.max.y - (lut[i] as f32 / 255.0) * rect.height();
                    pos2(x, y)
                })
                .collect();
            p.add(Shape::line(curve_pts, Stroke::new(2.0, curve_col)));

            for pt in points.iter() {
                let sp = pos2(rect.min.x + pt[0] * rect.width(), rect.max.y - pt[1] * rect.height());
                p.circle_filled(sp, 5.0, Color32::WHITE);
                p.circle_stroke(sp, 5.0, Stroke::new(1.5, curve_col));
            }
            p.rect_stroke(rect, 4.0, Stroke::new(1.0, Color32::from_gray(75)), egui::StrokeKind::Inside);
        }
        EffectConfig::Posterize { levels } => {
            c |= ui.add(egui::Slider::new(levels, 2..=64).text("Levels")).changed();
        }
        EffectConfig::TemperatureTint { temperature, tint } => {
            c |= ui.add(egui::Slider::new(temperature, -100.0..=100.0).text("Temperature")).changed();
            c |= ui.add(egui::Slider::new(tint, -100.0..=100.0).text("Tint")).changed();
        }
        EffectConfig::GaussianBlur { radius } => {
            c |= ui.add(egui::Slider::new(radius, 0.0..=80.0).text("Radius")).changed();
        }
        EffectConfig::BoxBlur { radius } => {
            c |= ui.add(egui::Slider::new(radius, 1..=50).text("Radius")).changed();
        }
        EffectConfig::MotionBlur { angle, distance } => {
            c |= ui.add(egui::Slider::new(angle, 0.0..=360.0).suffix("°").text("Angle")).changed();
            c |= ui.add(egui::Slider::new(distance, 1..=80).text("Distance")).changed();
        }
        EffectConfig::RadialBlur { angle } => {
            c |= ui.add(egui::Slider::new(angle, 1.0..=45.0).suffix("°").text("Angle")).changed();
        }
        EffectConfig::ZoomBlur { amount } => {
            c |= ui.add(egui::Slider::new(amount, 1.0..=100.0).text("Zoom Amount")).changed();
        }
        EffectConfig::AddNoise { intensity, saturation, coverage, seed } => {
            c |= ui.add(egui::Slider::new(intensity, 0.0..=100.0).text("Intensity")).changed();
            c |= ui.add(egui::Slider::new(saturation, 0.0..=400.0).text("Color Saturation")).changed();
            c |= ui.add(egui::Slider::new(coverage, 0.0..=100.0).suffix("%").text("Coverage")).changed();
            if ui.button("Reseed Noise").clicked() {
                *seed = seed.wrapping_add(137);
                c = true;
            }
        }
        EffectConfig::Median { radius, percentile } => {
            c |= ui.add(egui::Slider::new(radius, 1..=8).text("Radius")).changed();
            c |= ui.add(egui::Slider::new(percentile, 0.0..=100.0).suffix("%").text("Percentile")).changed();
        }
        EffectConfig::Sharpen { amount } => {
            c |= ui.add(egui::Slider::new(amount, 0.0..=20.0).text("Amount")).changed();
        }
        EffectConfig::Glow { radius, brightness, contrast } => {
            c |= ui.add(egui::Slider::new(radius, 1.0..=20.0).text("Radius")).changed();
            c |= ui.add(egui::Slider::new(brightness, -100.0..=100.0).text("Brightness")).changed();
            c |= ui.add(egui::Slider::new(contrast, -100.0..=100.0).text("Contrast")).changed();
        }
        EffectConfig::Vignette { radius, density } => {
            c |= ui.add(egui::Slider::new(radius, 0.2..=1.6).text("Radius")).changed();
            c |= ui.add(egui::Slider::new(density, 0.0..=1.0).text("Density")).changed();
        }
        EffectConfig::EdgeDetect { angle } | EffectConfig::Emboss { angle } => {
            c |= ui.add(egui::Slider::new(angle, 0.0..=360.0).suffix("°").text("Angle")).changed();
        }
        EffectConfig::Outline { thickness, intensity } => {
            c |= ui.add(egui::Slider::new(thickness, 1..=10).text("Thickness")).changed();
            c |= ui.add(egui::Slider::new(intensity, 0.0..=100.0).text("Intensity")).changed();
        }
        EffectConfig::Pixelate { cell_size } => {
            c |= ui.add(egui::Slider::new(cell_size, 2..=100).text("Cell Size")).changed();
        }
        EffectConfig::Bulge { amount } => {
            c |= ui.add(egui::Slider::new(amount, -100.0..=100.0).text("Bulge / Pinch")).changed();
        }
        EffectConfig::Twist { amount, size } => {
            c |= ui.add(egui::Slider::new(amount, -180.0..=180.0).suffix("°").text("Amount")).changed();
            c |= ui.add(egui::Slider::new(size, 0.2..=2.0).text("Size")).changed();
        }
        EffectConfig::FrostedGlass { scatter, seed } => {
            c |= ui.add(egui::Slider::new(scatter, 1..=25).text("Maximum Scatter")).changed();
            if ui.button("Reseed").clicked() {
                *seed = seed.wrapping_add(31);
                c = true;
            }
        }
        EffectConfig::OilPainting { brush_size, coarseness } => {
            c |= ui.add(egui::Slider::new(brush_size, 1..=7).text("Brush Size")).changed();
            c |= ui.add(egui::Slider::new(coarseness, 3..=64).text("Coarseness")).changed();
        }
        EffectConfig::PencilSketch { tip_size, range } => {
            c |= ui.add(egui::Slider::new(tip_size, 1..=15).text("Pencil Tip Size")).changed();
            c |= ui.add(egui::Slider::new(range, -20.0..=20.0).text("Range")).changed();
        }
        EffectConfig::Clouds { scale, roughness, seed } => {
            c |= ui.add(egui::Slider::new(scale, 16.0..=400.0).text("Scale")).changed();
            c |= ui.add(egui::Slider::new(roughness, 0.1..=0.95).text("Roughness")).changed();
            if ui.button("Reseed Clouds").clicked() {
                *seed = seed.wrapping_add(991);
                c = true;
            }
        }
        EffectConfig::GridLines { cell_size, line_width } => {
            c |= ui.add(egui::Slider::new(cell_size, 4..=128).text("Cell Size")).changed();
            c |= ui.add(egui::Slider::new(line_width, 1..=12).text("Line Width")).changed();
        }
        EffectConfig::RemoveBackground { tolerance, edge_softness } => {
            c |= ui.add(egui::Slider::new(tolerance, 2.0..=75.0).text("Tolerance %")).changed();
            c |= ui.add(egui::Slider::new(edge_softness, 0.0..=6.0).text("Edge Softness")).changed();
        }
        EffectConfig::ColorBalance { shadows, midtones, highlights } => {
            ui.label(RichText::new("Shadows (Cyan-Red / Mag-Green / Yel-Blue)").size(11.0).strong());
            c |= ui.add(egui::Slider::new(&mut shadows[0], -100.0..=100.0).text("S-Red")).changed();
            c |= ui.add(egui::Slider::new(&mut shadows[1], -100.0..=100.0).text("S-Green")).changed();
            c |= ui.add(egui::Slider::new(&mut shadows[2], -100.0..=100.0).text("S-Blue")).changed();
            ui.label(RichText::new("Midtones").size(11.0).strong());
            c |= ui.add(egui::Slider::new(&mut midtones[0], -100.0..=100.0).text("M-Red")).changed();
            c |= ui.add(egui::Slider::new(&mut midtones[1], -100.0..=100.0).text("M-Green")).changed();
            c |= ui.add(egui::Slider::new(&mut midtones[2], -100.0..=100.0).text("M-Blue")).changed();
            ui.label(RichText::new("Highlights").size(11.0).strong());
            c |= ui.add(egui::Slider::new(&mut highlights[0], -100.0..=100.0).text("H-Red")).changed();
            c |= ui.add(egui::Slider::new(&mut highlights[1], -100.0..=100.0).text("H-Green")).changed();
            c |= ui.add(egui::Slider::new(&mut highlights[2], -100.0..=100.0).text("H-Blue")).changed();
        }
        EffectConfig::ShadowsHighlights { shadows_lift, highlights_recover } => {
            c |= ui.add(egui::Slider::new(shadows_lift, -100.0..=100.0).text("Shadows Lift")).changed();
            c |= ui.add(egui::Slider::new(highlights_recover, -100.0..=100.0).text("Highlights Recover")).changed();
        }
        EffectConfig::SelectiveColor { target_hue, hue_shift, sat_shift, light_shift } => {
            ui.horizontal_wrapped(|ui| {
                for (lbl, h) in [("Red", 0.0), ("Yel", 60.0), ("Grn", 120.0), ("Cyn", 180.0), ("Blu", 240.0), ("Mag", 300.0)] {
                    if ui.small_button(lbl).clicked() {
                        *target_hue = h;
                        c = true;
                    }
                }
            });
            c |= ui.add(egui::Slider::new(target_hue, 0.0..=360.0).suffix("°").text("Target Hue")).changed();
            c |= ui.add(egui::Slider::new(hue_shift, -180.0..=180.0).suffix("°").text("Hue Shift")).changed();
            c |= ui.add(egui::Slider::new(sat_shift, -100.0..=100.0).suffix("%").text("Sat Shift")).changed();
            c |= ui.add(egui::Slider::new(light_shift, -100.0..=100.0).text("Light Shift")).changed();
        }
        EffectConfig::GradientMap { dark, mid, light } => {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("TPX Cyber").clicked() {
                    *dark = ColorRgba::from_rgb(14, 18, 36);
                    *mid = ColorRgba::TPX_EMERALD;
                    *light = ColorRgba::from_rgb(240, 255, 245);
                    c = true;
                }
                if ui.small_button("Sunset").clicked() {
                    *dark = ColorRgba::from_rgb(28, 12, 58);
                    *mid = ColorRgba::from_rgb(235, 72, 108);
                    *light = ColorRgba::from_rgb(255, 224, 130);
                    c = true;
                }
                if ui.small_button("Thermal").clicked() {
                    *dark = ColorRgba::from_rgb(12, 14, 92);
                    *mid = ColorRgba::from_rgb(220, 40, 60);
                    *light = ColorRgba::from_rgb(255, 248, 140);
                    c = true;
                }
            });
            c |= color_rgb_picker(ui, "Shadows:", dark);
            c |= color_rgb_picker(ui, "Midtones:", mid);
            c |= color_rgb_picker(ui, "Highlights:", light);
        }
        EffectConfig::BlackAndWhite | EffectConfig::InvertColors | EffectConfig::Sepia => {
            ui.label(RichText::new("Non-destructive preset adjustment (adjust opacity or blend mode in Layers!).").weak());
        }
        EffectConfig::CinematicBloom { threshold, intensity, anamorphic_streak } => {
            c |= ui.add(egui::Slider::new(threshold, 50.0..=245.0).text("Bright Threshold")).changed();
            c |= ui.add(egui::Slider::new(intensity, 0.0..=2.5).text("Glow Intensity")).changed();
            c |= ui.add(egui::Slider::new(anamorphic_streak, 0.0..=60.0).suffix(" px").text("Anamorphic Streak")).changed();
        }
        EffectConfig::VintageFilm { grain, fade, warmth, seed } => {
            c |= ui.add(egui::Slider::new(grain, 0.0..=80.0).text("35mm Grain")).changed();
            c |= ui.add(egui::Slider::new(fade, 0.0..=0.6).text("Matte Black Fade")).changed();
            c |= ui.add(egui::Slider::new(warmth, -0.5..=0.8).text("Color Warmth")).changed();
            if ui.button("Reseed Grain").clicked() {
                *seed = seed.wrapping_add(73);
                c = true;
            }
        }
        EffectConfig::ChromaticAberration { strength, radial } => {
            c |= ui.add(egui::Slider::new(strength, 0.0..=40.0).suffix(" px").text("RGB Shift")).changed();
            c |= ui.checkbox(radial, "Radial Lens Fringe (stronger at edges)").changed();
        }
        EffectConfig::GlitchVhs { intensity, slice_count, rgb_shift, seed } => {
            c |= ui.add(egui::Slider::new(intensity, 0.05..=1.0).text("Intensity")).changed();
            c |= ui.add(egui::Slider::new(slice_count, 2..=60).text("Glitch Slices")).changed();
            c |= ui.add(egui::Slider::new(rgb_shift, 0.0..=30.0).suffix(" px").text("RGB Split")).changed();
            if ui.button("Randomize Glitch").clicked() {
                *seed = seed.wrapping_add(509);
                c = true;
            }
        }
        EffectConfig::ComicHalftone { dot_size, angle, color_mode } => {
            c |= ui.add(egui::Slider::new(dot_size, 3.0..=28.0).suffix(" px").text("Dot Size")).changed();
            c |= ui.add(egui::Slider::new(angle, 0.0..=90.0).suffix("°").text("Screen Angle")).changed();
            c |= ui.checkbox(color_mode, "Color Pop-Art (off = B&W Newspaper)").changed();
        }
        EffectConfig::CrtScanlines { line_spacing, darkness, curvature } => {
            c |= ui.add(egui::Slider::new(line_spacing, 2..=10).suffix(" px").text("Line Spacing")).changed();
            c |= ui.add(egui::Slider::new(darkness, 0.05..=0.95).text("Scanline Darkness")).changed();
            c |= ui.add(egui::Slider::new(curvature, 0.0..=0.6).text("CRT Barrel Curvature")).changed();
        }
        EffectConfig::RetroDither { levels, mode } => {
            c |= ui.add(egui::Slider::new(levels, 2..=16).text("Palette Levels/Ch")).changed();
            ui.horizontal(|ui| {
                ui.label("Algorithm:");
                c |= ui.selectable_value(mode, DitherMode::Bayer4x4, "Bayer 4x4 Ordered").changed();
                c |= ui.selectable_value(mode, DitherMode::FloydSteinberg, "Floyd-Steinberg").changed();
            });
        }
        EffectConfig::Duotone { shadow, highlight, contrast } => {
            c |= color_rgb_picker(ui, "Shadow Color:", shadow);
            c |= color_rgb_picker(ui, "Highlight Color:", highlight);
            c |= ui.add(egui::Slider::new(contrast, 0.4..=2.5).text("Contrast")).changed();
        }
        EffectConfig::PixelSort { low_thresh, high_thresh, vertical } => {
            c |= ui.add(egui::Slider::new(low_thresh, 0.0..=0.95).text("Low Luminance")).changed();
            c |= ui.add(egui::Slider::new(high_thresh, 0.05..=1.0).text("High Luminance")).changed();
            if *low_thresh >= *high_thresh {
                *high_thresh = (*low_thresh + 0.05).min(1.0);
            }
            c |= ui.checkbox(vertical, "Sort Vertically (Columns)").changed();
        }
        EffectConfig::Kuwahara { radius } => {
            c |= ui.add(egui::Slider::new(radius, 2..=9).text("Brush Radius")).changed();
        }
        EffectConfig::StainedGlass { cell_size, border_width, seed } => {
            c |= ui.add(egui::Slider::new(cell_size, 8..=96).suffix(" px").text("Cell Size")).changed();
            c |= ui.add(egui::Slider::new(border_width, 0.0..=6.0).text("Lead Border")).changed();
            if ui.button("Shuffle Cells").clicked() {
                *seed = seed.wrapping_add(199);
                c = true;
            }
        }
        EffectConfig::AsciiMatrix { cell_size, green_matrix } => {
            c |= ui.add(egui::Slider::new(cell_size, 4..=24).suffix(" px").text("Block Size")).changed();
            c |= ui.checkbox(green_matrix, "Phosphor Green Matrix Mode").changed();
        }
        EffectConfig::Kaleidoscope { segments, rotation } => {
            c |= ui.add(egui::Slider::new(segments, 3..=24).text("Mirror Slices")).changed();
            c |= ui.add(egui::Slider::new(rotation, 0.0..=360.0).suffix("°").text("Rotation")).changed();
        }
        EffectConfig::WaveRipple { amplitude, wavelength, phase } => {
            c |= ui.add(egui::Slider::new(amplitude, 0.0..=60.0).suffix(" px").text("Amplitude")).changed();
            c |= ui.add(egui::Slider::new(wavelength, 8.0..=200.0).suffix(" px").text("Wavelength")).changed();
            c |= ui.add(egui::Slider::new(phase, 0.0..=6.28).text("Wave Phase")).changed();
        }
    }
    c
}

fn render_jpeg_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.jpeg_dialog.clone() else {
        return;
    };
    let mut open = true;
    let mut save = false;
    let mut cancel = false;

    Window::new("JPEG Save Configuration")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.add(egui::Slider::new(&mut dlg.quality, 10..=100).text("Quality"));
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Save").strong().color(TPX_EMERALD)).clicked() {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if save {
        let res = app
            .active_doc()
            .map(|d| crate::io::save_document(d, &dlg.path, dlg.quality));
        match res {
            Some(Ok(())) => {
                if let Some(doc) = app.active_doc_mut() {
                    doc.file_path = Some(dlg.path.clone());
                    if let Some(name) = dlg.path.file_name().and_then(|s| s.to_str()) {
                        doc.title = name.to_string();
                    }
                    doc.dirty_saved = false;
                }
                app.config.push_recent(dlg.path);
                app.set_toast("Saved JPEG image!".to_string());
            }
            Some(Err(e)) => app.set_toast(format!("Save error: {e}")),
            None => {}
        }
        app.jpeg_dialog = None;
    } else if !open || cancel {
        app.jpeg_dialog = None;
    } else {
        app.jpeg_dialog = Some(dlg);
    }
}

fn render_color_range_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.color_range_dialog.take() else {
        return;
    };
    let mut open = true;
    let mut ok = false;
    let mut cancel = false;

    Window::new("Color Range Selection")
        .collapsible(false)
        .resizable(false)
        .default_pos(pos2(320.0, 140.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(275.0);
            if color_rgb_picker(ui, "Target Color:", &mut dlg.target_color) {
                dlg.dirty = true;
            }
            if ui.small_button("Use Primary Color").clicked() {
                dlg.target_color = app.primary_color;
                dlg.dirty = true;
            }
            if ui.add(egui::Slider::new(&mut dlg.fuzziness, 1.0..=180.0).text("Fuzziness")).changed() {
                dlg.dirty = true;
            }
            if ui.checkbox(&mut dlg.invert, "Invert Range").changed() {
                dlg.dirty = true;
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Select").strong().color(TPX_EMERALD)).clicked() {
                    ok = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if dlg.dirty {
        if let Some(doc) = app.active_doc_mut() {
            let src = doc.composite.clone();
            doc.selection.select_color_range(
                &src,
                [dlg.target_color.r, dlg.target_color.g, dlg.target_color.b],
                dlg.fuzziness,
                dlg.invert,
                SelectionCombineMode::Replace,
            );
        }
        dlg.dirty = false;
    }

    if ok {
        if let Some(doc) = app.active_doc_mut() {
            doc.push_history("Color Range Selection");
        }
        app.color_range_dialog = None;
    } else if cancel || !open {
        if let Some(doc) = app.active_doc_mut() {
            doc.selection = dlg.orig_selection;
        }
        app.color_range_dialog = None;
    } else {
        app.color_range_dialog = Some(dlg);
    }
}

fn render_timelapse_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    if app.timelapse_dialog.is_none() {
        return;
    }
    let frame_count = app.active_doc().map(|d| d.timelapse.len()).unwrap_or(0);
    let dt = ctx.input(|i| i.unstable_dt as f64).clamp(0.001, 0.1);
    let mut open = true;
    let mut do_export_gif = false;
    let mut do_clear = false;
    let mut fps_export = 10.0f32;

    if let Some(dlg) = &mut app.timelapse_dialog {
        if frame_count > 0 {
            dlg.frame_idx = dlg.frame_idx.min(frame_count - 1);
            if dlg.playing && frame_count > 1 {
                dlg.accum += dt;
                let step = 1.0 / dlg.fps.clamp(1.0, 30.0) as f64;
                if dlg.accum >= step {
                    dlg.accum -= step;
                    dlg.frame_idx = (dlg.frame_idx + 1) % frame_count;
                }
                ctx.request_repaint();
            }
            let need_decode = dlg
                .preview_tex
                .as_ref()
                .map(|(idx, _, _)| *idx != dlg.frame_idx)
                .unwrap_or(true);
            if need_decode {
                if let Some(doc) = app.documents.get(app.active_doc_idx) {
                    if let Some((surf, lbl)) = doc.timelapse.decode_frame(dlg.frame_idx) {
                        let ci = ColorImage::from_rgba_unmultiplied(
                            [surf.width as usize, surf.height as usize],
                            &surf.data,
                        );
                        if let Some((idx, tex, text)) = &mut dlg.preview_tex {
                            tex.set(ci, TextureOptions::LINEAR);
                            *idx = dlg.frame_idx;
                            *text = lbl.to_string();
                        } else {
                            let tex = ctx.load_texture("timelapse_preview", ci, TextureOptions::LINEAR);
                            dlg.preview_tex = Some((dlg.frame_idx, tex, lbl.to_string()));
                        }
                    }
                }
            }
        }
        fps_export = dlg.fps;

        Window::new("Timelapse Speedpaint Player & Export")
            .collapsible(false)
            .resizable(true)
            .default_size(vec2(520.0, 440.0))
            .open(&mut open)
            .show(ctx, |ui| {
                if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut doc.timelapse.enabled, "Auto-Record Edits in Background");
                        ui.separator();
                        ui.label(RichText::new(format!("Recorded Steps: {frame_count}")).color(TPX_MINT));
                    });
                }
                ui.separator();

                if frame_count == 0 {
                    ui.label("No timelapse frames recorded yet — draw a few strokes first!");
                } else {
                    if let Some((_, tex, lbl)) = &dlg.preview_tex {
                        ui.label(RichText::new(format!("Step {}/{frame_count}: {lbl}", dlg.frame_idx + 1)).strong());
                        let avail = vec2(ui.available_width().max(240.0), 270.0);
                        let (prect, _) = ui.allocate_exact_size(avail, Sense::hover());
                        super::draw_checkerboard(ui.painter(), prect, 8.0);
                        let sz = tex.size_vec2();
                        let scale = (prect.width() / sz.x.max(1.0)).min(prect.height() / sz.y.max(1.0));
                        let img_r = egui::Rect::from_center_size(prect.center(), sz * scale);
                        ui.painter().image(
                            tex.id(),
                            img_r,
                            egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }

                    let max_idx = frame_count.saturating_sub(1);
                    ui.add(egui::Slider::new(&mut dlg.frame_idx, 0..=max_idx).text("Timeline"));
                    ui.horizontal(|ui| {
                        if ui
                            .button(RichText::new(if dlg.playing { "Pause" } else { "Play" }).strong().color(TPX_EMERALD))
                            .clicked()
                        {
                            dlg.playing = !dlg.playing;
                        }
                        ui.add(egui::Slider::new(&mut dlg.fps, 2.0..=30.0).text("Speed FPS"));
                    });
                }

                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            frame_count > 0,
                            egui::Button::new(RichText::new("Export Speedpaint GIF...").strong().color(TPX_EMERALD)),
                        )
                        .clicked()
                    {
                        do_export_gif = true;
                    }
                    if ui.add_enabled(frame_count > 0, egui::Button::new("Clear Recording")).clicked() {
                        do_clear = true;
                    }
                });
            });
    }

    if do_clear {
        if let Some(doc) = app.active_doc_mut() {
            doc.timelapse.clear();
        }
        if let Some(dlg) = &mut app.timelapse_dialog {
            dlg.frame_idx = 0;
            dlg.playing = false;
            dlg.preview_tex = None;
        }
    }
    if do_export_gif {
        let default_name = app
            .active_doc()
            .map(|d| format!("{}_timelapse.gif", d.title.split('.').next().unwrap_or("T-CreativeStudio")))
            .unwrap_or_else(|| "timelapse.gif".to_string());
        if let Some(path) = io::pick_save_gif(&default_name) {
            let res = app.active_doc().map(|d| d.timelapse.export_gif(&path, fps_export));
            match res {
                Some(Ok(bytes)) => app.set_toast(format!("Exported Timelapse GIF ({:.1} KB)!", bytes as f64 / 1024.0)),
                Some(Err(e)) => app.set_toast(format!("Timelapse GIF failed: {e}")),
                None => {}
            }
        }
    }
    if !open {
        app.timelapse_dialog = None;
    }
}

fn render_spritesheet_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    let Some(mut dlg) = app.spritesheet_dialog.clone() else {
        return;
    };
    let Some((doc_w, doc_h, n_frames, title)) = app
        .active_doc()
        .map(|d| (d.width, d.height, d.animation.frames.len() as u32, d.title.clone()))
    else {
        app.spritesheet_dialog = None;
        return;
    };
    let mut open = true;
    let mut do_export = false;
    let mut cancel = false;

    let cols = dlg.columns.clamp(1, n_frames.max(1));
    let rows = n_frames.max(1).div_ceil(cols);
    let sheet_w = cols * doc_w + dlg.padding * cols.saturating_sub(1);
    let sheet_h = rows * doc_h + dlg.padding * rows.saturating_sub(1);

    Window::new("Export Game Sprite Sheet PNG")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(290.0);
            ui.label(RichText::new(format!("Animation Frames: {n_frames}")).strong().color(TPX_MINT));
            ui.add(egui::Slider::new(&mut dlg.columns, 1..=n_frames.max(1)).text("Columns"));
            ui.add(egui::Slider::new(&mut dlg.padding, 0..=64).suffix(" px").text("Padding"));
            ui.separator();
            ui.label(RichText::new(format!("Layout: {cols} cols x {rows} rows")).monospace());
            ui.label(RichText::new(format!("Output PNG: {sheet_w} x {sheet_h} px")).strong().color(TPX_EMERALD));
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Export PNG...").strong().color(TPX_EMERALD)).clicked() {
                    do_export = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if do_export {
        let default_name = format!("{}_spritesheet.png", title.split('.').next().unwrap_or("sprite"));
        if let Some(path) = io::pick_save_png(&default_name, "Export Sprite Sheet PNG — T-CreativeStudio") {
            let res = app.active_doc().map(|d| {
                d.animation
                    .export_spritesheet(&path, d.width, d.height, dlg.columns, dlg.padding)
            });
            match res {
                Some(Ok((sw, sh))) => app.set_toast(format!("Exported Sprite Sheet ({sw}x{sh} px)!")),
                Some(Err(e)) => app.set_toast(format!("Sprite Sheet export failed: {e}")),
                None => {}
            }
        }
        app.spritesheet_dialog = None;
    } else if cancel || !open {
        app.spritesheet_dialog = None;
    } else {
        app.spritesheet_dialog = Some(dlg);
    }
}

fn render_about_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    if !app.show_about_dialog {
        return;
    }
    let mut open = true;
    Window::new("About T-CreativeStudio")
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                if let Some(tex) = &app.tpx_logo_tex {
                    ui.image((tex.id(), vec2(132.0, 132.0)));
                }
                ui.add_space(6.0);
                ui.label(RichText::new("T-CreativeStudio v2.6.0").size(22.0).strong().color(TPX_EMERALD));
                ui.label(RichText::new("Powered by TPX · Truly Unified 2D + SVG + Animation + Video + 3D + Audio Canvas").color(TPX_MINT));
                ui.add_space(6.0);
                ui.label("Overlayable Workspace Toggles: Combine 2D Drawing, Video Layers & Spinning 3D Objects on ONE Live Canvas!");
                ui.label("Drag ANY Video Clip straight from the Unlimited Timeline onto a 3D Cube to play live video on its sides!");
                ui.label("Cubic-Bezier Motion Curves for Video & 3D Keyframes · Floating Audacity Pop-Out with Dynamic Noise Reduction");
                ui.label("26+ Brushes · SVG Logo Studio (Booleans & Spline Bend) · 100MB Alternate History · Del/Entf Everywhere");
                ui.add_space(6.0);
                ui.separator();
                ui.label(RichText::new("Key Shortcuts").strong());
                ui.label("Alt+1: Toggle 2D · Alt+2: Toggle Video · Alt+3: Toggle 3D · Alt+4: Audio Pop-Out · Ctrl+K: Command Palette");
                ui.label("3D Layer Active: G/R/S Gizmo · RMB Orbit · Del/Entf Delete · Y: SVG Logo · F: Smart Bucket · F11: Anim");
                ui.label("F5-F9: Tools/History/Layers/Colors/Brushes · [ / ]: Size");
                ui.add_space(8.0);
                if ui.button("Close").clicked() {
                    app.show_about_dialog = false;
                }
            });
        });
    if !open {
        app.show_about_dialog = false;
    }
}

/// Interactive **Video Export Quality Menu** + **Live Streaming Export Progress / Loading Bar**!
fn render_video_export_dialog_and_progress(ctx: &egui::Context, app: &mut PaintItApp) {
    // 1. Active or Completed Export Progress Modal (with Live Loading Bar, ETA, Cancel & Open Folder!)
    if app.video_export_job.is_some() {
        let mut cancel_req = false;
        let mut close_req = false;
        let mut open_folder_path: Option<std::path::PathBuf> = None;

        if let Some(job) = &app.video_export_job {
            let fname = job
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("video")
                .to_string();
            let done_frames = job.next_frame.min(job.total_frames);
            let total = job.total_frames.max(1);
            let frac = (done_frames as f32 / total as f32).clamp(0.0, 1.0);
            let elapsed = job.start_instant.elapsed().as_secs_f64();
            let fps_rate = if elapsed > 0.05 && done_frames > 0 {
                done_frames as f64 / elapsed
            } else {
                0.0
            };
            let eta_secs = if fps_rate > 0.05 && done_frames < total {
                (total - done_frames) as f64 / fps_rate
            } else {
                0.0
            };

            Window::new("Exporting Video — T-CreativeStudio")
                .id(egui::Id::new("tcs_video_export_progress_win"))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    match &job.finished {
                        None => {
                            ui.label(
                                RichText::new(format!(
                                    "Rendering & Encoding '{}' [{}]",
                                    fname, job.format_label
                                ))
                                .strong()
                                .size(13.0)
                                .color(TPX_EMERALD),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{}x{} @ {:.0} fps · 3D AA: {}",
                                    job.out_w,
                                    job.out_h,
                                    job.fps,
                                    match job.aa_3d {
                                        0 => "1x Fast",
                                        1 => "1.5x Smooth SSAA",
                                        _ => "2x2 Ultra SSAA",
                                    }
                                ))
                                .weak()
                                .size(11.0),
                            );
                            ui.add_space(8.0);
                            let bar = egui::ProgressBar::new(frac)
                                .desired_width(390.0)
                                .desired_height(22.0)
                                .fill(TPX_EMERALD)
                                .text(format!(
                                    "Frame {} / {}  ({:.0}%)",
                                    done_frames,
                                    total,
                                    frac * 100.0
                                ));
                            ui.add(bar);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let eta_str = if done_frames >= 2 && eta_secs > 0.1 {
                                    format!("ETA: ~{:.1}s", eta_secs)
                                } else {
                                    "Estimating time...".into()
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "Elapsed: {:.1}s · Speed: {:.1} fps · {}",
                                        elapsed, fps_rate, eta_str
                                    ))
                                    .monospace()
                                    .size(11.0)
                                    .color(TPX_MINT),
                                );
                            });
                            ui.add_space(8.0);
                            ui.separator();
                            ui.horizontal(|ui| {
                                if ui.button("Cancel Export").clicked() {
                                    cancel_req = true;
                                }
                            });
                        }
                        Some(Ok((actual_path, bytes, total_elapsed))) => {
                            let actual_name = actual_path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("video");
                            ui.label(
                                RichText::new("Video Export Complete!")
                                    .strong()
                                    .size(15.0)
                                    .color(TPX_EMERALD),
                            );
                            ui.add_space(4.0);
                            ui.label(RichText::new(format!("File: {actual_name}")).strong());
                            ui.label(
                                RichText::new(format!(
                                    "{} frames ({}x{} @ {:.0} fps) · {:.2} MB · Finished in {:.1}s",
                                    total,
                                    job.out_w,
                                    job.out_h,
                                    job.fps,
                                    *bytes as f64 / (1024.0 * 1024.0),
                                    total_elapsed
                                ))
                                .monospace()
                                .color(TPX_MINT),
                            );
                            ui.add_space(6.0);
                            ui.add(
                                egui::ProgressBar::new(1.0)
                                    .desired_width(390.0)
                                    .desired_height(18.0)
                                    .fill(TPX_EMERALD)
                                    .text("100% Complete"),
                            );
                            ui.add_space(8.0);
                            ui.separator();
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Show in Explorer")
                                                .strong()
                                                .color(Color32::from_rgb(12, 20, 16)),
                                        )
                                        .fill(TPX_EMERALD),
                                    )
                                    .clicked()
                                {
                                    open_folder_path = Some(actual_path.clone());
                                }
                                if ui.button("Done").clicked() {
                                    close_req = true;
                                }
                            });
                        }
                        Some(Err(err)) => {
                            ui.label(
                                RichText::new("Video Export Failed")
                                    .strong()
                                    .size(14.0)
                                    .color(Color32::from_rgb(255, 95, 105)),
                            );
                            ui.add_space(4.0);
                            ui.label(err);
                            ui.add_space(8.0);
                            if ui.button("Close").clicked() {
                                close_req = true;
                            }
                        }
                    }
                });
        }

        if let Some(p) = open_folder_path {
            #[cfg(windows)]
            {
                let _ = std::process::Command::new("explorer")
                    .arg(format!("/select,{}", p.display()))
                    .spawn();
            }
        }
        if cancel_req {
            app.cancel_video_export_job();
        } else if close_req {
            app.video_export_job = None;
        }
        return;
    }

    // 2. Interactive Video Export Settings Menu (Quality Presets, Bitrate Slider, Resolution, FPS, 3D SSAA!)
    let Some(mut dlg) = app.video_export_dialog.clone() else {
        return;
    };
    let (canvas_w, canvas_h, doc_title, anim_dur) = app
        .active_doc()
        .map(|d| {
            (
                d.width,
                d.height,
                d.title.clone(),
                d.animation.frames.len() as f64 / d.animation.fps.max(1.0) as f64,
            )
        })
        .unwrap_or((1280, 720, "T-CreativeStudio".into(), 0.0));
    let dur = app.video_project.total_duration_secs().max(anim_dur).max(2.0);
    let (out_w, out_h) = dlg.resolution.resolve(canvas_w, canvas_h);
    let total_frames = ((dur * dlg.fps as f64).ceil() as usize).clamp(1, 18000);
    let bitrate_bps = dlg.computed_bitrate_bps(out_w, out_h);
    let est_mb = match dlg.format {
        VideoExportFormat::Mp4 => {
            let vid_bytes = (bitrate_bps as f64 / 8.0) * dur;
            let aud_bytes = if dlg.include_audio { 24_000.0 * dur } else { 0.0 };
            (vid_bytes + aud_bytes) / (1024.0 * 1024.0)
        }
        VideoExportFormat::Avi => {
            let kb_per_frame = (out_w as f64 * out_h as f64 / 15000.0) * (dlg.quality as f64 / 85.0);
            (kb_per_frame * total_frames as f64) / 1024.0
        }
        VideoExportFormat::Gif => (out_w as f64 * out_h as f64 * 0.14 * total_frames as f64) / (1024.0 * 1024.0),
    };

    let mut open = true;
    let mut start_export = false;
    let mut cancel = false;

    Window::new("Export Video — Quality & Render Settings")
        .id(egui::Id::new("tcs_video_export_settings_win"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.set_min_width(410.0);

            ui.label(RichText::new("Quick Quality Preset:").strong().color(TPX_MINT));
            ui.horizontal_wrapped(|ui| {
                for p in VideoExportPreset::ALL {
                    let sel = dlg.preset == p;
                    if ui
                        .selectable_label(sel, RichText::new(p.name()).strong().size(11.5))
                        .clicked()
                    {
                        dlg.apply_preset(p);
                    }
                }
            });

            ui.separator();

            egui::Grid::new("tcs_vexp_grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Format:");
                    ComboBox::from_id_salt("vexp_fmt")
                        .width(240.0)
                        .selected_text(dlg.format.name())
                        .show_ui(ui, |ui| {
                            for f in VideoExportFormat::ALL {
                                ui.selectable_value(&mut dlg.format, f, f.name());
                            }
                        });
                    ui.end_row();

                    ui.label("Resolution:");
                    ComboBox::from_id_salt("vexp_res")
                        .width(240.0)
                        .selected_text(format!("{} ({}x{})", dlg.resolution.name(), out_w, out_h))
                        .show_ui(ui, |ui| {
                            for r in VideoExportRes::ALL {
                                let (rw, rh) = r.resolve(canvas_w, canvas_h);
                                ui.selectable_value(&mut dlg.resolution, r, format!("{} ({}x{})", r.name(), rw, rh));
                            }
                        });
                    ui.end_row();

                    ui.label("Frame Rate:");
                    ui.horizontal(|ui| {
                        for f in [12u32, 24, 30, 60] {
                            ui.selectable_value(&mut dlg.fps, f, format!("{f} fps"));
                        }
                    });
                    ui.end_row();

                    ui.label("Quality:");
                    ui.horizontal(|ui| {
                        ui.add(egui::Slider::new(&mut dlg.quality, 20..=100).suffix("%"));
                        if dlg.format == VideoExportFormat::Mp4 {
                            ui.label(
                                RichText::new(format!("{:.1} Mbps", bitrate_bps as f64 / 1_000_000.0))
                                    .monospace()
                                    .size(10.5)
                                    .color(TPX_MINT),
                            );
                        }
                    });
                    ui.end_row();

                    ui.label("3D Quality (AA):");
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut dlg.aa_3d, 0, "1x Fast");
                        ui.selectable_value(&mut dlg.aa_3d, 1, "1.5x Smooth");
                        ui.selectable_value(&mut dlg.aa_3d, 2, "2x2 Ultra SSAA");
                    });
                    ui.end_row();

                    ui.label("Audio:");
                    ui.checkbox(&mut dlg.include_audio, "Include Audio Mixdown (AAC / PCM)");
                    ui.end_row();
                });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "Duration: {:.2}s · {} frames · {}x{} · Est. ~{:.1} MB",
                        dur, total_frames, out_w, out_h, est_mb
                    ))
                    .monospace()
                    .size(11.0)
                    .color(TPX_EMERALD),
                );
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("Export {}...", dlg.format.ext().to_uppercase()))
                                .strong()
                                .size(12.5)
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    start_export = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if start_export {
        let stem = doc_title.split('.').next().unwrap_or("T-CreativeStudio");
        let ext = dlg.format.ext();
        if let Some(path) = rfd::FileDialog::new()
            .set_title("T-CreativeStudio — Save Exported Video")
            .set_file_name(format!("{stem}_Video.{ext}"))
            .add_filter(dlg.format.name(), &[ext])
            .save_file()
        {
            app.video_export_dialog = None;
            app.start_video_export_job(path, dlg, dur, out_w, out_h);
        } else {
            app.video_export_dialog = Some(dlg);
        }
    } else if !open || cancel {
        app.video_export_dialog = None;
    } else {
        app.video_export_dialog = Some(dlg);
    }
}

/// Classic **Unsaved Changes Confirmation Dialog** when closing the app!
fn render_quit_confirm_dialog(ctx: &egui::Context, app: &mut PaintItApp) {
    if !app.show_quit_confirm_dialog {
        return;
    }
    let dirty_names: Vec<String> = app
        .documents
        .iter()
        .filter(|d| d.dirty_saved)
        .map(|d| d.title.clone())
        .collect();
    let dirty_timeline = app.video_project.revision != app.saved_video_revision;
    let dirty_3d = app.scene_3d.revision != app.saved_3d_revision;

    let mut save_and_quit = false;
    let mut quit_without_saving = false;
    let mut cancel = false;

    Window::new("Unsaved Changes — T-CreativeStudio")
        .id(egui::Id::new("tcs_quit_confirm_dialog"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.label(
                RichText::new("You have unsaved changes. Are you sure you want to quit?")
                    .strong()
                    .size(13.5),
            );
            ui.add_space(6.0);
            if !dirty_names.is_empty() {
                ui.label(
                    RichText::new(format!("Unsaved document(s): {}", dirty_names.join(", ")))
                        .color(TPX_MINT)
                        .size(11.5),
                );
            }
            if dirty_timeline || dirty_3d {
                let mut extras = Vec::new();
                if dirty_timeline {
                    extras.push("Unified Video Timeline");
                }
                if dirty_3d {
                    extras.push("3D Studio Scene");
                }
                ui.label(
                    RichText::new(format!("Unsaved studio changes: {}", extras.join(" & ")))
                        .color(Color32::from_rgb(255, 200, 95))
                        .size(11.5),
                );
            }
            ui.add_space(10.0);
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Save & Quit")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    save_and_quit = true;
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Don't Save (Quit)")
                                .strong()
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgb(175, 48, 56)),
                    )
                    .clicked()
                {
                    quit_without_saving = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });

    if save_and_quit {
        app.show_quit_confirm_dialog = false;
        if app.save_all_dirty_docs() {
            app.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    } else if quit_without_saving {
        app.show_quit_confirm_dialog = false;
        app.allow_close = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else if cancel {
        app.show_quit_confirm_dialog = false;
    }
}
