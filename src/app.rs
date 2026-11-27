use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{ColorImage, Context, Key, TextureHandle, TextureOptions};

use crate::audio::{AudioClip, AudioProject, LiveAudioEngine};
use crate::effects::{
    adjustments, bg_remove,
    procedural::{generate_procedural_texture, ProceduralTexKind},
    EffectConfig,
};
use crate::engine::{
    AlignKind, ColorRgba, Document, GuideAxis, IntRect, Layer, LayerKind, ShapeLayerData, Surface,
    TextLayerData,
};
use crate::io::{self, AppConfig, ExportFormat, LoadedDocument};
use crate::studio3d::{Mesh3D, Scene3D};
use crate::tools::{
    brushes::{self, StrokeContext},
    retouch, BrushCategory, BrushPreset, CustomBrushTip, FloatingPixels, InteractiveCurve,
    InteractiveGradient, InteractiveShape, InteractiveText, LogoShapeKind, MeshWarp,
    PerspectiveTransform, ToolId, ToolSettings, VectorLayerData, VectorPath,
};
use crate::ui::audio_studio::{AudioStudioSignal, AudioStudioUiState};
use crate::ui::dialogs::{
    CanvasSizeDialog, ColorRangeDialog, EffectDialogState, ExportDialog, JpegQualityDialog,
    LayerPropsDialog, LayerStylesDialog, NewBgMode, NewImageDialog, RefineSelectionDialog,
    ResizeDialog, SpriteSheetDialog, TimelapseDialog,
};
use crate::ui::history_graph::{HistoryGraphAction, HistoryGraphWindow};
use crate::ui::studio3d_ui::{Studio3DSignal, Studio3DUiState};
use crate::ui::timeline::{TimelineAction, TimelineUiState};
use crate::ui::video_studio::{VideoStudioSignal, VideoStudioUiState};
use crate::video::{VideoClip, VideoClipSource, VideoProject, VideoTrackKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioMode {
    Studio2D,
    Audio,
    Video,
    Studio3D,
}

impl StudioMode {
    pub const ALL: [Self; 4] = [Self::Studio2D, Self::Audio, Self::Video, Self::Studio3D];
    pub fn pill_name(self) -> &'static str {
        match self {
            Self::Studio2D => "2D",
            Self::Audio => "Audio",
            Self::Video => "Video",
            Self::Studio3D => "3D",
        }
    }
    pub fn full_name(self) -> &'static str {
        match self {
            Self::Studio2D => "2D Draw / Photo / SVG / Anim",
            Self::Audio => "Audio Studio (Audacity DSP)",
            Self::Video => "Video Editor (CapCut-Style)",
            Self::Studio3D => "3D Studio (Blender-Lite + Physics)",
        }
    }
    pub fn shortcut(self) -> &'static str {
        match self {
            Self::Studio2D => "Alt+1",
            Self::Audio => "Alt+2",
            Self::Video => "Alt+3",
            Self::Studio3D => "Alt+4",
        }
    }
}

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
    OpenExportDialog,
    SwitchDoc(usize),
    CloseDoc(usize),
    CloseActiveDoc,
    Exit,
    Undo,
    Redo,
    JumpHistory(usize),
    JumpHistoryNode(u64),
    ForkHistoryBranch(Option<String>),
    OpenHistoryGraph,
    Cut,
    Copy,
    CopyMerged,
    Paste,
    PasteNewLayer,
    PasteNewImage,
    EraseSelection,
    FillSelection,
    ContentAwareFillSelection,
    SelectAll,
    Deselect,
    InvertSelection,
    OpenRefineSelectionDialog,
    OpenColorRangeDialog,
    ToggleQuickMask,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    Zoom100,
    ClearGuides,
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
    AddGroup,
    AddAdjustmentLayer(EffectConfig),
    EditAdjustmentLayer(usize),
    DeleteLayer,
    DuplicateLayer,
    MergeLayerDown,
    MoveLayerUp,
    MoveLayerDown,
    ReorderLayer(usize, usize),
    SelectLayer(usize),
    ImportLayerFromFile,
    FlipLayerHorizontal,
    FlipLayerVertical,
    OpenLayerProperties,
    OpenLayerStylesDialog,
    AddLayerMask(bool),
    DeleteLayerMask,
    ApplyLayerMask,
    InvertLayerMask,
    ToggleMaskEdit(usize),
    ToggleClipMask,
    RasterizeLayer,
    EditSmartLayer(usize),
    AlignLayer(AlignKind),
    StartPerspectiveTransform,
    StartMeshWarp,
    VectorPenStroke,
    VectorPenFill,
    VectorPenToSelection,
    AddVectorLogoShape(LogoShapeKind),
    ExportSvgVector,
    GenerateProceduralLayer(ProceduralTexKind),
    ExtractImagePalette,
    LoadReferenceImage,
    OpenTimelapseDialog,
    OpenSpriteSheetDialog,
    ExportAnimationGif,
    ExportAnimationPngSeq,
    QuickAutoLevel,
    QuickBlackAndWhite,
    QuickInvertColors,
    QuickSepia,
    QuickRemoveBackground,
    OpenEffect(EffectConfig),
    RepeatLastEffect,
    SelectTool(ToolId),
    SelectBrushPreset(BrushPreset),
    LoadCustomBrushTip,
    RefreshInteractiveOverlay,
    CommitInteractive,
    CancelInteractive,
}

pub struct PaintItApp {
    pub config: AppConfig,
    pub studio_mode: StudioMode,
    pub prev_studio_mode: StudioMode,
    pub show_command_palette: bool,
    pub command_palette_query: String,
    pub audio_project: AudioProject,
    pub audio_engine: LiveAudioEngine,
    pub audio_ui: AudioStudioUiState,
    pub video_project: VideoProject,
    pub video_ui: VideoStudioUiState,
    pub scene_3d: Scene3D,
    pub studio3d_ui: Studio3DUiState,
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

    // Panel visibility (F5..F11)
    pub show_tools_panel: bool,
    pub show_history_panel: bool,
    pub show_layers_panel: bool,
    pub show_colors_panel: bool,
    pub show_brushes_panel: bool,
    pub show_navigator_panel: bool,
    pub show_timeline_panel: bool,
    pub show_vector_logo_panel: bool,
    pub brush_category_filter: BrushCategory,

    // SVG Logo Studio selection state
    pub selected_vector_obj: Option<usize>,
    pub selected_vector_node: Option<usize>,
    pub vector_drag_dirty: bool,
    pub last_saved_win_rect: Option<([f32; 2], [f32; 2], bool)>,

    // Navigator & Reference Window (F10)
    pub ref_window_tab: u8,
    pub ref_image: Option<Surface>,
    pub ref_image_tex: Option<TextureHandle>,
    pub ref_zoom: f32,
    pub ref_pan: [f32; 2],
    pub ref_flip_h: bool,
    pub last_viewport_size: [f32; 2],

    // Quick Mask overlay texture
    pub quick_mask_tex: Option<TextureHandle>,
    pub quick_mask_dirty: bool,

    // GPU Texture caches
    pub tpx_logo_tex: Option<TextureHandle>,
    pub checkerboard_tex: TextureHandle,
    pub color_wheel_tex: Option<TextureHandle>,
    pub color_wheel_v_key: i32,
    pub canvas_textures: HashMap<u64, TextureHandle>,
    pub canvas_uploaded_rev: HashMap<u64, (u64, bool)>,
    pub doc_thumbnails: HashMap<u64, TextureHandle>,
    pub doc_thumb_rev: HashMap<u64, u64>,
    pub layer_thumbnails: HashMap<u64, (u64, TextureHandle)>,
    pub mask_thumbnails: HashMap<u64, (u64, TextureHandle)>,
    pub brush_previews: HashMap<BrushPreset, TextureHandle>,
    pub brush_previews_dark: bool,
    pub custom_brush_tip: Option<CustomBrushTip>,

    // Tool runtime state
    pub cursor_canvas_pos: Option<[f32; 2]>,
    pub stroke_active: bool,
    pub stroke_secondary: bool,
    pub stroke_last_pos: Option<[f32; 2]>,
    pub stabilized_pos: Option<[f32; 2]>,
    pub stroke_pressure: f32,
    pub smart_erase_target: Option<[u8; 4]>,
    pub inpaint_mask: Option<Vec<u8>>,
    pub drag_start_canvas: Option<[f32; 2]>,
    pub drag_cur_canvas: Option<[f32; 2]>,
    pub drag_start_angle: f32,
    pub active_handle: Option<DragHandle>,
    pub lasso_points: Vec<(f32, f32)>,
    pub move_sel_accum: [f32; 2],
    pub clone_anchor: Option<[f32; 2]>,
    pub clone_offset: Option<[f32; 2]>,
    pub clone_source_snap: Option<Surface>,
    pub dragging_guide: Option<(GuideAxis, Option<usize>)>,
    pub dragging_split_preview: bool,
    pub active_snap_lines: (Option<f32>, Option<f32>),
    pub drag_layer_idx: Option<usize>,

