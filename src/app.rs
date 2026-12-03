use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use egui::{ColorImage, Context, Key, TextureHandle, TextureOptions};

use crate::audio::{load_audio_file, AudioClip, AudioProject, LiveAudioEngine};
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
use crate::studio3d::{
    raycast_scene, render_scene_3d, ExternalTextures3D, Mesh3D, Scene3D, TextureSource3D,
};
use crate::tools::{
    brushes::{self, StrokeContext},
    retouch, BrushCategory, BrushPreset, CustomBrushTip, FloatingPixels, FloatingSelection,
    InteractiveCurve, InteractiveGradient, InteractiveShape, InteractiveText, LogoShapeKind,
    MeshWarp, PerspectiveTransform, ShapeDrawMode, ToolId, ToolSettings, VectorLayerData,
    VectorPath,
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
use crate::video::{
    io as video_io,
    render::{render_single_clip_surface, sample_clip_texture_at, VideoRenderContext},
    VideoClip, VideoClipSource, VideoProject, VideoTrackKind,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragHandle {
    Move,
    Rotate,
    Pivot,
    Corner(usize),
    Edge(usize),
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
    FillSelectionSecondary,
    NudgeActive(f32, f32),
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
    ExportUnifiedVideo,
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

pub struct BackgroundExportHandle {
    pub frames_done: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    pub cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub done_rx: std::sync::mpsc::Receiver<Result<(PathBuf, usize, f64), String>>,
}

pub struct VideoExportJob {
    pub path: PathBuf,
    pub format_label: String,
    pub out_w: u32,
    pub out_h: u32,
    pub fps: f32,
    pub dur_secs: f64,
    pub total_frames: usize,
    pub next_frame: usize,
    pub aa_3d: u8,
    pub include_audio: bool,
    pub start_instant: std::time::Instant,
    pub handle: Option<BackgroundExportHandle>,
    pub finished: Option<Result<(PathBuf, usize, f64), String>>,
}

#[derive(Clone)]
pub enum StudioClipboard {
    /// Lossless 2D RGBA pixels + exact copied bounding box + non-rectangular selection mask!
    Pixels {
        surface: Surface,
        bounds: IntRect,
        sel_mask: Option<Vec<u8>>,
        mask_dims: (u32, u32),
    },
    /// 3D Object (mesh, material, painted texture, keyframes, transform)
    Object3D(crate::studio3d::Object3D),
    /// Unified Timeline Clip (Video, Image, Drawing, AnimFrame, Text, Audio, or 3D Ref + its Object3D)
    TimelineClip {
        clip: crate::video::VideoClip,
        object_3d: Option<crate::studio3d::Object3D>,
    },
    /// Individual keyframes copied from the Unified Timeline
    Keyframe3D(crate::studio3d::Keyframe3D),
    KeyframeCam(crate::studio3d::CameraKeyframe3D),
    KeyframeClip(crate::video::ClipKeyframe),
    /// One or more cels copied/cut from a 2D Frame-by-Frame Animation Group (pastes into FBF OR Image Track OR Canvas!)
    FbfCells {
        cells: Vec<crate::video::FrameByFrameCell>,
        fps: f32,
    },
    /// SVG Vector Logo shape
    VectorShape(crate::tools::vector_logo::VectorObject),
}

pub struct PaintItApp {
    pub config: AppConfig,
    /// Non-destructive independent overlay toggles (combine 2D + Video + 3D + Audio simultaneously on ONE canvas!)
    pub show_2d_workspace: bool,
    pub show_video_overlay: bool,
    pub show_3d_overlay: bool,
    pub show_audio_popout: bool,
    /// By default Video & 3D controls are **docked inside the integrated app UI** — only become floating pop-outs if the user pops/pulls them out!
    pub dock_video_inspector: bool,
    pub dock_3d_inspector: bool,
    pub docked_inspector_focus_3d: bool,
    /// Strict focus isolation: true ONLY when actively editing a 3D object/clip/camera in 3D space;
    /// clicking ANY 2D paint tool flips this to `false` so 2D painting NEVER touches 3D!
    pub edit_focus_3d: bool,
    /// When `Some(cid)` while 3D is ON, the on-canvas Blender Move+Rotate+Scale gizmo moves/rotates/scales
    /// that 2D Image / Drawing / Video / Text timeline clip freely in 3D world space!
    pub active_3d_clip_id: Option<u64>,
    /// When `true`, temporarily shows the active 2D Canvas / Image flat & 1:1 full-screen for detailed 2D editing,
    /// then snaps right back into full 3D space when turned off!
    pub flat_edit_2d: bool,
    /// True while exporting final MP4/AVI/GIF frames (forces exact synchronous streaming video decode!).
    pub exporting_exact_video: bool,
    /// True while dragging a 3D gizmo or orbiting camera (enables fast 0.68x adaptive 3D preview, snapping to 100% on release!)
    pub is_3d_interacting: bool,
    /// Active transparent 2D Drawing Overlay clip ID being painted on top of video!
    pub active_drawing_clip_id: Option<u64>,
    /// When actively drawing inside a 2D Frame-by-Frame Animation Group, tracks `(clip_id, cell_idx)` synced to `Draw #<clip_id>`!
    pub active_fbf_cell: Option<(u64, usize)>,
    /// Tracks `(clip_id, layer_revision)` so we ONLY clone the `Draw #<cid>` surface when actually modified!
    pub last_synced_draw_rev: (Option<u64>, u64),
    pub show_command_palette: bool,
    pub command_palette_query: String,
    pub audio_project: AudioProject,
    pub audio_engine: LiveAudioEngine,
    pub audio_ui: AudioStudioUiState,
    pub video_project: VideoProject,
    pub video_ui: VideoStudioUiState,
    pub scene_3d: Scene3D,
    pub studio3d_ui: Studio3DUiState,
    pub last_canvas_screen_rect: Option<egui::Rect>,
    pub last_unified_sync_key: (u64, u64, u64, bool, bool),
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
    pub drag_orig_box: Option<([f32; 2], [f32; 2], f32)>,
    pub active_handle: Option<DragHandle>,
    pub lasso_points: Vec<(f32, f32)>,
    pub clone_anchor: Option<[f32; 2]>,
    pub clone_offset: Option<[f32; 2]>,
    pub clone_source_snap: Option<Surface>,
    pub recolor_sampled_target: Option<ColorRgba>,
    pub last_brush_click_pos: Option<[f32; 2]>,
    pub internal_clipboard: Option<(Surface, Option<IntRect>)>,
    pub studio_clipboard: Option<StudioClipboard>,
    pub last_os_clip_seq: u32,
    pub prev_ctrl_v_down: bool,
    pub paste_expand_dialog: Option<(Surface, bool)>,
    pub dragging_guide: Option<(GuideAxis, Option<usize>)>,
    pub dragging_split_preview: bool,
    pub active_snap_lines: (Option<f32>, Option<f32>),
    pub drag_layer_idx: Option<usize>,

    // Interactive uncommitted objects
    pub floating_pixels: Option<FloatingPixels>,
    pub floating_selection: Option<FloatingSelection>,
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
    pub video_export_dialog: Option<crate::ui::dialogs::VideoExportDialog>,
    pub video_export_job: Option<VideoExportJob>,
    pub export_3d_aa_override: Option<u8>,
    pub show_quit_confirm_dialog: bool,
    pub allow_close: bool,
    pub saved_video_revision: u64,
    pub saved_3d_revision: u64,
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
            show_2d_workspace: true,
            show_video_overlay: false,
            show_3d_overlay: false,
            show_audio_popout: false,
            dock_video_inspector: true,
            dock_3d_inspector: true,
            docked_inspector_focus_3d: true,
            edit_focus_3d: false,
            active_3d_clip_id: None,
            flat_edit_2d: false,
            exporting_exact_video: false,
            is_3d_interacting: false,
            active_drawing_clip_id: None,
            active_fbf_cell: None,
            last_synced_draw_rev: (None, 0),
            show_command_palette: false,
            command_palette_query: String::new(),
            audio_project: AudioProject::new(),
            audio_engine: LiveAudioEngine::new(),
            audio_ui: AudioStudioUiState::default(),
            video_project: VideoProject::default(),
            video_ui: VideoStudioUiState::default(),
            scene_3d: Scene3D::new_starter(),
            studio3d_ui: Studio3DUiState::default(),
            last_canvas_screen_rect: None,
            last_unified_sync_key: (0, u64::MAX, 0, false, false),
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
            drag_orig_box: None,
            active_handle: None,
            lasso_points: Vec::new(),
            clone_anchor: None,
            clone_offset: None,
            clone_source_snap: None,
            recolor_sampled_target: None,
            last_brush_click_pos: None,
            internal_clipboard: None,
            studio_clipboard: None,
            last_os_clip_seq: io::os_clipboard_seq(),
            prev_ctrl_v_down: false,
            paste_expand_dialog: None,
            dragging_guide: None,
            dragging_split_preview: false,
            active_snap_lines: (None, None),
            drag_layer_idx: None,
            floating_pixels: None,
            floating_selection: None,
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
            video_export_dialog: None,
            video_export_job: None,
            export_3d_aa_override: None,
            show_quit_confirm_dialog: false,
            allow_close: false,
            saved_video_revision: 1,
            saved_3d_revision: 1,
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
        app.saved_video_revision = app.video_project.revision;
        app.saved_3d_revision = app.scene_3d.revision;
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
            || self.floating_selection.is_some()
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
            || self.video_export_dialog.is_some()
            || self.video_export_job.is_some()
            || self.timelapse_dialog.is_some()
            || self.spritesheet_dialog.is_some()
            || self.jpeg_dialog.is_some()
            || self.paste_expand_dialog.is_some()
            || self.show_about_dialog
            || self.show_quit_confirm_dialog
    }

    /// True if ANY open document, the Unified Video Timeline, or the 3D Scene has unsaved edits!
    pub fn has_unsaved_changes(&self) -> bool {
        self.documents.iter().any(|d| d.dirty_saved)
            || self.video_project.revision != self.saved_video_revision
            || self.scene_3d.revision != self.saved_3d_revision
    }

    /// Save all modified documents (prompting Save As for untitled docs). Returns `true` if safe to quit!
    pub fn save_all_dirty_docs(&mut self) -> bool {
        self.commit_interactive();
        let prev_idx = self.active_doc_idx;
        let dirty_indices: Vec<usize> = self
            .documents
            .iter()
            .enumerate()
            .filter(|(_, d)| d.dirty_saved)
            .map(|(i, _)| i)
            .collect();
        for idx in dirty_indices {
            self.active_doc_idx = idx;
            let existing = self.documents.get(idx).and_then(|d| d.file_path.clone());
            if let Some(path) = existing {
                self.save_to_path(path);
            } else {
                self.trigger_save_as();
            }
            if self.documents.get(idx).map(|d| d.dirty_saved).unwrap_or(false) {
                // User cancelled Save As or save failed -> stay open!
                self.active_doc_idx = prev_idx.min(self.documents.len().saturating_sub(1));
                return false;
            }
        }
        self.active_doc_idx = prev_idx.min(self.documents.len().saturating_sub(1));
        self.saved_video_revision = self.video_project.revision;
        self.saved_3d_revision = self.scene_3d.revision;
        true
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

    /// Start a live Paint.NET-style floating paste (`MoveSelectedPixels` with 8 side/corner handles,
    /// RMB rotation, movable pivot, and live transforming marching ants!).
    /// Universal Context-Aware Copy / Cut dispatcher for Audio Studio, Timeline Keyframes,
    /// Unified Timeline Clips, 3D Objects, and SVG Vector Logo shapes.
    /// Returns `true` if handled in a specialized context, or `false` to proceed with Paint.NET 2D pixel Copy/Cut!
    pub fn try_context_copy_or_cut(&mut self, is_cut: bool) -> bool {
        let verb = if is_cut { "Cut" } else { "Copied" };

        // 1. Floating Audacity Audio Studio Pop-Out (when hovered)
        if self.show_audio_popout && self.audio_ui.window_hovered {
            let ok = if is_cut {
                self.audio_project.cut_selection()
            } else {
                self.audio_project.copy_selection()
            };
            if ok {
                self.set_toast(format!("{verb} audio to clipboard"));
            } else {
                self.set_toast("Select an audio range or clip first".into());
            }
            return true;
        }

        let has_2d_sel = self
            .active_doc()
            .map(|d| d.selection.is_active())
            .unwrap_or(false)
            || self.floating_pixels.is_some();

        // 2. Selected Timeline Keyframe (3D Object KF, 3D Camera KF, or Clip KF)
        if !has_2d_sel || self.video_ui.panel_hovered {
            if let Some((oid, ki)) = self.video_ui.selected_3d_kf {
                if let Some(o) = self.scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                    if ki < o.keyframes.len() {
                        let kf = if is_cut {
                            let removed = o.keyframes.remove(ki);
                            self.video_ui.selected_3d_kf = None;
                            self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                            removed
                        } else {
                            o.keyframes[ki].clone()
                        };
                        self.studio_clipboard = Some(StudioClipboard::Keyframe3D(kf));
                        self.last_os_clip_seq = io::os_clipboard_seq();
                        self.set_toast(format!("{verb} 3D keyframe"));
                        return true;
                    }
                }
            }
            if let Some(ki) = self.video_ui.selected_cam_kf {
                if ki < self.scene_3d.camera.keyframes.len() {
                    let kf = if is_cut {
                        let removed = self.scene_3d.camera.keyframes.remove(ki);
                        self.video_ui.selected_cam_kf = None;
                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                        removed
                    } else {
                        self.scene_3d.camera.keyframes[ki].clone()
                    };
                    self.studio_clipboard = Some(StudioClipboard::KeyframeCam(kf));
                    self.last_os_clip_seq = io::os_clipboard_seq();
                    self.set_toast(format!("{verb} 3D camera keyframe"));
                    return true;
                }
            }
            if let Some(ki) = self.video_project.selected_keyframe_idx {
                if let Some(clip) = self.video_project.selected_clip_mut() {
                    if ki < clip.keyframes.len() {
                        let kf = if is_cut {
                            let removed = clip.keyframes.remove(ki);
                            self.video_project.selected_keyframe_idx = None;
                            self.video_project.revision = self.video_project.revision.wrapping_add(1);
                            removed
                        } else {
                            clip.keyframes[ki].clone()
                        };
                        self.studio_clipboard = Some(StudioClipboard::KeyframeClip(kf));
                        self.last_os_clip_seq = io::os_clipboard_seq();
                        self.set_toast(format!("{verb} clip keyframe"));
                        return true;
                    }
                }
            }
        }

        // 3. Unified Timeline FBF Cels OR Clip (when Timeline dock is hovered!)
        if self.video_ui.panel_hovered {
            // 3a. Copy / Cut 1 or MULTIPLE selected cels inside a 2D Frame-by-Frame Animation Group!
            if let Some(fbf_cid) = self.video_ui.selected_fbf_clip_id {
                if self.video_project.selected_clip_id == Some(fbf_cid)
                    && !self.video_ui.selected_fbf_cells.is_empty()
                {
                    let mut indices = self.video_ui.selected_fbf_cells.clone();
                    indices.sort_unstable();
                    indices.dedup();
                    let extracted = self.video_project.clips.iter().find(|c| c.id == fbf_cid).and_then(|c| {
                        c.fbf_group().map(|g| {
                            let cells: Vec<crate::video::FrameByFrameCell> = indices
                                .iter()
                                .filter_map(|&i| g.cells.get(i).cloned())
                                .collect();
                            (cells, g.fps)
                        })
                    });
                    if let Some((cells, fps)) = extracted {
                        if !cells.is_empty() {
                            let n = cells.len();
                            let first_surf = (*cells[0].surface).clone();
                            let _ = io::copy_surface_to_clipboard(&first_surf);
                            self.studio_clipboard = Some(StudioClipboard::FbfCells { cells, fps });
                            self.last_os_clip_seq = io::os_clipboard_seq();
                            if is_cut {
                                let (_, group_deleted) = self.video_project.fbf_delete_cells(fbf_cid, &indices);
                                if group_deleted {
                                    self.video_ui.selected_fbf_clip_id = None;
                                    self.video_ui.selected_fbf_cells.clear();
                                    if self.active_drawing_clip_id == Some(fbf_cid) {
                                        self.active_drawing_clip_id = None;
                                    }
                                    self.active_fbf_cell = None;
                                    self.remove_video_clip_layer(fbf_cid);
                                } else {
                                    let max_i = self
                                        .video_project
                                        .clips
                                        .iter()
                                        .find(|c| c.id == fbf_cid)
                                        .and_then(|c| c.fbf_group().map(|g| g.cells.len().saturating_sub(1)))
                                        .unwrap_or(0);
                                    let next_i = indices[0].min(max_i);
                                    self.video_ui.selected_fbf_cells = vec![next_i];
                                    self.focus_fbf_cell(fbf_cid, next_i);
                                }
                            }
                            self.set_toast(format!(
                                "{verb} {n} FBF frame{} (Ctrl+V into any FBF Group or Image Track!)",
                                if n == 1 { "" } else { "s" }
                            ));
                            return true;
                        }
                    }
                }
            }
            if let Some(cid) = self.video_project.selected_clip_id {
                if let Some(clip) = self.video_project.clips.iter().find(|c| c.id == cid).cloned() {
                    let ref_oid = clip.is_3d_object_ref();
                    let obj_3d = ref_oid.and_then(|oid| {
                        self.scene_3d.objects.iter().find(|o| o.id == oid).cloned()
                    });
                    let cname = clip.name.clone();
                    self.studio_clipboard = Some(StudioClipboard::TimelineClip {
                        clip,
                        object_3d: obj_3d,
                    });
                    self.last_os_clip_seq = io::os_clipboard_seq();
                    if is_cut {
                        if self.active_3d_clip_id == Some(cid) {
                            self.active_3d_clip_id = None;
                        }
                        if self.active_drawing_clip_id == Some(cid) {
                            self.active_drawing_clip_id = None;
                        }
                        self.video_project.delete_selected_clip(false);
                        if let Some(oid) = ref_oid {
                            if !self.video_project.clips.iter().any(|c| c.is_3d_object_ref() == Some(oid)) {
                                self.scene_3d.objects.retain(|o| o.id != oid);
                                if self.scene_3d.selected_obj_id == Some(oid) {
                                    self.scene_3d.selected_obj_id = self.scene_3d.objects.last().map(|o| o.id);
                                }
                                self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                            }
                        }
                        self.remove_video_clip_layer(cid);
                    }
                    self.set_toast(format!("{verb} timeline clip '{cname}'"));
                    return true;
                }
            }
        }

        // 4. 3D Gizmo Mode (when NO 2D pixel selection is active)
        if self.show_3d_overlay && self.edit_focus_3d && !self.flat_edit_2d && !has_2d_sel {
            if let Some(cid) = self.active_3d_clip_id {
                if let Some(clip) = self.video_project.clips.iter().find(|c| c.id == cid).cloned() {
                    let cname = clip.name.clone();
                    self.studio_clipboard = Some(StudioClipboard::TimelineClip {
                        clip,
                        object_3d: None,
                    });
                    self.last_os_clip_seq = io::os_clipboard_seq();
                    if is_cut {
                        self.active_3d_clip_id = None;
                        self.video_project.selected_clip_id = Some(cid);
                        self.video_project.delete_selected_clip(false);
                        self.remove_video_clip_layer(cid);
                    }
                    self.set_toast(format!("{verb} 3D plane clip '{cname}'"));
                    return true;
                }
            } else if let Some(obj) = self.scene_3d.selected_object().cloned() {
                let oid = obj.id;
                let oname = obj.name.clone();
                self.studio_clipboard = Some(StudioClipboard::Object3D(obj));
                self.last_os_clip_seq = io::os_clipboard_seq();
                if is_cut && self.scene_3d.delete_selected_object() {
                    self.video_project.clips.retain(|c| c.is_3d_object_ref() != Some(oid));
                    self.video_project.revision = self.video_project.revision.wrapping_add(1);
                }
                self.set_toast(format!("{verb} 3D object '{oname}'"));
                return true;
            }
        }

        // 5. SVG Vector Logo Tool shape (when NO 2D pixel selection is active)
        if !has_2d_sel
            && self.active_tool == ToolId::VectorLogo
            && self.selected_vector_obj.is_some()
            && self.active_doc().map(|d| d.active_layer_ref().is_vector()).unwrap_or(false)
        {
            if let Some(sel_idx) = self.selected_vector_obj {
                let mut copied: Option<crate::tools::vector_logo::VectorObject> = None;
                if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                    if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                        if sel_idx < vdata.objects.len() {
                            copied = Some(if is_cut {
                                vdata.objects.remove(sel_idx)
                            } else {
                                vdata.objects[sel_idx].clone()
                            });
                            if is_cut {
                                self.selected_vector_obj = vdata.objects.len().checked_sub(1);
                            }
                        }
                    }
                    if is_cut && copied.is_some() {
                        doc.active_layer_mut().rerender_smart();
                        doc.mark_dirty_all();
                        doc.push_history("Cut Vector Shape");
                    }
                }
                if let Some(vobj) = copied {
                    let vname = vobj.name.clone();
                    self.studio_clipboard = Some(StudioClipboard::VectorShape(vobj));
                    self.last_os_clip_seq = io::os_clipboard_seq();
                    self.set_toast(format!("{verb} vector shape '{vname}'"));
                    return true;
                }
            }
        }

        false
    }

    pub fn start_paste_surface(&mut self, surf: Surface, into_new_layer: bool, expand_canvas: bool) {
        self.start_paste_surface_at(surf, None, None, (0, 0), into_new_layer, expand_canvas);
    }

    /// Paint.NET exact floating paste preserving copied selection bounds & non-rectangular selection mask
    /// (Ellipse / Lasso / Magic Wand), automatically entering Move Selected Pixels ("Move Area") mode!
    pub fn start_paste_surface_at(
        &mut self,
        surf: Surface,
        copied_bounds: Option<IntRect>,
        copied_mask: Option<Vec<u8>>,
        copied_mask_dims: (u32, u32),
        into_new_layer: bool,
        expand_canvas: bool,
    ) {
        let (pw, ph) = (surf.width, surf.height);
        if pw == 0 || ph == 0 {
            return;
        }
        let sampling = self.tool_settings.transform_sampling;
        if let Some(doc) = self.active_doc_mut() {
            if expand_canvas && (pw > doc.width || ph > doc.height) {
                let nw = doc.width.max(pw);
                let nh = doc.height.max(ph);
                doc.resize_canvas(nw, nh, -1, -1, ColorRgba::TRANSPARENT);
            }
            if into_new_layer {
                let mut l = Layer::new("Pasted Layer", doc.width, doc.height);
                l.mark_modified();
                let insert_at = (doc.active_layer + 1).min(doc.layers.len());
                doc.layers.insert(insert_at, l);
                doc.active_layer = insert_at;
                doc.mark_dirty_all();
            } else {
                // If active layer isn't paintable (3D/Video/Group/Adjustment), select the top paintable 2D layer or create one!
                let non_paintable = doc.active_layer_ref().is_scene3d()
                    || doc.active_layer_ref().is_video()
                    || doc.active_layer_ref().is_group()
                    || doc.active_layer_ref().is_adjustment();
                if non_paintable {
                    if let Some(idx) = doc.layers.iter().rposition(|l| {
                        l.visible
                            && !l.is_scene3d()
                            && !l.is_video()
                            && !l.is_group()
                            && !l.is_adjustment()
                    }) {
                        doc.active_layer = idx;
                    } else {
                        let l = Layer::new("Pasted Layer", doc.width, doc.height);
                        let insert_at = (doc.active_layer + 1).min(doc.layers.len());
                        doc.layers.insert(insert_at, l);
                        doc.active_layer = insert_at;
                        doc.mark_dirty_all();
                    }
                }
            }
            let layer_idx = doc.active_layer;
            let backup = doc.active_layer_ref().surface.clone();
            // Exact Paint.NET placement:
            // - If pasted from an in-canvas marked area that fits, place it right at those marked bounds!
            // - Otherwise center it in the canvas (or top-left if canvas was just expanded).
            let (orig_bounds, cx, cy, orig_sel_mask, orig_mask_dims) = if let Some(b) = copied_bounds {
                if !expand_canvas
                    && b.x >= 0
                    && b.y >= 0
                    && b.x + b.w <= doc.width as i32
                    && b.y + b.h <= doc.height as i32
                    && b.w == pw as i32
                    && b.h == ph as i32
                {
                    let mask_ok = copied_mask.is_some()
                        && copied_mask_dims.0 > 0
                        && copied_mask_dims.1 > 0;
                    (
                        b,
                        b.x as f32 + b.w as f32 * 0.5,
                        b.y as f32 + b.h as f32 * 0.5,
                        if mask_ok { copied_mask } else { None },
                        if mask_ok { copied_mask_dims } else { (doc.width, doc.height) },
                    )
                } else {
                    let cx = if expand_canvas { pw as f32 * 0.5 } else { doc.width as f32 * 0.5 };
                    let cy = if expand_canvas { ph as f32 * 0.5 } else { doc.height as f32 * 0.5 };
                    (IntRect::new(0, 0, pw as i32, ph as i32), cx, cy, None, (doc.width, doc.height))
                }
            } else {
                let cx = if expand_canvas { pw as f32 * 0.5 } else { doc.width as f32 * 0.5 };
                let cy = if expand_canvas { ph as f32 * 0.5 } else { doc.height as f32 * 0.5 };
                (IntRect::new(0, 0, pw as i32, ph as i32), cx, cy, None, (doc.width, doc.height))
            };
            let fp = FloatingPixels {
                pixels: surf,
                orig_bounds,
                center: [cx, cy],
                size: [pw as f32, ph as f32],
                angle: 0.0,
                pivot_offset: [0.0, 0.0],
                flip_h: false,
                flip_v: false,
                sampling,
                orig_sel_mask,
                orig_mask_dims,
                layer_backup: backup,
                layer_index: layer_idx,
                is_paste: true,
                is_new_layer_paste: into_new_layer,
            };
            fp.sync_selection(&mut doc.selection);
            self.floating_pixels = Some(fp);
            self.active_tool = ToolId::MoveSelectedPixels;
            self.edit_focus_3d = false;
            self.refresh_interactive_overlay();
            self.set_toast(
                "Pasted (Move Area mode) — drag to move, 8 handles to scale, RMB to rotate, Enter to stamp".to_string(),
            );
        }
    }

    pub fn refresh_interactive_overlay(&mut self) {
        if let Some(fp) = &mut self.floating_pixels {
            fp.sampling = self.tool_settings.transform_sampling;
        }
        if let Some(fp_clone) = self.floating_pixels.clone() {
            if let Some(doc) = self.active_doc_mut() {
                fp_clone.sync_selection(&mut doc.selection);
            }
        }
        if let Some(fs_clone) = self.floating_selection.clone() {
            if let Some(doc) = self.active_doc_mut() {
                fs_clone.apply_to(&mut doc.selection);
            }
        }
        if let Some(sh) = &mut self.interactive_shape {
            sh.kind = self.tool_settings.shape_kind;
            sh.draw_mode = self.tool_settings.shape_draw_mode;
            let (pri, sec) = if sh.swapped {
                (self.secondary_color, self.primary_color)
            } else {
                (self.primary_color, self.secondary_color)
            };
            // Exact Paint.NET color mapping:
            // Outline -> Primary, Filled -> Primary (swapped on RMB), Fill+Outline -> Primary outline + Secondary fill!
            sh.stroke_color = pri;
            sh.fill_color = match sh.draw_mode {
                ShapeDrawMode::Filled => pri,
                _ => sec,
            };
            sh.stroke_width = self.tool_settings.brush_width;
            sh.corner_radius = self.tool_settings.corner_radius;
            sh.dash_style = self.tool_settings.dash_style;
            sh.antialiasing = self.tool_settings.antialiasing;
            sh.alpha_blending = self.tool_settings.alpha_blending;
        }
        if let Some(cv) = &mut self.interactive_curve {
            cv.color = if cv.swapped {
                self.secondary_color
            } else {
                self.primary_color
            };
            cv.width = self.tool_settings.brush_width;
            cv.dash = self.tool_settings.dash_style;
            cv.arrow_start = self.tool_settings.arrow_start;
            cv.arrow_end = self.tool_settings.arrow_end;
            cv.antialiasing = self.tool_settings.antialiasing;
            cv.alpha_blending = self.tool_settings.alpha_blending;
            cv.spline_mode = self.tool_settings.curve_spline_mode;
        }
        if let Some(g) = &mut self.interactive_gradient {
            g.primary = self.primary_color;
            g.secondary = self.secondary_color;
            g.kind = self.tool_settings.gradient_kind;
            g.mode = self.tool_settings.gradient_mode;
            g.repeat = self.tool_settings.gradient_repeat;
            g.alpha_blending = self.tool_settings.alpha_blending;
        }
        if let Some(t) = &mut self.interactive_text {
            t.color = if t.swapped {
                self.secondary_color
            } else {
                self.primary_color
            };
            t.strikethrough = self.tool_settings.font_strikethrough;
            t.antialiasing = self.tool_settings.antialiasing;
            t.alpha_blending = self.tool_settings.alpha_blending;
        }

        let ov = crate::ui::canvas_view::build_interactive_overlay(self);
        if let Some(doc) = self.active_doc_mut() {
            doc.set_overlay(ov);
        }
    }

    pub fn commit_interactive(&mut self) {
        self.commit_interactive_with_opts(false);
    }

    pub fn commit_interactive_keep_selection(&mut self) {
        self.commit_interactive_with_opts(true);
    }

    fn commit_interactive_with_opts(&mut self, keep_selection: bool) {
        self.active_snap_lines = (None, None);
        if let Some(fs) = self.floating_selection.take() {
            if let Some(doc) = self.active_doc_mut() {
                fs.apply_to(&mut doc.selection);
                doc.push_history("Transform Selection");
            }
            return;
        }
        if let Some(mw) = self.mesh_warp.take() {
            if let Some(doc) = self.active_doc_mut() {
                if let Some(layer) = doc.layers.get_mut(mw.layer_index) {
                    mw.render_into(&mut layer.surface);
                    layer.rasterize();
                    layer.mark_modified();
                }
                doc.set_overlay(None);
                if !keep_selection {
                    doc.selection.clear();
                }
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
                if !keep_selection {
                    doc.selection.clear();
                }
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
                if keep_selection {
                    fp.sync_selection(&mut doc.selection);
                } else {
                    doc.selection.clear();
                }
                doc.push_history(if fp.is_new_layer_paste {
                    "Paste into New Layer"
                } else if fp.is_paste {
                    "Paste"
                } else {
                    "Move Selected Pixels"
                });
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
                            angle: sh.angle,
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
                        angle: sh.angle,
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
                let col = txt.color;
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
                        strikethrough: txt.strikethrough,
                        align: ts.text_align,
                        antialiasing: txt.antialiasing,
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
                        crate::tools::text::render_text_ex(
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
                            txt.strikethrough,
                            ts.text_align,
                            txt.antialiasing,
                            txt.alpha_blending,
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
        if let Some(fs) = self.floating_selection.take() {
            if let Some(doc) = self.active_doc_mut() {
                doc.selection = fs.orig_selection_backup;
            }
        }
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
                if fp.is_new_layer_paste {
                    if fp.layer_index < doc.layers.len() && doc.layers.len() > 1 {
                        doc.layers.remove(fp.layer_index);
                        doc.active_layer = doc.active_layer.min(doc.layers.len() - 1);
                        doc.mark_dirty_all();
                    }
                    doc.selection.clear();
                } else if !fp.is_paste {
                    if let Some(layer) = doc.layers.get_mut(fp.layer_index) {
                        layer.surface = fp.layer_backup;
                        layer.mark_modified();
                    }
                    if let Some(orig_mask) = fp.orig_sel_mask {
                        doc.selection.mask = Some(orig_mask);
                        doc.selection.recompute_cache();
                    }
                } else {
                    doc.selection.clear();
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

            // Feature #10: Quick Mask ruby-red overlay texture sync (freed immediately when disabled!)
            if !doc.quick_mask_mode {
                self.quick_mask_tex = None;
            } else if self.quick_mask_dirty || self.quick_mask_tex.is_none() {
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

            // Layer & Mask thumbnails — update IN-PLACE via `tex.set()` (zero per-stroke GPU texture leaks!)
            for layer in &doc.layers {
                let stale = self
                    .layer_thumbnails
                    .get(&layer.id)
                    .map(|(rev, _)| *rev != layer.revision)
                    .unwrap_or(true);
                if stale && !layer.is_group() && !layer.is_adjustment() && layer.surface.width > 0 && layer.surface.height > 0 {
                    let thumb = layer.surface.make_thumbnail(44);
                    let ci = ColorImage::from_rgba_unmultiplied(
                        [thumb.width as usize, thumb.height as usize],
                        &thumb.data,
                    );
                    if let Some((rev, tex)) = self.layer_thumbnails.get_mut(&layer.id) {
                        tex.set(ci, TextureOptions::LINEAR);
                        *rev = layer.revision;
                    } else {
                        let tex = ctx.load_texture(format!("layer_thumb_{}", layer.id), ci, TextureOptions::LINEAR);
                        self.layer_thumbnails.insert(layer.id, (layer.revision, tex));
                    }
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
                        let w = doc.width as usize;
                        let h = doc.height as usize;
                        if w > 0 && h > 0 && m.len() >= w * h {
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
                        }
                        let ci = ColorImage::from_rgba_unmultiplied([tw, th], &rgba);
                        if let Some((rev, tex)) = self.mask_thumbnails.get_mut(&layer.id) {
                            tex.set(ci, TextureOptions::LINEAR);
                            *rev = layer.revision;
                        } else {
                            let tex = ctx.load_texture(format!("mask_thumb_{}", layer.id), ci, TextureOptions::LINEAR);
                            self.mask_thumbnails.insert(layer.id, (layer.revision, tex));
                        }
                    }
                }
            }
        } else {
            self.quick_mask_tex = None;
        }

        // Prune orphaned GPU layer/mask thumbnails when layers or masks were deleted/merged/flattened!
        if self.layer_thumbnails.len() > 48 || self.mask_thumbnails.len() > 24 {
            let mut live_layers = std::collections::HashSet::new();
            let mut live_masks = std::collections::HashSet::new();
            for doc in &self.documents {
                for l in &doc.layers {
                    live_layers.insert(l.id);
                    if l.mask.is_some() {
                        live_masks.insert(l.id);
                    }
                }
            }
            self.layer_thumbnails.retain(|id, _| live_layers.contains(id));
            self.mask_thumbnails.retain(|id, _| live_masks.contains(id));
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
                if let Some(tex) = self.doc_thumbnails.get_mut(&doc.id) {
                    tex.set(ci, TextureOptions::LINEAR);
                } else {
                    let tex = ctx.load_texture(format!("doc_thumb_{}", doc.id), ci, TextureOptions::LINEAR);
                    self.doc_thumbnails.insert(doc.id, tex);
                }
                self.doc_thumb_rev.insert(doc.id, doc.composite_revision);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &Context, actions: &mut Vec<AppAction>) {
        if self.has_modal_dialog() {
            self.prev_ctrl_v_down = false;
            return;
        }
        let text_typing = self.interactive_text.is_some();
        let wants_kb = ctx.wants_keyboard_input();

        ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let shift = i.modifiers.shift;
            let alt = i.modifiers.alt;

            // Track Windows raw VK_V key-down edge so `Ctrl+V` ALWAYS fires even when `egui-winit 0.31`
            // silently swallows `Ctrl+V` with ZERO events because the OS clipboard holds an image!
            let raw_v_down = i.focused && ctrl && io::win_v_key_down();
            let raw_ctrl_v_edge = raw_v_down && !self.prev_ctrl_v_down;
            self.prev_ctrl_v_down = raw_v_down;

            // Global Overlay Workspace Toggles (Alt+1..4) & Fuzzy Command Palette (Ctrl+K)
            if ctrl && i.key_pressed(Key::K) {
                self.show_command_palette = !self.show_command_palette;
                return;
            }
            if alt && !ctrl {
                if i.key_pressed(Key::Num1) {
                    self.toggle_2d_workspace();
                    return;
                } else if i.key_pressed(Key::Num2) {
                    self.toggle_video_overlay();
                    return;
                } else if i.key_pressed(Key::Num3) {
                    self.toggle_3d_overlay();
                    return;
                } else if i.key_pressed(Key::Num4) {
                    self.show_audio_popout = !self.show_audio_popout;
                    return;
                } else if i.key_pressed(Key::N) {
                    // Shortcut: Add New Frame in 2D Animation (Alt+N) onto the Unified 2D / Image track!
                    self.add_new_2d_anim_frame();
                    return;
                } else if i.key_pressed(Key::D) {
                    // Shortcut: Duplicate Current/Last Frame in 2D Animation (Alt+D) onto the Unified 2D / Image track!
                    self.duplicate_2d_anim_frame();
                    return;
                }
            }

            if self.show_command_palette {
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
            } else if i.key_pressed(Key::Escape)
                && !wants_kb
                && self.active_doc().map(|d| d.selection.is_active()).unwrap_or(false)
            {
                // Paint.NET parity: Esc deselects active selection when nothing is floating!
                actions.push(AppAction::Deselect);
                return;
            }

            // Let egui TextEdit / DragValue fields handle Ctrl+A/C/V/X/Z/Y and all typing keys cleanly!
            if text_typing || wants_kb {
                return;
            }

            // Paint.NET Arrow-Key Nudging (1px, or 10px with Ctrl!) for MoveSelectedPixels, MoveSelection, and InteractiveShape!
            let nudge_mode = self.floating_pixels.is_some()
                || self.floating_selection.is_some()
                || self.interactive_shape.is_some()
                || matches!(
                    self.active_tool,
                    ToolId::MoveSelectedPixels | ToolId::MoveSelection
                );
            if nudge_mode {
                let step = if ctrl { 10.0 } else { 1.0 };
                let mut ndx = 0.0f32;
                let mut ndy = 0.0f32;
                if i.key_pressed(Key::ArrowLeft) {
                    ndx -= step;
                }
                if i.key_pressed(Key::ArrowRight) {
                    ndx += step;
                }
                if i.key_pressed(Key::ArrowUp) {
                    ndy -= step;
                }
                if i.key_pressed(Key::ArrowDown) {
                    ndy += step;
                }
                if ndx != 0.0 || ndy != 0.0 {
                    actions.push(AppAction::NudgeActive(ndx, ndy));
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

            // CRITICAL FIX for `egui-winit 0.31`:
            // `egui-winit` intercepts Ctrl+C/X/V BEFORE emitting `Event::Key`, turning them into
            // `Event::Copy`, `Event::Cut`, and `Event::Paste(text)` (or ZERO events on `Ctrl+V` when the
            // clipboard holds an image!). Checking BOTH `i.events` AND `raw_ctrl_v_edge` guarantees
            // Ctrl+C / Ctrl+Shift+C / Ctrl+X / Ctrl+Shift+X / Ctrl+V / Ctrl+Shift+V / Ctrl+Alt+V work 100% everywhere!
            let mut ev_copy = false;
            let mut ev_cut = false;
            let mut ev_paste = false;
            for ev in &i.events {
                match ev {
                    egui::Event::Copy => ev_copy = true,
                    egui::Event::Cut => ev_cut = true,
                    egui::Event::Paste(_) => ev_paste = true,
                    _ => {}
                }
            }
            if ev_cut || (ctrl && i.key_pressed(Key::X)) {
                if shift {
                    actions.push(AppAction::CropToSelection);
                } else {
                    actions.push(AppAction::Cut);
                }
                return;
            }
            if ev_copy || (ctrl && i.key_pressed(Key::C)) {
                if shift {
                    actions.push(AppAction::CopyMerged);
                } else {
                    actions.push(AppAction::Copy);
                }
                return;
            }
            if ev_paste || raw_ctrl_v_edge || (ctrl && i.key_pressed(Key::V)) {
                if alt {
                    actions.push(AppAction::PasteNewImage);
                } else if shift {
                    actions.push(AppAction::PasteNewLayer);
                } else {
                    actions.push(AppAction::Paste);
                }
                return;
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
                    if self.show_3d_overlay {
                        self.scene_3d.reset_camera_to_standard();
                        self.set_toast("3D Camera reset to Standard Front (Ctrl+R)".into());
                    } else {
                        actions.push(AppAction::OpenResizeDialog);
                    }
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

            let in_3d_gizmo_mode = self.show_3d_overlay && self.edit_focus_3d && !self.flat_edit_2d;

            if i.key_pressed(Key::Delete) {
                // If Audio Pop-Out is hovered, let Audio Studio handle Del exclusively!
                if self.show_audio_popout && self.audio_ui.window_hovered {
                    return;
                }
                // LASER-PRECISE CENTRALIZED Del / Entf key (fires EXACTLY ONCE per keypress!):
                // 1. If a SPECIFIC KEYFRAME (3D Object KF, 3D Camera KF, or Video/Image Clip KF) is selected,
                //    delete ONLY THAT SINGLE KEYFRAME — NEVER the whole object!
                if let Some((oid, ki)) = self.video_ui.selected_3d_kf.take() {
                    if let Some(o) = self.scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                        if ki < o.keyframes.len() {
                            o.keyframes.remove(ki);
                            self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                            self.set_toast("Deleted selected 3D keyframe".into());
                        }
                    }
                } else if let Some(ki) = self.video_ui.selected_cam_kf.take() {
                    if ki < self.scene_3d.camera.keyframes.len() {
                        self.scene_3d.camera.keyframes.remove(ki);
                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                        self.set_toast("Deleted selected 3D camera keyframe".into());
                    }
                } else if let Some(ki) = self.video_project.selected_keyframe_idx.take() {
                    if let Some(c) = self.video_project.selected_clip_mut() {
                        if ki < c.keyframes.len() {
                            c.keyframes.remove(ki);
                            self.video_project.revision = self.video_project.revision.wrapping_add(1);
                            self.set_toast("Deleted selected clip keyframe".into());
                        }
                    }
                } else if self.show_3d_overlay && self.edit_focus_3d && self.active_3d_clip_id.is_none() {
                    let del_oid = self.scene_3d.selected_obj_id;
                    if self.scene_3d.delete_selected_object() {
                        if let Some(oid) = del_oid {
                            self.video_project.clips.retain(|c| c.is_3d_object_ref() != Some(oid));
                            self.video_project.revision = self.video_project.revision.wrapping_add(1);
                        }
                        self.set_toast("Deleted 3D object".into());
                    }
                } else if self.active_tool == ToolId::VectorLogo
                    && self.selected_vector_obj.is_some()
                    && self.active_doc().map(|d| d.active_layer_ref().is_vector()).unwrap_or(false)
                {
                    if let Some(sel_idx) = self.selected_vector_obj {
                        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                            if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                                if sel_idx < vdata.objects.len() {
                                    vdata.objects.remove(sel_idx);
                                    self.selected_vector_obj = vdata.objects.len().checked_sub(1);
                                    doc.active_layer_mut().rerender_smart();
                                    doc.mark_dirty_all();
                                    doc.push_history("Delete Vector Shape");
                                }
                            }
                        }
                    }
                } else if self.active_doc().map(|d| d.selection.is_active()).unwrap_or(false) {
                    actions.push(AppAction::EraseSelection);
                } else if (self.show_video_overlay || self.show_timeline_panel || self.active_3d_clip_id.is_some())
                    && self.video_project.selected_clip_id.is_some()
                {
                    if let Some(cid) = self.video_project.selected_clip_id {
                        // 1. If 1 or more cels are selected inside an FBF Group, delete ONLY those cels!
                        if self.video_ui.selected_fbf_clip_id == Some(cid)
                            && !self.video_ui.selected_fbf_cells.is_empty()
                            && self
                                .video_project
                                .clips
                                .iter()
                                .any(|c| c.id == cid && c.is_fbf_group())
                        {
                            let indices = self.video_ui.selected_fbf_cells.clone();
                            let count = indices.len();
                            let (changed, group_deleted) = self.video_project.fbf_delete_cells(cid, &indices);
                            if changed {
                                if group_deleted {
                                    self.video_ui.selected_fbf_clip_id = None;
                                    self.video_ui.selected_fbf_cells.clear();
                                    if self.active_drawing_clip_id == Some(cid) {
                                        self.active_drawing_clip_id = None;
                                    }
                                    self.active_fbf_cell = None;
                                    self.remove_video_clip_layer(cid);
                                    self.set_toast("Deleted FBF Animation Group".into());
                                } else {
                                    let max_i = self
                                        .video_project
                                        .clips
                                        .iter()
                                        .find(|c| c.id == cid)
                                        .and_then(|c| c.fbf_group().map(|g| g.cells.len().saturating_sub(1)))
                                        .unwrap_or(0);
                                    let next_i = indices.iter().copied().min().unwrap_or(0).min(max_i);
                                    self.video_ui.selected_fbf_cells = vec![next_i];
                                    self.focus_fbf_cell(cid, next_i);
                                    self.set_toast(format!(
                                        "Deleted {count} FBF frame{}",
                                        if count == 1 { "" } else { "s" }
                                    ));
                                }
                            }
                        } else if let Some((did, fi)) = self
                            .video_project
                            .clips
                            .iter()
                            .find(|c| c.id == cid)
                            .and_then(|c| c.is_anim_frame())
                        {
                            // 2. Legacy document AnimFrame: delete BOTH the frame AND its clip cleanly (NEVER re-spawns at end!)
                            self.delete_legacy_anim_frame(did, fi);
                        } else {
                            let ref_oid = self
                                .video_project
                                .clips
                                .iter()
                                .find(|c| c.id == cid)
                                .and_then(|c| c.is_3d_object_ref());
                            if self.active_3d_clip_id == Some(cid) {
                                self.active_3d_clip_id = None;
                            }
                            if self.active_drawing_clip_id == Some(cid) {
                                self.active_drawing_clip_id = None;
                                self.active_fbf_cell = None;
                            }
                            if self.video_project.delete_selected_clip(false) {
                                if let Some(oid) = ref_oid {
                                    // Also remove the 3D object when its timeline clip is deleted!
                                    if !self.video_project.clips.iter().any(|c| c.is_3d_object_ref() == Some(oid)) {
                                        self.scene_3d.objects.retain(|o| o.id != oid);
                                        if self.scene_3d.selected_obj_id == Some(oid) {
                                            self.scene_3d.selected_obj_id = self.scene_3d.objects.last().map(|o| o.id);
                                        }
                                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                                    }
                                }
                                self.remove_video_clip_layer(cid);
                                self.set_toast("Deleted selected timeline clip".into());
                            }
                        }
                    }
                } else if self
                    .active_doc()
                    .map(|d| !d.active_layer_ref().is_scene3d() && !d.active_layer_ref().is_video())
                    .unwrap_or(false)
                {
                    actions.push(AppAction::EraseSelection);
                }
            } else if i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::Comma) {
                self.step_unified_frame(-1);
            } else if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Period) {
                self.step_unified_frame(1);
            } else if i.key_pressed(Key::Backspace) && shift {
                actions.push(AppAction::FillSelectionSecondary);
            } else if i.key_pressed(Key::Backspace) {
                actions.push(AppAction::FillSelection);
            } else if i.key_pressed(Key::X) {
                std::mem::swap(&mut self.primary_color, &mut self.secondary_color);
                if self.has_active_interactive() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            } else if i.key_pressed(Key::D) && shift && !in_3d_gizmo_mode {
                actions.push(AppAction::StartMeshWarp);
            } else if i.key_pressed(Key::D) {
                self.primary_color = ColorRgba::BLACK;
                self.secondary_color = ColorRgba::WHITE;
                if self.has_active_interactive() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            } else if i.key_pressed(Key::A) {
                actions.push(AppAction::SelectTool(ToolId::VectorPen));
            } else if i.key_pressed(Key::Y) {
                actions.push(AppAction::SelectTool(ToolId::VectorLogo));
            } else if i.key_pressed(Key::OpenBracket) {
                self.tool_settings.brush_width = (self.tool_settings.brush_width * 0.82).max(1.0);
                if self.has_active_interactive() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            } else if i.key_pressed(Key::CloseBracket) {
                self.tool_settings.brush_width = (self.tool_settings.brush_width * 1.22).min(300.0);
                if self.has_active_interactive() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            } else if i.key_pressed(Key::B) {
                actions.push(AppAction::SelectTool(ToolId::Paintbrush));
            } else if i.key_pressed(Key::E) {
                actions.push(AppAction::SelectTool(ToolId::Eraser));
            } else if i.key_pressed(Key::P) {
                actions.push(AppAction::SelectTool(ToolId::Pencil));
            } else if i.key_pressed(Key::F) {
                actions.push(AppAction::SelectTool(ToolId::PaintBucket));
            } else if i.key_pressed(Key::G) && !in_3d_gizmo_mode {
                actions.push(AppAction::SelectTool(ToolId::Gradient));
            } else if i.key_pressed(Key::K) {
                actions.push(AppAction::SelectTool(ToolId::ColorPicker));
            } else if i.key_pressed(Key::L) {
                actions.push(AppAction::SelectTool(ToolId::CloneStamp));
            } else if i.key_pressed(Key::R) {
                if self.show_3d_overlay {
                    let ph = self.video_project.playhead_secs;
                    self.scene_3d.reset_view_to_actual_camera(ph);
                    self.set_toast("3D View reset to Actual Keyframed Camera (R)".into());
                } else {
                    actions.push(AppAction::SelectTool(ToolId::Recolor));
                }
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
            } else if i.key_pressed(Key::V) && !in_3d_gizmo_mode {
                actions.push(AppAction::SelectTool(ToolId::PerspectiveWarp));
            } else if i.key_pressed(Key::S) && !in_3d_gizmo_mode {
                let next = match self.active_tool {
                    ToolId::RectSelect => ToolId::LassoSelect,
                    ToolId::LassoSelect => ToolId::EllipseSelect,
                    ToolId::EllipseSelect => ToolId::MagicWand,
                    _ => ToolId::RectSelect,
                };
                actions.push(AppAction::SelectTool(next));
            } else if i.key_pressed(Key::M) && !in_3d_gizmo_mode {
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
                    self.effect_dialog = None;
                    if i < self.documents.len() {
                        self.active_doc_idx = i;
                        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                    }
                }
                AppAction::CloseDoc(i) => {
                    self.commit_interactive();
                    self.effect_dialog = None;
                    if i < self.documents.len() {
                        let removed = self.documents.remove(i);
                        self.canvas_textures.remove(&removed.id);
                        self.canvas_uploaded_rev.remove(&removed.id);
                        self.doc_thumbnails.remove(&removed.id);
                        self.doc_thumb_rev.remove(&removed.id);
                        for l in &removed.layers {
                            self.layer_thumbnails.remove(&l.id);
                            self.mask_thumbnails.remove(&l.id);
                        }
                        for fr in &removed.animation.frames {
                            for l in &fr.layers {
                                self.layer_thumbnails.remove(&l.id);
                                self.mask_thumbnails.remove(&l.id);
                            }
                        }
                        self.quick_mask_tex = None;
                        self.history_graph.clear_cache();
                        self.timeline_ui.clear_cache();
                        // Clean up AnimFrame/LiveDocument/LiveAnimation clips referencing the closed document!
                        self.video_project.clips.retain(|c| !matches!(
                            c.source,
                            VideoClipSource::AnimFrame { doc_id, .. }
                                | VideoClipSource::LiveDocument { doc_id }
                                | VideoClipSource::LiveAnimation { doc_id }
                                if doc_id == removed.id
                        ));
                        self.video_project.revision = self.video_project.revision.wrapping_add(1);
                        if i < self.active_doc_idx {
                            self.active_doc_idx = self.active_doc_idx.saturating_sub(1);
                        }
                        if self.active_doc_idx >= self.documents.len() && !self.documents.is_empty() {
                            self.active_doc_idx = self.documents.len() - 1;
                        }
                        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                    }
                }
                AppAction::CloseActiveDoc => {
                    if !self.documents.is_empty() {
                        let idx = self.active_doc_idx;
                        self.process_actions(ctx, vec![AppAction::CloseDoc(idx)]);
                    }
                }
                AppAction::Exit => {
                    if self.auto_screenshot.is_none() && !self.allow_close && self.has_unsaved_changes() {
                        self.show_quit_confirm_dialog = true;
                    } else {
                        self.allow_close = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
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
                    if self.try_context_copy_or_cut(true) {
                        continue;
                    }
                    // Paint.NET exact: cutting active floating pixels copies & deletes ONLY the floating pixels!
                    if let Some(fp) = self.floating_pixels.take() {
                        let cur_bounds = IntRect::new(
                            (fp.center[0] - fp.size[0] * 0.5).round() as i32,
                            (fp.center[1] - fp.size[1] * 0.5).round() as i32,
                            fp.pixels.width as i32,
                            fp.pixels.height as i32,
                        );
                        self.internal_clipboard = Some((fp.pixels.clone(), Some(cur_bounds)));
                        self.studio_clipboard = Some(StudioClipboard::Pixels {
                            surface: fp.pixels.clone(),
                            bounds: cur_bounds,
                            sel_mask: fp.orig_sel_mask.clone(),
                            mask_dims: fp.orig_mask_dims,
                        });
                        let _ = io::copy_surface_to_clipboard(&fp.pixels);
                        self.last_os_clip_seq = io::os_clipboard_seq();
                        if let Some(doc) = self.active_doc_mut() {
                            if fp.is_new_layer_paste && fp.layer_index < doc.layers.len() && doc.layers.len() > 1 {
                                doc.layers.remove(fp.layer_index);
                                doc.active_layer = doc.active_layer.min(doc.layers.len() - 1);
                            }
                            doc.set_overlay(None);
                            doc.selection.clear();
                            doc.mark_dirty_all();
                            doc.push_history("Cut");
                        }
                        self.set_toast("Cut floating area to clipboard".to_string());
                    } else {
                        self.commit_interactive_keep_selection();
                        let cut_data = self.active_doc_mut().map(|doc| {
                            let non_raster = doc.active_layer_ref().is_scene3d()
                                || doc.active_layer_ref().is_video()
                                || doc.active_layer_ref().is_group()
                                || doc.active_layer_ref().is_adjustment();
                            // If a non-raster layer (e.g. 3D Scene) was highlighted, switch to topmost visible 2D layer!
                            if non_raster {
                                if let Some(idx) = doc.layers.iter().rposition(|l| {
                                    l.visible
                                        && !l.is_scene3d()
                                        && !l.is_video()
                                        && !l.is_group()
                                        && !l.is_adjustment()
                                }) {
                                    doc.active_layer = idx;
                                }
                            }
                            let still_non_raster = doc.active_layer_ref().is_scene3d()
                                || doc.active_layer_ref().is_video()
                                || doc.active_layer_ref().is_group()
                                || doc.active_layer_ref().is_adjustment();
                            let (surf, bounds) = doc.extract_selected_surface(still_non_raster);
                            let sel_mask = doc.selection.mask.clone();
                            let mask_dims = (doc.selection.width, doc.selection.height);
                            let res = io::copy_surface_to_clipboard(&surf);
                            if !still_non_raster {
                                doc.erase_selection();
                            }
                            (surf, bounds, sel_mask, mask_dims, res)
                        });
                        if let Some((surf, bounds, sel_mask, mask_dims, res)) = cut_data {
                            self.internal_clipboard = Some((surf.clone(), Some(bounds)));
                            self.studio_clipboard = Some(StudioClipboard::Pixels {
                                surface: surf,
                                bounds,
                                sel_mask,
                                mask_dims,
                            });
                            self.last_os_clip_seq = io::os_clipboard_seq();
                            match res {
                                Ok(()) => self.set_toast("Cut area to clipboard (Ctrl+V to paste & move)".to_string()),
                                Err(_) => self.set_toast("Cut area to internal clipboard (Ctrl+V to paste)".to_string()),
                            }
                        }
                    }
                }
                AppAction::Copy => {
                    if self.try_context_copy_or_cut(false) {
                        continue;
                    }
                    // Paint.NET exact: copying active floating pixels copies them directly without losing selection!
                    if let Some(fp) = &self.floating_pixels {
                        let surf = fp.pixels.clone();
                        let cur_bounds = IntRect::new(
                            (fp.center[0] - fp.size[0] * 0.5).round() as i32,
                            (fp.center[1] - fp.size[1] * 0.5).round() as i32,
                            surf.width as i32,
                            surf.height as i32,
                        );
                        self.internal_clipboard = Some((surf.clone(), Some(cur_bounds)));
                        self.studio_clipboard = Some(StudioClipboard::Pixels {
                            surface: surf.clone(),
                            bounds: cur_bounds,
                            sel_mask: fp.orig_sel_mask.clone(),
                            mask_dims: fp.orig_mask_dims,
                        });
                        let res = io::copy_surface_to_clipboard(&surf);
                        self.last_os_clip_seq = io::os_clipboard_seq();
                        match res {
                            Ok(()) => self.set_toast("Copied floating area (Ctrl+V to paste a second copy)".to_string()),
                            Err(_) => self.set_toast("Copied floating area (Ctrl+V to paste)".to_string()),
                        }
                    } else {
                        self.commit_interactive_keep_selection();
                        let copy_data = self.active_doc().map(|doc| {
                            let non_raster = doc.active_layer_ref().is_scene3d()
                                || doc.active_layer_ref().is_video()
                                || doc.active_layer_ref().is_group()
                                || doc.active_layer_ref().is_adjustment();
                            // If a 3D/Group/Adjustment layer happens to be active, copy from the merged visible image
                            // so marking an area + Ctrl+C NEVER silently copies blank transparent pixels!
                            let (surf, bounds) = doc.extract_selected_surface(non_raster);
                            let sel_mask = doc.selection.mask.clone();
                            let mask_dims = (doc.selection.width, doc.selection.height);
                            (surf, bounds, sel_mask, mask_dims)
                        });
                        if let Some((surf, bounds, sel_mask, mask_dims)) = copy_data {
                            self.internal_clipboard = Some((surf.clone(), Some(bounds)));
                            self.studio_clipboard = Some(StudioClipboard::Pixels {
                                surface: surf.clone(),
                                bounds,
                                sel_mask,
                                mask_dims,
                            });
                            let res = io::copy_surface_to_clipboard(&surf);
                            self.last_os_clip_seq = io::os_clipboard_seq();
                            match res {
                                Ok(()) => self.set_toast("Copied selection (Ctrl+V to paste & move)".to_string()),
                                Err(_) => self.set_toast("Copied selection (Ctrl+V to paste)".to_string()),
                            }
                        }
                    }
                }
                AppAction::CopyMerged => {
                    self.commit_interactive_keep_selection();
                    if let Some(doc) = self.active_doc() {
                        let (surf, bounds) = doc.extract_selected_surface(true);
                        let sel_mask = doc.selection.mask.clone();
                        let mask_dims = (doc.selection.width, doc.selection.height);
                        self.internal_clipboard = Some((surf.clone(), Some(bounds)));
                        self.studio_clipboard = Some(StudioClipboard::Pixels {
                            surface: surf.clone(),
                            bounds,
                            sel_mask,
                            mask_dims,
                        });
                        let res = io::copy_surface_to_clipboard(&surf);
                        self.last_os_clip_seq = io::os_clipboard_seq();
                        match res {
                            Ok(()) => self.set_toast("Copied merged selection (Ctrl+V to paste & move)".to_string()),
                            Err(_) => self.set_toast("Copied merged selection".to_string()),
                        }
                    }
                }
                act @ (AppAction::Paste | AppAction::PasteNewLayer) => {
                    let into_new_layer = matches!(act, AppAction::PasteNewLayer);

                    // 1. Floating Audacity Audio Studio Pop-Out (when hovered)
                    if !into_new_layer && self.show_audio_popout && self.audio_ui.window_hovered {
                        if self.audio_project.paste_at_playhead() {
                            self.set_toast("Pasted audio at playhead".into());
                        } else {
                            self.set_toast("Audio clipboard is empty".into());
                        }
                        continue;
                    }

                    // 2. Detect whether an external app (Snipping Tool, browser, etc.) updated the Windows clipboard!
                    let os_seq = io::os_clipboard_seq();
                    let external_os_updated = os_seq != 0 && os_seq != self.last_os_clip_seq;

                    if external_os_updated || self.studio_clipboard.is_none() {
                        match io::paste_surface_from_clipboard() {
                            Ok(os_surf) => {
                                self.last_os_clip_seq = os_seq;
                                self.commit_interactive();
                                let oversized = self
                                    .active_doc()
                                    .map(|d| os_surf.width > d.width || os_surf.height > d.height)
                                    .unwrap_or(false);
                                if oversized {
                                    self.paste_expand_dialog = Some((os_surf, into_new_layer));
                                } else {
                                    self.start_paste_surface(os_surf, into_new_layer, false);
                                }
                                continue;
                            }
                            Err(e) => {
                                if self.studio_clipboard.is_none() {
                                    self.set_toast(e);
                                    continue;
                                }
                            }
                        }
                    }

                    // 3. Paste from our lossless unified StudioClipboard!
                    match self.studio_clipboard.clone() {
                        Some(StudioClipboard::Pixels {
                            surface,
                            bounds,
                            sel_mask,
                            mask_dims,
                        }) => {
                            // SUPERCHARGED CANVAS -> TIMELINE BRIDGE!
                            // If hovering the Timeline when pressing Ctrl+V, paste directly as an FBF Cel OR transparent Image clip!
                            if !into_new_layer && self.video_ui.panel_hovered {
                                let (dw, dh) = self.active_doc().map(|d| (d.width, d.height)).unwrap_or((1280, 720));
                                let sel_fbf_cid = self
                                    .video_project
                                    .selected_clip_id
                                    .filter(|cid| self.video_project.clips.iter().any(|c| c.id == *cid && c.is_fbf_group()));
                                let hovering_fbf = self.video_ui.hovered_track_kind == Some(VideoTrackKind::FrameByFrame2D);
                                if let Some(fbf_cid) = sel_fbf_cid.filter(|_| {
                                    hovering_fbf
                                        || self.video_ui.hovered_track_kind != Some(VideoTrackKind::Drawing2D)
                                }) {
                                    // Pad/place pixels onto a transparent canvas of the FBF group's dimensions!
                                    let mut cel_surf = Surface::new(dw, dh);
                                    let ox = if bounds.x >= 0 && bounds.y >= 0 && bounds.x + surface.width as i32 <= dw as i32 && bounds.y + surface.height as i32 <= dh as i32 {
                                        bounds.x
                                    } else {
                                        (dw as i32 - surface.width as i32) / 2
                                    };
                                    let oy = if bounds.x >= 0 && bounds.y >= 0 && bounds.x + surface.width as i32 <= dw as i32 && bounds.y + surface.height as i32 <= dh as i32 {
                                        bounds.y
                                    } else {
                                        (dh as i32 - surface.height as i32) / 2
                                    };
                                    cel_surf.blit_overwrite(&surface, ox, oy);
                                    let insert_at = if self.video_ui.selected_fbf_clip_id == Some(fbf_cid) {
                                        self.video_ui.selected_fbf_cells.iter().copied().max().map(|i| i + 1).unwrap_or(usize::MAX)
                                    } else {
                                        usize::MAX
                                    };
                                    let cell = crate::video::FrameByFrameCell {
                                        id: 0,
                                        name: "Pasted Cel".into(),
                                        surface: Arc::new(cel_surf),
                                        hold_frames: 1,
                                    };
                                    if let Some((new_idx, abs_t)) = self.video_project.fbf_insert_cells(fbf_cid, insert_at, vec![cell]) {
                                        self.video_project.playhead_secs = abs_t;
                                        self.video_ui.selected_fbf_clip_id = Some(fbf_cid);
                                        self.video_ui.selected_fbf_cells = vec![new_idx];
                                        self.focus_fbf_cell(fbf_cid, new_idx);
                                        self.set_toast("Pasted canvas selection as new FBF cel!".into());
                                    }
                                } else if hovering_fbf {
                                    // Hovering an empty FBF track -> create a brand-new FBF Group starting with these pixels!
                                    let mut cel_surf = Surface::new(dw, dh);
                                    let ox = (dw as i32 - surface.width as i32) / 2;
                                    let oy = (dh as i32 - surface.height as i32) / 2;
                                    cel_surf.blit_overwrite(&surface, ox, oy);
                                    let ph = self.video_project.playhead_secs;
                                    let cid = self.video_project.create_fbf_group(None, dw, dh, 12.0, ph);
                                    if let Some(c) = self.video_project.clips.iter_mut().find(|c| c.id == cid) {
                                        if let Some(g) = c.fbf_group_mut() {
                                            if let Some(first) = g.cells.first_mut() {
                                                first.surface = Arc::new(cel_surf);
                                            }
                                        }
                                    }
                                    self.video_ui.selected_fbf_clip_id = Some(cid);
                                    self.video_ui.selected_fbf_cells = vec![0];
                                    self.focus_fbf_cell(cid, 0);
                                    self.set_toast("Pasted canvas selection as new 2D Anim Group!".into());
                                } else {
                                    // Hovering Timeline (2D / Image track or general lanes) -> paste directly as a transparent Image clip!
                                    let mut img_surf = Surface::new(dw, dh);
                                    let ox = if bounds.x >= 0 && bounds.y >= 0 && bounds.x + surface.width as i32 <= dw as i32 && bounds.y + surface.height as i32 <= dh as i32 {
                                        bounds.x
                                    } else {
                                        (dw as i32 - surface.width as i32) / 2
                                    };
                                    let oy = if bounds.x >= 0 && bounds.y >= 0 && bounds.x + surface.width as i32 <= dw as i32 && bounds.y + surface.height as i32 <= dh as i32 {
                                        bounds.y
                                    } else {
                                        (dh as i32 - surface.height as i32) / 2
                                    };
                                    img_surf.blit_overwrite(&surface, ox, oy);
                                    let ids = self.video_project.paste_surfaces_as_image_clips(
                                        vec![("Pasted Image".into(), img_surf)],
                                        2.0,
                                    );
                                    if let Some(&cid) = ids.first() {
                                        self.video_project.selected_clip_id = Some(cid);
                                        self.focus_paintable_2d_target();
                                    }
                                    self.set_toast("Pasted selection onto Timeline as Image clip!".into());
                                }
                                continue;
                            }
                            self.commit_interactive();
                            let oversized = self
                                .active_doc()
                                .map(|d| surface.width > d.width || surface.height > d.height)
                                .unwrap_or(false);
                            if oversized {
                                self.paste_expand_dialog = Some((surface, into_new_layer));
                            } else {
                                self.start_paste_surface_at(
                                    surface,
                                    Some(bounds),
                                    sel_mask,
                                    mask_dims,
                                    into_new_layer,
                                    false,
                                );
                            }
                        }
                        Some(StudioClipboard::FbfCells { cells, fps }) => {
                            let n = cells.len();
                            let hovering_img_track = self.video_ui.panel_hovered
                                && self.video_ui.hovered_track_kind == Some(VideoTrackKind::Drawing2D);
                            let hovering_fbf_track = self.video_ui.panel_hovered
                                && self.video_ui.hovered_track_kind == Some(VideoTrackKind::FrameByFrame2D);
                            let sel_fbf_cid = self
                                .video_project
                                .selected_clip_id
                                .filter(|cid| self.video_project.clips.iter().any(|c| c.id == *cid && c.is_fbf_group()));

                            if !self.video_ui.panel_hovered && !into_new_layer && !hovering_fbf_track && sel_fbf_cid.is_none() {
                                // On Canvas -> paste first cel as Paint.NET floating Move Area!
                                if let Some(first) = cells.first() {
                                    self.commit_interactive();
                                    self.start_paste_surface((*first.surface).clone(), into_new_layer, false);
                                }
                            } else if hovering_img_track || (self.video_ui.panel_hovered && !hovering_fbf_track && sel_fbf_cid.is_none()) {
                                // Paste ALL copied FBF cels as independent sequential Image clips on 2D / Image track!
                                let fd = (1.0 / fps.clamp(1.0, 120.0) as f64).max(0.04);
                                let items: Vec<(String, Surface)> = cells
                                    .iter()
                                    .map(|c| (c.name.clone(), (*c.surface).clone()))
                                    .collect();
                                let ids = self.video_project.paste_surfaces_as_image_clips(items, fd);
                                if let Some(&cid) = ids.first() {
                                    self.video_project.selected_clip_id = Some(cid);
                                }
                                self.set_toast(format!("Pasted {n} FBF frame{} onto Image track!", if n == 1 { "" } else { "s" }));
                            } else if let Some(fbf_cid) = sel_fbf_cid {
                                // Insert ALL copied cels right into the selected FBF Group!
                                let insert_at = if self.video_ui.selected_fbf_clip_id == Some(fbf_cid) {
                                    self.video_ui.selected_fbf_cells.iter().copied().max().map(|i| i + 1).unwrap_or(usize::MAX)
                                } else {
                                    usize::MAX
                                };
                                if let Some((first_idx, abs_t)) = self.video_project.fbf_insert_cells(fbf_cid, insert_at, cells) {
                                    self.video_project.playhead_secs = abs_t;
                                    self.video_ui.selected_fbf_clip_id = Some(fbf_cid);
                                    self.video_ui.selected_fbf_cells = (first_idx..first_idx + n).collect();
                                    self.focus_fbf_cell(fbf_cid, first_idx);
                                    self.set_toast(format!("Inserted {n} cel{} into FBF group!", if n == 1 { "" } else { "s" }));
                                }
                            } else {
                                // Spawn a fresh FBF Group with those copied cels at playhead!
                                let (dw, dh) = cells
                                    .first()
                                    .map(|c| (c.surface.width, c.surface.height))
                                    .unwrap_or((1280, 720));
                                let ph = self.video_project.playhead_secs;
                                let cid = self.video_project.create_fbf_group(None, dw, dh, fps, ph);
                                if let Some(c) = self.video_project.clips.iter_mut().find(|c| c.id == cid) {
                                    if let Some(g) = c.fbf_group_mut() {
                                        g.cells = cells;
                                    }
                                    c.sync_fbf_duration();
                                }
                                self.video_ui.selected_fbf_clip_id = Some(cid);
                                self.video_ui.selected_fbf_cells = vec![0];
                                self.focus_fbf_cell(cid, 0);
                                self.set_toast(format!("Pasted {n} cel{} as new 2D Anim Group!", if n == 1 { "" } else { "s" }));
                            }
                        }
                        Some(StudioClipboard::Object3D(obj)) => {
                            let new_oid = self.scene_3d.paste_object(&obj);
                            let name = self
                                .scene_3d
                                .objects
                                .iter()
                                .find(|o| o.id == new_oid)
                                .map(|o| o.name.clone())
                                .unwrap_or_else(|| "3D Object Copy".into());
                            let ph = self.video_project.playhead_secs;
                            let dur = self
                                .video_project
                                .clip_duration_for_3d_object(obj.id)
                                .max(4.0);
                            let cid = self.video_project.ensure_3d_object_clip(new_oid, name.clone(), ph, dur);
                            self.video_project.selected_clip_id = Some(cid);
                            self.show_3d_overlay = true;
                            self.edit_focus_3d = true;
                            self.active_3d_clip_id = None;
                            self.set_toast(format!("Pasted 3D Object '{name}' — Move/Rotate/Scale Gizmo active"));
                        }
                        Some(StudioClipboard::TimelineClip { clip, object_3d }) => {
                            // Vice-versa Image -> FBF Group paste: if an Image/Drawing clip is pasted while hovering/selecting an FBF Group,
                            // insert it straight into the FBF Group as a new cel!
                            let sel_fbf_cid = self
                                .video_project
                                .selected_clip_id
                                .filter(|cid| self.video_project.clips.iter().any(|c| c.id == *cid && c.is_fbf_group()));
                            let img_surf_opt = match &clip.source {
                                VideoClipSource::Image(s) | VideoClipSource::DrawingOverlay(s) => Some((**s).clone()),
                                _ => None,
                            };
                            if let (Some(fbf_cid), Some(img_surf)) = (
                                sel_fbf_cid.filter(|_| {
                                    self.video_ui.hovered_track_kind == Some(VideoTrackKind::FrameByFrame2D)
                                        || self.video_ui.selected_fbf_clip_id.is_some()
                                }),
                                img_surf_opt,
                            ) {
                                let (dw, dh) = self.active_doc().map(|d| (d.width, d.height)).unwrap_or((1280, 720));
                                let fitted = if img_surf.width != dw || img_surf.height != dh {
                                    let mut c = Surface::new(dw, dh);
                                    c.blit_overwrite(&img_surf, (dw as i32 - img_surf.width as i32) / 2, (dh as i32 - img_surf.height as i32) / 2);
                                    c
                                } else {
                                    img_surf
                                };
                                let insert_at = if self.video_ui.selected_fbf_clip_id == Some(fbf_cid) {
                                    self.video_ui.selected_fbf_cells.iter().copied().max().map(|i| i + 1).unwrap_or(usize::MAX)
                                } else {
                                    usize::MAX
                                };
                                let cell = crate::video::FrameByFrameCell {
                                    id: 0,
                                    name: clip.name.clone(),
                                    surface: Arc::new(fitted),
                                    hold_frames: 1,
                                };
                                if let Some((idx, abs_t)) = self.video_project.fbf_insert_cells(fbf_cid, insert_at, vec![cell]) {
                                    self.video_project.playhead_secs = abs_t;
                                    self.video_ui.selected_fbf_clip_id = Some(fbf_cid);
                                    self.video_ui.selected_fbf_cells = vec![idx];
                                    self.focus_fbf_cell(fbf_cid, idx);
                                    self.set_toast(format!("Inserted '{}' into FBF Animation Group!", clip.name));
                                }
                            } else {
                                let new_oid = object_3d.as_ref().map(|obj| self.scene_3d.paste_object(obj));
                                let new_cid = self.video_project.paste_clip_at_playhead(&clip, new_oid);
                                if let Some(oid) = new_oid {
                                    self.scene_3d.selected_obj_id = Some(oid);
                                    self.active_3d_clip_id = None;
                                } else if !clip.is_audio_only() {
                                    self.active_3d_clip_id = Some(new_cid);
                                }
                                self.set_toast(format!("Pasted clip '{}' at playhead", clip.name));
                            }
                        }
                        Some(StudioClipboard::Keyframe3D(mut kf)) => {
                            let ph = self.video_project.playhead_secs;
                            let clip_start = self
                                .scene_3d
                                .selected_obj_id
                                .map(|oid| self.video_project.clip_start_for_3d_object(oid))
                                .unwrap_or(0.0);
                            kf.time_secs = (ph - clip_start).max(0.0);
                            if let Some(obj) = self.scene_3d.selected_object_mut() {
                                obj.keyframes.retain(|k| (k.time_secs - kf.time_secs).abs() > 0.015);
                                obj.keyframes.push(kf);
                                obj.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                                self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                                self.set_toast("Pasted 3D keyframe at playhead".into());
                            }
                        }
                        Some(StudioClipboard::KeyframeCam(mut kf)) => {
                            kf.time_secs = self.video_project.playhead_secs.max(0.0);
                            self.scene_3d.camera.keyframes.retain(|k| (k.time_secs - kf.time_secs).abs() > 0.015);
                            self.scene_3d.camera.keyframes.push(kf);
                            self.scene_3d.camera.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                            self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                            self.set_toast("Pasted 3D camera keyframe at playhead".into());
                        }
                        Some(StudioClipboard::KeyframeClip(mut kf)) => {
                            let ph = self.video_project.playhead_secs;
                            let mut pasted_ok = false;
                            if let Some(clip) = self.video_project.selected_clip_mut() {
                                kf.time_secs = (ph - clip.start_secs).max(0.0);
                                clip.keyframes.retain(|k| (k.time_secs - kf.time_secs).abs() > 0.015);
                                clip.keyframes.push(kf);
                                clip.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                                pasted_ok = true;
                            }
                            if pasted_ok {
                                self.video_project.revision = self.video_project.revision.wrapping_add(1);
                                self.set_toast("Pasted clip keyframe at playhead".into());
                            }
                        }
                        Some(StudioClipboard::VectorShape(mut vobj)) => {
                            let mut pasted_name = None;
                            if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                                    let nid = vdata.objects.iter().map(|o| o.id).max().unwrap_or(0) + 1;
                                    vobj.id = nid;
                                    if !vobj.name.ends_with(" Copy") {
                                        vobj.name = format!("{} Copy", vobj.name);
                                    }
                                    vobj.translate(16.0, 16.0);
                                    pasted_name = Some(vobj.name.clone());
                                    vdata.objects.push(vobj);
                                    self.selected_vector_obj = Some(vdata.objects.len() - 1);
                                    doc.active_layer_mut().rerender_smart();
                                    doc.mark_dirty_all();
                                    doc.push_history("Paste Vector Shape");
                                }
                            }
                            if let Some(name) = pasted_name {
                                self.active_tool = ToolId::VectorLogo;
                                self.tool_settings.vector_edit_mode = crate::tools::VectorEditMode::Transform;
                                self.edit_focus_3d = false;
                                self.set_toast(format!("Pasted vector shape '{name}' — Transform mode active"));
                            } else {
                                self.set_toast("Select an SVG Vector layer to paste vector shape".into());
                            }
                        }
                        None => {}
                    }
                }
                AppAction::PasteNewImage => {
                    self.commit_interactive();
                    let os_seq = io::os_clipboard_seq();
                    let external_os_updated = os_seq != 0 && os_seq != self.last_os_clip_seq;
                    let pasted = if !external_os_updated {
                        if let Some(StudioClipboard::Pixels { surface, .. }) = &self.studio_clipboard {
                            Ok(surface.clone())
                        } else {
                            io::paste_surface_from_clipboard()
                        }
                    } else {
                        io::paste_surface_from_clipboard()
                    };
                    match pasted {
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
                    // Paint.NET exact: Delete while floating deletes ONLY the floating pixels (not whole layer!)
                    if let Some(fp) = self.floating_pixels.take() {
                        if let Some(doc) = self.active_doc_mut() {
                            if fp.is_new_layer_paste && fp.layer_index < doc.layers.len() && doc.layers.len() > 1 {
                                doc.layers.remove(fp.layer_index);
                                doc.active_layer = doc.active_layer.min(doc.layers.len() - 1);
                            }
                            doc.set_overlay(None);
                            doc.selection.clear();
                            doc.mark_dirty_all();
                            doc.push_history("Erase Selection");
                        }
                    } else {
                        self.commit_interactive_keep_selection();
                        if let Some(doc) = self.active_doc_mut() {
                            doc.erase_selection();
                        }
                    }
                }
                AppAction::FillSelection => {
                    self.commit_interactive_keep_selection();
                    let pri = self.primary_color;
                    if let Some(doc) = self.active_doc_mut() {
                        doc.fill_selection(pri);
                    }
                }
                AppAction::FillSelectionSecondary => {
                    self.commit_interactive_keep_selection();
                    let sec = self.secondary_color;
                    if let Some(doc) = self.active_doc_mut() {
                        doc.fill_selection(sec);
                    }
                }
                AppAction::NudgeActive(ndx, ndy) => {
                    if let Some(fp) = &mut self.floating_pixels {
                        fp.center[0] += ndx;
                        fp.center[1] += ndy;
                        self.refresh_interactive_overlay();
                    } else if let Some(fs) = &mut self.floating_selection {
                        fs.center[0] += ndx;
                        fs.center[1] += ndy;
                        self.refresh_interactive_overlay();
                    } else if let Some(sh) = &mut self.interactive_shape {
                        sh.rect[0] += ndx;
                        sh.rect[1] += ndy;
                        sh.rect[2] += ndx;
                        sh.rect[3] += ndy;
                        self.refresh_interactive_overlay();
                    } else if self.active_tool == ToolId::MoveSelection {
                        if let Some(doc) = self.active_doc() {
                            if let Some(mut fs) = FloatingSelection::from_selection(&doc.selection) {
                                fs.center[0] += ndx;
                                fs.center[1] += ndy;
                                self.floating_selection = Some(fs);
                                self.refresh_interactive_overlay();
                            }
                        }
                    } else if self.active_tool == ToolId::MoveSelectedPixels {
                        // Auto-lift selection on first arrow key press (exact Paint.NET behavior!)
                        if let Some(doc) = self.active_doc_mut() {
                            let non_raster = doc.active_layer_ref().is_scene3d()
                                || doc.active_layer_ref().is_video()
                                || doc.active_layer_ref().is_group()
                                || doc.active_layer_ref().is_adjustment();
                            if !non_raster {
                                let layer_idx = doc.active_layer;
                                let backup = doc.active_layer_ref().surface.clone();
                                let (pixels, bounds) = doc.extract_selected_surface(false);
                                let orig_mask = doc.selection.mask.clone();
                                let (mw, mh) = (doc.selection.width, doc.selection.height);
                                if let Some(mask) = &orig_mask {
                                    let surf = &mut doc.active_layer_mut().surface;
                                    for (i, &m) in mask.iter().enumerate() {
                                        if m == 255 {
                                            let p = i * 4;
                                            surf.data[p..p + 4].copy_from_slice(&[0, 0, 0, 0]);
                                        } else if m > 0 {
                                            let p = i * 4;
                                            let rem = ((surf.data[p + 3] as u32 * (255 - m as u32) + 127) / 255) as u8;
                                            surf.data[p + 3] = rem;
                                            if rem == 0 {
                                                surf.data[p..p + 3].copy_from_slice(&[0, 0, 0]);
                                            }
                                        }
                                    }
                                } else {
                                    doc.active_layer_mut().surface.clear();
                                }
                                doc.active_layer_mut().mark_modified();
                                let cx = bounds.x as f32 + bounds.w as f32 * 0.5 + ndx;
                                let cy = bounds.y as f32 + bounds.h as f32 * 0.5 + ndy;
                                self.floating_pixels = Some(FloatingPixels {
                                    pixels,
                                    orig_bounds: bounds,
                                    center: [cx, cy],
                                    size: [bounds.w.max(1) as f32, bounds.h.max(1) as f32],
                                    angle: 0.0,
                                    pivot_offset: [0.0, 0.0],
                                    flip_h: false,
                                    flip_v: false,
                                    sampling: self.tool_settings.transform_sampling,
                                    orig_sel_mask: orig_mask,
                                    orig_mask_dims: (mw, mh),
                                    layer_backup: backup,
                                    layer_index: layer_idx,
                                    is_paste: false,
                                    is_new_layer_paste: false,
                                });
                                self.refresh_interactive_overlay();
                            }
                        }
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
                    // Keep transformed selection alive when committing floating pixels so Ctrl+Shift+X crops straight to it!
                    self.commit_interactive_keep_selection();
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
                    let mut picked_3d = false;
                    let mut picked_draw_cid: Option<u64> = None;
                    let mut picked_2d = false;
                    if let Some(doc) = self.active_doc_mut() {
                        if idx < doc.layers.len() {
                            doc.active_layer = idx;
                            let l = &doc.layers[idx];
                            if l.is_scene3d() {
                                picked_3d = true;
                            } else if !l.is_video() {
                                picked_2d = true;
                                if let Some(rest) = l.name.strip_prefix("Draw #") {
                                    picked_draw_cid = rest.parse::<u64>().ok();
                                }
                            }
                        }
                    }
                    if picked_3d && self.show_3d_overlay {
                        self.edit_focus_3d = true;
                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                    } else if picked_2d {
                        self.edit_focus_3d = false;
                        self.active_drawing_clip_id = picked_draw_cid;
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
                            self.tool_settings.font_strikethrough = td.strikethrough;
                            self.tool_settings.text_align = td.align;
                            self.tool_settings.antialiasing = td.antialiasing;
                            self.primary_color = td.color;
                            self.active_tool = ToolId::Text;
                            if let Some(doc) = self.active_doc_mut() {
                                doc.active_layer = idx;
                            }
                            let cbyte = td.text.len();
                            self.interactive_text = Some(InteractiveText {
                                pos: td.pos,
                                text: td.text,
                                cursor_byte: cbyte,
                                color: td.color,
                                strikethrough: td.strikethrough,
                                antialiasing: td.antialiasing,
                                alpha_blending: true,
                                swapped: false,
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
                                angle: sd.angle,
                                pivot_offset: [0.0, 0.0],
                                kind: sd.kind,
                                draw_mode: sd.draw_mode,
                                stroke_color: sd.stroke_color,
                                fill_color: sd.fill_color,
                                stroke_width: sd.stroke_width,
                                corner_radius: sd.corner_radius,
                                dash_style: self.tool_settings.dash_style,
                                antialiasing: sd.antialiasing,
                                alpha_blending: true,
                                swapped: false,
                                editing_layer_idx: Some(idx),
                            });
                            self.refresh_interactive_overlay();
                            self.set_toast("Editing Shape Layer — drag 8 handles or RMB rotate, Enter to apply".to_string());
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
                    self.edit_focus_3d = false;
                    self.focus_paintable_2d_target();
                    let non_warpable = self
                        .active_doc()
                        .map(|d| {
                            let l = d.active_layer_ref();
                            l.is_scene3d()
                                || l.is_video()
                                || l.is_group()
                                || matches!(l.kind, LayerKind::Adjustment(_))
                        })
                        .unwrap_or(true);
                    if non_warpable {
                        self.set_toast("Select a 2D raster layer to use Perspective Warp (use 3D Gizmos for 3D/Video planes)".into());
                    } else if let Some(doc) = self.active_doc_mut() {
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
                    self.edit_focus_3d = false;
                    self.focus_paintable_2d_target();
                    let non_warpable = self
                        .active_doc()
                        .map(|d| {
                            let l = d.active_layer_ref();
                            l.is_scene3d()
                                || l.is_video()
                                || l.is_group()
                                || matches!(l.kind, LayerKind::Adjustment(_))
                        })
                        .unwrap_or(true);
                    if non_warpable {
                        self.set_toast("Select a 2D raster layer to use Mesh Warp (use 3D Gizmos for 3D/Video planes)".into());
                    } else if let Some(doc) = self.active_doc_mut() {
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
                AppAction::ExportUnifiedVideo => {
                    self.commit_interactive();
                    self.export_unified_video();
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
                    // Clicking ANY 2D editing/selection/move/warp/retouch tool switches cleanly to 2D editing
                    // on a real paintable 2D target (NEVER leaving `active_layer` stuck on `LayerKind::Scene3D`!).
                    self.edit_focus_3d = false;
                    let is_nav_only = matches!(tool, ToolId::Pan | ToolId::Zoom);
                    if !is_nav_only {
                        self.focus_paintable_2d_target();
                    }
                    if tool != self.active_tool {
                        self.commit_interactive_keep_selection();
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
                    self.edit_focus_3d = false;
                    self.focus_paintable_2d_target();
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
                self.saved_video_revision = self.video_project.revision;
                self.saved_3d_revision = self.scene_3d.revision;
                self.config.push_recent(path);
                self.set_toast("Saved successfully!".to_string());
            }
            Some(Err(e)) => self.set_toast(format!("Save failed: {e}")),
            None => {}
        }
    }

    /// Toggle 2D Drawing & Photo Tools overlay independently (never closes Video, 3D, or Audio!).
    pub fn toggle_2d_workspace(&mut self) {
        self.show_2d_workspace = !self.show_2d_workspace;
        if self.show_2d_workspace {
            self.set_toast("2D Drawing & Photo Tools ON".into());
        } else {
            self.set_toast("2D Drawing Tools hidden (Canvas & Layers stay live)".into());
        }
    }

    /// Toggle CapCut-style Video Timeline & Docked Clip Inspector on top of the live canvas!
    pub fn toggle_video_overlay(&mut self) {
        self.show_video_overlay = !self.show_video_overlay;
        if !self.show_video_overlay {
            self.video_project.playing = false;
            self.audio_engine.stop();
        } else {
            self.docked_inspector_focus_3d = false;
            self.set_toast(
                "Video Overlay ON — drop MP4/MKV/AVI/Audio directly or drag video onto a 3D Cube!".into(),
            );
        }
        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
    }

    /// Toggle Blender-Lite 3D Studio docked panel & ensure a live `LayerKind::Scene3D` layer + timeline clips exist!
    /// Disabling 3D immediately resets the viewport work camera back to the actual keyframed camera (or front camera)!
    pub fn toggle_3d_overlay(&mut self) {
        self.show_3d_overlay = !self.show_3d_overlay;
        if self.show_3d_overlay {
            self.ensure_3d_layer_exists();
            self.sync_linked_3d_textures();
            self.docked_inspector_focus_3d = true;
            self.edit_focus_3d = true;
            self.active_3d_clip_id = None;
            // Ensure existing 3D objects get a duration stretch on the Unified Timeline!
            let objs: Vec<(u64, String)> = self
                .scene_3d
                .objects
                .iter()
                .map(|o| (o.id, o.name.clone()))
                .collect();
            for (oid, oname) in objs {
                self.video_project.ensure_3d_object_clip(oid, oname, 0.0, 6.0);
            }
            // Ensure the 2D canvas image itself lives as a SINGLE 3D-movable clip on a `2D / Image` track
            // (instead of a separate immovable base plane that duplicates your drawing!).
            if let Some(doc) = self.active_doc() {
                let did = doc.id;
                let has_anim_clip = self.video_project.clips.iter().any(|c| {
                    matches!(c.source, VideoClipSource::AnimFrame { doc_id, .. } if doc_id == did)
                });
                if !has_anim_clip {
                    if doc.animation.frames.len() > 1 {
                        let nf = doc.animation.frames.len();
                        let fps = doc.animation.fps;
                        self.video_project.ensure_anim_frame_clips(did, nf, fps);
                    } else {
                        let ins = self.video_project.tracks.len();
                        let tr = self.video_project.insert_track_at(ins, VideoTrackKind::Drawing2D, None);
                        let clip = VideoClip::new(
                            0,
                            "2D Canvas",
                            tr,
                            0.0,
                            6.0,
                            VideoClipSource::AnimFrame { doc_id: did, frame_idx: 0 },
                        );
                        self.video_project.add_clip(clip);
                    }
                }
            }
            self.set_toast(
                "3D Space ON — Scroll zooms camera · RMB Orbit 360° · R resets to Camera · Ctrl+R Standard Front!".into(),
            );
        } else {
            self.edit_focus_3d = false;
            self.active_3d_clip_id = None;
            let ph = self.video_project.playhead_secs;
            self.scene_3d.reset_view_to_actual_camera(ph);
        }
        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
    }

    /// Ensure all 2D Animation frames of the active document live as real movable/stretchable clips on a `2D / Image` track!
    pub fn sync_anim_frames_to_2d_track(&mut self) {
        if let Some(doc) = self.active_doc() {
            let doc_id = doc.id;
            let num_f = doc.animation.frames.len();
            let fps = doc.animation.fps;
            if num_f > 1 || self.show_timeline_panel {
                self.video_project.ensure_anim_frame_clips(doc_id, num_f, fps);
            }
        }
    }

    /// Step the Master Unified Timeline 1 frame forward (+1) or backward (-1), syncing 2D Anim + Video + 3D!
    pub fn step_unified_frame(&mut self, dir: i32) {
        self.commit_interactive();
        let fps = if self.show_timeline_panel && !self.show_video_overlay {
            self.active_doc()
                .map(|d| d.animation.fps.max(1.0) as f64)
                .unwrap_or(self.video_project.fps.max(1.0) as f64)
        } else {
            self.video_project.fps.max(1.0) as f64
        };
        let step = 1.0 / fps;
        self.video_project.playing = false;
        self.audio_engine.stop();
        self.video_project.playhead_secs = (self.video_project.playhead_secs + dir as f64 * step).max(0.0);
        self.video_project.revision = self.video_project.revision.wrapping_add(1);
        self.scene_3d.camera_view_overridden = false;
        let ph = self.video_project.playhead_secs;
        self.sync_active_anim_frame_from_playhead(ph);
    }

    /// Sync active 2D animation frame from either an `AnimFrame` clip under the playhead OR FPS modulo!
    pub fn sync_active_anim_frame_from_playhead(&mut self, ph: f64) {
        let Some(doc_id) = self.active_doc().map(|d| d.id) else {
            return;
        };
        let clip_fi = self.video_project.clips.iter().find_map(|c| {
            if let Some((did, fi)) = c.is_anim_frame() {
                // Half-open interval [start - eps, end - eps) so stepping 1 frame forward from 0.0 -> 0.0833s
                // cleanly enters Frame 1 instead of staying stuck on Frame 0's end boundary!
                if did == doc_id && ph >= c.start_secs - 1e-5 && ph < c.end_secs() - 1e-5 {
                    return Some(fi);
                }
            }
            None
        });
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            let n = doc.animation.frames.len();
            if n > 1 {
                let target = clip_fi.unwrap_or_else(|| {
                    let raw = (ph * doc.animation.fps.max(1.0) as f64).floor() as usize;
                    match doc.animation.playback_mode {
                        crate::engine::PlaybackMode::Loop => raw % n,
                        crate::engine::PlaybackMode::Once => raw.min(n - 1),
                        crate::engine::PlaybackMode::PingPong => {
                            let span = (n * 2 - 2).max(1);
                            let p = raw % span;
                            if p < n { p } else { span - p }
                        }
                    }
                });
                if target < n && target != doc.animation.current_frame {
                    doc.switch_frame(target);
                }
            }
        }
    }

    /// Flush any painted strokes from the active backing `Draw #<cid>` layer into `FrameByFrameGroup.cells[cell_idx]`!
    pub fn flush_active_fbf_cell(&mut self) {
        let Some((cid, ci)) = self.active_fbf_cell else {
            return;
        };
        let layer_info = self.active_doc().and_then(|d| {
            d.layers
                .iter()
                .find(|l| l.name == format!("Draw #{cid}"))
                .map(|l| (l.revision, l.surface.clone()))
        });
        if let Some((rev, surf)) = layer_info {
            if self.last_synced_draw_rev != (Some(cid), rev) {
                if let Some(c) = self.video_project.clips.iter_mut().find(|c| c.id == cid) {
                    if let Some(g) = c.fbf_group_mut() {
                        if let Some(cell) = g.cells.get_mut(ci) {
                            cell.surface = Arc::new(surf);
                        }
                    }
                }
                self.last_synced_draw_rev = (Some(cid), rev);
                self.video_project.revision = self.video_project.revision.wrapping_add(1);
            }
        }
    }

    /// Focus a specific cel inside a 2D Frame-by-Frame Animation Group for instant transparent drawing!
    pub fn focus_fbf_cell(&mut self, clip_id: u64, cell_idx: usize) {
        self.flush_active_fbf_cell();
        let cel_data = self.video_project.clips.iter().find(|c| c.id == clip_id).and_then(|c| {
            let g = c.fbf_group()?;
            if g.cells.is_empty() {
                return None;
            }
            let clamped = cell_idx.min(g.cells.len() - 1);
            let surf = (*g.cells[clamped].surface).clone();
            let range = g.cell_time_range(clamped).unwrap_or((0.0, g.frame_dur_secs()));
            Some((clamped, surf, c.start_secs + range.0, c.start_secs + range.1))
        });
        let Some((clamped, surf, abs_start, abs_end)) = cel_data else {
            return;
        };
        // Move playhead cleanly inside this cel if it's currently outside it
        let ph = self.video_project.playhead_secs;
        if ph < abs_start - 1e-4 || ph >= abs_end - 1e-4 {
            self.video_project.playhead_secs = abs_start + 1e-4;
        }
        self.video_project.selected_clip_id = Some(clip_id);
        self.active_drawing_clip_id = Some(clip_id);
        self.active_fbf_cell = Some((clip_id, clamped));
        self.edit_focus_3d = false;
        self.video_ui.selected_fbf_clip_id = Some(clip_id);
        if !self.video_ui.selected_fbf_cells.contains(&clamped) {
            self.video_ui.selected_fbf_cells = vec![clamped];
        }

        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            let fitted = if surf.width != doc.width || surf.height != doc.height {
                surf.resize(doc.width, doc.height, crate::engine::ResampleMethod::Bilinear)
            } else {
                surf
            };
            let lname = format!("Draw #{clip_id}");
            let new_rev = if let Some(idx) = doc.layers.iter().position(|l| l.name == lname) {
                doc.layers[idx].surface = fitted;
                doc.layers[idx].mark_modified();
                doc.active_layer = idx;
                doc.layers[idx].revision
            } else {
                let mut layer = Layer::from_surface(lname, fitted);
                layer.visible = true;
                layer.mark_modified();
                let r = layer.revision;
                doc.layers.push(layer);
                doc.active_layer = doc.layers.len() - 1;
                r
            };
            self.last_synced_draw_rev = (Some(clip_id), new_rev);
            doc.mark_dirty_all();
        }
        self.video_project.revision = self.video_project.revision.wrapping_add(1);
    }

    /// Cleanly delete a legacy document `AnimFrame` (removes BOTH the document frame AND its timeline clip,
    /// shifting subsequent indices down so `ensure_anim_frame_clips` NEVER re-spawns it at the end!).
    pub fn delete_legacy_anim_frame(&mut self, did: u64, idx: usize) {
        self.commit_interactive();
        let deleted = self.active_doc_mut().and_then(|doc| {
            if doc.id == did {
                doc.delete_frame(idx).then_some(doc.animation.current_frame)
            } else {
                None
            }
        });
        if let Some(new_cur) = deleted {
            self.video_project.clips.retain(|c| {
                !matches!(c.source, VideoClipSource::AnimFrame { doc_id, frame_idx } if doc_id == did && frame_idx == idx)
            });
            for c in &mut self.video_project.clips {
                if let VideoClipSource::AnimFrame { doc_id, frame_idx } = &mut c.source {
                    if *doc_id == did && *frame_idx > idx {
                        *frame_idx -= 1;
                        c.name = format!("Frame {}", *frame_idx + 1);
                    }
                }
            }
            self.active_drawing_clip_id = None;
            self.active_fbf_cell = None;
            if let Some(c) = self.video_project.clips.iter().find(|c| c.is_anim_frame() == Some((did, new_cur))) {
                self.video_project.selected_clip_id = Some(c.id);
                self.video_project.playhead_secs = c.start_secs;
            }
            self.video_project.revision = self.video_project.revision.wrapping_add(1);
            self.sync_anim_frames_to_2d_track();
            self.set_toast(format!("Deleted Frame #{}", idx + 1));
        } else {
            self.set_toast("Cannot delete the last remaining canvas frame (delete or create an FBF Animation instead)".into());
        }
    }

    /// Add a new 2D Animation Frame (`Alt+N` / Command Palette):
    /// - If a **2D Frame-by-Frame Animation Group** is selected (or under playhead), inserts a fresh transparent cel right inside it!
    /// - Otherwise adds a clean blank frame on the active document and guarantees immediate drawability!
    pub fn add_new_2d_anim_frame(&mut self) {
        self.commit_interactive();
        let (doc_w, doc_h) = self.active_doc().map(|d| (d.width, d.height)).unwrap_or((1280, 720));
        let ph = self.video_project.playhead_secs;
        let active_fbf_cid = self
            .video_project
            .selected_clip_id
            .filter(|cid| self.video_project.clips.iter().any(|c| c.id == *cid && c.is_fbf_group()))
            .or_else(|| {
                self.video_project
                    .clips
                    .iter()
                    .find(|c| c.is_fbf_group() && ph >= c.start_secs - 1e-4 && ph <= c.end_secs() + 1e-4)
                    .map(|c| c.id)
            });

        if let Some(fbf_cid) = active_fbf_cid {
            self.flush_active_fbf_cell();
            let after_idx = if self.video_ui.selected_fbf_clip_id == Some(fbf_cid) {
                self.video_ui.selected_fbf_cells.iter().copied().max().unwrap_or(0)
            } else {
                self.video_project
                    .clips
                    .iter()
                    .find(|c| c.id == fbf_cid)
                    .and_then(|c| c.fbf_group().and_then(|g| g.cell_index_at((ph - c.start_secs).max(0.0))))
                    .unwrap_or(0)
            };
            if let Some((new_idx, abs_t)) = self.video_project.fbf_add_blank_cell(fbf_cid, after_idx, doc_w, doc_h) {
                self.show_timeline_panel = true;
                self.video_project.playhead_secs = abs_t + 1e-4;
                self.video_ui.selected_fbf_clip_id = Some(fbf_cid);
                self.video_ui.selected_fbf_cells = vec![new_idx];
                self.focus_fbf_cell(fbf_cid, new_idx);
                self.set_toast(format!("Added transparent FBF Cel #{} (ready to draw!)", new_idx + 1));
            }
            return;
        }

        let mut new_cur = None;
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            if doc.animation.base_layers.is_some() {
                doc.add_frame_from_base();
            } else {
                doc.add_empty_transparent_frame();
            }
            new_cur = Some((doc.id, doc.animation.current_frame, doc.animation.frames.len(), doc.animation.fps));
        }
        if let Some((did, cur, total, fps)) = new_cur {
            self.show_timeline_panel = true;
            // Clear stale clip locks so drawing NEVER locks up after adding frames!
            self.active_drawing_clip_id = None;
            self.active_fbf_cell = None;
            self.edit_focus_3d = false;
            self.video_project.ensure_anim_frame_clips(did, total, fps);
            if let Some(c) = self.video_project.clips.iter().find(|c| c.is_anim_frame() == Some((did, cur))) {
                self.video_project.playhead_secs = c.start_secs + 1e-4;
                self.video_project.selected_clip_id = Some(c.id);
            }
            self.video_project.revision = self.video_project.revision.wrapping_add(1);
            self.set_toast(format!("Added transparent Frame #{} (Alt+N — ready to draw!)", cur + 1));
        }
    }

    /// Duplicate current/last 2D Animation Frame (`Alt+D` / Command Palette):
    /// Works seamlessly for BOTH **2D FBF Animation Groups** and legacy document frames!
    pub fn duplicate_2d_anim_frame(&mut self) {
        self.commit_interactive();
        let ph = self.video_project.playhead_secs;
        let active_fbf_cid = self
            .video_project
            .selected_clip_id
            .filter(|cid| self.video_project.clips.iter().any(|c| c.id == *cid && c.is_fbf_group()))
            .or_else(|| {
                self.video_project
                    .clips
                    .iter()
                    .find(|c| c.is_fbf_group() && ph >= c.start_secs - 1e-4 && ph <= c.end_secs() + 1e-4)
                    .map(|c| c.id)
            });

        if let Some(fbf_cid) = active_fbf_cid {
            self.flush_active_fbf_cell();
            let cur_idx = if self.video_ui.selected_fbf_clip_id == Some(fbf_cid) {
                self.video_ui.selected_fbf_cells.first().copied().unwrap_or(0)
            } else {
                self.video_project
                    .clips
                    .iter()
                    .find(|c| c.id == fbf_cid)
                    .and_then(|c| c.fbf_group().and_then(|g| g.cell_index_at((ph - c.start_secs).max(0.0))))
                    .unwrap_or(0)
            };
            if let Some((new_idx, abs_t)) = self.video_project.fbf_duplicate_cell(fbf_cid, cur_idx) {
                self.show_timeline_panel = true;
                self.video_project.playhead_secs = abs_t + 1e-4;
                self.video_ui.selected_fbf_clip_id = Some(fbf_cid);
                self.video_ui.selected_fbf_cells = vec![new_idx];
                self.focus_fbf_cell(fbf_cid, new_idx);
                self.set_toast(format!("Duplicated FBF Cel -> #{} (Alt+D)", new_idx + 1));
            }
            return;
        }

        let mut new_cur = None;
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            doc.duplicate_frame();
            new_cur = Some((doc.id, doc.animation.current_frame, doc.animation.frames.len(), doc.animation.fps));
        }
        if let Some((did, cur, total, fps)) = new_cur {
            self.show_timeline_panel = true;
            self.active_drawing_clip_id = None;
            self.active_fbf_cell = None;
            self.edit_focus_3d = false;
            self.video_project.ensure_anim_frame_clips(did, total, fps);
            if let Some(c) = self.video_project.clips.iter().find(|c| c.is_anim_frame() == Some((did, cur))) {
                self.video_project.playhead_secs = c.start_secs + 1e-4;
                self.video_project.selected_clip_id = Some(c.id);
            }
            self.video_project.revision = self.video_project.revision.wrapping_add(1);
            self.set_toast(format!("Duplicated Frame -> #{} (Alt+D)", cur + 1));
        }
    }

    /// Create (or focus) a **transparent no-background 2D Drawing Overlay** at the current playhead!
    /// Defaults to **1 frame duration** (`1.0 / fps`), and you can pull its edges wider in the Unified Timeline
    /// to hold the drawing across as many frames as you want (just like CapCut)!
    pub fn create_drawing_overlay_at_playhead(&mut self) {
        self.edit_focus_3d = false;
        let ph = self.video_project.playhead_secs;
        let frame_dur = (1.0 / self.video_project.fps.max(1.0) as f64).max(0.04);
        let (doc_w, doc_h) = self
            .active_doc()
            .map(|d| (d.width, d.height))
            .unwrap_or((1280, 720));

        // If we already have a DrawingOverlay clip covering the current playhead, just focus its layer!
        if let Some(existing) = self
            .video_project
            .clips
            .iter()
            .find(|c| c.is_drawing_overlay() && ph >= c.start_secs - 1e-4 && ph <= c.end_secs() + 1e-4)
        {
            let cid = existing.id;
            self.active_drawing_clip_id = Some(cid);
            self.video_project.selected_clip_id = Some(cid);
            if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                if let Some(idx) = doc.layers.iter().position(|l| l.name == format!("Draw #{cid}")) {
                    doc.active_layer = idx;
                    return;
                }
            }
        }

        let surf = Arc::new(Surface::new(doc_w, doc_h));
        let tr = self
            .video_project
            .find_non_overlapping_track(VideoTrackKind::Drawing2D, ph, ph + frame_dur, 0);
        let clip = VideoClip::new(
            0,
            format!("Draw @{:.2}s", ph),
            tr,
            ph,
            frame_dur,
            VideoClipSource::DrawingOverlay(surf),
        );
        let cid = self.video_project.add_clip(clip);
        self.active_drawing_clip_id = Some(cid);

        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            let layer = Layer::new(format!("Draw #{cid}"), doc_w, doc_h);
            doc.layers.push(layer);
            doc.active_layer = doc.layers.len() - 1;
            doc.mark_dirty_all();
        }
        self.set_toast("Created 1-frame transparent Drawing Overlay — paint freely, or pull its bar wider in the Timeline!".into());
    }

    /// Ensure the active 2D document has a live `LayerKind::Scene3D` layer (reorderable anywhere in the stack!).
    pub fn ensure_3d_layer_exists(&mut self) {
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            if let Some(idx) = doc.layers.iter().position(|l| l.is_scene3d()) {
                doc.active_layer = idx;
                return;
            }
            let layer = Layer::new_scene3d_layer("3D Scene", doc.width, doc.height);
            doc.layers.push(layer);
            doc.active_layer = doc.layers.len() - 1;
            doc.mark_dirty_all();
        }
    }

    /// Insert a live `LayerKind::Video` layer into the active document so video plays between or over 2D layers!
    pub fn attach_video_clip_as_layer(&mut self, clip_id: u64, name: String) {
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            if doc
                .layers
                .iter()
                .any(|l| matches!(l.kind, LayerKind::Video { clip_id: cid } if cid == clip_id))
            {
                return;
            }
            let layer = Layer::new_video_layer(format!("Video: {name}"), doc.width, doc.height, clip_id);
            let ins = (doc.active_layer + 1).min(doc.layers.len());
            doc.layers.insert(ins, layer);
            doc.active_layer = ins;
            doc.mark_dirty_all();
        }
        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
    }

    /// Remove any `LayerKind::Video` referencing a deleted clip from the active document.
    pub fn remove_video_clip_layer(&mut self, clip_id: u64) {
        if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
            if doc.layers.len() > 1 {
                if let Some(idx) = doc.layers.iter().position(|l| {
                    matches!(l.kind, LayerKind::Video { clip_id: cid } if cid == clip_id)
                        || l.name == format!("Draw #{clip_id}")
                }) {
                    doc.layers.remove(idx);
                    if doc.active_layer >= doc.layers.len() {
                        doc.active_layer = doc.layers.len().saturating_sub(1);
                    }
                    doc.mark_dirty_all();
                }
            }
        }
        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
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
                    obj.material.texture_source = crate::studio3d::TextureSource3D::StaticOrPainted;
                    updated += 1;
                }
            }
        }
        if updated > 0 {
            self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
        }
        updated
    }

    /// Zero-friction smart router: picks the exact paintable 2D layer for whatever timeline item is currently selected!
    /// - `DrawingOverlay` -> edits that `Draw #<cid>` clip directly
    /// - Imported `Image` clip -> edits that image directly (via synced backing `Draw #<cid>` layer!)
    /// - `Video` clip -> creates/focuses a 1-frame transparent `DrawingOverlay` on top of the video
    /// - `2D Canvas` / `AnimFrame` / `3D Object` / none -> selects your real paintable 2D layer (`Background` / raster layer) with ZERO surprise junk layers!
    pub fn focus_paintable_2d_target(&mut self) {
        let sel_cid = self.active_3d_clip_id.or(self.video_project.selected_clip_id);
        let ph = self.video_project.playhead_secs;
        let clip_info = sel_cid.and_then(|cid| {
            self.video_project.clips.iter().find(|c| c.id == cid).map(|c| {
                let kind = match &c.source {
                    VideoClipSource::DrawingOverlay(_) => 1u8,
                    VideoClipSource::Image(_) => 2u8,
                    VideoClipSource::StreamingVideo(_) | VideoClipSource::FrameSequence { .. } => 3u8,
                    VideoClipSource::AnimFrame { .. } => 4u8,
                    VideoClipSource::FrameByFrameGroup(g) => {
                        let _ = g;
                        5u8
                    }
                    _ => 0u8,
                };
                (cid, kind, c.start_secs)
            })
        });

        match clip_info {
            Some((cid, 5, cs)) => {
                // 2D Frame-by-Frame Animation Group -> focus the active cel at playhead (or selected cel)!
                let target_ci = if self.video_ui.selected_fbf_clip_id == Some(cid) && !self.video_ui.selected_fbf_cells.is_empty() {
                    self.video_ui.selected_fbf_cells[0]
                } else {
                    self.video_project
                        .clips
                        .iter()
                        .find(|c| c.id == cid)
                        .and_then(|c| c.fbf_group().and_then(|g| g.cell_index_at((ph - cs).max(0.0))))
                        .unwrap_or(0)
                };
                self.focus_fbf_cell(cid, target_ci);
                return;
            }
            Some((cid, 1, _)) => {
                // DrawingOverlay clip -> focus its `Draw #<cid>` layer
                self.active_drawing_clip_id = Some(cid);
                self.active_fbf_cell = None;
                if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                    if let Some(idx) = doc.layers.iter().position(|l| l.name == format!("Draw #{cid}")) {
                        doc.active_layer = idx;
                        return;
                    }
                    // If `Draw #<cid>` layer wasn't created yet (e.g. after switching doc frames), recreate it cleanly!
                    if let Some(surf) = self.video_project.clips.iter().find(|c| c.id == cid).and_then(|c| {
                        if let VideoClipSource::DrawingOverlay(s) = &c.source { Some((**s).clone()) } else { None }
                    }) {
                        let mut layer = Layer::from_surface(format!("Draw #{cid}"), surf);
                        layer.visible = true;
                        doc.layers.push(layer);
                        doc.active_layer = doc.layers.len() - 1;
                        return;
                    }
                }
            }
            Some((cid, 2, _)) => {
                // Imported Image clip -> ensure a synced backing `Draw #<cid>` layer containing the image's exact pixels!
                let img_surf = self.video_project.clips.iter().find(|c| c.id == cid).and_then(|c| {
                    if let VideoClipSource::Image(s) = &c.source {
                        Some((**s).clone())
                    } else {
                        None
                    }
                });
                self.active_drawing_clip_id = Some(cid);
                self.active_fbf_cell = None;
                if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                    if let Some(idx) = doc.layers.iter().position(|l| l.name == format!("Draw #{cid}")) {
                        doc.active_layer = idx;
                        return;
                    }
                    if let Some(surf) = img_surf {
                        let resized = if surf.width != doc.width || surf.height != doc.height {
                            surf.resize(doc.width, doc.height, crate::engine::ResampleMethod::Bilinear)
                        } else {
                            surf
                        };
                        let mut layer = Layer::from_surface(format!("Draw #{cid}"), resized);
                        layer.visible = false; // Rendered inside 3D Scene / Video clip (never double-composited!)
                        doc.layers.push(layer);
                        doc.active_layer = doc.layers.len() - 1;
                        return;
                    }
                }
            }
            Some((_, 3, _)) => {
                // Immutable Video clip -> create/focus a 1-frame transparent Drawing Overlay on top!
                self.active_fbf_cell = None;
                self.create_drawing_overlay_at_playhead();
                return;
            }
            _ => {
                // `2D Canvas` (`AnimFrame`), `3D Object`, or nothing selected -> switch straight to your real 2D raster layer!
                self.active_drawing_clip_id = None;
                self.active_fbf_cell = None;
                if let Some(doc) = self.documents.get_mut(self.active_doc_idx) {
                    if let Some(idx) = doc.layers.iter().rposition(|l| {
                        !l.is_scene3d() && !l.is_video() && !l.name.starts_with("Draw #")
                    }) {
                        doc.active_layer = idx;
                    }
                }
            }
        }
    }

    /// Plain-English label for what the user is currently transforming or painting on (shown in the top Canvas Mode Pill!).
    pub fn active_paint_target_name(&self) -> String {
        if let Some(cid) = self.active_drawing_clip_id {
            if let Some(c) = self.video_project.clips.iter().find(|c| c.id == cid) {
                return c.name.clone();
            }
        }
        if let Some(doc) = self.active_doc() {
            let l = doc.active_layer_ref();
            if !l.is_scene3d() && !l.is_video() {
                return l.name.clone();
            }
        }
        "2D Canvas".into()
    }

    /// Returns the 3D world transform `(pos_3d, rot_3d_deg, scale_3d, flat_locked)` of the currently targeted 2D/Image/Drawing plane
    /// so 2D tools can ray-map strokes pixel-accurately onto moved/tilted/zoomed 3D planes!
    pub fn active_paint_plane_3d_transform(
        &self,
    ) -> Option<(crate::studio3d::Vec3, crate::studio3d::Vec3, crate::studio3d::Vec3, bool)> {
        if self.flat_edit_2d {
            return None;
        }
        let doc = self.active_doc()?;
        let has_vis_3d = doc.layers.iter().any(|l| l.is_scene3d() && l.visible);
        if !has_vis_3d || !self.scene_3d.show_2d_screen_in_3d {
            return None;
        }
        let ph = self.video_project.playhead_secs;
        let clip = if let Some(cid) = self.active_drawing_clip_id {
            self.video_project.clips.iter().find(|c| c.id == cid)
        } else {
            // Find the active `AnimFrame` (`2D Canvas`) clip for this document
            self.video_project.clips.iter().find(|c| {
                matches!(c.source, VideoClipSource::AnimFrame { doc_id, .. } if doc_id == doc.id)
                    && ph >= c.start_secs - 1e-4
                    && ph < c.end_secs() + 1e-4
            })
        }?;
        let local_t = (ph - clip.start_secs).max(0.0);
        let (p3, r3, s3) = clip.eval_transform_3d(local_t);
        let z_w = self.video_project.track_base_z(clip.track_idx) + clip.z_offset + p3[2];
        let pos = crate::studio3d::Vec3::new(p3[0], p3[1], z_w);
        let rot = crate::studio3d::Vec3::new(r3[0], r3[1], r3[2]);
        let scl = crate::studio3d::Vec3::new(s3[0], s3[1], s3[2]);
        let flat_locked = !clip.perspective_3d
            && pos.x.abs() < 1e-4
            && pos.y.abs() < 1e-4
            && rot.x.abs() < 1e-3
            && rot.y.abs() < 1e-3
            && rot.z.abs() < 1e-3
            && (scl.x - 1.0).abs() < 1e-4
            && (scl.y - 1.0).abs() < 1e-4;
        Some((pos, rot, scl, flat_locked))
    }

    /// Synchronize ALL dynamic Unified layers (`Video`, `DrawingOverlay`, and **Unified Z-Buffered 3D World Space**)!
    /// - 2D canvas & video planes sit in 3D world space at their track-ordered Z depths (`+Z` front, `-Z` back)!
    /// - When camera is straight-on (`yaw=0, pitch=0, dist=5.0`) and `!perspective_3d`: zero perspective distortion, AND 3D cubes
    ///   smoothly pass IN FRONT OF, THROUGH, and BEHIND videos/images in real time!
    /// - When camera orbits/zooms or planes move in 3D: renders true double-sided 3D planes with customizable Back-Side Texture!
    /// - Cached cleanly -> **0.0 ms idle overhead**!
    pub fn sync_unified_dynamic_layers(&mut self) {
        // First sync any freshly painted strokes from active `Draw #<cid>` layer back into its
        // `DrawingOverlay`, `Image`, OR `FrameByFrameGroup` cel — ONLY when `l.revision` actually changed!
        if let Some(cid) = self.active_drawing_clip_id {
            let draw_rev = self.active_doc().and_then(|d| {
                d.layers
                    .iter()
                    .find(|l| l.name == format!("Draw #{cid}"))
                    .map(|l| l.revision)
            });
            if let Some(rev) = draw_rev {
                if self.last_synced_draw_rev != (Some(cid), rev) {
                    let painted_surf = self.active_doc().and_then(|d| {
                        d.layers
                            .iter()
                            .find(|l| l.name == format!("Draw #{cid}"))
                            .map(|l| l.surface.clone())
                    });
                    if let Some(surf) = painted_surf {
                        let fbf_ci = self.active_fbf_cell.and_then(|(fc, ci)| (fc == cid).then_some(ci));
                        if let Some(c) = self.video_project.clips.iter_mut().find(|c| c.id == cid) {
                            match &mut c.source {
                                VideoClipSource::DrawingOverlay(slot) => {
                                    *slot = Arc::new(surf);
                                }
                                VideoClipSource::Image(slot) => {
                                    *slot = Arc::new(surf);
                                }
                                VideoClipSource::FrameByFrameGroup(g) => {
                                    let idx = fbf_ci.unwrap_or(0);
                                    if let Some(cell) = g.cells.get_mut(idx) {
                                        cell.surface = Arc::new(surf);
                                    }
                                }
                                _ => {}
                            }
                        }
                        self.last_synced_draw_rev = (Some(cid), rev);
                        self.video_project.revision = self.video_project.revision.wrapping_add(1);
                    }
                }
            }
            // If scrubbing playhead inside the active FBF group crossed into a DIFFERENT cel, load the new cel automatically!
            if let Some((fcid, cur_ci)) = self.active_fbf_cell {
                if fcid == cid {
                    let ph_now = self.video_project.playhead_secs;
                    let wanted_ci = self.video_project.clips.iter().find(|c| c.id == cid).and_then(|c| {
                        if ph_now >= c.start_secs - 1e-4 && ph_now <= c.end_secs() + 1e-4 {
                            c.fbf_group().and_then(|g| g.cell_index_at((ph_now - c.start_secs).max(0.0)))
                        } else {
                            None
                        }
                    });
                    if let Some(new_ci) = wanted_ci {
                        if new_ci != cur_ci {
                            self.focus_fbf_cell(cid, new_ci);
                        }
                    }
                }
            }
        }

        let Some(doc) = self.documents.get(self.active_doc_idx) else {
            return;
        };
        let active_doc_id = doc.id;
        let has_video_layers = doc.layers.iter().any(|l| l.is_video());
        let has_3d_layers = doc.layers.iter().any(|l| l.is_scene3d());
        let has_visible_3d = !self.flat_edit_2d && doc.layers.iter().any(|l| l.is_scene3d() && l.visible);
        let scene3d_owns_unified = has_visible_3d && self.scene_3d.show_2d_screen_in_3d;
        let has_draw_clips = self.video_project.clips.iter().any(|c| {
            c.is_drawing_overlay() || c.is_fbf_group() || matches!(c.source, VideoClipSource::Image(_))
        });
        if !has_video_layers && !has_3d_layers && !has_draw_clips {
            return;
        }
        let doc_w = doc.width;
        let doc_h = doc.height;
        let show_gizmos_now = self.show_3d_overlay && self.edit_focus_3d && !self.flat_edit_2d;

        let ph = self.video_project.playhead_secs;
        let quantized_ms = (ph * 1000.0).round() as u64;
        let doc_2d_rev: u64 = doc
            .layers
            .iter()
            .filter(|l| !l.is_scene3d() && !l.is_video())
            .fold(doc.layers.len() as u64, |acc, l| {
                acc.wrapping_mul(31)
                    .wrapping_add(l.id.wrapping_mul(131))
                    .wrapping_add(l.revision)
                    .wrapping_add(l.style_revision.wrapping_mul(17))
                    .wrapping_add((l.visible as u64) << 1)
                    .wrapping_add((l.opacity as u64) << 8)
                    .wrapping_add((l.blend_mode as u64) << 16)
                    .wrapping_add((l.mask.is_some() as u64) << 24)
                    .wrapping_add((l.mask_enabled as u64) << 25)
                    .wrapping_add((l.clipped as u64) << 26)
                    .wrapping_add((l.style.is_active() as u64) << 27)
            });
        // NOTE: NEVER include `doc.composite_revision` here! `sync_unified_dynamic_layers` marks `doc` dirty,
        // which increments `doc.composite_revision` on the very next `update_composite()` -> permanent 100% CPU cache-bust loop!
        let extra_state_hash: u64 = active_doc_id
            .wrapping_mul(1315423911)
            .wrapping_add((doc.animation.current_frame as u64).wrapping_mul(2654435761))
            .wrapping_add(
                doc.overlay
                    .as_ref()
                    .map(|ov| {
                        0xA5A5_1111u64
                            .wrapping_add((ov.target_layer_index as u64) << 8)
                            .wrapping_add(ov.surface.data.len() as u64)
                    })
                    .unwrap_or(0),
            )
            .wrapping_add(if has_visible_3d { 1 } else { 0 })
            .wrapping_add(if self.video_project.playing { 2 } else { 0 })
            .wrapping_add(if self.is_3d_interacting { 4 } else { 0 })
            .wrapping_add(if self.flat_edit_2d { 8 } else { 0 })
            .wrapping_add(self.active_3d_clip_id.unwrap_or(0).wrapping_mul(65599));
        let sync_key = (
            self.video_project
                .revision
                .wrapping_add(doc_2d_rev)
                .wrapping_add(extra_state_hash),
            quantized_ms,
            self.scene_3d.revision,
            self.show_3d_overlay,
            show_gizmos_now,
        );
        if sync_key == self.last_unified_sync_key {
            return;
        }
        self.last_unified_sync_key = sync_key;

        // If `flat_edit_2d` is active, temporarily clear `LayerKind::Scene3D` surface so the user edits 2D flat & crisp 1:1!
        if self.flat_edit_2d {
            if let Some(doc_mut) = self.documents.get_mut(self.active_doc_idx) {
                for l in &mut doc_mut.layers {
                    if l.is_scene3d() {
                        l.surface = Surface::new(doc_w, doc_h);
                    }
                    if let Some(cid) = self.active_drawing_clip_id {
                        if l.name == format!("Draw #{cid}") {
                            l.visible = true;
                        }
                    }
                }
                doc_mut.mark_dirty_all();
            }
            return;
        }

        // 0. Show/Hide transparent `Draw #<cid>` layers:
        //    - When `scene3d_owns_unified` is true, `3D Scene` ALREADY renders every `DrawingOverlay` & `Image` in true 3D Z-space,
        //      so keep the raw `Draw #<cid>` layer hidden during 2D compositing (prevents ghost double-draw!).
        //    - In pure 2D mode, show `Draw #<cid>` strictly while playhead is inside its timeline stretch!
        if has_draw_clips {
            let vis_states: Vec<(String, bool, Option<Surface>)> = self
                .video_project
                .clips
                .iter()
                .filter(|c| c.is_drawing_overlay() || c.is_fbf_group() || matches!(c.source, VideoClipSource::Image(_)))
                .map(|c| {
                    let track_vis = self.video_project.tracks.get(c.track_idx).map(|t| t.visible).unwrap_or(false);
                    let active = !scene3d_owns_unified
                        && track_vis
                        && ph >= c.start_secs - 1e-4
                        && ph < c.end_secs() + 1e-4;
                    let fbf_preview = if active {
                        if let VideoClipSource::FrameByFrameGroup(g) = &c.source {
                            let local_t = (ph - c.start_secs).max(0.0);
                            if !self.video_project.playing
                                && self.active_fbf_cell.map(|(fc, _)| fc) == Some(c.id)
                                && g.onion_skin
                            {
                                g.cell_index_at(local_t).and_then(|ci| g.composite_with_onion(ci))
                            } else {
                                g.surface_at(local_t).map(|s| (**s).clone())
                            }
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    (format!("Draw #{}", c.id), active, fbf_preview)
                })
                .collect();
            if let Some(doc_mut) = self.documents.get_mut(self.active_doc_idx) {
                let mut any_dirty = false;
                for (lname, active, fbf_surf) in vis_states {
                    let is_active_editing = self
                        .active_drawing_clip_id
                        .map(|cid| lname == format!("Draw #{cid}"))
                        .unwrap_or(false);
                    if let Some(l) = doc_mut.layers.iter_mut().find(|l| l.name == lname) {
                        if l.visible != active {
                            l.visible = active;
                            any_dirty = true;
                        }
                        if let Some(s) = fbf_surf {
                            if !is_active_editing {
                                l.surface = s;
                                any_dirty = true;
                            }
                        }
                    } else if active {
                        if let Some(s) = fbf_surf {
                            let mut layer = Layer::from_surface(lname, s);
                            layer.visible = true;
                            doc_mut.layers.push(layer);
                            any_dirty = true;
                        }
                    }
                }
                if any_dirty {
                    doc_mut.mark_dirty_all();
                }
            }
        }

        // 1. Evaluate Cubic-Bezier 3D Object (using CLIP-LOCAL time so keyframes stick to the clip!) & Camera Keyframes!
        let mut obj_clip_starts: HashMap<u64, f64> = HashMap::new();
        for c in &self.video_project.clips {
            if let Some(oid) = c.is_3d_object_ref() {
                obj_clip_starts.insert(oid, c.start_secs);
            }
        }
        self.scene_3d
            .apply_timeline_time_with_clips(ph, &obj_clip_starts, true);

        // 2. Render each active timeline visual clip ONCE into `clip_surfaces`!
        //    When `scene3d_owns_unified` is true, clear stationary `LayerKind::Video` surfaces in `doc.layers`
        //    so moving/rotating a clip in 3D space NEVER leaves a ghost immovable copy bleeding through behind it!
        let mut rendered_video_layers: Vec<(usize, Surface)> = Vec::new();
        let mut clip_surfaces: HashMap<u64, Surface> = HashMap::new();
        {
            let rctx = VideoRenderContext {
                documents: &self.documents,
                render_3d_frame: None,
                exact_streaming: self.exporting_exact_video,
            };
            for clip in &self.video_project.clips {
                if clip.is_audio_only() || clip.is_3d_object_ref().is_some() {
                    continue;
                }
                // Never bleed another open document's AnimFrame into this document's 3D viewport!
                if let Some((did, _)) = clip.is_anim_frame() {
                    if did != active_doc_id {
                        continue;
                    }
                }
                let track_vis = self.video_project.tracks.get(clip.track_idx).map(|t| t.visible).unwrap_or(false);
                if track_vis && ph >= clip.start_secs - 1e-4 && ph < clip.end_secs() + 1e-4 {
                    let s = render_single_clip_surface(clip, ph, doc_w, doc_h, &rctx);
                    clip_surfaces.insert(clip.id, s);
                }
            }
            if let Some(doc_ref) = self.documents.get(self.active_doc_idx) {
                for (idx, layer) in doc_ref.layers.iter().enumerate() {
                    if let LayerKind::Video { clip_id } = layer.kind {
                        if scene3d_owns_unified {
                            // Only clear if not already empty (avoids allocating 8.3 MB/frame per Video layer!)
                            let already_empty = layer.surface.data.iter().skip(3).step_by(4).all(|&a| a == 0);
                            if !already_empty {
                                rendered_video_layers.push((idx, Surface::new(doc_w, doc_h)));
                            }
                        } else {
                            let surf = if has_3d_layers {
                                clip_surfaces
                                    .get(&clip_id)
                                    .cloned()
                                    .unwrap_or_else(|| Surface::new(doc_w, doc_h))
                            } else {
                                clip_surfaces
                                    .remove(&clip_id)
                                    .unwrap_or_else(|| Surface::new(doc_w, doc_h))
                            };
                            rendered_video_layers.push((idx, surf));
                        }
                    }
                }
            }
        }
        if let Some(doc_mut) = self.documents.get_mut(self.active_doc_idx) {
            for (idx, surf) in rendered_video_layers {
                if let Some(layer) = doc_mut.layers.get_mut(idx) {
                    layer.surface = surf;
                }
            }
        }

        // 3. Render UNIFIED 3D WORLD SPACE (`LayerKind::Scene3D`) with:
        //    - True Z-Depth Intersection between 2D Screen / Video Layers & 3D Meshes!
        //    - Full 3D World Position/Rotation/Scale for EVERY Timeline Clip (2D Image, Drawing, Video, Text, 3D)!
        //    - Double-Sided 2D Screen in 3D Space when camera orbits (with custom Back-Side Texture!)
        //    - ZERO duplicate immovable base plane!
        if has_3d_layers {
            let mut ext_video: HashMap<u64, Surface> = HashMap::new();
            let mut ext_2d: HashMap<u64, Surface> = HashMap::new();
            let mut base_2d_screen: Option<Surface> = None;
            let mut back_screen_surf: Option<Surface> = None;
            let mut back_screen_color = self.scene_3d.screen_back_color;
            let mirror_back = matches!(
                self.scene_3d.screen_back_texture,
                crate::studio3d::ScreenBackTexture::MirrorFront
            );

            let has_any_anim_frame_clip = self.video_project.clips.iter().any(|c| {
                matches!(c.source, VideoClipSource::AnimFrame { doc_id, .. } if doc_id == active_doc_id)
            });

            {
                let rctx = VideoRenderContext {
                    documents: &self.documents,
                    render_3d_frame: None,
                    exact_streaming: self.exporting_exact_video,
                };
                // Sample live textures for 3D Objects
                for obj in &self.scene_3d.objects {
                    match obj.material.texture_source {
                        TextureSource3D::LiveVideoClip(cid) => {
                            if !ext_video.contains_key(&cid) {
                                if let Some(clip) = self.video_project.clips.iter().find(|c| c.id == cid) {
                                    if let Some(tex) =
                                        sample_clip_texture_at(clip, ph, 512, 512, &rctx)
                                    {
                                        ext_video.insert(cid, tex);
                                    }
                                }
                            }
                        }
                        TextureSource3D::Live2DLayer(lid) => {
                            if !ext_2d.contains_key(&lid) {
                                if let Some(doc_ref) = self.documents.get(self.active_doc_idx) {
                                    if let Some(l) = doc_ref.layers.iter().find(|l| l.id == lid) {
                                        ext_2d.insert(lid, l.surface.clone());
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }

                // Only build fallback `base_2d_screen` if the 2D canvas is NOT already represented by an `AnimFrame` clip
                // (and ALWAYS exclude `"Draw #"` layers so `DrawingOverlay` clips are NEVER duplicated!).
                if self.scene_3d.show_2d_screen_in_3d {
                    if !has_any_anim_frame_clip {
                        if let Some(doc_ref) = self.documents.get(self.active_doc_idx) {
                            let non_3d_layers: Vec<Layer> = doc_ref
                                .layers
                                .iter()
                                .filter(|l| {
                                    !l.is_scene3d()
                                        && !l.is_video()
                                        && !l.name.starts_with("Draw #")
                                        && l.visible
                                })
                                .cloned()
                                .collect();
                            if !non_3d_layers.is_empty() {
                                let mut out = Surface::new(doc_w, doc_h);
                                crate::engine::Compositor::composite_region(
                                    &non_3d_layers,
                                    &mut out,
                                    crate::engine::IntRect::new(0, 0, doc_w as i32, doc_h as i32),
                                    doc_ref.overlay.as_ref(),
                                );
                                base_2d_screen = Some(out);
                            }
                        }
                    }
                    // Resolve Back-of-Screen texture for 180° orbit!
                    match &self.scene_3d.screen_back_texture {
                        crate::studio3d::ScreenBackTexture::SolidColor(col) => {
                            back_screen_color = *col;
                        }
                        crate::studio3d::ScreenBackTexture::MirrorFront => {
                            // Handled per-plane via `mirror_back: true` so EVERY plane mirrors its OWN front!
                            back_screen_surf = None;
                        }
                        crate::studio3d::ScreenBackTexture::CustomImage(s) => {
                            back_screen_surf = Some(s.clone());
                        }
                        crate::studio3d::ScreenBackTexture::LiveVideoClip(cid) => {
                            if let Some(clip) = self.video_project.clips.iter().find(|c| c.id == *cid) {
                                back_screen_surf = sample_clip_texture_at(clip, ph, 512, 512, &rctx);
                            }
                        }
                        crate::studio3d::ScreenBackTexture::Live2DLayer(lid) => {
                            if let Some(doc_ref) = self.documents.get(self.active_doc_idx) {
                                back_screen_surf = doc_ref
                                    .layers
                                    .iter()
                                    .find(|l| l.id == *lid)
                                    .map(|l| l.surface.clone());
                            }
                        }
                    }
                }
            }

            // Build active 3D object Z-map from Unified Timeline stretches!
            let mut active_obj_base_z: HashMap<u64, f32> = HashMap::new();
            for obj in &self.scene_3d.objects {
                if let Some(bz) = self.video_project.eval_3d_object_visibility_and_base_z(obj.id, ph) {
                    active_obj_base_z.insert(obj.id, bz);
                }
            }

            let mut ext_tex = ExternalTextures3D::default();
            ext_tex.video_frames = ext_video;
            for (k, v) in &ext_2d {
                ext_tex.layer_surfaces.insert(*k, v);
            }
            ext_tex.active_obj_base_z = Some(active_obj_base_z);
            // Force opaque 3D studio sky whenever `2D Canvas` is a movable timeline clip or camera orbited —
            // guarantees ZERO ghost immovable `Background` ever bleeds through behind moved/hidden/deleted planes!
            ext_tex.opaque_studio_bg =
                !self.scene_3d.camera.is_front_default() || has_any_anim_frame_clip;
            ext_tex.interactive_fast = self.is_3d_interacting || self.video_project.playing;
            ext_tex.quality_aa = self.export_3d_aa_override.unwrap_or(0);

            // Embed 2D Base Screen + every active Video / Image / Drawing / AnimFrame / Text clip with its FULL 3D TRS!
            let mut clip_gizmo_pos = None;
            if self.scene_3d.show_2d_screen_in_3d {
                let base_z = if clip_surfaces.is_empty() { 0.0 } else { -0.45 };
                if let Some(ref base_s) = base_2d_screen {
                    ext_tex.screen_planes.push(crate::studio3d::ScreenPlane3D {
                        clip_id: None,
                        front: base_s,
                        back: back_screen_surf.as_ref(),
                        mirror_back,
                        back_color: back_screen_color,
                        pos_3d: crate::studio3d::Vec3::new(0.0, 0.0, base_z),
                        rot_3d_deg: crate::studio3d::Vec3::ZERO,
                        scale_3d: crate::studio3d::Vec3::ONE,
                        perspective_3d: false,
                        opacity: 1.0,
                    });
                }
                for clip in &self.video_project.clips {
                    if let Some(csurf) = clip_surfaces.get(&clip.id) {
                        let local_t = (ph - clip.start_secs).max(0.0);
                        let (p3, r3, s3) = clip.eval_transform_3d(local_t);
                        let z_w = self.video_project.track_base_z(clip.track_idx) + clip.z_offset + p3[2];
                        let wpos = crate::studio3d::Vec3::new(p3[0], p3[1], z_w);
                        if self.active_3d_clip_id == Some(clip.id) {
                            clip_gizmo_pos = Some(wpos);
                        }
                        ext_tex.screen_planes.push(crate::studio3d::ScreenPlane3D {
                            clip_id: Some(clip.id),
                            front: csurf,
                            back: back_screen_surf.as_ref(),
                            mirror_back,
                            back_color: back_screen_color,
                            pos_3d: wpos,
                            rot_3d_deg: crate::studio3d::Vec3::new(r3[0], r3[1], r3[2]),
                            scale_3d: crate::studio3d::Vec3::new(s3[0], s3[1], s3[2]),
                            perspective_3d: clip.perspective_3d,
                            opacity: 1.0,
                        });
                    }
                }
            }
            ext_tex.gizmo_override_pos = clip_gizmo_pos;

            let rendered_3d =
                render_scene_3d(&self.scene_3d, doc_w, doc_h, show_gizmos_now, &ext_tex);
            if let Some(doc_mut) = self.documents.get_mut(self.active_doc_idx) {
                let s3d_count = doc_mut.layers.iter().filter(|l| l.is_scene3d()).count();
                let mut moved_3d = Some(rendered_3d);
                let mut remaining = s3d_count;
                for layer in &mut doc_mut.layers {
                    if layer.is_scene3d() {
                        remaining = remaining.saturating_sub(1);
                        if remaining == 0 {
                            if let Some(s) = moved_3d.take() {
                                layer.surface = s;
                            }
                        } else if let Some(ref s) = moved_3d {
                            layer.surface = s.clone();
                        }
                    }
                }
            }
        }

        if let Some(doc_mut) = self.documents.get_mut(self.active_doc_idx) {
            doc_mut.mark_dirty_all();
        }
    }

    /// Smart OS Drag-and-Drop router: drops Videos (INSTANT <30ms streaming!), Audio, 3D `.obj`, GIFs, and Images!
    pub fn handle_dropped_file(&mut self, path: PathBuf) {
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Media")
            .to_string();

        match ext.as_str() {
            "mp4" | "mov" | "mkv" | "webm" | "m4v" | "wmv" | "ts" | "mts" => {
                // INSTANT (< 30 ms!) streaming video open — even for 1-minute or 2-hour 4K videos!
                match crate::video::streaming::StreamingVideoHandle::open_native(&path) {
                    Ok(handle) => {
                        let dur = handle.duration_secs.max(0.5);
                        let fps = handle.fps;
                        let start = self.video_project.playhead_secs;
                        let tr = self
                            .video_project
                            .find_non_overlapping_track(VideoTrackKind::Video, start, start + dur, 0);
                        let clip = VideoClip::new(
                            0,
                            name.clone(),
                            tr,
                            start,
                            dur,
                            VideoClipSource::StreamingVideo(handle),
                        );
                        let cid = self.video_project.add_clip(clip);
                        self.show_video_overlay = true;
                        self.docked_inspector_focus_3d = false;
                        self.edit_focus_3d = false;
                        self.attach_video_clip_as_layer(cid, name.clone());
                        self.set_toast(format!(
                            "Opened '{name}' ({dur:.1}s @ {fps:.0}fps) instantly — audio loading in background!"
                        ));
                    }
                    Err(e) => self.set_toast(format!("Video import failed: {e}")),
                }
            }
            "avi" => match video_io::import_video_file(&path, 240) {
                Ok((frames, fps, audio)) => {
                    let dur = (frames.len() as f64 / fps.max(1.0) as f64).max(0.5);
                    let start = self.video_project.playhead_secs;
                    let tr = self
                        .video_project
                        .find_non_overlapping_track(VideoTrackKind::Video, start, start + dur, 0);
                    let mut clip = VideoClip::new(
                        0,
                        name.clone(),
                        tr,
                        start,
                        dur,
                        VideoClipSource::FrameSequence {
                            frames: Arc::new(frames),
                            source_fps: fps,
                        },
                    );
                    clip.embedded_audio = audio.map(|(s, sr)| (Arc::new(s), sr));
                    let cid = self.video_project.add_clip(clip);
                    self.show_video_overlay = true;
                    self.docked_inspector_focus_3d = false;
                    self.edit_focus_3d = false;
                    self.attach_video_clip_as_layer(cid, name.clone());
                    self.set_toast(format!("Imported '{name}.avi' ({dur:.1}s)!"));
                }
                Err(e) => self.set_toast(format!("AVI import failed: {e}")),
            },
            "wav" | "mp3" | "ogg" | "flac" | "m4a" | "aac" => {
                match load_audio_file(&path, self.audio_project.sample_rate) {
                    Ok((samples, sr)) => {
                        if self.show_audio_popout {
                            self.audio_project.add_clip_to_track(
                                self.audio_project.selected_track,
                                name.clone(),
                                self.audio_project.playhead_secs,
                                samples,
                            );
                            self.set_toast(format!("Dropped audio '{name}' into Audio Studio Pop-Out!"));
                        } else {
                            let dur = (samples.len() as f64 / sr.max(1) as f64).max(0.2);
                            let peaks = Arc::new(AudioClip::build_peaks(&samples));
                            let tr = self.video_project.find_track_idx(VideoTrackKind::Audio, false);
                            let clip = VideoClip::new(
                                0,
                                name.clone(),
                                tr,
                                self.video_project.playhead_secs,
                                dur,
                                VideoClipSource::AudioOnly {
                                    samples: Arc::new(samples),
                                    sample_rate: sr,
                                    peaks,
                                },
                            );
                            self.video_project.add_clip(clip);
                            self.show_video_overlay = true;
                            self.set_toast(format!(
                                "Dropped audio '{name}' ({dur:.1}s) onto Video Timeline! Double-click to open Audio Studio."
                            ));
                        }
                    }
                    Err(e) => self.set_toast(format!("Audio drop failed: {e}")),
                }
            }
            "obj" => match Mesh3D::import_obj(&path) {
                Ok(mesh) => {
                    self.show_3d_overlay = true;
                    self.ensure_3d_layer_exists();
                    let oid = self.scene_3d
                        .add_custom_mesh(name.clone(), mesh, ColorRgba::from_rgb(175, 225, 200));
                    let ph = self.video_project.playhead_secs;
                    self.video_project.ensure_3d_object_clip(oid, name.clone(), ph, 6.0);
                    self.set_toast(format!("Imported 3D mesh '{name}.obj' into live 3D Scene!"));
                }
                Err(e) => self.set_toast(format!("OBJ drop failed: {e}")),
            },
            "gif" if self.show_video_overlay => {
                match video_io::import_video_file(&path, 24) {
                    Ok((frames, fps, audio)) => {
                        let dur = (frames.len() as f64 / fps.max(1.0) as f64).max(0.5);
                        let ph = self.video_project.playhead_secs;
                        let tr = self.video_project.find_non_overlapping_track(VideoTrackKind::Video, ph, ph + dur, 0);
                        let mut clip = VideoClip::new(
                            0,
                            name.clone(),
                            tr,
                            ph,
                            dur,
                            VideoClipSource::FrameSequence {
                                frames: Arc::new(frames),
                                source_fps: fps,
                            },
                        );
                        clip.embedded_audio = audio.map(|(s, sr)| (Arc::new(s), sr));
                        let cid = self.video_project.add_clip(clip);
                        self.attach_video_clip_as_layer(cid, name.clone());
                        self.set_toast(format!("Dropped animated GIF '{name}' onto Video Timeline & Layer!"));
                    }
                    Err(_) => self.open_path(path),
                }
            }
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tga" if self.show_video_overlay || self.show_3d_overlay => {
                if let Ok(img) = image::ImageReader::open(&path).and_then(|r| {
                    r.decode()
                        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
                }) {
                    let surf = Surface::from_rgba_image(img.to_rgba8());
                    let ph = self.video_project.playhead_secs;
                    let tr = self.video_project.find_non_overlapping_track(VideoTrackKind::Drawing2D, ph, ph + 4.0, 0);
                    let clip = VideoClip::new(
                        0,
                        name.clone(),
                        tr,
                        ph,
                        4.0,
                        VideoClipSource::Image(Arc::new(surf)),
                    );
                    let cid = self.video_project.add_clip(clip);
                    self.attach_video_clip_as_layer(cid, name.clone());
                    if self.show_3d_overlay {
                        self.active_3d_clip_id = Some(cid);
                        self.edit_focus_3d = true;
                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                    }
                    self.set_toast(format!("Dropped image '{name}' onto 2D / Image Track!"));
                } else {
                    self.open_path(path);
                }
            }
            _ => self.open_path(path),
        }
    }

    /// Open the interactive **Export Video Studio Menu** (Quality Presets, Bitrate Slider, Resolution,
    /// FPS, 3D SSAA, Audio Toggle & Live Streaming Progress Bar)!
    pub fn export_unified_video(&mut self) {
        if self.video_export_job.is_some() {
            return;
        }
        let mut dlg = crate::ui::dialogs::VideoExportDialog::default();
        let proj_fps = self.video_project.fps.round() as u32;
        dlg.fps = match proj_fps {
            0..=16 => 12,
            17..=26 => 24,
            27..=45 => 30,
            _ => 60,
        };
        self.video_export_dialog = Some(dlg);
    }

    /// Launch a **2-Stage Background Pipelined Video Export Job** (`tcs-vid-render` -> `sync_channel(4)` -> `tcs-vid-encode`):
    /// - Runs frame rendering & hardware NV12 H.264 / streaming AVI / streaming GIF encoding in parallel on background threads!
    /// - Zero UI-thread VSync stalls, zero per-frame OpenGL texture uploads, zero multi-GB AVI/GIF RAM spikes!
    /// - Caches static 2D layers & flattened animation frames across the entire export, renders directly at `min(out, doc)` resolution!
    pub fn start_video_export_job(
        &mut self,
        path: PathBuf,
        dlg: crate::ui::dialogs::VideoExportDialog,
        dur_secs: f64,
        out_w: u32,
        out_h: u32,
    ) {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;
        use crate::ui::dialogs::VideoExportFormat;

        self.commit_interactive();
        let fps = dlg.fps.clamp(12, 60) as f32;
        let total_frames = ((dur_secs * fps as f64).ceil() as usize).clamp(1, 18000);
        let bitrate_bps = dlg.computed_bitrate_bps(out_w, out_h);

        self.video_project.playing = false;
        self.audio_engine.stop();

        // Pre-mix audio ONCE before spawning threads (~15ms for 60s!) so MP4 can interleave audio on the fly!
        let audio_mix: Vec<(f32, f32)> = if dlg.include_audio {
            self.video_project.mixdown_audio(0.0, dur_secs, 44100)
        } else {
            Vec::new()
        };

        // Snapshot lightweight export state (ZERO history stack, ZERO timelapse, ZERO onion_composite!)
        let Some(active_doc) = self.documents.get(self.active_doc_idx) else {
            self.set_toast("No active document to export!".into());
            return;
        };
        let doc_id = active_doc.id;
        let doc_w = active_doc.width;
        let doc_h = active_doc.height;
        let mut export_doc = Document::new_blank(&active_doc.title, doc_w, doc_h, ColorRgba::TRANSPARENT);
        export_doc.id = doc_id;
        export_doc.layers = active_doc.layers.clone();
        export_doc.animation.frames = active_doc.animation.frames.clone();
        export_doc.animation.current_frame = active_doc.animation.current_frame;
        export_doc.animation.fps = active_doc.animation.fps;
        export_doc.animation.onion_skin = false;
        export_doc.overlay = active_doc.overlay.clone();
        export_doc.timelapse.enabled = false;
        // Ensure active frame slot in export_doc.animation.frames is synced once!
        if let Some(fr) = export_doc.animation.frames.get_mut(export_doc.animation.current_frame) {
            if fr.layers.is_empty() {
                fr.layers = export_doc.layers.clone();
            }
        }

        let export_vp = self.video_project.clone_for_export();
        let mut export_scene3d = self.scene_3d.clone();
        export_scene3d.reset_view_to_actual_camera(0.0);

        let aa_3d = dlg.aa_3d;
        let jpeg_quality = dlg.quality.clamp(50, 98);
        let req_format = dlg.format;
        let include_audio = dlg.include_audio && !audio_mix.is_empty();

        let format_label = match req_format {
            #[cfg(windows)]
            VideoExportFormat::Mp4 => "MP4 H.264 (HW NV12)".to_string(),
            #[cfg(not(windows))]
            VideoExportFormat::Mp4 => "AVI MJPEG".to_string(),
            VideoExportFormat::Avi => "AVI MJPEG".to_string(),
            VideoExportFormat::Gif => "Animated GIF".to_string(),
        };

        let frames_done = Arc::new(AtomicUsize::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        let (done_tx, done_rx) = std::sync::mpsc::channel::<Result<(PathBuf, usize, f64), String>>();
        let (frame_tx, frame_rx) = std::sync::mpsc::sync_channel::<(usize, Surface)>(4);

        let frames_done_enc = frames_done.clone();
        let cancel_enc = cancel.clone();
        let cancel_rnd = cancel.clone();
        let path_enc = path.clone();
        let start_inst = std::time::Instant::now();

        // STAGE 2: Dedicated Background ENCODE Thread (overlaps HW H.264 / JPEG / GIF encoding with rendering!)
        let _enc_spawn = std::thread::Builder::new()
            .name("tcs-vid-encode".into())
            .spawn(move || {
                enum EncBackend {
                    #[cfg(windows)]
                    Mp4(crate::video::win_mf::NativeMp4StreamWriter, Vec<(f32, f32)>),
                    Avi {
                        path: PathBuf,
                        jpegs: Vec<Vec<u8>>,
                        quality: u8,
                    },
                    Gif(video_io::StreamingGifWriter),
                }

                let mut actual_path = path_enc.clone();
                let mut backend: Result<EncBackend, String> = match req_format {
                    VideoExportFormat::Mp4 => {
                        #[cfg(windows)]
                        {
                            match crate::video::win_mf::NativeMp4StreamWriter::new(
                                &path_enc,
                                out_w,
                                out_h,
                                fps,
                                bitrate_bps,
                                include_audio,
                                44100,
                            ) {
                                Ok(wtr) => {
                                    let sr = wtr.audio_sample_rate();
                                    let resampled = if include_audio && sr != 44100 {
                                        crate::audio::resample_speed(&audio_mix, 44100.0 / sr as f32)
                                    } else {
                                        audio_mix.clone()
                                    };
                                    Ok(EncBackend::Mp4(wtr, resampled))
                                }
                                Err(_) => {
                                    actual_path = path_enc.with_extension("avi");
                                    Ok(EncBackend::Avi {
                                        path: actual_path.clone(),
                                        jpegs: Vec::with_capacity(total_frames),
                                        quality: jpeg_quality,
                                    })
                                }
                            }
                        }
                        #[cfg(not(windows))]
                        {
                            actual_path = path_enc.with_extension("avi");
                            Ok(EncBackend::Avi {
                                path: actual_path.clone(),
                                jpegs: Vec::with_capacity(total_frames),
                                quality: jpeg_quality,
                            })
                        }
                    }
                    VideoExportFormat::Avi => Ok(EncBackend::Avi {
                        path: actual_path.clone(),
                        jpegs: Vec::with_capacity(total_frames),
                        quality: jpeg_quality,
                    }),
                    VideoExportFormat::Gif => {
                        video_io::StreamingGifWriter::new(&actual_path, fps).map(EncBackend::Gif)
                    }
                };

                let mut enc_err: Option<String> = None;
                if let Ok(ref mut b) = backend {
                    for (fi, surf) in frame_rx {
                        if cancel_enc.load(Ordering::Relaxed) {
                            break;
                        }
                        let step_res = match b {
                            #[cfg(windows)]
                            EncBackend::Mp4(wtr, aud_buf) => {
                                let r = wtr.write_video_frame(&surf, fi);
                                // Interleave matching stereo audio samples right alongside every 4th video frame!
                                if r.is_ok() && !aud_buf.is_empty() && (fi % 4 == 3 || fi + 1 == total_frames) {
                                    let target_samp = (((fi + 1) as f64 / fps as f64) * wtr.audio_sample_rate() as f64).round() as usize;
                                    wtr.write_audio_up_to(aud_buf, target_samp);
                                }
                                r
                            }
                            EncBackend::Avi { jpegs, quality, .. } => {
                                let sized = if surf.width != out_w || surf.height != out_h {
                                    surf.resize(out_w, out_h, crate::engine::ResampleMethod::Bilinear)
                                } else {
                                    surf
                                };
                                jpegs.push(video_io::encode_surface_jpeg(&sized, *quality));
                                Ok(())
                            }
                            EncBackend::Gif(gw) => {
                                let sized = if surf.width != out_w || surf.height != out_h {
                                    surf.resize(out_w, out_h, crate::engine::ResampleMethod::Bilinear)
                                } else {
                                    surf
                                };
                                gw.write_frame(sized)
                            }
                        };
                        if let Err(e) = step_res {
                            enc_err = Some(e);
                            cancel_enc.store(true, Ordering::Relaxed);
                            break;
                        }
                        frames_done_enc.fetch_add(1, Ordering::Relaxed);
                    }
                } else if let Err(e) = backend {
                    cancel_enc.store(true, Ordering::Relaxed);
                    let _ = done_tx.send(Err(e));
                    return;
                }

                if cancel_enc.load(Ordering::Relaxed) {
                    if let Ok(b) = backend {
                        match b {
                            #[cfg(windows)]
                            EncBackend::Mp4(wtr, _) => wtr.abort(),
                            EncBackend::Avi { path, .. } => {
                                let _ = std::fs::remove_file(path);
                            }
                            EncBackend::Gif(gw) => gw.abort(),
                        }
                    }
                    if let Some(e) = enc_err {
                        let _ = done_tx.send(Err(e));
                    }
                    return;
                }

                let fin_res = match backend.unwrap() {
                    #[cfg(windows)]
                    EncBackend::Mp4(wtr, aud_buf) => {
                        let sr = wtr.audio_sample_rate();
                        wtr.finish(&aud_buf, sr).map(|bytes| (actual_path, bytes))
                    }
                    EncBackend::Avi { path, jpegs, .. } => {
                        video_io::export_mjpeg_avi_from_jpegs(
                            &path, out_w, out_h, &jpegs, fps, &audio_mix, 44100,
                        )
                        .map(|bytes| (path, bytes))
                    }
                    EncBackend::Gif(gw) => gw.finish().map(|bytes| (actual_path, bytes)),
                };
                let elapsed = start_inst.elapsed().as_secs_f64();
                let _ = done_tx.send(fin_res.map(|(p, bytes)| (p, bytes, elapsed)));
            });

        // STAGE 1: Dedicated Background RENDER Thread (runs at 100% CPU, zero VSync/UI stalls!)
        let _rnd_spawn = std::thread::Builder::new()
            .name("tcs-vid-render".into())
            .spawn(move || {
                // Render directly at target resolution when downscaling (e.g. 720p export of 1080p/4K canvas -> 2.25-9× faster!)
                let render_w = out_w.min(doc_w).max(16);
                let render_h = out_h.min(doc_h).max(16);
                let has_3d_layers = export_doc.layers.iter().any(|l| l.is_scene3d());
                let has_visible_3d = export_doc.layers.iter().any(|l| l.is_scene3d() && l.visible);
                let scene3d_owns_unified = has_visible_3d && export_scene3d.show_2d_screen_in_3d;
                let has_any_anim_frame_clip = export_vp.clips.iter().any(|c| {
                    matches!(c.source, VideoClipSource::AnimFrame { doc_id: did, .. } if did == doc_id)
                });

                // Precompute 3D clip start map ONCE!
                let mut obj_clip_starts: HashMap<u64, f64> = HashMap::new();
                for c in &export_vp.clips {
                    if let Some(oid) = c.is_3d_object_ref() {
                        obj_clip_starts.insert(oid, c.start_secs);
                    }
                }

                // Pre-cache static 2D flattened surfaces per animation frame ONCE (never re-flattened 300×!)
                let mut cached_anim_flats: HashMap<usize, Surface> = HashMap::new();
                let flatten_2d_layers = |layers: &[Layer], overlay: Option<&crate::engine::FloatingOverlay>| -> Option<Surface> {
                    let non_3d: Vec<Layer> = layers
                        .iter()
                        .filter(|l| !l.is_scene3d() && !l.is_video() && !l.name.starts_with("Draw #") && l.visible)
                        .cloned()
                        .collect();
                    if non_3d.is_empty() {
                        return None;
                    }
                    let mut out = Surface::new(doc_w, doc_h);
                    crate::engine::Compositor::composite_region(
                        &non_3d,
                        &mut out,
                        crate::engine::IntRect::new(0, 0, doc_w as i32, doc_h as i32),
                        overlay,
                    );
                    Some(out)
                };

                let static_base_2d: Option<Surface> = if !has_any_anim_frame_clip && export_scene3d.show_2d_screen_in_3d {
                    flatten_2d_layers(&export_doc.layers, export_doc.overlay.as_ref())
                } else {
                    None
                };

                let mirror_back = matches!(
                    export_scene3d.screen_back_texture,
                    crate::studio3d::ScreenBackTexture::MirrorFront
                );
                let mut docs_slice = [export_doc];

                for fi in 0..total_frames {
                    if cancel_rnd.load(Ordering::Relaxed) {
                        break;
                    }
                    let t = fi as f64 / fps as f64;

                    // Sync active animation frame directly without thumbnail generation or onion-skinning!
                    if docs_slice[0].animation.frames.len() > 1 {
                        let anim_clip_target = export_vp.clips.iter().find_map(|c| {
                            if let Some((did, fidx)) = c.is_anim_frame() {
                                if did == doc_id && t >= c.start_secs - 1e-4 && t < c.end_secs() + 1e-4 {
                                    return Some(fidx);
                                }
                            }
                            None
                        });
                        let target_f = anim_clip_target.unwrap_or_else(|| {
                            let afps = docs_slice[0].animation.fps.max(1.0) as f64;
                            ((t * afps).floor() as usize) % docs_slice[0].animation.frames.len()
                        });
                        if target_f != docs_slice[0].animation.current_frame {
                            if let Some(fr) = docs_slice[0].animation.frames.get(target_f) {
                                docs_slice[0].layers = fr.layers.clone();
                                docs_slice[0].animation.current_frame = target_f;
                            }
                        }
                    }

                    // Evaluate 3D object & camera keyframes at exact time `t`
                    export_scene3d.apply_timeline_time_with_clips(t, &obj_clip_starts, true);

                    // Render active visual timeline clips (using cached AnimFrame surfaces!)
                    let mut clip_surfaces: HashMap<u64, Surface> = HashMap::new();
                    {
                        let rctx = VideoRenderContext {
                            documents: &docs_slice,
                            render_3d_frame: None,
                            exact_streaming: true,
                        };
                        for clip in &export_vp.clips {
                            if clip.is_audio_only() || clip.is_3d_object_ref().is_some() {
                                continue;
                            }
                            if let Some((did, fidx)) = clip.is_anim_frame() {
                                if did != doc_id {
                                    continue;
                                }
                                let track_vis = export_vp.tracks.get(clip.track_idx).map(|tr| tr.visible).unwrap_or(false);
                                if track_vis && t >= clip.start_secs - 1e-4 && t < clip.end_secs() + 1e-4 {
                                    // Fast cached AnimFrame lookup when clip has identity transform/effects!
                                    let is_plain = !clip.chroma_key.enabled
                                        && clip.adjustments.is_identity()
                                        && clip.filter == crate::video::VideoFilterKind::None
                                        && clip.effect == crate::video::VideoEffectKind::None
                                        && clip.anim_in == crate::video::ClipAnimKind::None
                                        && clip.anim_out == crate::video::ClipAnimKind::None
                                        && clip.mask_shape == crate::video::ClipMaskShape::None
                                        && clip.keyframes.is_empty()
                                        && clip.pos_x.abs() < 1e-4
                                        && clip.pos_y.abs() < 1e-4
                                        && (clip.scale - 1.0).abs() < 1e-4
                                        && clip.rotation_deg.abs() < 1e-4
                                        && clip.opacity >= 0.995
                                        && !clip.flip_h
                                        && !clip.flip_v;
                                    if is_plain {
                                        let flat = cached_anim_flats.entry(fidx).or_insert_with(|| {
                                            let layers_ref = if fidx == docs_slice[0].animation.current_frame {
                                                &docs_slice[0].layers
                                            } else if let Some(fr) = docs_slice[0].animation.frames.get(fidx) {
                                                &fr.layers
                                            } else {
                                                &docs_slice[0].layers
                                            };
                                            flatten_2d_layers(layers_ref, None)
                                                .unwrap_or_else(|| Surface::new(doc_w, doc_h))
                                        });
                                        clip_surfaces.insert(clip.id, flat.clone());
                                        continue;
                                    }
                                }
                            }
                            let track_vis = export_vp.tracks.get(clip.track_idx).map(|tr| tr.visible).unwrap_or(false);
                            if track_vis && t >= clip.start_secs - 1e-4 && t < clip.end_secs() + 1e-4 {
                                let s = render_single_clip_surface(clip, t, render_w, render_h, &rctx);
                                clip_surfaces.insert(clip.id, s);
                            }
                        }
                    }

                    // FAST PATH: When `scene3d_owns_unified` is true and 3D scene covers the whole frame (opaque),
                    // the 3D render IS the final frame — ZERO redundant 2D layer compositing or clones!
                    let final_frame = if has_3d_layers && scene3d_owns_unified && (export_scene3d.camera.is_front_default() == false || has_any_anim_frame_clip || static_base_2d.is_some()) {
                        let rctx = VideoRenderContext {
                            documents: &docs_slice,
                            render_3d_frame: None,
                            exact_streaming: true,
                        };
                        let mut ext_video: HashMap<u64, Surface> = HashMap::new();
                        let mut ext_2d: HashMap<u64, Surface> = HashMap::new();
                        let mut back_screen_surf: Option<Surface> = None;
                        let mut back_screen_color = export_scene3d.screen_back_color;

                        for obj in &export_scene3d.objects {
                            match obj.material.texture_source {
                                TextureSource3D::LiveVideoClip(cid) => {
                                    if !ext_video.contains_key(&cid) {
                                        if let Some(clip) = export_vp.clips.iter().find(|c| c.id == cid) {
                                            if let Some(tex) = sample_clip_texture_at(clip, t, 512, 512, &rctx) {
                                                ext_video.insert(cid, tex);
                                            }
                                        }
                                    }
                                }
                                TextureSource3D::Live2DLayer(lid) => {
                                    if !ext_2d.contains_key(&lid) {
                                        if let Some(l) = docs_slice[0].layers.iter().find(|l| l.id == lid) {
                                            ext_2d.insert(lid, l.surface.clone());
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        match &export_scene3d.screen_back_texture {
                            crate::studio3d::ScreenBackTexture::SolidColor(col) => back_screen_color = *col,
                            crate::studio3d::ScreenBackTexture::MirrorFront => {}
                            crate::studio3d::ScreenBackTexture::CustomImage(s) => back_screen_surf = Some(s.clone()),
                            crate::studio3d::ScreenBackTexture::LiveVideoClip(cid) => {
                                if let Some(clip) = export_vp.clips.iter().find(|c| c.id == *cid) {
                                    back_screen_surf = sample_clip_texture_at(clip, t, 512, 512, &rctx);
                                }
                            }
                            crate::studio3d::ScreenBackTexture::Live2DLayer(lid) => {
                                back_screen_surf = docs_slice[0].layers.iter().find(|l| l.id == *lid).map(|l| l.surface.clone());
                            }
                        }

                        let mut active_obj_base_z: HashMap<u64, f32> = HashMap::new();
                        for obj in &export_scene3d.objects {
                            if let Some(bz) = export_vp.eval_3d_object_visibility_and_base_z(obj.id, t) {
                                active_obj_base_z.insert(obj.id, bz);
                            }
                        }
                        let mut ext_tex = ExternalTextures3D::default();
                        ext_tex.video_frames = ext_video;
                        for (k, v) in &ext_2d {
                            ext_tex.layer_surfaces.insert(*k, v);
                        }
                        ext_tex.active_obj_base_z = Some(active_obj_base_z);
                        ext_tex.opaque_studio_bg = !export_scene3d.camera.is_front_default() || has_any_anim_frame_clip;
                        ext_tex.interactive_fast = false;
                        ext_tex.quality_aa = aa_3d;

                        let base_z = if clip_surfaces.is_empty() { 0.0 } else { -0.45 };
                        if let Some(ref base_s) = static_base_2d {
                            ext_tex.screen_planes.push(crate::studio3d::ScreenPlane3D {
                                clip_id: None,
                                front: base_s,
                                back: back_screen_surf.as_ref(),
                                mirror_back,
                                back_color: back_screen_color,
                                pos_3d: crate::studio3d::Vec3::new(0.0, 0.0, base_z),
                                rot_3d_deg: crate::studio3d::Vec3::ZERO,
                                scale_3d: crate::studio3d::Vec3::ONE,
                                perspective_3d: false,
                                opacity: 1.0,
                            });
                        }
                        for clip in &export_vp.clips {
                            if let Some(csurf) = clip_surfaces.get(&clip.id) {
                                let local_t = (t - clip.start_secs).max(0.0);
                                let (p3, r3, s3) = clip.eval_transform_3d(local_t);
                                let z_w = export_vp.track_base_z(clip.track_idx) + clip.z_offset + p3[2];
                                ext_tex.screen_planes.push(crate::studio3d::ScreenPlane3D {
                                    clip_id: Some(clip.id),
                                    front: csurf,
                                    back: back_screen_surf.as_ref(),
                                    mirror_back,
                                    back_color: back_screen_color,
                                    pos_3d: crate::studio3d::Vec3::new(p3[0], p3[1], z_w),
                                    rot_3d_deg: crate::studio3d::Vec3::new(r3[0], r3[1], r3[2]),
                                    scale_3d: crate::studio3d::Vec3::new(s3[0], s3[1], s3[2]),
                                    perspective_3d: clip.perspective_3d,
                                    opacity: 1.0,
                                });
                            }
                        }

                        render_scene_3d(&export_scene3d, render_w, render_h, false, &ext_tex)
                    } else {
                        // Pure 2D / Video / Drawing composition path
                        for clip in &export_vp.clips {
                            if clip.is_drawing_overlay() || matches!(clip.source, VideoClipSource::Image(_)) {
                                let track_vis = export_vp.tracks.get(clip.track_idx).map(|tr| tr.visible).unwrap_or(false);
                                let active = track_vis && t >= clip.start_secs - 1e-4 && t < clip.end_secs() + 1e-4;
                                let lname = format!("Draw #{}", clip.id);
                                if let Some(l) = docs_slice[0].layers.iter_mut().find(|l| l.name == lname) {
                                    l.visible = active;
                                }
                            }
                        }
                        for layer in &mut docs_slice[0].layers {
                            if let LayerKind::Video { clip_id } = layer.kind {
                                layer.surface = clip_surfaces
                                    .remove(&clip_id)
                                    .unwrap_or_else(|| Surface::new(doc_w, doc_h));
                            }
                        }
                        let mut out = Surface::new(doc_w, doc_h);
                        crate::engine::Compositor::composite_region(
                            &docs_slice[0].layers,
                            &mut out,
                            crate::engine::IntRect::new(0, 0, doc_w as i32, doc_h as i32),
                            docs_slice[0].overlay.as_ref(),
                        );
                        out
                    };

                    if frame_tx.send((fi, final_frame)).is_err() {
                        break;
                    }
                }
                // Dropping `frame_tx` signals Encode Thread to finalize cleanly!
            });

        self.video_export_job = Some(VideoExportJob {
            path,
            format_label,
            out_w,
            out_h,
            fps,
            dur_secs,
            total_frames,
            next_frame: 0,
            aa_3d,
            include_audio,
            start_instant: start_inst,
            handle: Some(BackgroundExportHandle {
                frames_done,
                cancel,
                done_rx,
            }),
            finished: None,
        });
    }

    /// Cancel an active background export immediately, clean up partial output, and notify the user!
    pub fn cancel_video_export_job(&mut self) {
        if let Some(mut job) = self.video_export_job.take() {
            if let Some(h) = job.handle.take() {
                h.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            self.set_toast("Video export cancelled".into());
        }
    }

    /// Poll atomic progress of the active background Video Export Job (~0% UI CPU, silky 60fps progress bar!).
    fn step_video_export_job(&mut self, ctx: &Context) {
        let active = self
            .video_export_job
            .as_ref()
            .map(|j| j.finished.is_none())
            .unwrap_or(false);
        if !active {
            return;
        }
        let mut toast_msg: Option<String> = None;
        if let Some(job) = self.video_export_job.as_mut() {
            if let Some(ref h) = job.handle {
                job.next_frame = h
                    .frames_done
                    .load(std::sync::atomic::Ordering::Relaxed)
                    .min(job.total_frames);
                match h.done_rx.try_recv() {
                    Ok(Ok((p, bytes, elapsed))) => {
                        toast_msg = Some(format!(
                            "Exported {} ({:.2} MB in {:.1}s)!",
                            p.file_name().and_then(|s| s.to_str()).unwrap_or("video"),
                            bytes as f64 / (1024.0 * 1024.0),
                            elapsed
                        ));
                        job.next_frame = job.total_frames;
                        job.path = p.clone();
                        job.finished = Some(Ok((p, bytes, elapsed)));
                        job.handle = None;
                        ctx.request_repaint();
                    }
                    Ok(Err(e)) => {
                        toast_msg = Some(format!("Video export failed: {e}"));
                        job.finished = Some(Err(e));
                        job.handle = None;
                        ctx.request_repaint();
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        // Gentle 20 Hz UI progress bar poll — zero wasted CPU/GPU!
                        ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        job.finished = Some(Err("Export worker exited unexpectedly".into()));
                        job.handle = None;
                        ctx.request_repaint();
                    }
                }
            }
        }
        if let Some(msg) = toast_msg {
            self.set_toast(msg);
        }
    }

    /// Extrude the currently selected shape from SVG Logo Studio into a live 3D mesh!
    fn extrude_active_svg_to_3d(&mut self) -> Result<String, String> {
        let sel_idx = self.selected_vector_obj;
        let found = self.active_doc().and_then(|doc| {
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
        self.ensure_3d_layer_exists();
        self.scene_3d.add_custom_mesh(label.clone(), mesh, col);
        Ok(format!("Extruded '{label}' from SVG Logo Studio into 3D!"))
    }
}

impl eframe::App for PaintItApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // Classic Unsaved-Changes Close Guard (intercepts OS window X button, Alt+F4, and File -> Exit!)
        if self.auto_screenshot.is_none() && ctx.input(|i| i.viewport().close_requested()) {
            if !self.allow_close && self.has_unsaved_changes() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.show_quit_confirm_dialog = true;
            }
        }

        // Advance active non-blocking Video Export Job (~35ms slice per frame -> smooth loading bar!)
        self.step_video_export_job(ctx);

        let now = ctx.input(|i| i.time);
        let dt = ((now - self.last_time) as f32).clamp(0.001, 0.05);
        self.last_time = now;

        // Smooth viewport zoom/pan easing & live 2D Frame Animation playback (ALWAYS active on the unified canvas!)
        if let Some(doc) = self.active_doc_mut() {
            if doc.viewport.step_animation(dt) {
                ctx.request_repaint();
            }
            if doc.step_animation(dt as f64) {
                ctx.request_repaint();
            }
        }

        // Handle Smart OS file drag-and-drop onto window (Videos, Audio, 3D .obj, GIFs, Images)
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        for path in dropped {
            self.handle_dropped_file(path);
        }

        // Sync dynamic window title reflecting active overlays
        let mut active_badges: Vec<&str> = Vec::new();
        if self.show_2d_workspace {
            active_badges.push("2D");
        }
        if self.show_video_overlay {
            active_badges.push("Video");
        }
        if self.show_3d_overlay {
            active_badges.push("3D");
        }
        if self.show_audio_popout {
            active_badges.push("Audio");
        }
        let mode_str = if active_badges.is_empty() {
            "Canvas".to_string()
        } else {
            active_badges.join("+")
        };
        let desired_title = if let Some(doc) = self.active_doc() {
            let dirty = if doc.dirty_saved { "*" } else { "" };
            format!("{}{} [{mode_str}] — T-CreativeStudio (TPX)", doc.title, dirty)
        } else {
            format!("T-CreativeStudio [{mode_str}] — TPX")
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

        // 1. TOP MENU + DOCUMENT TABS + OVERLAY TRIGGERS (`2D | Video | 3D | Audio`)
        crate::ui::menu_bar::render_top_bars(ctx, self, &mut actions);

        // 2. SIDE PANELS (Left 2D Tool/Brush/Color Dock when `2D` is ON; Right Layers & History Dock!)
        crate::ui::panels::render_side_panels(ctx, self, &mut actions);

        // 2B. INTEGRATED DOCKED INSPECTOR PANEL FOR VIDEO & 3D (Docked inside app UI by default!
        //     Only becomes a floating pop-out window if the user clicks "Pop Out" or drags the header out!)
        let mut video_sigs = Vec::new();
        let mut s3d_sigs = Vec::new();
        let show_docked_vid = self.show_video_overlay && self.dock_video_inspector;
        let show_docked_3d = self.show_3d_overlay && self.dock_3d_inspector;
        let layer_list_for_3d: Vec<(u64, String)> = if self.show_3d_overlay {
            self.active_doc()
                .map(|d| {
                    d.layers
                        .iter()
                        .filter(|l| !l.is_scene3d())
                        .map(|l| (l.id, l.name.clone()))
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };

        if show_docked_vid || show_docked_3d {
            // Pick active docked tab cleanly
            let showing_3d = if show_docked_3d && show_docked_vid {
                self.docked_inspector_focus_3d
            } else {
                show_docked_3d
            };
            let dock_resp = egui::SidePanel::right("tcs_integrated_inspector_dock")
                .resizable(true)
                .default_width(304.0)
                .min_width(256.0)
                .max_width(430.0)
                .show(ctx, |ui| {
                    // Integrated Header Strip (with Tabs when both Video & 3D are ON, plus "Pop Out" / Drag-to-Undock!)
                    let hdr_resp = ui
                        .horizontal(|ui| {
                            if show_docked_vid && show_docked_3d {
                                if ui
                                    .selectable_label(
                                        !self.docked_inspector_focus_3d,
                                        egui::RichText::new("Video Clip")
                                            .strong()
                                            .size(11.0)
                                            .color(egui::Color32::from_rgb(110, 190, 255)),
                                    )
                                    .clicked()
                                {
                                    self.docked_inspector_focus_3d = false;
                                }
                                if ui
                                    .selectable_label(
                                        self.docked_inspector_focus_3d,
                                        egui::RichText::new("3D Studio")
                                            .strong()
                                            .size(11.0)
                                            .color(egui::Color32::from_rgb(205, 130, 255)),
                                    )
                                    .clicked()
                                {
                                    self.docked_inspector_focus_3d = true;
                                }
                            } else if showing_3d {
                                ui.label(
                                    egui::RichText::new("3D Studio")
                                        .strong()
                                        .size(11.5)
                                        .color(egui::Color32::from_rgb(205, 130, 255)),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new("Video Clip Inspector")
                                        .strong()
                                        .size(11.5)
                                        .color(egui::Color32::from_rgb(110, 190, 255)),
                                );
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("Pop Out")
                                    .on_hover_text("Undock this panel into a movable floating window (or drag this header bar out!)")
                                    .clicked()
                                {
                                    if showing_3d {
                                        self.dock_3d_inspector = false;
                                    } else {
                                        self.dock_video_inspector = false;
                                        self.video_ui.show_inspector_window = true;
                                    }
                                }
                            });
                        })
                        .response;

                    // Allow user to literally "pull" the docked inspector out of the UI by dragging its header!
                    let pull = ui.interact(hdr_resp.rect, ui.id().with("tcs_pull_out_hdr"), egui::Sense::drag());
                    if pull.dragged() && pull.drag_delta().length() > 14.0 {
                        if showing_3d {
                            self.dock_3d_inspector = false;
                        } else {
                            self.dock_video_inspector = false;
                            self.video_ui.show_inspector_window = true;
                        }
                    }

                    ui.separator();

                    if showing_3d {
                        let dragging_vid = self.video_ui.dragging_clip_outside_to_3d;
                        crate::ui::studio3d_ui::render_studio_3d_contents(
                            ctx,
                            ui,
                            &mut self.scene_3d,
                            &mut self.studio3d_ui,
                            &self.video_project,
                            &layer_list_for_3d,
                            dragging_vid,
                            &mut s3d_sigs,
                        );
                    } else {
                        crate::ui::video_studio::render_video_clip_inspector_contents(
                            ui,
                            &mut self.video_project,
                            self.show_3d_overlay,
                            &mut self.video_ui,
                            &mut video_sigs,
                        );
                    }
                });

            let _ = dock_resp;
        }

        // 3. ONE MASTER UNIFIED TIMELINE DOCK (2D / Image Tracks + 3D Tracks + Video + Text + Audio!)
        let show_master_timeline =
            self.show_video_overlay || self.show_3d_overlay || self.show_timeline_panel;
        if self.show_timeline_panel {
            self.sync_anim_frames_to_2d_track();
        }
        let mut anim_acts = Vec::new();
        if show_master_timeline {
            let prev_ph = self.video_project.playhead_secs;
            let doc_opt = self.documents.get_mut(self.active_doc_idx);
            crate::ui::video_studio::render_unified_timeline_dock(
                ctx,
                doc_opt,
                &mut self.timeline_ui,
                &mut self.video_project,
                &mut self.scene_3d,
                self.show_timeline_panel,
                self.show_video_overlay,
                self.show_3d_overlay,
                &mut self.audio_engine,
                &mut self.video_ui,
                &mut video_sigs,
                &mut anim_acts,
            );

            // Sync 2D Frame Animation automatically whenever the Master Unified Timeline plays OR scrubs!
            let ph_changed = (self.video_project.playhead_secs - prev_ph).abs() > 1e-5;
            if self.video_project.playing || ph_changed {
                if self.video_project.playing {
                    self.scene_3d.camera_view_overridden = false;
                }
                let ph = self.video_project.playhead_secs;
                self.sync_active_anim_frame_from_playhead(ph);
            }
        }

        // Process 2D Frame Animation actions emitted from the Master Unified Timeline!
        for ta in anim_acts {
            match ta {
                TimelineAction::SwitchFrame(idx) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.switch_frame(idx);
                    }
                }
                TimelineAction::AddBlankFrame => {
                    self.add_new_2d_anim_frame();
                }
                TimelineAction::AddFrameFromBase => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.add_frame_from_base();
                    }
                    self.sync_anim_frames_to_2d_track();
                }
                TimelineAction::AddEmptyTransparentFrame => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        doc.add_empty_transparent_frame();
                    }
                    self.sync_anim_frames_to_2d_track();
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
                    self.duplicate_2d_anim_frame();
                }
                TimelineAction::DeleteFrame(idx) => {
                    self.commit_interactive();
                    let deleted_doc = self.active_doc_mut().and_then(|doc| {
                        let did = doc.id;
                        doc.delete_frame(idx).then_some(did)
                    });
                    if let Some(did) = deleted_doc {
                        // Remove deleted frame's AnimFrame clip and shift subsequent frame_idx down by 1!
                        self.video_project.clips.retain(|c| {
                            !matches!(c.source, VideoClipSource::AnimFrame { doc_id, frame_idx } if doc_id == did && frame_idx == idx)
                        });
                        for c in &mut self.video_project.clips {
                            if let VideoClipSource::AnimFrame { doc_id, frame_idx } = &mut c.source {
                                if *doc_id == did && *frame_idx > idx {
                                    *frame_idx -= 1;
                                    c.name = format!("Frame {}", *frame_idx + 1);
                                }
                            }
                        }
                        self.video_project.revision = self.video_project.revision.wrapping_add(1);
                    }
                    self.sync_anim_frames_to_2d_track();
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
                    self.video_project.playing = !self.video_project.playing;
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

        // 4. SYNC LIVE VIDEO & 3D LAYERS (0ms cached when static!) -> UPLOAD GPU TEXTURES -> UNIFIED CANVAS!
        self.sync_unified_dynamic_layers();
        self.sync_gpu_textures(ctx);
        crate::ui::canvas_view::render_canvas_and_status(ctx, self, &mut actions);

        // 5. OPTIONAL FLOATING WINDOWS (Only shown if explicitly popped out by user, plus Audio Pop-Out!)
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

        // Video Clip Inspector Floating Pop-Out (ONLY when user clicked "Pop Out" / pulled it out!)
        if self.show_video_overlay && !self.dock_video_inspector {
            let mut open_v = self.video_ui.show_inspector_window;
            crate::ui::video_studio::render_video_clip_inspector_floating_window(
                ctx,
                &mut self.video_project,
                self.show_3d_overlay,
                &mut self.video_ui,
                &mut open_v,
                &mut self.dock_video_inspector,
                &mut video_sigs,
            );
            self.video_ui.show_inspector_window = open_v;
            if !open_v {
                // Closing floating pop-out re-docks it cleanly so next time Video is used it's right in the UI!
                self.dock_video_inspector = true;
                self.video_ui.show_inspector_window = true;
            }
        }

        // 3D Studio Floating Pop-Out (ONLY when user clicked "Pop Out" / pulled it out!)
        if self.show_3d_overlay && !self.dock_3d_inspector {
            let dragging_vid = self.video_ui.dragging_clip_outside_to_3d;
            let mut open_3d = self.show_3d_overlay;
            crate::ui::studio3d_ui::render_studio_3d_floating_window(
                ctx,
                &mut self.scene_3d,
                &mut self.studio3d_ui,
                &self.video_project,
                &layer_list_for_3d,
                dragging_vid,
                &mut open_3d,
                &mut self.dock_3d_inspector,
                &mut s3d_sigs,
            );
            self.show_3d_overlay = open_3d;
            if !open_3d {
                self.dock_3d_inspector = true;
            }
        }

        // Audacity-Grade Audio Studio Floating Pop-Out Window!
        let mut audio_sigs = Vec::new();
        if self.show_audio_popout {
            let mut open_audio = self.show_audio_popout;
            crate::ui::audio_studio::render_audio_studio_popout(
                ctx,
                &mut open_audio,
                &mut self.audio_project,
                &mut self.audio_engine,
                &mut self.audio_ui,
                &mut audio_sigs,
            );
            self.show_audio_popout = open_audio;
        }

        // Auto-release WASAPI stream & mixdown buffer once natural EOF is reached (prevents lingering audio thread & RAM!)
        if !self.audio_engine.is_playing() && self.audio_engine.has_active_stream() {
            self.audio_engine.stop();
        }

        // Poll background streaming audio & refresh smoothly ONLY while a scrubbed frame is landing (0% idle CPU!)
        if self.video_project.poll_streaming_audio() {
            ctx.request_repaint();
        }
        if self.video_project.has_pending_streaming_frames() {
            self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
            ctx.request_repaint_after(std::time::Duration::from_millis(24));
        }

        // Handle Video Overlay Signals
        for sig in video_sigs {
            match sig {
                VideoStudioSignal::Toast(m) => self.set_toast(m),
                VideoStudioSignal::AttachClipAsLayer { clip_id, name } => {
                    self.attach_video_clip_as_layer(clip_id, name);
                }
                VideoStudioSignal::RemoveClipLayer(cid) => {
                    self.remove_video_clip_layer(cid);
                }
                VideoStudioSignal::Focus3DObject(oid) => {
                    self.show_3d_overlay = true;
                    self.ensure_3d_layer_exists();
                    self.scene_3d.selected_obj_id = Some(oid);
                    self.active_3d_clip_id = None;
                    self.edit_focus_3d = true;
                    self.docked_inspector_focus_3d = true;
                    self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                }
                VideoStudioSignal::Focus2DClip(cid) => {
                    let is_anim = self
                        .video_project
                        .clips
                        .iter()
                        .find(|c| c.id == cid)
                        .map(|c| c.is_anim_frame().is_some())
                        .unwrap_or(false);
                    if is_anim {
                        // Legacy AnimFrame lives on real doc layers — NEVER lock `active_drawing_clip_id` to it!
                        self.active_drawing_clip_id = None;
                        self.active_fbf_cell = None;
                    } else {
                        self.active_drawing_clip_id = Some(cid);
                    }
                    if self.show_3d_overlay {
                        // When 3D is toggled ON, clicking ANY 2D/Image/Drawing/FBF clip lets you move/rotate/scale it freely in 3D space!
                        // (Picking any 2D paint tool immediately switches focus back to 2D painting!)
                        self.active_3d_clip_id = Some(cid);
                        self.edit_focus_3d = true;
                        self.docked_inspector_focus_3d = false;
                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                    } else {
                        self.edit_focus_3d = false;
                        self.active_3d_clip_id = None;
                        self.focus_paintable_2d_target();
                    }
                }
                VideoStudioSignal::CreateFbfGroupAtPlayhead => {
                    let (dw, dh) = self.active_doc().map(|d| (d.width, d.height)).unwrap_or((1280, 720));
                    let ph = self.video_project.playhead_secs;
                    let cid = self.video_project.create_fbf_group(None, dw, dh, 12.0, ph);
                    self.video_ui.selected_fbf_clip_id = Some(cid);
                    self.video_ui.selected_fbf_cells = vec![0];
                    self.focus_fbf_cell(cid, 0);
                    self.set_toast("Created transparent 2D Frame-by-Frame Animation Group — paint freely, Alt+N adds cels!".into());
                }
                VideoStudioSignal::FbfAddCell { clip_id, after_idx } => {
                    self.flush_active_fbf_cell();
                    let (dw, dh) = self.active_doc().map(|d| (d.width, d.height)).unwrap_or((1280, 720));
                    if let Some((new_idx, abs_t)) = self.video_project.fbf_add_blank_cell(clip_id, after_idx, dw, dh) {
                        self.video_project.playhead_secs = abs_t + 1e-4;
                        self.video_ui.selected_fbf_clip_id = Some(clip_id);
                        self.video_ui.selected_fbf_cells = vec![new_idx];
                        self.focus_fbf_cell(clip_id, new_idx);
                        self.set_toast(format!("Added transparent FBF Cel #{}", new_idx + 1));
                    }
                }
                VideoStudioSignal::FbfDuplicateCell { clip_id, cell_idx } => {
                    self.flush_active_fbf_cell();
                    if let Some((new_idx, abs_t)) = self.video_project.fbf_duplicate_cell(clip_id, cell_idx) {
                        self.video_project.playhead_secs = abs_t + 1e-4;
                        self.video_ui.selected_fbf_clip_id = Some(clip_id);
                        self.video_ui.selected_fbf_cells = vec![new_idx];
                        self.focus_fbf_cell(clip_id, new_idx);
                        self.set_toast(format!("Duplicated FBF Cel -> #{}", new_idx + 1));
                    }
                }
                VideoStudioSignal::FbfDeleteCells { clip_id, indices } => {
                    let count = indices.len();
                    let (changed, group_deleted) = self.video_project.fbf_delete_cells(clip_id, &indices);
                    if changed {
                        if group_deleted {
                            self.video_ui.selected_fbf_clip_id = None;
                            self.video_ui.selected_fbf_cells.clear();
                            if self.active_drawing_clip_id == Some(clip_id) {
                                self.active_drawing_clip_id = None;
                            }
                            self.active_fbf_cell = None;
                            self.remove_video_clip_layer(clip_id);
                            self.set_toast("Deleted FBF Animation Group".into());
                        } else {
                            let max_i = self
                                .video_project
                                .clips
                                .iter()
                                .find(|c| c.id == clip_id)
                                .and_then(|c| c.fbf_group().map(|g| g.cells.len().saturating_sub(1)))
                                .unwrap_or(0);
                            let next_i = indices.iter().copied().min().unwrap_or(0).min(max_i);
                            self.video_ui.selected_fbf_cells = vec![next_i];
                            self.focus_fbf_cell(clip_id, next_i);
                            self.set_toast(format!("Deleted {count} FBF frame{}", if count == 1 { "" } else { "s" }));
                        }
                    }
                }
                VideoStudioSignal::FbfExtractCellsToImages {
                    clip_id,
                    indices,
                    remove_from_group,
                } => {
                    self.flush_active_fbf_cell();
                    let ids = self
                        .video_project
                        .fbf_extract_cells_to_image_clips(clip_id, &indices, remove_from_group);
                    if !ids.is_empty() {
                        self.video_ui.selected_fbf_clip_id = None;
                        self.video_ui.selected_fbf_cells.clear();
                        self.active_fbf_cell = None;
                        self.set_toast(format!(
                            "Pulled {} cel{} out to 2D / Image track!",
                            ids.len(),
                            if ids.len() == 1 { "" } else { "s" }
                        ));
                    }
                }
                VideoStudioSignal::FbfSelectCell { clip_id, cell_idx } => {
                    self.focus_fbf_cell(clip_id, cell_idx);
                }
                VideoStudioSignal::FbfAbsorbImageClip {
                    fbf_clip_id,
                    img_clip_id,
                } => {
                    self.flush_active_fbf_cell();
                    if let Some((idx, abs_t)) = self.video_project.fbf_absorb_image_clip(fbf_clip_id, img_clip_id, None) {
                        self.remove_video_clip_layer(img_clip_id);
                        self.video_project.playhead_secs = abs_t + 1e-4;
                        self.video_ui.selected_fbf_clip_id = Some(fbf_clip_id);
                        self.video_ui.selected_fbf_cells = vec![idx];
                        self.focus_fbf_cell(fbf_clip_id, idx);
                        self.set_toast(format!("Pulled image into FBF group as Cel #{}!", idx + 1));
                    }
                }
                VideoStudioSignal::DeleteLegacyAnimFrame { doc_id, frame_idx } => {
                    self.delete_legacy_anim_frame(doc_id, frame_idx);
                }
                VideoStudioSignal::FocusVideoClip(cid) => {
                    self.docked_inspector_focus_3d = false;
                    if self.show_3d_overlay {
                        self.active_3d_clip_id = Some(cid);
                        self.edit_focus_3d = true;
                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                    } else {
                        self.edit_focus_3d = false;
                        self.active_3d_clip_id = None;
                    }
                }
                VideoStudioSignal::SwitchToAnimFrame(fi) => {
                    self.commit_interactive();
                    if let Some(doc) = self.active_doc_mut() {
                        if fi < doc.animation.frames.len() && fi != doc.animation.current_frame {
                            doc.switch_frame(fi);
                        }
                    }
                }
                VideoStudioSignal::CreateDrawingOverlayAtPlayhead => {
                    self.create_drawing_overlay_at_playhead();
                }
                VideoStudioSignal::OpenClipInAudioPopout {
                    clip_id,
                    name,
                    samples,
                    sample_rate,
                } => {
                    let ready = if sample_rate != self.audio_project.sample_rate && sample_rate > 0 {
                        crate::audio::resample_speed(
                            &samples,
                            sample_rate as f32 / self.audio_project.sample_rate as f32,
                        )
                    } else {
                        samples
                    };
                    // Isolate to a single clean track so old unrelated Audio Studio tracks don't get mixed
                    // back into this timeline clip on "Apply Changes Back"!
                    self.audio_project.push_undo();
                    self.audio_project.tracks.truncate(1);
                    if self.audio_project.tracks.is_empty() {
                        self.audio_project.add_track(Some("Audio 1".into()));
                    }
                    if let Some(tr) = self.audio_project.tracks.get_mut(0) {
                        tr.clips.clear();
                        tr.mute = false;
                        tr.solo = false;
                        tr.gain_db = 0.0;
                        tr.pan = 0.0;
                    }
                    self.audio_project.add_clip_to_track(0, name.clone(), 0.0, ready);
                    self.audio_project.selected_track = 0;
                    self.audio_project.playhead_secs = 0.0;
                    self.audio_ui.linked_timeline_clip_id = Some(clip_id);
                    self.show_audio_popout = true;
                    self.set_toast(format!(
                        "Opened '{name}' in Audio Studio Pop-Out! Apply Noise Reduction/EQ, then click 'Apply Changes Back'!"
                    ));
                }
                VideoStudioSignal::BindVideoClipTo3D {
                    clip_id,
                    target_obj_id,
                    drop_screen_pos,
                } => {
                    self.show_3d_overlay = true;
                    self.ensure_3d_layer_exists();
                    let resolved_id = target_obj_id.or_else(|| {
                        let pos = drop_screen_pos?;
                        let rect = self.last_canvas_screen_rect?;
                        if rect.contains(pos) {
                            let nx = ((pos.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
                            let ny = ((pos.y - rect.min.y) / rect.height().max(1.0)).clamp(0.0, 1.0);
                            let aspect = rect.width() / rect.height().max(1.0);
                            raycast_scene(&self.scene_3d, nx, ny, aspect).map(|h| h.object_id)
                        } else {
                            None
                        }
                    });
                    let obj_opt = if let Some(oid) = resolved_id {
                        self.scene_3d.selected_obj_id = Some(oid);
                        self.scene_3d.objects.iter_mut().find(|o| o.id == oid)
                    } else {
                        self.scene_3d.selected_object_mut()
                    };
                    if let Some(obj) = obj_opt {
                        obj.material.texture_source = TextureSource3D::LiveVideoClip(clip_id);
                        obj.material.base_color = ColorRgba::WHITE;
                        obj.material.uv_scale = 1.0;
                        let oname = obj.name.clone();
                        self.scene_3d.revision = self.scene_3d.revision.wrapping_add(1);
                        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                        self.set_toast(format!(
                            "Mapped live video directly onto 3D '{oname}'! Press Play to watch it play on the 3D surface!"
                        ));
                    } else {
                        self.set_toast("Add a 3D object first, then drag the video onto it!".into());
                    }
                }
                VideoStudioSignal::ExportUnifiedVideo => {
                    self.export_unified_video();
                }
                VideoStudioSignal::FreezeUnifiedFrameToLayer => {
                    // Render a clean GIZMO-FREE snapshot of the current unified frame and add it as a proper
                    // timeline `Image` clip on a `2D / Image` track (NEVER an opaque raster layer on top of `3D Scene`!).
                    let saved_3d_ov = self.show_3d_overlay;
                    let saved_flat = self.flat_edit_2d;
                    self.show_3d_overlay = false;
                    self.flat_edit_2d = false;
                    self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                    self.sync_unified_dynamic_layers();
                    let snap = self.documents.get_mut(self.active_doc_idx).map(|doc| {
                        doc.update_composite();
                        doc.composite.clone()
                    });
                    self.show_3d_overlay = saved_3d_ov;
                    self.flat_edit_2d = saved_flat;
                    self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                    if let Some(snap_surf) = snap {
                        let ph = self.video_project.playhead_secs;
                        let dur = 2.0;
                        let tr = self.video_project.find_non_overlapping_track(
                            VideoTrackKind::Drawing2D,
                            ph,
                            ph + dur,
                            0,
                        );
                        let clip = VideoClip::new(
                            0,
                            format!("Frozen @{ph:.2}s"),
                            tr,
                            ph,
                            dur,
                            VideoClipSource::Image(Arc::new(snap_surf)),
                        );
                        let cid = self.video_project.add_clip(clip);
                        self.video_project.selected_clip_id = Some(cid);
                        self.set_toast("Captured clean Freeze Frame onto a 2D / Image Timeline Track!".into());
                    }
                }
            }
        }

        // Handle 3D Overlay Signals
        for sig in s3d_sigs {
            match sig {
                Studio3DSignal::Toast(m) => self.set_toast(m),
                Studio3DSignal::OpenTextureIn2D {
                    obj_id,
                    obj_name,
                    texture,
                } => {
                    let title = format!("3D Tex: {obj_name}");
                    let mut doc = Document::from_surface(title.clone(), texture, None);
                    doc.history_settings = self.config.history_settings.clone();
                    let doc_id = doc.id;
                    self.documents.push(doc);
                    self.active_doc_idx = self.documents.len() - 1;
                    if let Some(o) = self.scene_3d.objects.iter_mut().find(|o| o.id == obj_id) {
                        o.linked_doc_id = Some(doc_id);
                    }
                    self.show_2d_workspace = true;
                    self.edit_focus_3d = false;
                    self.set_toast(format!(
                        "Opened '{title}' in a linked 2D tab! Paint freely, then click 'Sync 2D' in 3D Studio!"
                    ));
                }
                Studio3DSignal::SyncLinkedTexturesFrom2D => {
                    let n = self.sync_linked_3d_textures();
                    self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                    self.set_toast(if n > 0 {
                        format!("Synced {n} linked 2D texture(s) onto live 3D scene!")
                    } else {
                        "No linked 2D texture tabs open yet — click 'Edit Tex in 2D' on a 3D object!".into()
                    });
                }
                Studio3DSignal::ExtrudeActiveSvgLogo => match self.extrude_active_svg_to_3d() {
                    Ok(m) => {
                        if let Some(last) = self.scene_3d.objects.last() {
                            let oid = last.id;
                            let oname = last.name.clone();
                            let ph = self.video_project.playhead_secs;
                            self.video_project.ensure_3d_object_clip(oid, oname, ph, 4.0);
                        }
                        self.edit_focus_3d = true;
                        self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                        self.set_toast(m);
                    }
                    Err(e) => self.set_toast(e),
                },
                Studio3DSignal::Select3DLayerInDoc => {
                    self.ensure_3d_layer_exists();
                    self.edit_focus_3d = true;
                    self.set_toast("3D Focus ON — drag Move/Rotate/Scale Gizmos or RMB Orbit 360° around your 2D Screen!".into());
                }
                Studio3DSignal::ObjectAdded { obj_id, name } => {
                    let ph = self.video_project.playhead_secs;
                    self.video_project.ensure_3d_object_clip(obj_id, name, ph, 4.0);
                    self.edit_focus_3d = true;
                    self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                }
                Studio3DSignal::ObjectDeleted(oid) => {
                    self.video_project.clips.retain(|c| c.is_3d_object_ref() != Some(oid));
                    self.video_project.revision = self.video_project.revision.wrapping_add(1);
                    self.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                }
            }
        }

        // Handle Audio Studio Pop-Out Signals
        for sig in audio_sigs {
            match sig {
                AudioStudioSignal::Toast(m) => self.set_toast(m),
                AudioStudioSignal::SendMixToVideo {
                    name,
                    samples,
                    sample_rate,
                } => {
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
                    self.show_video_overlay = true;
                    self.set_toast(format!("Sent Audio Mix ({dur:.1}s) onto Video Timeline!"));
                }
                AudioStudioSignal::ApplyBackToTimelineClip {
                    clip_id,
                    samples,
                    sample_rate,
                } => {
                    let dur = (samples.len() as f64 / sample_rate.max(1) as f64).max(0.1);
                    let peaks = Arc::new(AudioClip::build_peaks(&samples));
                    let s_arc = Arc::new(samples);
                    if let Some(clip) = self.video_project.clips.iter_mut().find(|c| c.id == clip_id) {
                        match &mut clip.source {
                            VideoClipSource::AudioOnly {
                                samples: dst_s,
                                sample_rate: dst_sr,
                                peaks: dst_p,
                            } => {
                                *dst_s = s_arc;
                                *dst_sr = sample_rate;
                                *dst_p = peaks;
                                clip.duration_secs = dur;
                            }
                            _ => {
                                clip.embedded_audio = Some((s_arc, sample_rate));
                            }
                        }
                        self.video_project.revision = self.video_project.revision.wrapping_add(1);
                        self.set_toast("Applied cleaned Audio Studio DSP directly back onto Timeline Clip!".into());
                    }
                }
            }
        }

        // Shared Dialogs & Fuzzy Command Palette (Ctrl+K)
        crate::ui::dialogs::render_dialogs(ctx, self, &mut actions);
        crate::ui::command_palette::render_command_palette(ctx, self, &mut actions);

        if !actions.is_empty() {
            self.process_actions(ctx, actions);
            self.sync_unified_dynamic_layers();
            self.sync_gpu_textures(ctx);
        }

        // Optional automated screenshot capture (`--screenshot <path>`)
        if self.auto_screenshot.is_some() {
            self.frame_count += 1;
            if self.frame_count == 15 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            } else if self.frame_count < 15 {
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
                    self.allow_close = true;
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
