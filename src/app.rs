use std::collections::HashMap;
use std::path::PathBuf;

use egui::{ColorImage, Context, Key, TextureHandle, TextureOptions};

use crate::effects::{adjustments, EffectConfig};
use crate::engine::{ColorRgba, Document, Surface};
use crate::io::{self, AppConfig, LoadedDocument};
use crate::tools::{
    FloatingPixels, InteractiveCurve, InteractiveGradient, InteractiveShape, InteractiveText,
    ToolId, ToolSettings,
};
use crate::ui::dialogs::{
    CanvasSizeDialog, EffectDialogState, JpegQualityDialog, LayerPropsDialog, NewBgMode,
    NewImageDialog, ResizeDialog,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragHandle {
    Move,
    Rotate,
    Corner(usize),
    Point(usize),
}

pub enum AppAction {
    OpenNewDialog,
    CreateNewDoc(u32, u32, ColorRgba),
    OpenFileDialog,
    OpenFilePath(PathBuf),
    Save,
    SaveAs,
    SwitchDoc(usize),
    CloseDoc(usize),
    CloseActiveDoc,
    Exit,
    Undo,
    Redo,
    JumpHistory(usize),
    Cut,
    Copy,
    CopyMerged,
    Paste,
    PasteNewLayer,
    PasteNewImage,
    EraseSelection,
    FillSelection,
    SelectAll,
    Deselect,
    InvertSelection,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Zoom100,
    CropToSelection,
    OpenResizeDialog,
    OpenCanvasSizeDialog,
    FlipHorizontal,
    FlipVertical,
    Rotate90Cw,
    Rotate90Ccw,
    Rotate180,
    Flatten,
    AddLayer,
    DeleteLayer,
    DuplicateLayer,
    MergeLayerDown,
    MoveLayerUp,
    MoveLayerDown,
    SelectLayer(usize),
    ImportLayerFromFile,
    FlipLayerHorizontal,
    FlipLayerVertical,
    OpenLayerProperties,
    QuickAutoLevel,
    QuickBlackAndWhite,
    QuickInvertColors,
    QuickSepia,
    OpenEffect(EffectConfig),
    RepeatLastEffect,
    SelectTool(ToolId),
    RefreshInteractiveOverlay,
    CommitInteractive,
    CancelInteractive,
}

pub struct PaintItApp {
    pub config: AppConfig,
    pub documents: Vec<Document>,
    pub active_doc_idx: usize,
    pub next_untitled_num: usize,

    pub active_tool: ToolId,
    pub previous_tool: Option<ToolId>,
    pub tool_settings: ToolSettings,
    pub primary_color: ColorRgba,
    pub secondary_color: ColorRgba,
    pub editing_primary: bool,
    pub colors_expanded: bool,
    pub hex_input: String,
    pub hex_input_synced: String,

    // Panel visibility (F5..F8)
    pub show_tools_panel: bool,
    pub show_history_panel: bool,
    pub show_layers_panel: bool,
    pub show_colors_panel: bool,

    // GPU Texture caches
    pub tpx_logo_tex: Option<TextureHandle>,
    pub checkerboard_tex: TextureHandle,
    pub color_wheel_tex: Option<TextureHandle>,
    pub color_wheel_v_key: i32,
    pub canvas_textures: HashMap<u64, TextureHandle>,
    pub canvas_uploaded_rev: HashMap<u64, (u64, bool)>, // (rev, nearest_filter)
    pub doc_thumbnails: HashMap<u64, TextureHandle>,
    pub doc_thumb_rev: HashMap<u64, u64>,
    pub layer_thumbnails: HashMap<u64, (u64, TextureHandle)>,

    // Tool runtime state
    pub cursor_canvas_pos: Option<[f32; 2]>,
    pub stroke_active: bool,
    pub stroke_secondary: bool,
    pub stroke_last_pos: Option<[f32; 2]>,
    pub drag_start_canvas: Option<[f32; 2]>,
    pub drag_cur_canvas: Option<[f32; 2]>,
    pub drag_start_angle: f32,
    pub active_handle: Option<DragHandle>,
    pub lasso_points: Vec<(f32, f32)>,
    pub move_sel_accum: [f32; 2],
    pub clone_anchor: Option<[f32; 2]>,
    pub clone_offset: Option<[f32; 2]>,
    pub clone_source_snap: Option<Surface>,

    // Interactive uncommitted objects
    pub floating_pixels: Option<FloatingPixels>,
    pub interactive_shape: Option<InteractiveShape>,
    pub interactive_curve: Option<InteractiveCurve>,
    pub interactive_gradient: Option<InteractiveGradient>,
    pub interactive_text: Option<InteractiveText>,

    // Dialogs & status
    pub new_image_dialog: Option<NewImageDialog>,
    pub resize_dialog: Option<ResizeDialog>,
    pub canvas_size_dialog: Option<CanvasSizeDialog>,
    pub layer_props_dialog: Option<LayerPropsDialog>,
    pub effect_dialog: Option<EffectDialogState>,
    pub jpeg_dialog: Option<JpegQualityDialog>,
    pub show_about_dialog: bool,
    pub last_effect: Option<EffectConfig>,
    pub toast: Option<(String, f64)>,
    pub last_time: f64,
    pub last_window_title: String,
    pub auto_screenshot: Option<PathBuf>,
    pub frame_count: u64,
}

impl PaintItApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        startup_files: Vec<PathBuf>,
        auto_screenshot: Option<PathBuf>,
    ) -> Self {
        let config = AppConfig::load();
        crate::ui::apply_theme(&cc.egui_ctx, config.dark_mode);
        let tpx_logo_tex = crate::ui::load_tpx_logo_texture(&cc.egui_ctx);
        let checkerboard_tex = crate::ui::load_checkerboard_texture(&cc.egui_ctx);

        let mut app = Self {
            config,
            documents: Vec::new(),
            active_doc_idx: 0,
            next_untitled_num: 1,
            active_tool: ToolId::Paintbrush,
            previous_tool: None,
            tool_settings: ToolSettings::default(),
            primary_color: ColorRgba::BLACK,
            secondary_color: ColorRgba::WHITE,
            editing_primary: true,
            colors_expanded: false,
            hex_input: "000000".to_string(),
            hex_input_synced: "000000".to_string(),
            show_tools_panel: true,
            show_history_panel: true,
            show_layers_panel: true,
            show_colors_panel: true,
            tpx_logo_tex,
            checkerboard_tex,
            color_wheel_tex: None,
            color_wheel_v_key: -1,
            canvas_textures: HashMap::new(),
            canvas_uploaded_rev: HashMap::new(),
            doc_thumbnails: HashMap::new(),
            doc_thumb_rev: HashMap::new(),
            layer_thumbnails: HashMap::new(),
            cursor_canvas_pos: None,
            stroke_active: false,
            stroke_secondary: false,
            stroke_last_pos: None,
            drag_start_canvas: None,
            drag_cur_canvas: None,
            drag_start_angle: 0.0,
            active_handle: None,
            lasso_points: Vec::new(),
            move_sel_accum: [0.0, 0.0],
            clone_anchor: None,
            clone_offset: None,
            clone_source_snap: None,
            floating_pixels: None,
            interactive_shape: None,
            interactive_curve: None,
            interactive_gradient: None,
            interactive_text: None,
            new_image_dialog: None,
            resize_dialog: None,
            canvas_size_dialog: None,
            layer_props_dialog: None,
            effect_dialog: None,
            jpeg_dialog: None,
            show_about_dialog: false,
            last_effect: None,
            toast: None,
            last_time: 0.0,
            last_window_title: String::new(),
            auto_screenshot,
            frame_count: 0,
        };

        // Open any files passed via command-line arguments; otherwise open a fresh 1280x720 canvas (just like Paint.NET!)
        for path in startup_files {
            app.open_path(path);
        }
        if app.documents.is_empty() {
            app.create_new_doc(1280, 720, ColorRgba::WHITE);
        }

        app
    }

    pub fn active_doc(&self) -> Option<&Document> {
        self.documents.get(self.active_doc_idx)
    }

    pub fn active_doc_mut(&mut self) -> Option<&mut Document> {
        self.documents.get_mut(self.active_doc_idx)
    }

    pub fn has_active_interactive(&self) -> bool {
        self.floating_pixels.is_some()
            || self.interactive_shape.is_some()
            || self.interactive_curve.is_some()
            || self.interactive_gradient.is_some()
            || self.interactive_text.is_some()
    }

    pub fn has_modal_dialog(&self) -> bool {
        self.new_image_dialog.is_some()
            || self.resize_dialog.is_some()
            || self.canvas_size_dialog.is_some()
            || self.layer_props_dialog.is_some()
            || self.effect_dialog.is_some()
            || self.jpeg_dialog.is_some()
            || self.show_about_dialog
    }

    pub fn set_toast(&mut self, msg: String) {
        self.toast = Some((msg, self.last_time + 3.2));
    }

    fn create_new_doc(&mut self, w: u32, h: u32, bg: ColorRgba) {
        let title = format!("Untitled {}", self.next_untitled_num);
        self.next_untitled_num += 1;
        let doc = Document::new_blank(title, w, h, bg);
        self.documents.push(doc);
        self.active_doc_idx = self.documents.len() - 1;
    }

    fn open_path(&mut self, path: PathBuf) {
        match io::load_file(&path) {
            Ok(LoadedDocument::Flat(surf)) => {
                let title = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Image")
                    .to_string();
                let doc = Document::from_surface(title, surf, Some(path.clone()));
                self.documents.push(doc);
                self.active_doc_idx = self.documents.len() - 1;
                self.config.push_recent(path);
                self.set_toast("Image opened".to_string());
            }
            Ok(LoadedDocument::Layered(w, h, layers)) => {
                let title = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Project.pit")
                    .to_string();
                let doc = Document::from_layers(title, w, h, layers, Some(path.clone()));
                self.documents.push(doc);
                self.active_doc_idx = self.documents.len() - 1;
                self.config.push_recent(path);
                self.set_toast("PaintIt project loaded".to_string());
            }
            Err(e) => self.set_toast(format!("Open failed: {e}")),
        }
    }

    pub fn refresh_interactive_overlay(&mut self) {
        // Sync current toolbar settings into active interactive object
        if let Some(sh) = &mut self.interactive_shape {
            sh.kind = self.tool_settings.shape_kind;
            sh.draw_mode = self.tool_settings.shape_draw_mode;
            sh.stroke_color = self.primary_color;
            sh.fill_color = self.secondary_color;
            sh.stroke_width = self.tool_settings.brush_width;
            sh.corner_radius = self.tool_settings.corner_radius;
            sh.antialiasing = self.tool_settings.antialiasing;
        }
        if let Some(cv) = &mut self.interactive_curve {
            cv.color = self.primary_color;
            cv.width = self.tool_settings.brush_width;
            cv.dash = self.tool_settings.dash_style;
            cv.arrow_start = self.tool_settings.arrow_start;
            cv.arrow_end = self.tool_settings.arrow_end;
            cv.antialiasing = self.tool_settings.antialiasing;
        }
        if let Some(g) = &mut self.interactive_gradient {
            g.primary = self.primary_color;
            g.secondary = self.secondary_color;
            g.kind = self.tool_settings.gradient_kind;
            g.mode = self.tool_settings.gradient_mode;
        }
        if let Some(t) = &mut self.interactive_text {
            t.color = self.primary_color;
        }

        let ov = crate::ui::canvas_view::build_interactive_overlay(self);
        if let Some(doc) = self.active_doc_mut() {
            doc.set_overlay(ov);
        }
    }

    pub fn commit_interactive(&mut self) {
        if let Some(fp) = self.floating_pixels.take() {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(layer) = doc.layers.get_mut(fp.layer_index) {
                    fp.render_into(&mut layer.surface);
                    layer.mark_modified();
                }
                doc.set_overlay(None);
                doc.selection.clear();
                doc.push_history(if fp.is_paste { "Paste" } else { "Move Selected Pixels" });
            }
            return;
        }
        if let Some(g) = self.interactive_gradient.take() {
            if let Some(doc) = self.active_doc_mut() {
                let base = doc.active_layer_ref().surface.clone();
                let sel = doc.selection.clone();
                let mut out = Surface::new(doc.width, doc.height);
                crate::tools::gradient::render_gradient(&base, &mut out, &sel, &g);
                doc.active_layer_mut().surface = out;
                doc.active_layer_mut().mark_modified();
                doc.set_overlay(None);
                doc.push_history("Gradient");
            }
            return;
        }
        if let Some(sh) = self.interactive_shape.take() {
            if let Some(doc) = self.active_doc_mut() {
                let sel = doc.selection.clone();
                crate::tools::shapes::render_shape(&mut doc.active_layer_mut().surface, &sel, &sh);
                doc.active_layer_mut().mark_modified();
                doc.set_overlay(None);
                doc.push_history(sh.kind.name());
            }
            return;
        }
        if let Some(cv) = self.interactive_curve.take() {
            if let Some(doc) = self.active_doc_mut() {
                let sel = doc.selection.clone();
                crate::tools::shapes::render_curve(&mut doc.active_layer_mut().surface, &sel, &cv);
                doc.active_layer_mut().mark_modified();
                doc.set_overlay(None);
                doc.push_history("Line / Curve");
            }
            return;
        }
        if let Some(txt) = self.interactive_text.take() {
            if !txt.text.is_empty() {
                let ts = self.tool_settings.clone();
                let col = self.primary_color;
                if let Some(doc) = self.active_doc_mut() {
                    let sel = doc.selection.clone();
                    crate::tools::text::render_text(
                        &mut doc.active_layer_mut().surface,
                        &sel,
                        &txt.text,
                        txt.pos,
                        col,
                        &ts.font_family,
                        ts.font_size,
                        ts.font_bold,
                        ts.font_italic,
                        ts.font_underline,
                        ts.text_align,
                        ts.antialiasing,
                    );
                    doc.active_layer_mut().mark_modified();
                    doc.set_overlay(None);
                    doc.push_history("Text");
                }
            } else if let Some(doc) = self.active_doc_mut() {
                doc.set_overlay(None);
            }
        }
    }

    pub fn cancel_interactive(&mut self) {
        if let Some(fp) = self.floating_pixels.take() {
            if let Some(doc) = self.active_doc_mut() {
                if !fp.is_paste {
                    if let Some(layer) = doc.layers.get_mut(fp.layer_index) {
                        layer.surface = fp.layer_backup;
                        layer.mark_modified();
                    }
                }
                doc.set_overlay(None);
            }
        }
        self.interactive_shape = None;
        self.interactive_curve = None;
        self.interactive_gradient = None;
        self.interactive_text = None;
        if let Some(doc) = self.active_doc_mut() {
            doc.set_overlay(None);
        }
    }

    fn sync_gpu_textures(&mut self, ctx: &Context) {
        // 1. Active document full canvas texture
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            doc.update_composite();
            let nearest = doc.viewport.zoom >= 2.0;
            let need_upload = self
                .canvas_uploaded_rev
                .get(&doc.id)
                .map(|&(rev, old_near)| rev != doc.composite_revision || old_near != nearest)
                .unwrap_or(true);
            if need_upload {
                let ci = ColorImage::from_rgba_unmultiplied(
                    [doc.composite.width as usize, doc.composite.height as usize],
                    &doc.composite.data,
                );
                let opts = if nearest {
                    TextureOptions::NEAREST
                } else {
                    TextureOptions::LINEAR
                };
                if let Some(tex) = self.canvas_textures.get_mut(&doc.id) {
                    tex.set(ci, opts);
                } else {
                    let tex = ctx.load_texture(format!("canvas_{}", doc.id), ci, opts);
                    self.canvas_textures.insert(doc.id, tex);
                }
                self.canvas_uploaded_rev
                    .insert(doc.id, (doc.composite_revision, nearest));
            }

            // 2. Active document layer thumbnails (lazy per-layer revision)
            for layer in &doc.layers {
                let stale = self
                    .layer_thumbnails
                    .get(&layer.id)
                    .map(|(rev, _)| *rev != layer.revision)
                    .unwrap_or(true);
                if stale {
                    let thumb = layer.surface.make_thumbnail(44);
                    let ci = ColorImage::from_rgba_unmultiplied(
                        [thumb.width as usize, thumb.height as usize],
                        &thumb.data,
                    );
                    let tex = ctx.load_texture(format!("layer_thumb_{}", layer.id), ci, TextureOptions::LINEAR);
                    self.layer_thumbnails.insert(layer.id, (layer.revision, tex));
                }
            }
        }

        // 3. Document strip thumbnails
        for doc in &mut self.documents {
            doc.update_composite();
            let stale = self
                .doc_thumb_rev
                .get(&doc.id)
                .map(|&rev| rev != doc.composite_revision)
                .unwrap_or(true);
            if stale {
                let thumb = doc.composite.make_thumbnail(36);
                let ci = ColorImage::from_rgba_unmultiplied(
                    [thumb.width as usize, thumb.height as usize],
                    &thumb.data,
                );
                let tex = ctx.load_texture(format!("doc_thumb_{}", doc.id), ci, TextureOptions::LINEAR);
                self.doc_thumbnails.insert(doc.id, tex);
                self.doc_thumb_rev.insert(doc.id, doc.composite_revision);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context, actions: &mut Vec<AppAction>) {
        if self.has_modal_dialog() {
            return;
        }
        let text_typing = self.interactive_text.is_some();
        let wants_kb = ctx.wants_keyboard_input();

        ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;

            // Interactive Enter / Escape
            if self.has_active_interactive() {
                if i.key_pressed(Key::Enter) && !shift {
                    actions.push(AppAction::CommitInteractive);
                    return;
                }
                if i.key_pressed(Key::Escape) {
                    actions.push(AppAction::CancelInteractive);
                    return;
                }
            }

            // Function keys F4..F8
            if i.key_pressed(Key::F4) {
                actions.push(AppAction::OpenLayerProperties);
            }
            if i.key_pressed(Key::F5) {
                self.show_tools_panel = !self.show_tools_panel;
            }
            if i.key_pressed(Key::F6) {
                self.show_history_panel = !self.show_history_panel;
            }
            if i.key_pressed(Key::F7) {
                self.show_layers_panel = !self.show_layers_panel;
            }
            if i.key_pressed(Key::F8) {
                self.show_colors_panel = !self.show_colors_panel;
            }

            if ctrl {
                if i.key_pressed(Key::N) && !shift {
                    actions.push(AppAction::OpenNewDialog);
                } else if i.key_pressed(Key::N) && shift {
                    actions.push(AppAction::AddLayer);
                } else if i.key_pressed(Key::O) {
                    actions.push(AppAction::OpenFileDialog);
                } else if i.key_pressed(Key::S) && shift {
                    actions.push(AppAction::SaveAs);
                } else if i.key_pressed(Key::S) {
                    actions.push(AppAction::Save);
                } else if i.key_pressed(Key::W) {
                    actions.push(AppAction::CloseActiveDoc);
                } else if i.key_pressed(Key::Z) {
                    actions.push(AppAction::Undo);
                } else if i.key_pressed(Key::Y) {
                    actions.push(AppAction::Redo);
                } else if i.key_pressed(Key::X) && shift {
                    actions.push(AppAction::CropToSelection);
                } else if i.key_pressed(Key::X) {
                    actions.push(AppAction::Cut);
                } else if i.key_pressed(Key::C) && shift {
                    actions.push(AppAction::CopyMerged);
                } else if i.key_pressed(Key::C) {
                    actions.push(AppAction::Copy);
                } else if i.key_pressed(Key::V) && alt {
                    actions.push(AppAction::PasteNewImage);
                } else if i.key_pressed(Key::V) && shift {
                    actions.push(AppAction::PasteNewLayer);
                } else if i.key_pressed(Key::V) {
                    actions.push(AppAction::Paste);
                } else if i.key_pressed(Key::A) {
                    actions.push(AppAction::SelectAll);
                } else if i.key_pressed(Key::D) && shift {
                    actions.push(AppAction::DuplicateLayer);
                } else if i.key_pressed(Key::D) {
                    actions.push(AppAction::Deselect);
                } else if i.key_pressed(Key::I) && shift {
                    actions.push(AppAction::QuickInvertColors);
                } else if i.key_pressed(Key::I) {
                    actions.push(AppAction::InvertSelection);
                } else if i.key_pressed(Key::R) && shift {
                    actions.push(AppAction::OpenCanvasSizeDialog);
                } else if i.key_pressed(Key::R) {
                    actions.push(AppAction::OpenResizeDialog);
                } else if i.key_pressed(Key::M) && shift {
                    actions.push(AppAction::OpenEffect(EffectConfig::Curves {
                        points: vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]],
                        channel: crate::effects::CurveChannel::Rgb,
                    }));
                } else if i.key_pressed(Key::M) {
                    actions.push(AppAction::MergeLayerDown);
                } else if i.key_pressed(Key::F) && shift {
                    actions.push(AppAction::Flatten);
                } else if i.key_pressed(Key::F) {
                    actions.push(AppAction::RepeatLastEffect);
                } else if i.key_pressed(Key::L) && shift {
                    actions.push(AppAction::QuickAutoLevel);
                } else if i.key_pressed(Key::L) {
                    actions.push(AppAction::OpenEffect(EffectConfig::Levels {
                        in_black: 0,
                        in_white: 255,
                        gamma: 1.0,
                        out_black: 0,
                        out_white: 255,
                    }));
                } else if i.key_pressed(Key::G) && shift {
                    actions.push(AppAction::QuickBlackAndWhite);
                } else if i.key_pressed(Key::E) && shift {
                    actions.push(AppAction::QuickSepia);
                } else if i.key_pressed(Key::T) && shift {
                    actions.push(AppAction::OpenEffect(EffectConfig::BrightnessContrast {
                        brightness: 0.0,
                        contrast: 0.0,
                    }));
                } else if i.key_pressed(Key::U) && shift {
                    actions.push(AppAction::OpenEffect(EffectConfig::HueSaturation {
                        hue: 0.0,
                        saturation: 100.0,
                        lightness: 0.0,
                    }));
                } else if i.key_pressed(Key::P) && shift {
                    actions.push(AppAction::OpenEffect(EffectConfig::Posterize { levels: 4 }));
                } else if i.key_pressed(Key::B) {
                    actions.push(AppAction::ZoomFit);
                } else if i.key_pressed(Key::Num0) {
                    actions.push(AppAction::Zoom100);
                } else if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
                    actions.push(AppAction::ZoomIn);
                } else if i.key_pressed(Key::Minus) {
                    actions.push(AppAction::ZoomOut);
                } else if i.key_pressed(Key::Delete) && shift {
                    actions.push(AppAction::DeleteLayer);
                }
                return;
            }

            if text_typing || wants_kb {
                return;
            }

            // Single-key Paint.NET tool & editing shortcuts!
            if i.key_pressed(Key::Delete) {
                actions.push(AppAction::EraseSelection);
            } else if i.key_pressed(Key::Backspace) {
                actions.push(AppAction::FillSelection);
            } else if i.key_pressed(Key::X) {
                std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
            } else if i.key_pressed(Key::D) {
                self.primary_color = ColorRgba::BLACK;
                self.secondary_color = ColorRgba::WHITE;
            } else if i.key_pressed(Key::OpenBracket) {
                self.tool_settings.brush_width = (self.tool_settings.brush_width - 2.0).max(1.0);
            } else if i.key_pressed(Key::CloseBracket) {
                self.tool_settings.brush_width = (self.tool_settings.brush_width + 2.0).min(300.0);
            } else if i.key_pressed(Key::B) {
                actions.push(AppAction::SelectTool(ToolId::Paintbrush));
            } else if i.key_pressed(Key::E) {
                actions.push(AppAction::SelectTool(ToolId::Eraser));
            } else if i.key_pressed(Key::P) {
                actions.push(AppAction::SelectTool(ToolId::Pencil));
            } else if i.key_pressed(Key::F) {
                actions.push(AppAction::SelectTool(ToolId::PaintBucket));
            } else if i.key_pressed(Key::G) {
                actions.push(AppAction::SelectTool(ToolId::Gradient));
            } else if i.key_pressed(Key::K) {
                actions.push(AppAction::SelectTool(ToolId::ColorPicker));
            } else if i.key_pressed(Key::L) {
                actions.push(AppAction::SelectTool(ToolId::CloneStamp));
            } else if i.key_pressed(Key::R) {
                actions.push(AppAction::SelectTool(ToolId::Recolor));
            } else if i.key_pressed(Key::T) {
                actions.push(AppAction::SelectTool(ToolId::Text));
            } else if i.key_pressed(Key::H) {
                actions.push(AppAction::SelectTool(ToolId::Pan));
            } else if i.key_pressed(Key::Z) {
                actions.push(AppAction::SelectTool(ToolId::Zoom));
            } else if i.key_pressed(Key::S) {
                let next = match self.active_tool {
                    ToolId::RectSelect => ToolId::LassoSelect,
                    ToolId::LassoSelect => ToolId::EllipseSelect,
                    ToolId::EllipseSelect => ToolId::MagicWand,
                    _ => ToolId::RectSelect,
                };
                actions.push(AppAction::SelectTool(next));
            } else if i.key_pressed(Key::M) {
                let next = if self.active_tool == ToolId::MoveSelectedPixels {
                    ToolId::MoveSelection
                } else {
                    ToolId::MoveSelectedPixels
                };
                actions.push(AppAction::SelectTool(next));
            } else if i.key_pressed(Key::O) {
                let next = if self.active_tool == ToolId::LineCurve {
                    ToolId::Shapes
                } else {
                    ToolId::LineCurve
                };
                actions.push(AppAction::SelectTool(next));
            }
        });
    }

    fn process_actions(&mut self, ctx: &Context, actions: Vec<AppAction>) {
        for act in actions {
            match act {
                AppAction::OpenNewDialog => {
                    let (w, h) = self
                        .active_doc()
                        .map(|d| (d.width, d.height))
                        .unwrap_or((1280, 720));
                    self.new_image_dialog = Some(NewImageDialog {
                        width: w,
                        height: h,
                        bg_mode: NewBgMode::White,
                    });
                }
                AppAction::CreateNewDoc(w, h, bg) => {
                    self.commit_interactive();
                    self.create_new_doc(w, h, bg);
                }
                AppAction::OpenFileDialog => {
                    if let Some(path) = io::pick_open_file() {
                        self.commit_interactive();
                        self.open_path(path);
                    }
                }
                AppAction::OpenFilePath(p) => {
                    self.commit_interactive();
                    self.open_path(p);
                }
                AppAction::Save => {
                    self.commit_interactive();
                    let existing = self.active_doc().and_then(|d| d.file_path.clone());
                    if let Some(path) = existing {
                        self.save_to_path(path);
                    } else {
                        self.trigger_save_as();
                    }
                }
                AppAction::SaveAs => {
                    self.commit_interactive();
                    self.trigger_save_as();
                }
                AppAction::SwitchDoc(i) => {
                    self.commit_interactive();
                    if i < self.documents.len() {
                        self.active_doc_idx = i;
                    }
                }
                AppAction::CloseDoc(i) => {
                    self.commit_interactive();
                    if i < self.documents.len() {
                        let removed = self.documents.remove(i);
                        self.canvas_textures.remove(&removed.id);
                        self.canvas_uploaded_rev.remove(&removed.id);
                        self.doc_thumbnails.remove(&removed.id);
                        self.doc_thumb_rev.remove(&removed.id);
                        if self.active_doc_idx >= self.documents.len() && !self.documents.is_empty() {
                            self.active_doc_idx = self.documents.len() - 1;
                        }
                    }
                }
                AppAction::CloseActiveDoc => {
                    if !self.documents.is_empty() {
                        let idx = self.active_doc_idx;
                        self.process_actions(ctx, vec![AppAction::CloseDoc(idx)]);
                    }
                }
                AppAction::Exit => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                AppAction::Undo => {
                    self.cancel_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.undo();
                    }
                }
                AppAction::Redo => {
                    self.cancel_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.redo();
                    }
                }
                AppAction::JumpHistory(idx) => {
                    self.cancel_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.jump_history(idx);
                    }
                }
                AppAction::Cut => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        let (surf, _) = doc.extract_selected_surface(false);
                        match io::copy_surface_to_clipboard(&surf) {
                            Ok(()) => {
                                doc.erase_selection();
                                self.set_toast("Cut to clipboard".to_string());
                            }
                            Err(e) => self.set_toast(e),
                        }
                    }
                }
                AppAction::Copy => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        let (surf, _) = doc.extract_selected_surface(false);
                        match io::copy_surface_to_clipboard(&surf) {
                            Ok(()) => self.set_toast("Copied to clipboard".to_string()),
                            Err(e) => self.set_toast(e),
                        }
                    }
                }
                AppAction::CopyMerged => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        let (surf, _) = doc.extract_selected_surface(true);
                        match io::copy_surface_to_clipboard(&surf) {
                            Ok(()) => self.set_toast("Copied merged image to clipboard".to_string()),
                            Err(e) => self.set_toast(e),
                        }
                    }
                }
                AppAction::Paste => {
                    self.commit_interactive();
                    match io::paste_surface_from_clipboard() {
                        Ok(surf) => {
                            let (pw, ph) = (surf.width, surf.height);
                            if let Some(doc) = self.active_doc_mut() {
                                let layer_idx = doc.active_layer;
                                let backup = doc.active_layer_ref().surface.clone();
                                let cx = doc.width as f32 * 0.5;
                                let cy = doc.height as f32 * 0.5;
                                self.floating_pixels = Some(FloatingPixels {
                                    pixels: surf,
                                    orig_bounds: crate::engine::IntRect::new(0, 0, pw as i32, ph as i32),
                                    center: [cx, cy],
                                    size: [pw as f32, ph as f32],
                                    angle: 0.0,
                                    layer_backup: backup,
                                    layer_index: layer_idx,
                                    is_paste: true,
                                });
                                self.active_tool = ToolId::MoveSelectedPixels;
                                self.refresh_interactive_overlay();
                                self.set_toast("Pasted — drag to position, Enter to finish".to_string());
                            }
                        }
                        Err(e) => self.set_toast(e),
                    }
                }
                AppAction::PasteNewLayer => {
                    self.commit_interactive();
                    match io::paste_surface_from_clipboard() {
                        Ok(surf) => {
                            if let Some(doc) = self.active_doc_mut() {
                                doc.add_layer_from_surface("Pasted Layer", surf);
                                self.set_toast("Pasted into new layer".to_string());
                            }
                        }
                        Err(e) => self.set_toast(e),
                    }
                }
                AppAction::PasteNewImage => {
                    self.commit_interactive();
                    match io::paste_surface_from_clipboard() {
                        Ok(surf) => {
                            let title = format!("Clipboard {}", self.next_untitled_num);
                            self.next_untitled_num += 1;
                            let doc = Document::from_surface(title, surf, None);
                            self.documents.push(doc);
                            self.active_doc_idx = self.documents.len() - 1;
                            self.set_toast("Pasted into new image".to_string());
                        }
                        Err(e) => self.set_toast(e),
                    }
                }
                AppAction::EraseSelection => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.erase_selection();
                    }
                }
                AppAction::FillSelection => {
                    self.commit_interactive();
                    let pri = self.primary_color;
                    if let Some(doc) = self.active_doc_mut() {
                        doc.fill_selection(pri);
                    }
                }
                AppAction::SelectAll => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.selection.select_all();
                        doc.push_history("Select All");
                    }
                }
                AppAction::Deselect => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if doc.selection.is_active() {
                            doc.selection.clear();
                            doc.push_history("Deselect");
                        }
                    }
                }
                AppAction::InvertSelection => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.selection.invert();
                        doc.push_history("Invert Selection");
                    }
                }
                AppAction::ZoomIn => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.viewport.zoom = (doc.viewport.zoom * 1.25).clamp(0.05, 32.0);
                    }
                }
                AppAction::ZoomOut => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.viewport.zoom = (doc.viewport.zoom / 1.25).clamp(0.05, 32.0);
                    }
                }
                AppAction::ZoomFit => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.viewport.fit_requested = true;
                    }
                }
                AppAction::Zoom100 => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.viewport.zoom = 1.0;
                        doc.viewport.pan = [0.0, 0.0];
                    }
                }
                AppAction::CropToSelection => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if doc.crop_to_selection() {
                            doc.viewport.fit_requested = true;
                        }
                    }
                }
                AppAction::OpenResizeDialog => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        self.resize_dialog = Some(ResizeDialog {
                            width: doc.width,
                            height: doc.height,
                            orig_w: doc.width,
                            orig_h: doc.height,
                            maintain_aspect: true,
                            by_percent: false,
                            percent: 100.0,
                            method: crate::engine::ResampleMethod::Lanczos3,
                        });
                    }
                }
                AppAction::OpenCanvasSizeDialog => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        self.canvas_size_dialog = Some(CanvasSizeDialog {
                            width: doc.width,
                            height: doc.height,
                            anchor_x: 0,
                            anchor_y: 0,
                            bg_mode: NewBgMode::Transparent,
                        });
                    }
                }
                AppAction::FlipHorizontal => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.flip_horizontal();
                    }
                }
                AppAction::FlipVertical => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.flip_vertical();
                    }
                }
                AppAction::Rotate90Cw => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.rotate_90_cw();
                        doc.viewport.fit_requested = true;
                    }
                }
                AppAction::Rotate90Ccw => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.rotate_90_ccw();
                        doc.viewport.fit_requested = true;
                    }
                }
                AppAction::Rotate180 => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.rotate_180();
                    }
                }
                AppAction::Flatten => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.flatten();
                    }
                }
                AppAction::AddLayer => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.add_layer();
                    }
                }
                AppAction::DeleteLayer => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.delete_active_layer();
                    }
                }
                AppAction::DuplicateLayer => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.duplicate_active_layer();
                    }
                }
                AppAction::MergeLayerDown => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.merge_layer_down();
                    }
                }
                AppAction::MoveLayerUp => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.move_layer_up();
                    }
                }
                AppAction::MoveLayerDown => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.move_layer_down();
                    }
                }
                AppAction::SelectLayer(idx) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if idx < doc.layers.len() {
                            doc.active_layer = idx;
                        }
                    }
                }
                AppAction::ImportLayerFromFile => {
                    self.commit_interactive();
                    if let Some(path) = io::pick_open_file() {
                        match io::load_file(&path) {
                            Ok(LoadedDocument::Flat(surf)) => {
                                let name = path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("Imported Layer")
                                    .to_string();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.add_layer_from_surface(name, surf);
                                }
                            }
                            Ok(LoadedDocument::Layered(w, h, layers)) => {
                                let flat = crate::engine::Compositor::flatten(&layers, w, h);
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.add_layer_from_surface("Imported Project", flat);
                                }
                            }
                            Err(e) => self.set_toast(format!("Import failed: {e}")),
                        }
                    }
                }
                AppAction::FlipLayerHorizontal => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.active_layer_mut().surface.flip_horizontal();
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_all();
                        doc.push_history("Flip Layer Horizontal");
                    }
                }
                AppAction::FlipLayerVertical => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.active_layer_mut().surface.flip_vertical();
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_all();
                        doc.push_history("Flip Layer Vertical");
                    }
                }
                AppAction::OpenLayerProperties => {
                    if let Some(doc) = self.active_doc() {
                        let l = doc.active_layer_ref();
                        self.layer_props_dialog = Some(LayerPropsDialog {
                            layer_index: doc.active_layer,
                            name: l.name.clone(),
                            visible: l.visible,
                            blend_mode: l.blend_mode,
                            opacity: l.opacity,
                            orig_name: l.name.clone(),
                            orig_visible: l.visible,
                            orig_blend_mode: l.blend_mode,
                            orig_opacity: l.opacity,
                        });
                    }
                }
                AppAction::QuickAutoLevel => self.apply_instant_adjustment("Auto-Level", adjustments::auto_level),
                AppAction::QuickBlackAndWhite => {
                    self.apply_instant_adjustment("Black and White", adjustments::black_and_white)
                }
                AppAction::QuickInvertColors => {
                    self.apply_instant_adjustment("Invert Colors", adjustments::invert_colors)
                }
                AppAction::QuickSepia => self.apply_instant_adjustment("Sepia", adjustments::sepia),
                AppAction::OpenEffect(cfg) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        let src = doc.active_layer_ref().surface.clone();
                        let hist = adjustments::compute_luminance_histogram(&src);
                        self.effect_dialog = Some(EffectDialogState {
                            config: cfg.clone(),
                            initial_config: cfg,
                            source_surface: src,
                            target_layer_index: doc.active_layer,
                            histogram: hist,
                            dirty_preview: true,
                        });
                    }
                }
                AppAction::RepeatLastEffect => {
                    self.commit_interactive();
                    if let Some(eff) = self.last_effect.clone() {
                        let pri = self.primary_color;
                        let sec = self.secondary_color;
                        if let Some(doc) = self.active_doc_mut() {
                            let src = doc.active_layer_ref().surface.clone();
                            let sel = doc.selection.clone();
                            let out = eff.apply(&src, &sel, pri, sec);
                            doc.active_layer_mut().surface = out;
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_all();
                            doc.push_history(eff.name());
                        }
                    }
                }
                AppAction::SelectTool(tool) => {
                    if tool != self.active_tool {
                        self.commit_interactive();
                        self.previous_tool = Some(self.active_tool);
                        self.active_tool = tool;
                    }
                }
                AppAction::RefreshInteractiveOverlay => {
                    self.refresh_interactive_overlay();
                }
                AppAction::CommitInteractive => {
                    self.commit_interactive();
                }
                AppAction::CancelInteractive => {
                    self.cancel_interactive();
                }
            }
        }
    }

    fn apply_instant_adjustment<F>(&mut self, name: &str, f: F)
    where
        F: Fn(&Surface, &crate::engine::Selection) -> Surface,
    {
        self.commit_interactive();
        if let Some(doc) = self.active_doc_mut() {
            let src = doc.active_layer_ref().surface.clone();
            let sel = doc.selection.clone();
            let out = f(&src, &sel);
            doc.active_layer_mut().surface = out;
            doc.active_layer_mut().mark_modified();
            doc.mark_dirty_all();
            doc.push_history(name);
        }
    }

    fn trigger_save_as(&mut self) {
        let default_name = self
            .active_doc()
            .map(|d| {
                if d.title.contains('.') {
                    d.title.clone()
                } else {
                    format!("{}.png", d.title)
                }
            })
            .unwrap_or_else(|| "Untitled.png".to_string());
        if let Some(path) = io::pick_save_file(&default_name) {
            self.save_to_path(path);
        }
    }

    fn save_to_path(&mut self, path: PathBuf) {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("png")
            .to_ascii_lowercase();
        if ext == "jpg" || ext == "jpeg" {
            self.jpeg_dialog = Some(JpegQualityDialog { path, quality: 92 });
            return;
        }
        let res = self.active_doc().map(|d| io::save_document(d, &path, 92));
        match res {
            Some(Ok(())) => {
                if let Some(doc) = self.active_doc_mut() {
                    doc.file_path = Some(path.clone());
                    if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                        doc.title = name.to_string();
                    }
                    doc.dirty_saved = false;
                }
                self.config.push_recent(path);
                self.set_toast("Saved successfully!".to_string());
            }
            Some(Err(e)) => self.set_toast(format!("Save failed: {e}")),
            None => {}
        }
    }
}