    // Interactive uncommitted objects
    pub floating_pixels: Option<FloatingPixels>,
    pub perspective_transform: Option<PerspectiveTransform>,
    pub mesh_warp: Option<MeshWarp>,
    pub vector_path: VectorPath,
    pub interactive_shape: Option<InteractiveShape>,
    pub interactive_curve: Option<InteractiveCurve>,
    pub interactive_gradient: Option<InteractiveGradient>,
    pub interactive_text: Option<InteractiveText>,

    // Studio windows & dialogs
    pub timeline_ui: TimelineUiState,
    pub history_graph: HistoryGraphWindow,
    pub new_image_dialog: Option<NewImageDialog>,
    pub resize_dialog: Option<ResizeDialog>,
    pub canvas_size_dialog: Option<CanvasSizeDialog>,
    pub layer_props_dialog: Option<LayerPropsDialog>,
    pub layer_styles_dialog: Option<LayerStylesDialog>,
    pub refine_sel_dialog: Option<RefineSelectionDialog>,
    pub color_range_dialog: Option<ColorRangeDialog>,
    pub export_dialog: Option<ExportDialog>,
    pub timelapse_dialog: Option<TimelapseDialog>,
    pub spritesheet_dialog: Option<SpriteSheetDialog>,
    pub effect_dialog: Option<EffectDialogState>,
    pub jpeg_dialog: Option<JpegQualityDialog>,
    pub show_about_dialog: bool,
    pub last_effect: Option<EffectConfig>,
    pub toast: Option<(String, f64, f64)>, // (msg, start_time, end_time)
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
        let dark = config.dark_mode;
        crate::ui::apply_theme(&cc.egui_ctx, dark);
        let tpx_logo_tex = crate::ui::load_tpx_logo_texture(&cc.egui_ctx);
        let checkerboard_tex = crate::ui::load_checkerboard_texture(&cc.egui_ctx);

        let mut app = Self {
            config,
            studio_mode: StudioMode::Studio2D,
            prev_studio_mode: StudioMode::Studio2D,
            show_command_palette: false,
            command_palette_query: String::new(),
            audio_project: AudioProject::new(),
            audio_engine: LiveAudioEngine::new(),
            audio_ui: AudioStudioUiState::default(),
            video_project: VideoProject::default(),
            video_ui: VideoStudioUiState::default(),
            scene_3d: Scene3D::new_starter(),
            studio3d_ui: Studio3DUiState::default(),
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
            show_brushes_panel: true,
            show_navigator_panel: false,
            show_timeline_panel: false,
            show_vector_logo_panel: false,
            brush_category_filter: BrushCategory::Pencils,
            selected_vector_obj: None,
            selected_vector_node: None,
            vector_drag_dirty: false,
            last_saved_win_rect: None,
            ref_window_tab: 0,
            ref_image: None,
            ref_image_tex: None,
            ref_zoom: 1.0,
            ref_pan: [0.0, 0.0],
            ref_flip_h: false,
            last_viewport_size: [900.0, 620.0],
            quick_mask_tex: None,
            quick_mask_dirty: false,
            tpx_logo_tex,
            checkerboard_tex,
            color_wheel_tex: None,
            color_wheel_v_key: -1,
            canvas_textures: HashMap::new(),
            canvas_uploaded_rev: HashMap::new(),
            doc_thumbnails: HashMap::new(),
            doc_thumb_rev: HashMap::new(),
            layer_thumbnails: HashMap::new(),
            mask_thumbnails: HashMap::new(),
            brush_previews: HashMap::new(),
            brush_previews_dark: dark,
            custom_brush_tip: None,
            cursor_canvas_pos: None,
            stroke_active: false,
            stroke_secondary: false,
            stroke_last_pos: None,
            stabilized_pos: None,
            stroke_pressure: 1.0,
            smart_erase_target: None,
            inpaint_mask: None,
            drag_start_canvas: None,
            drag_cur_canvas: None,
            drag_start_angle: 0.0,
            active_handle: None,
            lasso_points: Vec::new(),
            move_sel_accum: [0.0, 0.0],
            clone_anchor: None,
            clone_offset: None,
            clone_source_snap: None,
            dragging_guide: None,
            dragging_split_preview: false,
            active_snap_lines: (None, None),
            drag_layer_idx: None,
            floating_pixels: None,
            perspective_transform: None,
            mesh_warp: None,
            vector_path: VectorPath::default(),
            interactive_shape: None,
            interactive_curve: None,
            interactive_gradient: None,
            interactive_text: None,
            timeline_ui: TimelineUiState::default(),
            history_graph: HistoryGraphWindow::default(),
            new_image_dialog: None,
            resize_dialog: None,
            canvas_size_dialog: None,
            layer_props_dialog: None,
            layer_styles_dialog: None,
            refine_sel_dialog: None,
            color_range_dialog: None,
            export_dialog: None,
            timelapse_dialog: None,
            spritesheet_dialog: None,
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
            || self.perspective_transform.is_some()
            || self.mesh_warp.is_some()
            || !self.vector_path.is_empty()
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
            || self.layer_styles_dialog.is_some()
            || self.refine_sel_dialog.is_some()
            || self.color_range_dialog.is_some()
            || self.export_dialog.is_some()
            || self.timelapse_dialog.is_some()
            || self.spritesheet_dialog.is_some()
            || self.jpeg_dialog.is_some()
            || self.show_about_dialog
    }

    pub fn set_toast(&mut self, msg: String) {
        self.toast = Some((msg, self.last_time, self.last_time + 3.0));
    }

    fn create_new_doc(&mut self, w: u32, h: u32, bg: ColorRgba) {
        let title = format!("Untitled {}", self.next_untitled_num);
        self.next_untitled_num += 1;
        let mut doc = Document::new_blank(title, w, h, bg);
        doc.history_settings = self.config.history_settings.clone();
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
                let mut doc = Document::from_surface(title, surf, Some(path.clone()));
                doc.history_settings = self.config.history_settings.clone();
                self.documents.push(doc);
                self.active_doc_idx = self.documents.len() - 1;
                self.config.push_recent(path);
                self.set_toast("Image opened".to_string());
            }
            Ok(LoadedDocument::Layered(w, h, layers)) => {
                let count = layers.len();
                let title = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Project")
                    .to_string();
                let mut doc = Document::from_layers(title, w, h, layers, Some(path.clone()));
                doc.history_settings = self.config.history_settings.clone();
                self.documents.push(doc);
                self.active_doc_idx = self.documents.len() - 1;
                self.config.push_recent(path);
                self.set_toast(format!("Loaded layered project ({count} layers)"));
            }
            Err(e) => self.set_toast(format!("Open failed: {e}")),
        }
    }

    pub fn refresh_interactive_overlay(&mut self) {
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
            cv.spline_mode = self.tool_settings.curve_spline_mode;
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
        self.active_snap_lines = (None, None);
        if let Some(mw) = self.mesh_warp.take() {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(layer) = doc.layers.get_mut(mw.layer_index) {
                    mw.render_into(&mut layer.surface);
                    layer.rasterize();
                    layer.mark_modified();
                }
                doc.set_overlay(None);
                doc.selection.clear();
                doc.push_history("Mesh Warp");
            }
            return;
        }
        if self.active_tool == ToolId::VectorPen && self.vector_path.nodes.len() >= 2 {
            self.stroke_vector_path();
            return;
        }
        if let Some(pt) = self.perspective_transform.take() {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(layer) = doc.layers.get_mut(pt.layer_index) {
                    pt.render_into(&mut layer.surface);
                    layer.rasterize();
                    layer.mark_modified();
                }
                doc.set_overlay(None);
                doc.selection.clear();
                doc.push_history("Perspective Transform");
            }
            return;
        }
        if let Some(fp) = self.floating_pixels.take() {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(layer) = doc.layers.get_mut(fp.layer_index) {
                    fp.render_into(&mut layer.surface);
                    layer.rasterize();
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
                doc.active_layer_mut().rasterize();
                doc.active_layer_mut().mark_modified();
                doc.set_overlay(None);
                doc.push_history("Gradient");
            }
            return;
        }
        if let Some(sh) = self.interactive_shape.take() {
            let smart = self.tool_settings.create_smart_layers;
            if let Some(doc) = self.active_doc_mut() {
                if let Some(edit_idx) = sh.editing_layer_idx {
                    if let Some(layer) = doc.layers.get_mut(edit_idx) {
                        layer.kind = LayerKind::Shape(ShapeLayerData {
                            rect: sh.rect,
                            kind: sh.kind,
                            draw_mode: sh.draw_mode,
                            stroke_color: sh.stroke_color,
                            fill_color: sh.fill_color,
                            stroke_width: sh.stroke_width,
                            corner_radius: sh.corner_radius,
                            antialiasing: sh.antialiasing,
                        });
                        layer.rerender_smart();
                    }
                    doc.set_overlay(None);
                    doc.push_history("Edit Shape Layer");
                } else if smart && !doc.selection.is_active() {
                    doc.set_overlay(None);
                    doc.add_shape_layer(ShapeLayerData {
                        rect: sh.rect,
                        kind: sh.kind,
                        draw_mode: sh.draw_mode,
                        stroke_color: sh.stroke_color,
                        fill_color: sh.fill_color,
                        stroke_width: sh.stroke_width,
                        corner_radius: sh.corner_radius,
                        antialiasing: sh.antialiasing,
                    });
                } else {
                    let sel = doc.selection.clone();
                    crate::tools::shapes::render_shape(
                        &mut doc.active_layer_mut().surface,
                        &sel,
                        &sh,
                    );
                    doc.active_layer_mut().rasterize();
                    doc.active_layer_mut().mark_modified();
                    doc.set_overlay(None);
                    doc.push_history(sh.kind.name());
                }
            }
            return;
        }
        if let Some(cv) = self.interactive_curve.take() {
            if let Some(doc) = self.active_doc_mut() {
                let sel = doc.selection.clone();
                crate::tools::shapes::render_curve(&mut doc.active_layer_mut().surface, &sel, &cv);
                doc.active_layer_mut().rasterize();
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
                    let td = TextLayerData {
                        text: txt.text.clone(),
                        pos: txt.pos,
                        color: col,
                        font_family: ts.font_family.clone(),
                        font_size: ts.font_size,
                        bold: ts.font_bold,
                        italic: ts.font_italic,
                        underline: ts.font_underline,
                        align: ts.text_align,
                        antialiasing: ts.antialiasing,
                    };
                    if let Some(edit_idx) = txt.editing_layer_idx {
                        if let Some(layer) = doc.layers.get_mut(edit_idx) {
                            layer.kind = LayerKind::Text(td);
                            layer.rerender_smart();
                        }
                        doc.set_overlay(None);
                        doc.push_history("Edit Text Layer");
                    } else if ts.create_smart_layers && !doc.selection.is_active() {
                        doc.set_overlay(None);
                        doc.add_text_layer(td);
                    } else {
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
                        doc.active_layer_mut().rasterize();
                        doc.active_layer_mut().mark_modified();
                        doc.set_overlay(None);
                        doc.push_history("Text");
                    }
                }
            } else if let Some(doc) = self.active_doc_mut() {
                doc.set_overlay(None);
            }
        }
    }

    pub fn cancel_interactive(&mut self) {
        self.active_snap_lines = (None, None);
        if let Some(mw) = self.mesh_warp.take() {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(layer) = doc.layers.get_mut(mw.layer_index) {
                    layer.surface = mw.layer_backup;
                    layer.mark_modified();
                }
                doc.set_overlay(None);
            }
        }
        if !self.vector_path.is_empty() && self.active_tool == ToolId::VectorPen {
            self.vector_path.clear();
        }
        if let Some(pt) = self.perspective_transform.take() {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(layer) = doc.layers.get_mut(pt.layer_index) {
                    layer.surface = pt.layer_backup;
                    layer.mark_modified();
                }
                doc.set_overlay(None);
            }
        }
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
        self.inpaint_mask = None;
        if let Some(doc) = self.active_doc_mut() {
            doc.set_overlay(None);
        }
    }

    fn ensure_brush_previews(&mut self, ctx: &Context) {
        if self.brush_previews_dark != self.config.dark_mode {
            self.brush_previews.clear();
            self.brush_previews_dark = self.config.dark_mode;
        }
        if !self.show_brushes_panel {
            return;
        }
        let dark = self.config.dark_mode;
        let tip = self.custom_brush_tip.as_ref();
        for &preset in BrushPreset::ALL.iter() {
            if !self.brush_previews.contains_key(&preset) {
                let surf = brushes::render_brush_preview(preset, dark, tip);
                let ci = ColorImage::from_rgba_unmultiplied(
                    [surf.width as usize, surf.height as usize],
                    &surf.data,
                );
                let tex = ctx.load_texture(format!("brush_prev_{preset:?}"), ci, TextureOptions::LINEAR);
                self.brush_previews.insert(preset, tex);
            }
        }
        if tip.is_some() && !self.brush_previews.contains_key(&BrushPreset::CustomTip) {
            let surf = brushes::render_brush_preview(BrushPreset::CustomTip, dark, tip);
            let ci = ColorImage::from_rgba_unmultiplied(
                [surf.width as usize, surf.height as usize],
                &surf.data,
            );
            let tex = ctx.load_texture("brush_prev_CustomTip", ci, TextureOptions::LINEAR);
            self.brush_previews.insert(BrushPreset::CustomTip, tex);
        }
    }

    fn sync_gpu_textures(&mut self, ctx: &Context) {
        self.ensure_brush_previews(ctx);

        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            doc.update_composite();
            let nearest = doc.viewport.zoom >= 2.0;
            let need_upload = self
                .canvas_uploaded_rev
                .get(&doc.id)
                .map(|&(rev, old_near)| rev != doc.composite_revision || old_near != nearest)
                .unwrap_or(true);
            if need_upload {
                let disp = doc.display_composite();
                let ci = ColorImage::from_rgba_unmultiplied(
                    [disp.width as usize, disp.height as usize],
                    &disp.data,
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

            // Feature #10: Quick Mask ruby-red overlay texture sync!
            if doc.quick_mask_mode && (self.quick_mask_dirty || self.quick_mask_tex.is_none()) {
                let w = doc.width as usize;
                let h = doc.height as usize;
                let mut rgba = vec![0u8; w * h * 4];
                if let Some(mask) = &doc.selection.mask {
                    for (i, &v) in mask.iter().enumerate() {
                        if v > 0 {
                            let p = i * 4;
                            rgba[p] = 245;
                            rgba[p + 1] = 32;
                            rgba[p + 2] = 68;
                            rgba[p + 3] = ((v as u16 * 130) / 255) as u8;
                        }
                    }
                }
                let ci = ColorImage::from_rgba_unmultiplied([w, h], &rgba);
                if let Some(tex) = &mut self.quick_mask_tex {
                    tex.set(ci, TextureOptions::NEAREST);
                } else {
                    self.quick_mask_tex = Some(ctx.load_texture("paintit_quick_mask", ci, TextureOptions::NEAREST));
                }
                self.quick_mask_dirty = false;
            }

            // Surface auto-fork Alternate History toast notification!
            if let Some(notice) = doc.history.last_fork_notice.take() {
                self.toast = Some((notice, self.last_time, self.last_time + 3.5));
            }

            // Layer & Mask thumbnails
            for layer in &doc.layers {
                let stale = self
                    .layer_thumbnails
                    .get(&layer.id)
                    .map(|(rev, _)| *rev != layer.revision)
                    .unwrap_or(true);
                if stale && !layer.is_group() {
                    let thumb = layer.surface.make_thumbnail(44);
                    let ci = ColorImage::from_rgba_unmultiplied(
                        [thumb.width as usize, thumb.height as usize],
                        &thumb.data,
                    );
                    let tex = ctx.load_texture(format!("layer_thumb_{}", layer.id), ci, TextureOptions::LINEAR);
                    self.layer_thumbnails.insert(layer.id, (layer.revision, tex));
                }

                if let Some(m) = &layer.mask {
                    let m_stale = self
                        .mask_thumbnails
                        .get(&layer.id)
                        .map(|(rev, _)| *rev != layer.revision)
                        .unwrap_or(true);
                    if m_stale {
                        let tw = 28usize;
                        let th = 22usize;
                        let mut rgba = vec![255u8; tw * th * 4];
                        let w = layer.surface.width as usize;
                        let h = layer.surface.height as usize;
                        for ty in 0..th {
                            let sy = (ty * h) / th;
                            for tx in 0..tw {
                                let sx = (tx * w) / tw;
                                let v = m[sy * w + sx];
                                let i = (ty * tw + tx) * 4;
                                rgba[i] = v;
                                rgba[i + 1] = v;
                                rgba[i + 2] = v;
                                rgba[i + 3] = 255;
                            }
                        }
                        let ci = ColorImage::from_rgba_unmultiplied([tw, th], &rgba);
                        let tex = ctx.load_texture(format!("mask_thumb_{}", layer.id), ci, TextureOptions::LINEAR);
                        self.mask_thumbnails.insert(layer.id, (layer.revision, tex));
                    }
                }
            }
        }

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

            // Global Studio Switcher (Alt+1..4) & Fuzzy Command Palette (Ctrl+K)
            if ctrl && i.key_pressed(Key::K) {
                self.show_command_palette = !self.show_command_palette;
                return;
            }
            if alt && !ctrl {
                if i.key_pressed(Key::Num1) {
                    self.studio_mode = StudioMode::Studio2D;
                    return;
                } else if i.key_pressed(Key::Num2) {
                    self.studio_mode = StudioMode::Audio;
                    return;
                } else if i.key_pressed(Key::Num3) {
                    self.studio_mode = StudioMode::Video;
                    return;
                } else if i.key_pressed(Key::Num4) {
                    self.studio_mode = StudioMode::Studio3D;
                    return;
                }
            }

            if self.show_command_palette || self.studio_mode != StudioMode::Studio2D {
                return;
            }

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
            if i.key_pressed(Key::F9) {
                self.show_brushes_panel = !self.show_brushes_panel;
            }
            if i.key_pressed(Key::F10) {
                self.show_navigator_panel = !self.show_navigator_panel;
            }
            if i.key_pressed(Key::F11) {
                self.show_timeline_panel = !self.show_timeline_panel;
            }
            if i.key_pressed(Key::F12) {
                self.show_vector_logo_panel = !self.show_vector_logo_panel;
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
                } else if i.key_pressed(Key::E) && shift && alt {
                    actions.push(AppAction::OpenExportDialog);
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
                } else if i.key_pressed(Key::G) {
                    actions.push(AppAction::AddGroup);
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

            if i.key_pressed(Key::Delete) {
                actions.push(AppAction::EraseSelection);
            } else if i.key_pressed(Key::Backspace) {
                actions.push(AppAction::FillSelection);
            } else if i.key_pressed(Key::X) {
                std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
            } else if i.key_pressed(Key::D) && shift {
                actions.push(AppAction::StartMeshWarp);
            } else if i.key_pressed(Key::D) {
                self.primary_color = ColorRgba::BLACK;
                self.secondary_color = ColorRgba::WHITE;
            } else if i.key_pressed(Key::A) {
                actions.push(AppAction::SelectTool(ToolId::VectorPen));
            } else if i.key_pressed(Key::Y) {
                actions.push(AppAction::SelectTool(ToolId::VectorLogo));
            } else if i.key_pressed(Key::Comma) && self.show_timeline_panel {
                if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                    let n = doc.animation.frames.len();
                    if n > 1 {
                        let prev = if doc.animation.current_frame == 0 {
                            n - 1
                        } else {
                            doc.animation.current_frame - 1
                        };
                        doc.switch_frame(prev);
                    }
                }
            } else if i.key_pressed(Key::Period) && self.show_timeline_panel {
                if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                    let n = doc.animation.frames.len();
                    if n > 1 {
                        let next = (doc.animation.current_frame + 1) % n;
                        doc.switch_frame(next);
                    }
                }
            } else if i.key_pressed(Key::OpenBracket) {
                self.tool_settings.brush_width = (self.tool_settings.brush_width * 0.82).max(1.0);
            } else if i.key_pressed(Key::CloseBracket) {
                self.tool_settings.brush_width = (self.tool_settings.brush_width * 1.22).min(300.0);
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
            } else if i.key_pressed(Key::J) {
                let next = if self.active_tool == ToolId::HealingBrush {
                    ToolId::ContentAwareRemove
                } else {
                    ToolId::HealingBrush
                };
                actions.push(AppAction::SelectTool(next));
            } else if i.key_pressed(Key::U) {
                actions.push(AppAction::SelectTool(ToolId::Smudge));
            } else if i.key_pressed(Key::Q) && shift {
                actions.push(AppAction::ToggleQuickMask);
            } else if i.key_pressed(Key::Q) {
                actions.push(AppAction::SelectTool(ToolId::Liquify));
            } else if i.key_pressed(Key::W) {
                actions.push(AppAction::SelectTool(ToolId::DodgeBurn));
            } else if i.key_pressed(Key::N) {
                actions.push(AppAction::SelectTool(ToolId::BlurSharpen));
            } else if i.key_pressed(Key::V) {
                actions.push(AppAction::SelectTool(ToolId::PerspectiveWarp));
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
                AppAction::OpenExportDialog => {
                    self.commit_interactive();
                    if self.active_doc().is_some() {
                        self.export_dialog = Some(ExportDialog {
                            format: ExportFormat::Png,
                            quality: 90,
                            scale: 1.0,
                            estimated_bytes: None,
                            dirty_estimate: true,
                        });
                    }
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
                        if doc.undo() {
                            self.set_toast("Undo".to_string());
                        }
                    }
                }
                AppAction::Redo => {
                    self.cancel_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if doc.redo() {
                            self.set_toast("Redo".to_string());
                        }
                    }
                }
                AppAction::JumpHistory(idx) => {
                    self.cancel_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.jump_history(idx);
                    }
                }
                AppAction::JumpHistoryNode(node_id) => {
                    self.cancel_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if doc.jump_history_node(node_id) {
                            self.set_toast(format!("Jumped to snapshot #{node_id}"));
                        }
                    }
                }
                AppAction::ForkHistoryBranch(name) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        let bid = doc.fork_branch(name);
                        let bname = doc
                            .history
                            .branch_by_id(bid)
                            .map(|b| b.name.clone())
                            .unwrap_or_else(|| format!("Timeline {bid}"));
                        self.set_toast(format!("Forked Alternate Timeline: {bname}"));
                    }
                }
                AppAction::OpenHistoryGraph => {
                    self.history_graph.open = true;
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
                                    orig_bounds: IntRect::new(0, 0, pw as i32, ph as i32),
                                    center: [cx, cy],
                                    size: [pw as f32, ph as f32],
                                    angle: 0.0,
                                    layer_backup: backup,
                                    layer_index: layer_idx,
                                    is_paste: true,
                                });
                                self.active_tool = ToolId::MoveSelectedPixels;
                                self.refresh_interactive_overlay();
                                self.set_toast("Pasted — drag to place, Enter to finish".to_string());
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
                AppAction::ContentAwareFillSelection => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if let Some(mask) = doc.selection.mask.clone() {
                            let dirty = retouch::content_aware_inpaint(
                                &mut doc.active_layer_mut().surface,
                                &mask,
                            );
                            if !dirty.is_empty() {
                                doc.active_layer_mut().rasterize();
                                doc.active_layer_mut().mark_modified();
                                doc.mark_dirty_rect(dirty);
                                doc.push_history("Content-Aware Fill");
                                self.set_toast("Content-Aware Fill applied!".to_string());
                            }
                        } else {
                            self.set_toast("Make a selection first (or use the Content-Aware Remove brush)!".to_string());
                        }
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
                AppAction::OpenRefineSelectionDialog => {
                    if let Some(doc) = self.active_doc() {
                        if doc.selection.is_active() {
                            self.refine_sel_dialog = Some(RefineSelectionDialog {
                                feather: 0.0,
                                expand_contract: 0,
                                smooth: 0,
                                border_width: 0,
                                orig_selection: doc.selection.clone(),
                            });
                        } else {
                            self.set_toast("Create a selection first to refine it!".to_string());
                        }
                    }
                }
                AppAction::OpenColorRangeDialog => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        self.color_range_dialog = Some(ColorRangeDialog {
                            target_color: self.primary_color,
                            fuzziness: 40.0,
                            invert: false,
                            orig_selection: doc.selection.clone(),
                            dirty: true,
                        });
                    }
                }
                AppAction::ToggleQuickMask => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.quick_mask_mode = !doc.quick_mask_mode;
                        let qm = doc.quick_mask_mode;
                        if !qm {
                            doc.selection.recompute_cache();
                        }
                        self.quick_mask_dirty = true;
                        self.set_toast(if qm {
                            "Quick Mask ON — paint ruby red with any brush to select (Eraser removes)!".to_string()
                        } else {
                            "Quick Mask OFF — converted to active selection!".to_string()
                        });
                    }
                }
                AppAction::ZoomIn => {
                    if let Some(doc) = self.active_doc_mut() {
                        let base = doc.viewport.target_zoom.unwrap_or(doc.viewport.zoom);
                        let pan = doc.viewport.target_pan.unwrap_or(doc.viewport.pan);
                        doc.viewport.animate_to((base * 1.3).clamp(0.05, 32.0), pan);
                    }
                }
                AppAction::ZoomOut => {
                    if let Some(doc) = self.active_doc_mut() {
                        let base = doc.viewport.target_zoom.unwrap_or(doc.viewport.zoom);
                        let pan = doc.viewport.target_pan.unwrap_or(doc.viewport.pan);
                        doc.viewport.animate_to((base / 1.3).clamp(0.05, 32.0), pan);
                    }
                }
                AppAction::ZoomFit => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.viewport.fit_requested = true;
                    }
                }
                AppAction::Zoom100 => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.viewport.animate_to(1.0, [0.0, 0.0]);
                    }
                }
                AppAction::ClearGuides => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.guides.clear();
                        self.set_toast("Cleared all guides".to_string());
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
                AppAction::AddGroup => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.add_group();
                        self.set_toast("Added Layer Group".to_string());
                    }
                }
                AppAction::AddAdjustmentLayer(cfg) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        let name = cfg.name();
                        doc.add_adjustment_layer(cfg);
                        let idx = doc.active_layer;
                        self.set_toast(format!("Added Non-Destructive Adjustment Layer: {name}"));
                        self.process_actions(ctx, vec![AppAction::EditAdjustmentLayer(idx)]);
                    }
                }
                AppAction::EditAdjustmentLayer(idx) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        if let Some(layer) = doc.layers.get(idx) {
                            if let LayerKind::Adjustment(cfg) = &layer.kind {
                                let below = crate::engine::Compositor::flatten(&doc.layers[..idx], doc.width, doc.height);
                                let hist = adjustments::compute_luminance_histogram(&below);
                                self.effect_dialog = Some(EffectDialogState {
                                    config: cfg.clone(),
                                    initial_config: cfg.clone(),
                                    source_surface: below,
                                    target_layer_index: idx,
                                    editing_adjustment_layer: true,
                                    histogram: hist,
                                    split_preview: false,
                                    split_ratio: 0.5,
                                    dirty_preview: false,
                                });
                            }
                        }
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
                AppAction::ReorderLayer(from, to) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.move_layer_to(from, to);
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
                        doc.active_layer_mut().rasterize();
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_all();
                        doc.push_history("Flip Layer Horizontal");
                    }
                }
                AppAction::FlipLayerVertical => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.active_layer_mut().surface.flip_vertical();
                        doc.active_layer_mut().rasterize();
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
                AppAction::OpenLayerStylesDialog => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc() {
                        let l = doc.active_layer_ref();
                        if l.is_group() {
                            self.set_toast("Select a content layer to add Layer Styles".to_string());
                        } else {
                            self.layer_styles_dialog = Some(LayerStylesDialog {
                                layer_index: doc.active_layer,
                                style: l.style.clone(),
                                orig_style: l.style.clone(),
                            });
                        }
                    }
                }
                AppAction::AddLayerMask(reveal) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.active_layer_mut().add_mask(reveal);
                        doc.mark_dirty_all();
                        doc.push_history(if reveal { "Add Layer Mask (Reveal)" } else { "Add Layer Mask (Hide)" });
                        self.set_toast("Mask added — paint Black to hide, White to reveal!".to_string());
                    }
                }
                AppAction::DeleteLayerMask => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.active_layer_mut().remove_mask();
                        doc.mark_dirty_all();
                        doc.push_history("Delete Layer Mask");
                    }
                }
                AppAction::ApplyLayerMask => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.active_layer_mut().apply_mask();
                        doc.mark_dirty_all();
                        doc.push_history("Apply Layer Mask");
                    }
                }
                AppAction::InvertLayerMask => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.active_layer_mut().invert_mask();
                        doc.mark_dirty_all();
                        doc.push_history("Invert Layer Mask");
                    }
                }
                AppAction::ToggleMaskEdit(idx) => {
                    if let Some(doc) = self.active_doc_mut() {
                        if let Some(l) = doc.layers.get_mut(idx) {
                            if l.mask.is_some() {
                                l.editing_mask = !l.editing_mask;
                                doc.active_layer = idx;
                                let editing = l.editing_mask;
                                self.set_toast(if editing {
                                    "Editing Layer Mask (Black=Hide, White=Reveal)".to_string()
                                } else {
                                    "Editing Layer Pixels".to_string()
                                });
                            }
                        }
                    }
                }
                AppAction::ToggleClipMask => {
                    if let Some(doc) = self.active_doc_mut() {
                        let clipped = {
                            let l = doc.active_layer_mut();
                            l.clipped = !l.clipped;
                            l.clipped
                        };
                        doc.mark_dirty_all();
                        doc.push_history("Toggle Clipping Mask");
                        self.set_toast(if clipped {
                            "Layer clipped to layer below".to_string()
                        } else {
                            "Clipping Mask released".to_string()
                        });
                    }
                }
                AppAction::RasterizeLayer => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if doc.active_layer_ref().is_smart() {
                            doc.active_layer_mut().rasterize();
                            doc.push_history("Rasterize Layer");
                            self.set_toast("Layer rasterized to pixels".to_string());
                        }
                    }
                }
                AppAction::EditSmartLayer(idx) => {
                    self.commit_interactive();
                    let kind_opt = self
                        .active_doc()
                        .and_then(|d| d.layers.get(idx))
                        .map(|l| l.kind.clone());
                    match kind_opt {
                        Some(LayerKind::Text(td)) => {
                            self.tool_settings.font_family = td.font_family;
                            self.tool_settings.font_size = td.font_size;
                            self.tool_settings.font_bold = td.bold;
                            self.tool_settings.font_italic = td.italic;
                            self.tool_settings.font_underline = td.underline;
                            self.tool_settings.text_align = td.align;
                            self.tool_settings.antialiasing = td.antialiasing;
                            self.primary_color = td.color;
                            self.active_tool = ToolId::Text;
                            if let Some(doc) = self.active_doc_mut() {
                                doc.active_layer = idx;
                            }
                            self.interactive_text = Some(InteractiveText {
                                pos: td.pos,
                                text: td.text,
                                color: td.color,
                                editing_layer_idx: Some(idx),
                            });
                            self.refresh_interactive_overlay();
                            self.set_toast("Editing Text Layer — type or drag nub, Enter to apply".to_string());
                        }
                        Some(LayerKind::Shape(sd)) => {
                            self.tool_settings.shape_kind = sd.kind;
                            self.tool_settings.shape_draw_mode = sd.draw_mode;
                            self.tool_settings.brush_width = sd.stroke_width;
                            self.tool_settings.corner_radius = sd.corner_radius;
                            self.tool_settings.antialiasing = sd.antialiasing;
                            self.primary_color = sd.stroke_color;
                            self.secondary_color = sd.fill_color;
                            self.active_tool = ToolId::Shapes;
                            if let Some(doc) = self.active_doc_mut() {
                                doc.active_layer = idx;
                            }
                            self.interactive_shape = Some(InteractiveShape {
                                rect: sd.rect,
                                kind: sd.kind,
                                draw_mode: sd.draw_mode,
                                stroke_color: sd.stroke_color,
                                fill_color: sd.fill_color,
                                stroke_width: sd.stroke_width,
                                corner_radius: sd.corner_radius,
                                antialiasing: sd.antialiasing,
                                editing_layer_idx: Some(idx),
                            });
                            self.refresh_interactive_overlay();
                            self.set_toast("Editing Shape Layer — drag handles, Enter to apply".to_string());
                        }
                        _ => {}
                    }
                }
                AppAction::AlignLayer(kind) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.align_active_layer(kind);
                    }
                }
                AppAction::StartPerspectiveTransform => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        let (surf, bounds) = doc.extract_selected_surface(false);
                        let backup = doc.active_layer_ref().surface.clone();
                        let layer_idx = doc.active_layer;
                        let sel = doc.selection.clone();
                        if let Some(mask) = &sel.mask {
                            let layer = doc.active_layer_mut();
                            for y in 0..layer.surface.height {
                                let row = y as usize * layer.surface.width as usize;
                                for x in 0..layer.surface.width {
                                    if mask[row + x as usize] > 0 {
                                        layer.surface.set_pixel(x, y, [0, 0, 0, 0]);
                                    }
                                }
                            }
                        } else {
                            doc.active_layer_mut().surface.clear();
                        }
                        self.perspective_transform = Some(PerspectiveTransform::from_rect(
                            surf,
                            bounds,
                            backup,
                            layer_idx,
                        ));
                        self.active_tool = ToolId::PerspectiveWarp;
                        self.refresh_interactive_overlay();
                        self.set_toast("Perspective Warp: drag the 4 corners, Enter to commit!".to_string());
                    }
                }
                AppAction::StartMeshWarp => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        let (surf, bounds) = doc.extract_selected_surface(false);
                        let backup = doc.active_layer_ref().surface.clone();
                        let layer_idx = doc.active_layer;
                        let sel = doc.selection.clone();
                        if let Some(mask) = &sel.mask {
                            let layer = doc.active_layer_mut();
                            for y in 0..layer.surface.height {
                                let row = y as usize * layer.surface.width as usize;
                                for x in 0..layer.surface.width {
                                    if mask[row + x as usize] > 0 {
                                        layer.surface.set_pixel(x, y, [0, 0, 0, 0]);
                                    }
                                }
                            }
                        } else {
                            doc.active_layer_mut().surface.clear();
                        }
                        self.mesh_warp = Some(MeshWarp::new(
                            surf,
                            bounds,
                            backup,
                            layer_idx,
                            self.tool_settings.mesh_warp_grid,
                        ));
                        self.active_tool = ToolId::MeshWarp;
                        self.refresh_interactive_overlay();
                        self.set_toast("Mesh Warp: drag lattice points to bend smoothly, Enter to commit!".to_string());
                    }
                }
                AppAction::VectorPenStroke => {
                    self.stroke_vector_path();
                }
                AppAction::VectorPenFill => {
                    if self.vector_path.nodes.len() >= 3 {
                        let col = self.primary_color;
                        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                            let sel = doc.selection.clone();
                            doc.active_layer_mut().rasterize();
                            let dirty = self.vector_path.fill_into(&mut doc.active_layer_mut().surface, &sel, col);
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_rect(dirty);
                            doc.push_history("Fill Vector Path");
                            self.set_toast("Filled Bezier vector path!".to_string());
                        }
                    }
                }
                AppAction::VectorPenToSelection => {
                    if self.vector_path.nodes.len() >= 3 {
                        let mode = self.tool_settings.selection_mode;
                        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                            self.vector_path.to_selection(&mut doc.selection, mode);
                            doc.push_history("Path to Selection");
                            self.set_toast("Converted Bezier path to selection!".to_string());
                        }
                    }
                }
                AppAction::AddVectorLogoShape(kind) => {
                    self.commit_interactive();
                    let fill = self.primary_color;
                    let stroke = self.secondary_color;
                    let bool_op = self.tool_settings.logo_boolean_op;
                    if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                        if !doc.active_layer_ref().is_vector() {
                            let vlayer = Layer::new_vector_layer(
                                "SVG Logo",
                                doc.width,
                                doc.height,
                                VectorLayerData::new(),
                            );
                            let ins = (doc.active_layer + 1).min(doc.layers.len());
                            doc.layers.insert(ins, vlayer);
                            doc.active_layer = ins;
                        }
                        let cx = doc.width as f32 * 0.5;
                        let cy = doc.height as f32 * 0.5;
                        let sz = (doc.width.min(doc.height) as f32 * 0.34).clamp(80.0, 320.0);
                        let (w, h) = if kind == LogoShapeKind::Arrow {
                            (sz * 1.4, sz * 0.55)
                        } else {
                            (sz, sz)
                        };
                        if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                            let idx = vdata.add_primitive(kind, [cx, cy], [w, h], fill, stroke);
                            if let Some(obj) = vdata.objects.get_mut(idx) {
                                obj.boolean_op = bool_op;
                            }
                            self.selected_vector_obj = Some(idx);
                        }
                        doc.active_layer_mut().rerender_smart();
                        doc.mark_dirty_all();
                        doc.push_history(format!("Add SVG {}", kind.name()));
                        self.active_tool = ToolId::VectorLogo;
                        self.show_vector_logo_panel = true;
                        self.set_toast(format!("Added {} — drag, Spline Bend, or combine with Booleans!", kind.name()));
                    }
                }
                AppAction::ExportSvgVector => {
                    self.commit_interactive();
                    let msg = if let Some(doc) = self.active_doc() {
                        let default_name = format!("{}.svg", doc.title.split('.').next().unwrap_or("logo"));
                        io::pick_save_svg(&default_name).map(|path| {
                            match io::export_document(doc, &path, ExportFormat::Svg, 92, 1.0) {
                                Ok(bytes) => format!("Exported crisp SVG vector ({:.1} KB)!", bytes as f64 / 1024.0),
                                Err(e) => format!("SVG export failed: {e}"),
                            }
                        })
                    } else {
                        None
                    };
                    if let Some(m) = msg {
                        self.set_toast(m);
                    }
                }
                AppAction::GenerateProceduralLayer(kind) => {
                    self.commit_interactive();
                    let pri = self.primary_color;
                    let sec = self.secondary_color;
                    let c_a = if pri == sec { ColorRgba::new(14, 22, 26, 255) } else { pri };
                    let c_b = if pri == sec { ColorRgba::TPX_EMERALD } else { sec };
                    if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                        let surf = generate_procedural_texture(kind, doc.width, doc.height, 8.0, 42, c_a, c_b);
                        let layer = Layer::from_surface(kind.name(), surf);
                        let ins = (doc.active_layer + 1).min(doc.layers.len());
                        doc.layers.insert(ins, layer);
                        doc.active_layer = ins;
                        doc.mark_dirty_all();
                        doc.push_history(format!("Procedural: {}", kind.name()));
                        self.set_toast(format!("Generated {} layer!", kind.name()));
                    }
                }
                AppAction::ExtractImagePalette => {
                    if let Some(doc) = self.active_doc() {
                        let extracted = adjustments::extract_dominant_palette(&doc.composite, 12);
                        if !extracted.is_empty() {
                            for (i, c) in extracted.into_iter().enumerate() {
                                if i < self.config.palette.len() {
                                    self.config.palette[i] = c;
                                } else {
                                    self.config.palette.push(c);
                                }
                            }
                            self.config.save();
                            self.set_toast("Extracted 12 dominant colors into your Palette!".to_string());
                        }
                    }
                }
                AppAction::LoadReferenceImage => {
                    if let Some(path) = io::pick_reference_image() {
                        if let Ok(LoadedDocument::Flat(surf)) = io::load_file(&path) {
                            let ci = ColorImage::from_rgba_unmultiplied(
                                [surf.width as usize, surf.height as usize],
                                &surf.data,
                            );
                            let tex = ctx.load_texture("paintit_reference_image", ci, TextureOptions::LINEAR);
                            self.ref_image = Some(surf);
                            self.ref_image_tex = Some(tex);
                            self.ref_zoom = 1.0;
                            self.ref_pan = [0.0, 0.0];
                            self.ref_flip_h = false;
                            self.ref_window_tab = 1;
                            self.show_navigator_panel = true;
                            self.set_toast("Reference image loaded — click it to sample colors!".to_string());
                        } else {
                            self.set_toast("Failed to load reference image".to_string());
                        }
                    }
                }
                AppAction::OpenTimelapseDialog => {
                    let last_idx = self
                        .active_doc()
                        .map(|d| d.timelapse.len().saturating_sub(1))
                        .unwrap_or(0);
                    self.timelapse_dialog = Some(TimelapseDialog {
                        frame_idx: last_idx,
                        playing: false,
                        fps: 8.0,
                        accum: 0.0,
                        preview_tex: None,
                    });
                }
                AppAction::OpenSpriteSheetDialog => {
                    if let Some(doc) = self.active_doc_mut() {
                        doc.sync_active_to_frame();
                        let n = doc.animation.frames.len() as u32;
                        let default_cols = (n as f32).sqrt().ceil().clamp(1.0, 16.0) as u32;
                        self.spritesheet_dialog = Some(SpriteSheetDialog {
                            columns: default_cols,
                            padding: 2,
                        });
                    }
                }
                AppAction::ExportAnimationGif => {
                    let msg = if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                        doc.sync_active_to_frame();
                        let name = format!("{}.gif", doc.title.split('.').next().unwrap_or("animation"));
                        let n_frames = doc.animation.frames.len();
                        io::pick_save_gif(&name).map(|path| match doc.animation.export_gif(&path, doc.width, doc.height) {
                            Ok(bytes) => format!(
                                "Exported Animated GIF ({n_frames} frames, {:.1} KB)!",
                                bytes as f64 / 1024.0
                            ),
                            Err(e) => format!("GIF export failed: {e}"),
                        })
                    } else {
                        None
                    };
                    if let Some(m) = msg {
                        self.set_toast(m);
                    }
                }
                AppAction::ExportAnimationPngSeq => {
                    let msg = if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                        doc.sync_active_to_frame();
                        io::pick_export_folder("Select Folder for PNG Frame Sequence").map(|dir| {
                            match doc.animation.export_png_sequence(&dir, doc.width, doc.height) {
                                Ok(n) => format!("Exported {n} PNG frames to {}", dir.display()),
                                Err(e) => format!("PNG sequence failed: {e}"),
                            }
                        })
                    } else {
                        None
                    };
                    if let Some(m) = msg {
                        self.set_toast(m);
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
                AppAction::QuickRemoveBackground => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        let src = doc.active_layer_ref().surface.clone();
                        let out = bg_remove::remove_background(&src, 18.0, 1.0);
                        doc.active_layer_mut().surface = out;
                        doc.active_layer_mut().rasterize();
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_all();
                        doc.push_history("Remove Background");
                        self.set_toast("Background removed! (Use Effects -> Remove Background for fine tuning)".to_string());
                    }
                }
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
                            editing_adjustment_layer: false,
                            histogram: hist,
                            split_preview: false,
                            split_ratio: 0.5,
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
                            doc.active_layer_mut().rasterize();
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
                        if tool == ToolId::PerspectiveWarp && self.perspective_transform.is_none() {
                            self.process_actions(ctx, vec![AppAction::StartPerspectiveTransform]);
                        } else if tool == ToolId::MeshWarp && self.mesh_warp.is_none() {
                            self.process_actions(ctx, vec![AppAction::StartMeshWarp]);
                        } else if tool == ToolId::VectorLogo {
                            self.show_vector_logo_panel = true;
                        }
                    }
                }
                AppAction::SelectBrushPreset(preset) => {
                    if preset.is_eraser() {
                        self.tool_settings.eraser_preset = preset;
                        self.active_tool = ToolId::Eraser;
                    } else {
                        self.tool_settings.brush_preset = preset;
                        self.active_tool = ToolId::Paintbrush;
                    }
                    self.tool_settings.brush_width = preset.default_width();
                    self.set_toast(format!("Selected {}", preset.name()));
                }
                AppAction::LoadCustomBrushTip => {
                    if let Some(path) = io::pick_brush_tip_png() {
                        if let Ok(LoadedDocument::Flat(surf)) = io::load_file(&path) {
                            let name = path
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("Custom")
                                .to_string();
                            self.custom_brush_tip = Some(CustomBrushTip::from_surface(name.clone(), &surf));
                            self.brush_previews.remove(&BrushPreset::CustomTip);
                            self.tool_settings.brush_preset = BrushPreset::CustomTip;
                            self.active_tool = ToolId::Paintbrush;
                            self.set_toast(format!("Loaded custom brush tip: {name}"));
                        } else {
                            self.set_toast("Failed to load brush tip image".to_string());
                        }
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

    fn stroke_vector_path(&mut self) {
        if self.vector_path.nodes.len() < 2 {
            return;
        }
        let col = self.primary_color;
        let ts = self.tool_settings.clone();
        let wrap = self.active_doc().map(|d| d.seamless_tile_mode).unwrap_or(false);
        let tip = self.custom_brush_tip.clone();
        let sctx = StrokeContext {
            preset: ts.brush_preset,
            radius: (ts.brush_width * 0.5).max(0.5),
            hardness: ts.hardness,
            opacity: ts.brush_opacity,
            antialiasing: ts.antialiasing,
            alpha_blending: ts.alpha_blending,
            angle_deg: ts.brush_angle_deg,
            pressure: 1.0,
            symmetry: ts.symmetry,
            radial_axes: ts.symmetry_radial_axes,
            smart_erase_target: None,
            smart_erase_tolerance: ts.tolerance,
            custom_tip: tip.as_ref(),
            wrap_tile: wrap,
        };
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            let sel = doc.selection.clone();
            doc.active_layer_mut().rasterize();
            let dirty = self.vector_path.stroke_with_brush(doc.active_layer_mut(), &sel, col, sctx);
            doc.active_layer_mut().mark_modified();
            doc.mark_dirty_rect(dirty);
            doc.push_history("Stroke Vector Path");
            self.set_toast(format!("Stroked Bezier path with {}!", ts.brush_preset.name()));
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
            doc.active_layer_mut().rasterize();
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

    /// Pull latest edits from any 2D Document linked to a 3D Object texture!
    pub fn sync_linked_3d_textures(&mut self) -> usize {
        let mut updated = 0usize;
        for obj in &mut self.scene_3d.objects {
            if let Some(doc_id) = obj.linked_doc_id {
                if let Some(doc) = self.documents.iter_mut().find(|d| d.id == doc_id) {
                    doc.update_composite();
                    obj.texture = Some(doc.composite.clone());
                    obj.material.base_color = ColorRgba::WHITE;
                    updated += 1;
                }
            }
        }
        if updated > 0 {
            self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
        }
        updated
    }

    /// Extrude the currently selected shape from SVG Logo Studio into a live 3D mesh!
    fn extrude_active_svg_to_3d(&mut self) -> Result<String, String> {
        let sel_idx = self.selected_vector_obj;
        let found = self.active_doc().and_then(|doc| {
            // Look on active layer first, then any Vector layer in the document
            let mut vlayer = match &doc.active_layer_ref().kind {
                LayerKind::Vector(v) if !v.objects.is_empty() => Some(v),
                _ => None,
            };
            if vlayer.is_none() {
                vlayer = doc.layers.iter().rev().find_map(|l| match &l.kind {
                    LayerKind::Vector(v) if !v.objects.is_empty() => Some(v),
                    _ => None,
                });
            }
            let vd = vlayer?;
            let obj = sel_idx
                .and_then(|i| vd.objects.get(i))
                .or_else(|| vd.objects.last())?;
            let poly = obj.eval_world_polygons().into_iter().next().unwrap_or_default();
            Some((obj.name.clone(), poly, obj.fill_color))
        });

        let Some((name, poly, col)) = found else {
            return Err("Create a shape in 2D SVG Logo Studio (tool Y / F12) first to extrude it into 3D!".into());
        };
        if poly.len() < 3 {
            return Err("SVG shape polygon had fewer than 3 points.".into());
        }
        let mesh = Mesh3D::from_extruded_polygon(&poly, 0.35);
        let label = format!("3D {name}");
        self.scene_3d.add_custom_mesh(label.clone(), mesh, col);
        Ok(format!("Extruded '{label}' from SVG Logo Studio into 3D!"))
    }
}

impl eframe::App for PaintItApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        let now = ctx.input(|i| i.time);
        let dt = ((now - self.last_time) as f32).clamp(0.001, 0.05);
        self.last_time = now;

        // Auto-sync linked 2D textures whenever entering 3D Studio, and pause audio/video cleanly on studio switch
        if self.studio_mode != self.prev_studio_mode {
            if self.studio_mode == StudioMode::Studio3D {
                self.sync_linked_3d_textures();
            }
            if self.prev_studio_mode == StudioMode::Video && self.studio_mode != StudioMode::Video {
                self.video_project.playing = false;
                self.audio_engine.stop();
            }
            self.prev_studio_mode = self.studio_mode;
        }

        // Smooth viewport zoom/pan easing & live Animation Studio playback (ONLY when in 2D Studio!)
        if self.studio_mode == StudioMode::Studio2D {
            if let Some(doc) = self.active_doc_mut() {
                if doc.viewport.step_animation(dt) {
                    ctx.request_repaint();
                }
                if doc.step_animation(dt as f64) {
                    ctx.request_repaint();
                }
            }
        }

        // Handle OS file drag-and-drop onto window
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

        // Sync window title only when changed
        let desired_title = match self.studio_mode {
            StudioMode::Studio2D => {
                if let Some(doc) = self.active_doc() {
                    let dirty = if doc.dirty_saved { "*" } else { "" };
                    format!("{}{} — T-CreativeStudio (TPX)", doc.title, dirty)
                } else {
                    "T-CreativeStudio — TPX".to_string()
                }
            }
            StudioMode::Audio => "Audio Studio — T-CreativeStudio (TPX)".to_string(),
            StudioMode::Video => "Video Editor — T-CreativeStudio (TPX)".to_string(),
            StudioMode::Studio3D => "3D Studio — T-CreativeStudio (TPX)".to_string(),
        };
        if desired_title != self.last_window_title {
            self.last_window_title = desired_title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(desired_title));
        }

        // Persist last window position/monitor & size cleanly (skip during automated --screenshot captures)
        if self.auto_screenshot.is_none() {
            let (outer, inner, maxed) = ctx.input(|i| {
                let vp = i.viewport();
                (vp.outer_rect, vp.inner_rect, vp.maximized.unwrap_or(false))
            });
            if let (Some(o), Some(inn)) = (outer, inner) {
                if inn.width() >= 880.0 && inn.height() >= 580.0 {
                    let cur = (
                        [o.min.x.round(), o.min.y.round()],
                        [inn.width().round(), inn.height().round()],
                        maxed,
                    );
                    if !maxed {
                        self.config.window_pos = Some(cur.0);
                        self.config.window_size = Some(cur.1);
                    }
                    self.config.window_maximized = maxed;
                    if self.last_saved_win_rect != Some(cur) && self.frame_count % 45 == 0 {
                        self.last_saved_win_rect = Some(cur);
                        self.config.save();
                    }
                }
            }
            self.frame_count = self.frame_count.wrapping_add(1);
        }

        let mut actions = Vec::new();
        self.handle_shortcuts(ctx, &mut actions);
        if self.studio_mode == StudioMode::Studio2D {
            self.sync_gpu_textures(ctx);
        }

        crate::ui::menu_bar::render_top_bars(ctx, self, &mut actions);

        match self.studio_mode {
            StudioMode::Studio2D => {
                crate::ui::panels::render_side_panels(ctx, self, &mut actions);

                // Dockable bottom Animation Timeline Studio (F11)
                if self.show_timeline_panel {
                    let dark = self.config.dark_mode;
                    let mut open = self.show_timeline_panel;
                    let tl_acts = if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                        self.timeline_ui.draw(ctx, doc, dark, &mut open)
                    } else {
                        Vec::new()
                    };
                    self.show_timeline_panel = open;
                    for ta in tl_acts {
                        match ta {
                            TimelineAction::SwitchFrame(idx) => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.switch_frame(idx);
                                }
                            }
                            TimelineAction::AddBlankFrame => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.add_blank_frame();
                                }
                            }
                            TimelineAction::AddFrameFromBase => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.add_frame_from_base();
                                }
                            }
                            TimelineAction::AddEmptyTransparentFrame => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.add_empty_transparent_frame();
                                }
                            }
                            TimelineAction::SetBaseFromFrame => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.set_base_from_current_frame();
                                }
                                self.set_toast("Set current frame as Animation Base Image!".to_string());
                            }
                            TimelineAction::SetBaseFromLayer => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.set_base_from_active_layer();
                                }
                                self.set_toast("Set active layer as Animation Base Image!".to_string());
                            }
                            TimelineAction::ClearBaseImage => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.clear_base_image();
                                }
                                self.set_toast("Cleared Animation Base Image".to_string());
                            }
                            TimelineAction::DuplicateFrame => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.duplicate_frame();
                                }
                            }
                            TimelineAction::DeleteFrame(idx) => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.delete_frame(idx);
                                }
                            }
                            TimelineAction::MoveFrame(from, to) => {
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.move_frame(from, to);
                                }
                            }
                            TimelineAction::ReverseFrames => {
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.reverse_frames();
                                }
                            }
                            TimelineAction::TogglePlay => {
                                self.commit_interactive();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.sync_active_to_frame();
                                    doc.animation.playing = !doc.animation.playing;
                                    doc.animation.accum_secs = 0.0;
                                    doc.mark_dirty_all();
                                }
                            }
                            TimelineAction::ExportGif => actions.push(AppAction::ExportAnimationGif),
                            TimelineAction::OpenSpriteSheetDialog => actions.push(AppAction::OpenSpriteSheetDialog),
                            TimelineAction::ExportPngSequence => actions.push(AppAction::ExportAnimationPngSeq),
                            TimelineAction::OnionChanged => {
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.sync_active_to_frame();
                                    doc.mark_dirty_all();
                                }
                            }
                        }
                    }
                }

                crate::ui::canvas_view::render_canvas_and_status(ctx, self, &mut actions);
                crate::ui::vector_panel::render_vector_logo_panel(ctx, self, &mut actions);

                // Alternate History Pop-out Version Control Graph Window!
                if self.history_graph.open {
                    let dark = self.config.dark_mode;
                    let hg_acts = if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                        self.history_graph
                            .show(ctx, doc, &mut self.config.history_settings, dark)
                    } else {
                        Vec::new()
                    };
                    for ha in hg_acts {
                        match ha {
                            HistoryGraphAction::JumpToNode(nid) => actions.push(AppAction::JumpHistoryNode(nid)),
                            HistoryGraphAction::ForkBranch(name) => actions.push(AppAction::ForkHistoryBranch(name)),
                            HistoryGraphAction::DeleteBranch(bid) => {
                                if let Some(doc) = self.active_doc_mut() {
                                    if doc.history.delete_branch(bid) {
                                        self.set_toast("Deleted alternate timeline branch".to_string());
                                    }
                                }
                            }
                            HistoryGraphAction::PruneNow => {
                                let hs = self.config.history_settings.clone();
                                if let Some(doc) = self.active_doc_mut() {
                                    doc.history_settings = hs.clone();
                                    doc.history.prune_with_settings(&hs);
                                }
                                self.set_toast("Pruned history tree according to settings".to_string());
                            }
                            HistoryGraphAction::SettingsChanged => {
                                let hs = self.config.history_settings.clone();
                                for doc in &mut self.documents {
                                    doc.history_settings = hs.clone();
                                }
                                self.config.save();
                            }
                        }
                    }
                }
            }

            StudioMode::Audio => {
                let mut sigs = Vec::new();
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::audio_studio::render_audio_studio(
                        ctx,
                        ui,
                        &mut self.audio_project,
                        &mut self.audio_engine,
                        &mut self.audio_ui,
                        &mut sigs,
                    );
                });
                for sig in sigs {
                    match sig {
                        AudioStudioSignal::Toast(m) => self.set_toast(m),
                        AudioStudioSignal::SendMixToVideo { name, samples, sample_rate } => {
                            let dur = (samples.len() as f64 / sample_rate.max(1) as f64).max(0.2);
                            let peaks = Arc::new(AudioClip::build_peaks(&samples));
                            let tr = self.video_project.find_track_idx(VideoTrackKind::Audio, false);
                            let clip = VideoClip::new(
                                0,
                                name,
                                tr,
                                self.video_project.playhead_secs,
                                dur,
                                VideoClipSource::AudioOnly {
                                    samples: Arc::new(samples),
                                    sample_rate,
                                    peaks,
                                },
                            );
                            self.video_project.add_clip(clip);
                            self.studio_mode = StudioMode::Video;
                            self.set_toast(format!("Sent Audio Mix ({dur:.1}s) onto Video Editor timeline!"));
                        }
                    }
                }
            }

            StudioMode::Video => {
                // Ensure any open 2D documents have fresh composites for Live2D / LiveAnimation clips!
                for doc in &mut self.documents {
                    doc.update_composite();
                }
                let mut sigs = Vec::new();
                let scene_ref = &self.scene_3d;
                let render_3d = |w: u32, h: u32, t: f64| scene_ref.render_for_video_time(w, h, t);
                let docs_ref = &self.documents;
                let active_idx = self.active_doc_idx;
                crate::ui::video_studio::render_video_studio(
                    ctx,
                    &mut self.video_project,
                    &mut self.audio_engine,
                    &mut self.video_ui,
                    docs_ref,
                    active_idx,
                    Some(&render_3d),
                    &mut sigs,
                );
                for sig in sigs {
                    match sig {
                        VideoStudioSignal::Toast(m) => self.set_toast(m),
                        VideoStudioSignal::PaintFrameIn2D(surf, title) => {
                            let mut doc = Document::from_surface(title.clone(), surf, None);
                            doc.history_settings = self.config.history_settings.clone();
                            self.documents.push(doc);
                            self.active_doc_idx = self.documents.len() - 1;
                            self.studio_mode = StudioMode::Studio2D;
                            self.set_toast(format!("Opened video frame '{title}' in 2D Studio for painting!"));
                        }
                        VideoStudioSignal::SendAudioToAudioStudio { name, samples, sample_rate } => {
                            let ready = if sample_rate != self.audio_project.sample_rate && sample_rate > 0 {
                                crate::audio::resample_speed(
                                    &samples,
                                    sample_rate as f32 / self.audio_project.sample_rate as f32,
                                )
                            } else {
                                samples
                            };
                            self.audio_project.add_clip_to_track(
                                self.audio_project.selected_track,
                                name.clone(),
                                self.audio_project.playhead_secs,
                                ready,
                            );
                            self.studio_mode = StudioMode::Audio;
                            self.set_toast(format!("Sent '{name}' to Audio Studio for Noise Reduction & DSP!"));
                        }
                    }
                }
            }

            StudioMode::Studio3D => {
                let mut sigs = Vec::new();
                let paint_col = self.primary_color;
                egui::CentralPanel::default().show(ctx, |ui| {
                    crate::ui::studio3d_ui::render_studio_3d(
                        ctx,
                        ui,
                        &mut self.scene_3d,
                        &mut self.studio3d_ui,
                        paint_col,
                        &mut sigs,
                    );
                });
                for sig in sigs {
                    match sig {
                        Studio3DSignal::Toast(m) => self.set_toast(m),
                        Studio3DSignal::OpenTextureIn2D { obj_id, obj_name, texture } => {
                            let title = format!("3D Tex: {obj_name}");
                            let mut doc = Document::from_surface(title.clone(), texture, None);
                            doc.history_settings = self.config.history_settings.clone();
                            let doc_id = doc.id;
                            self.documents.push(doc);
                            self.active_doc_idx = self.documents.len() - 1;
                            if let Some(o) = self.scene_3d.objects.iter_mut().find(|o| o.id == obj_id) {
                                o.linked_doc_id = Some(doc_id);
                            }
                            self.studio_mode = StudioMode::Studio2D;
                            self.set_toast(format!(
                                "Opened '{title}' in 2D Editor! Paint freely, then click 3D to auto-sync!"
                            ));
                        }
                        Studio3DSignal::SyncLinkedTexturesFrom2D => {
                            let n = self.sync_linked_3d_textures();
                            self.set_toast(if n > 0 {
                                format!("Synced {n} linked 2D texture(s) onto 3D scene!")
                            } else {
                                "No linked 2D texture tabs open yet — click 'Open Texture in 2D Editor' on a 3D object!".into()
                            });
                        }
                        Studio3DSignal::Render3DTo2DLayer(surf) => {
                            if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                                let resized = if surf.width != doc.width || surf.height != doc.height {
                                    let mut dst = Surface::new(doc.width, doc.height);
                                    for y in 0..doc.height {
                                        let fy = y as f32 * (surf.height as f32 / doc.height.max(1) as f32);
                                        for x in 0..doc.width {
                                            let fx = x as f32 * (surf.width as f32 / doc.width.max(1) as f32);
                                            dst.set_pixel(x, y, surf.sample_bilinear(fx, fy));
                                        }
                                    }
                                    dst
                                } else {
                                    surf
                                };
                                let layer = Layer::from_surface("3D Render", resized);
                                let ins = (doc.active_layer + 1).min(doc.layers.len());
                                doc.layers.insert(ins, layer);
                                doc.active_layer = ins;
                                doc.mark_dirty_all();
                                doc.push_history("Render 3D to Layer");
                                self.studio_mode = StudioMode::Studio2D;
                                self.set_toast("Stamped 3D Studio render onto a new 2D layer!".into());
                            }
                        }
                        Studio3DSignal::ExtrudeActiveSvgLogo => match self.extrude_active_svg_to_3d() {
                            Ok(m) => self.set_toast(m),
                            Err(e) => self.set_toast(e),
                        },
                    }
                }
            }
        }

        // Shared Dialogs, Command Palette (Ctrl+K), and Toast overlay across ALL Studios!
        crate::ui::dialogs::render_dialogs(ctx, self, &mut actions);
        crate::ui::command_palette::render_command_palette(ctx, self, &mut actions);

        // Render subtle animated toast in non-2D studios too
        if self.studio_mode != StudioMode::Studio2D {
            if let Some((msg, t0, t1)) = &self.toast {
                if now <= *t1 {
                    let fade = ((*t1 - now) / 0.45).clamp(0.0, 1.0) as f32;
                    let enter = ((now - *t0) / 0.16).clamp(0.0, 1.0) as f32;
                    let alpha = (fade * enter * 235.0) as u8;
                    egui::Area::new(egui::Id::new("tcs_global_toast"))
                        .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -18.0))
                        .interactable(false)
                        .show(ctx, |ui| {
                            egui::Frame::NONE
                                .fill(egui::Color32::from_rgba_unmultiplied(16, 26, 22, alpha))
                                .stroke(egui::Stroke::new(
                                    1.2,
                                    egui::Color32::from_rgba_unmultiplied(30, 238, 118, alpha),
                                ))
                                .corner_radius(6.0)
                                .inner_margin(egui::Margin::symmetric(12, 6))
                                .show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(msg)
                                            .strong()
                                            .size(12.0)
                                            .color(egui::Color32::from_rgba_unmultiplied(235, 255, 244, alpha)),
                                    );
                                });
                        });
                    ctx.request_repaint();
                }
            }
        }

        if !actions.is_empty() {
            self.process_actions(ctx, actions);
            if self.studio_mode == StudioMode::Studio2D {
                self.sync_gpu_textures(ctx);
            }
        }

        // Optional automated screenshot capture (`--screenshot <path>`)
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

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.audio_engine.stop();
        if self.auto_screenshot.is_none() {
            self.config.save();
        }
    }
}