impl eframe::App for PaintItApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.last_time = ctx.input(|i| i.time);

        // Handle OS file drag-and-drop onto window!
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            self.open_path(path);
        }

        // Sync window title with active document (only when changed!)
        let desired_title = if let Some(doc) = self.active_doc() {
            let dirty = if doc.dirty_saved { "*" } else { "" };
            format!("{}{} — PaintIt (TPX)", doc.title, dirty)
        } else {
            "PaintIt — TPX".to_string()
        };
        if desired_title != self.last_window_title {
            self.last_window_title = desired_title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(desired_title));
        }

        let mut actions = Vec::new();
        self.handle_shortcuts(ctx, &mut actions);

        // Ensure GPU textures are up to date before drawing UI
        self.sync_gpu_textures(ctx);

        // Render Paint.NET UI layout
        crate::ui::menu_bar::render_top_bars(ctx, self, &mut actions);
        crate::ui::panels::render_side_panels(ctx, self, &mut actions);
        crate::ui::canvas_view::render_canvas_and_status(ctx, self, &mut actions);
        crate::ui::dialogs::render_dialogs(ctx, self, &mut actions);

        if !actions.is_empty() {
            self.process_actions(ctx, actions);
            self.sync_gpu_textures(ctx);
        }

        // Optional automated screenshot capture for visual testing (`--screenshot <path>`)
        if self.auto_screenshot.is_some() {
            self.frame_count += 1;
            if self.frame_count == 4 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            } else if self.frame_count < 4 {
                ctx.request_repaint();
            }
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                if let Some(path) = self.auto_screenshot.take() {
                    let w = img.width() as u32;
                    let h = img.height() as u32;
                    let mut raw = Vec::with_capacity((w * h * 4) as usize);
                    for c in &img.pixels {
                        raw.extend_from_slice(&[c.r(), c.g(), c.b(), c.a()]);
                    }
                    if let Some(buf) = image::RgbaImage::from_raw(w, h, raw) {
                        let _ = buf.save(&path);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}
