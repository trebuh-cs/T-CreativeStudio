use std::sync::Arc;

use egui::{
    pos2, vec2, Color32, ComboBox, Context, CornerRadius, DragValue, Rect, RichText,
    ScrollArea, Sense, Stroke, Window,
};

use crate::audio::{load_audio_file, AudioClip, LiveAudioEngine};
use crate::engine::{keyframes::CurveEasing, BlendMode, ColorRgba, Document, PlaybackMode};
use crate::studio3d::Scene3D;
use crate::tools::text::system_fonts;
use crate::video::{
    io as video_io, ClipAnimKind, ClipMaskShape, EasingKind, TextAnimKind, VideoAdjustments,
    VideoClip, VideoClipSource, VideoEffectKind, VideoFilterKind, VideoProject, VideoTextData,
    VideoTrackKind,
};

use super::curve_editor::render_curve_editor;
use super::timeline::{TimelineAction, TimelineUiState};
use super::{draw_checkerboard, TPX_EMERALD, TPX_MINT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoInspectorTab {
    Transform,
    Keyframes,
    Animation,
    Text,
    Adjust,
    Effects,
    Audio,
    MaskChroma,
}

impl VideoInspectorTab {
    pub const ALL: [Self; 8] = [
        Self::Transform,
        Self::Keyframes,
        Self::Animation,
        Self::Text,
        Self::Adjust,
        Self::Effects,
        Self::Audio,
        Self::MaskChroma,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Transform => "Transform",
            Self::Keyframes => "Keyframes",
            Self::Animation => "In/Out",
            Self::Text => "Text",
            Self::Adjust => "Color",
            Self::Effects => "Effects",
            Self::Audio => "Audio",
            Self::MaskChroma => "Mask/Key",
        }
    }
}

pub enum VideoStudioSignal {
    Toast(String),
    /// Add a newly created Video/Text/Drawing clip as a live layer in the active 2D Document!
    AttachClipAsLayer { clip_id: u64, name: String },
    /// Remove any layer referencing a deleted clip
    RemoveClipLayer(u64),
    /// Open audio clip inside the floating Audacity Pop-Out Window!
    OpenClipInAudioPopout {
        clip_id: u64,
        name: String,
        samples: Vec<(f32, f32)>,
        sample_rate: u32,
    },
    /// User dragged a video clip from the timeline and dropped it directly onto the 3D scene / object!
    BindVideoClipTo3D { clip_id: u64, target_obj_id: Option<u64>, drop_screen_pos: Option<egui::Pos2> },
    /// User clicked a 3D object stretch on the unified timeline -> switch edit focus to that 3D Object!
    Focus3DObject(u64),
    /// User clicked a 2D Drawing / Image / AnimFrame clip on the unified timeline -> focus 2D (or 3D gizmo when 3D is ON)!
    Focus2DClip(u64),
    /// User clicked a Video / Text clip on the unified timeline -> focus Video Clip Inspector (and 3D gizmo when 3D is ON)!
    FocusVideoClip(u64),
    /// User clicked an `AnimFrame` clip -> switch active 2D animation frame!
    SwitchToAnimFrame(usize),
    /// User clicked "+ Draw Frame" -> create a 1-frame transparent drawing overlay at playhead!
    CreateDrawingOverlayAtPlayhead,
    /// User clicked "+ 2D Anim" -> create a new transparent multi-cel 2D Frame-by-Frame Animation Group on a `2D Anim (FBF)` track!
    CreateFbfGroupAtPlayhead,
    /// Add a blank transparent cel right after `after_idx` inside an FBF group.
    FbfAddCell { clip_id: u64, after_idx: usize },
    /// Duplicate `cell_idx` inside an FBF group.
    FbfDuplicateCell { clip_id: u64, cell_idx: usize },
    /// Delete selected cel(s) inside an FBF group (or whole group if empty).
    FbfDeleteCells { clip_id: u64, indices: Vec<usize> },
    /// Extract selected cel(s) out of an FBF group as independent `Image` clips on a `2D / Image` track!
    FbfExtractCellsToImages { clip_id: u64, indices: Vec<usize>, remove_from_group: bool },
    /// User clicked a specific cel inside an FBF group -> focus & jump playhead for instant drawing!
    FbfSelectCell { clip_id: u64, cell_idx: usize },
    /// User dragged an Image or DrawingOverlay clip onto an FBF group -> absorb it as a cel!
    FbfAbsorbImageClip { fbf_clip_id: u64, img_clip_id: u64 },
    /// Delete a legacy document AnimFrame cleanly (removes both clip and underlying document frame!).
    DeleteLegacyAnimFrame { doc_id: u64, frame_idx: usize },
    /// Request exporting the full unified canvas (2D + Animation + Video + 3D + Audio) to video!
    ExportUnifiedVideo,
    /// Stamp the current unified composite frame into a new 2D painting layer!
    FreezeUnifiedFrameToLayer,
}

pub struct VideoStudioUiState {
    pub inspector_tab: VideoInspectorTab,
    pub show_inspector_window: bool,
    pub show_curve_drawer: bool,
    pub last_tick_time: f64,
    pub default_kf_easing: CurveEasing,
    /// Explicit user-controlled height of the bottom Unified Timeline dock (prevents egui's auto-shrink feedback loop!).
    pub panel_height: f32,
    /// Vertical scroll offset (px) for the track stack (controlled via Vertical Scrollbar or Shift+Wheel).
    pub track_scroll_y: f32,
    pub dragging_h_scroll: Option<(f32, f64)>, // (start_mouse_x, start_scroll_secs)
    pub dragging_v_scroll: Option<(f32, f32)>, // (start_mouse_y, start_scroll_y)
    /// When dragging a clip in the timeline; if dragged ABOVE the timeline dock onto the canvas/3D panel,
    /// switches into "Drag Video Clip -> 3D Cube" payload mode!
    pub dragging_clip: Option<(u64, f64, usize)>, // (clip_id, grab_offset_secs, orig_track)
    pub dragging_clip_outside_to_3d: Option<u64>,
    /// Live CapCut drop target preview: `(insert_new_track_at, target_track_idx, start_secs, dur_secs, kind)`
    pub drop_preview: Option<(Option<usize>, Option<usize>, f64, f64, VideoTrackKind)>,
    /// Highlighted FBF group target when dragging an Image / Drawing clip onto an FBF group to absorb it!
    pub absorb_target_fbf: Option<u64>,
    /// Bright vertical magnetic snap guide timestamp while dragging/trimming!
    pub snap_guide_secs: Option<f64>,
    pub trimming_left: Option<(u64, f64, f64, f64)>,
    pub trimming_right: Option<(u64, f64)>,
    pub dragging_keyframe: Option<(u64, usize)>,    // (clip_id, kf_idx)
    pub dragging_3d_kf: Option<(u64, usize)>,       // (obj_id, kf_idx)
    pub dragging_cam_kf: Option<usize>,             // cam kf_idx
    pub selected_3d_kf: Option<(u64, usize)>,       // (obj_id, kf_idx)
    pub selected_cam_kf: Option<usize>,             // cam kf_idx
    /// Selected cel indices inside an FBF Group clip (supports single click + Ctrl/Shift multi-select!)
    pub selected_fbf_clip_id: Option<u64>,
    pub selected_fbf_cells: Vec<usize>,
    pub fbf_select_anchor: Option<usize>,
    pub hovered_track_kind: Option<VideoTrackKind>,
    pub panel_hovered: bool,
}

impl Default for VideoStudioUiState {
    fn default() -> Self {
        Self {
            inspector_tab: VideoInspectorTab::Transform,
            show_inspector_window: true,
            show_curve_drawer: false,
            last_tick_time: 0.0,
            default_kf_easing: CurveEasing::EaseInOut,
            panel_height: 268.0,
            track_scroll_y: 0.0,
            dragging_h_scroll: None,
            dragging_v_scroll: None,
            dragging_clip: None,
            dragging_clip_outside_to_3d: None,
            drop_preview: None,
            absorb_target_fbf: None,
            snap_guide_secs: None,
            trimming_left: None,
            trimming_right: None,
            dragging_keyframe: None,
            dragging_3d_kf: None,
            dragging_cam_kf: None,
            selected_3d_kf: None,
            selected_cam_kf: None,
            selected_fbf_clip_id: None,
            selected_fbf_cells: Vec::new(),
            fbf_select_anchor: None,
            hovered_track_kind: None,
            panel_hovered: false,
        }
    }
}

fn fmt_vid_time(s: f64) -> String {
    let s = s.max(0.0);
    let m = (s / 60.0).floor() as u32;
    let rem = s - m as f64 * 60.0;
    format!("{m:02}:{rem:05.2}")
}

/// **ONE Master Unified Timeline Dock** combining:
/// 1. **2D Frame-by-Frame Animation Cel Filmstrip** (GPU thumbs, Onion Skin, Base Plate, FPS, Loop/PingPong)
/// 2. **3D Scene Object & Camera Keyframe Lanes** (clickable/draggable diamonds, `+KF`, `360°`, `Bob`, Bezier Curves)
/// 3. **Unlimited Stacked Video / Text / Audio Tracks** (native MP4/MKV import, split, trim, drag video onto 3D Cube!)
/// 4. **Inline Cubic-Bezier Curve Drawer** for ANY selected Video or 3D keyframe!
#[allow(clippy::too_many_arguments)]
pub fn render_unified_timeline_dock(
    ctx: &Context,
    mut doc: Option<&mut Document>,
    timeline_thumbs: &mut TimelineUiState,
    project: &mut VideoProject,
    scene_3d: &mut Scene3D,
    show_2d_anim: bool,
    show_video: bool,
    show_3d: bool,
    audio_engine: &mut LiveAudioEngine,
    state: &mut VideoStudioUiState,
    signals: &mut Vec<VideoStudioSignal>,
    anim_actions: &mut Vec<TimelineAction>,
) {
    let now = ctx.input(|i| i.time);
    let dt = if state.last_tick_time > 0.0 {
        (now - state.last_tick_time).clamp(0.0, 0.1)
    } else {
        0.0
    };
    state.last_tick_time = now;

    // Sync GPU frame thumbnails when 2D animation lane is visible
    let has_anim_frames = doc.as_ref().map(|d| d.animation.frames.len() > 1).unwrap_or(false);
    let show_anim_lane = show_2d_anim || has_anim_frames;
    if show_anim_lane {
        if let Some(d) = doc.as_deref() {
            timeline_thumbs.sync_thumbs(ctx, d);
        }
    }

    // Compute unified duration across 2D Animation + Video Clips + 3D Keyframes
    let anim_dur = doc
        .as_ref()
        .map(|d| d.animation.frames.len() as f64 / d.animation.fps.max(1.0) as f64)
        .unwrap_or(0.0);
    let s3d_dur = scene_3d
        .objects
        .iter()
        .flat_map(|o| o.keyframes.iter().map(|k| k.time_secs))
        .chain(scene_3d.camera.keyframes.iter().map(|k| k.time_secs))
        .fold(0.0f64, f64::max);
    let unified_dur = project
        .total_duration_secs()
        .max(anim_dur)
        .max(s3d_dur)
        .max(6.0);

    // Advance unified playhead when playing (drives 2D Anim + Video + 3D + Audio together!)
    if project.playing {
        if audio_engine.is_playing() {
            project.playhead_secs = audio_engine.current_time_secs();
        } else {
            project.playhead_secs += dt;
        }
        let loop_anim = doc
            .as_ref()
            .map(|d| d.animation.playback_mode != PlaybackMode::Once)
            .unwrap_or(false);
        if project.playhead_secs >= unified_dur {
            project.playhead_secs = 0.0;
            if !loop_anim || show_video {
                project.playing = false;
                audio_engine.stop();
            } else {
                ctx.request_repaint();
            }
        } else {
            ctx.request_repaint();
        }
    }

    let max_panel_h = (ctx.screen_rect().height() * 0.68).clamp(240.0, 680.0);
    state.panel_height = state.panel_height.clamp(175.0, max_panel_h);

    let dock_resp = egui::TopBottomPanel::bottom("tcs_unified_video_timeline")
        .resizable(false)
        .exact_height(state.panel_height)
        .frame(
            egui::Frame::side_top_panel(ctx.style().as_ref())
                .inner_margin(egui::Margin {
                    left: 8,
                    right: 8,
                    top: 2,
                    bottom: 5,
                }),
        )
        .show(ctx, |ui| {
            // 0. ROCK-SOLID CUSTOM TOP RESIZE GRIP BAR (100% drift-free — NEVER shrinks on mouse move!)
            let (grip_rect, grip_resp) =
                ui.allocate_exact_size(vec2(ui.available_width(), 6.0), Sense::drag());
            if grip_resp.hovered() || grip_resp.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
            if grip_resp.dragged() {
                let dy = grip_resp.drag_delta().y;
                if dy.abs() > 0.01 {
                    state.panel_height = (state.panel_height - dy).clamp(175.0, max_panel_h);
                }
            }
            let grip_col = if grip_resp.dragged() {
                TPX_EMERALD
            } else if grip_resp.hovered() {
                TPX_MINT
            } else {
                Color32::from_rgb(56, 68, 66)
            };
            let pill = Rect::from_center_size(grip_rect.center(), vec2(44.0, 2.5));
            ui.painter().rect_filled(pill, 2.0, grip_col);

            // 1. MASTER UNIFIED TRANSPORT + MEDIA + ANIMATION + TRACKS + CURVES BAR
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 3.0);

                ui.label(
                    RichText::new("UNIFIED TIMELINE")
                        .strong()
                        .size(10.5)
                        .color(TPX_EMERALD),
                );
                ui.separator();

                if ui.small_button("|<").on_hover_text("Jump to 0:00").clicked() {
                    project.playhead_secs = 0.0;
                    project.playing = false;
                    audio_engine.stop();
                    scene_3d.camera_view_overridden = false;
                    project.revision = project.revision.wrapping_add(1);
                    if show_anim_lane {
                        anim_actions.push(TimelineAction::SwitchFrame(0));
                    }
                }
                if ui.small_button("<1f").on_hover_text("Step Back 1 Frame").clicked() {
                    let step_fps = if show_anim_lane && !show_video {
                        doc.as_ref().map(|d| d.animation.fps.max(1.0) as f64).unwrap_or(project.fps as f64)
                    } else {
                        project.fps as f64
                    };
                    project.playing = false;
                    audio_engine.stop();
                    scene_3d.camera_view_overridden = false;
                    project.playhead_secs = (project.playhead_secs - 1.0 / step_fps).max(0.0);
                    project.revision = project.revision.wrapping_add(1);
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if project.playing { "|| Pause" } else { "> Play" })
                                .strong()
                                .size(11.0)
                                .color(if project.playing {
                                    Color32::from_rgb(12, 20, 16)
                                } else {
                                    TPX_EMERALD
                                }),
                        )
                        .fill(if project.playing {
                            TPX_EMERALD
                        } else {
                            Color32::from_rgb(26, 38, 34)
                        }),
                    )
                    .clicked()
                {
                    if project.playing {
                        project.playing = false;
                        audio_engine.stop();
                    } else {
                        if project.playhead_secs >= unified_dur - 0.05 {
                            project.playhead_secs = 0.0;
                        }
                        project.playing = true;
                        let mix = project.mixdown_audio(project.playhead_secs, unified_dur, 44100);
                        if mix.iter().any(|&(l, r)| l.abs() > 1e-4 || r.abs() > 1e-4) {
                            let _ = audio_engine.play(mix, 44100, project.playhead_secs);
                        }
                    }
                }
                if ui.small_button("1f>").on_hover_text("Step Forward 1 Frame").clicked() {
                    let step_fps = if show_anim_lane && !show_video {
                        doc.as_ref().map(|d| d.animation.fps.max(1.0) as f64).unwrap_or(project.fps as f64)
                    } else {
                        project.fps as f64
                    };
                    project.playing = false;
                    audio_engine.stop();
                    scene_3d.camera_view_overridden = false;
                    project.playhead_secs += 1.0 / step_fps;
                    project.revision = project.revision.wrapping_add(1);
                }

                let cur_f_str = doc
                    .as_ref()
                    .map(|d| format!(" · F{}/{}", d.animation.current_frame + 1, d.animation.frames.len()))
                    .unwrap_or_default();
                ui.label(
                    RichText::new(format!(
                        "{} / {}{}",
                        fmt_vid_time(project.playhead_secs),
                        fmt_vid_time(unified_dur),
                        cur_f_str
                    ))
                    .monospace()
                    .strong()
                    .size(11.0)
                    .color(TPX_EMERALD),
                );

                ui.separator();

                if show_video || show_anim_lane || show_3d {
                    // Instant Streaming Video/Img Import (< 30ms for 1-minute+ MP4/MKV!)
                    if ui
                        .small_button(RichText::new("+ Video/Img").color(Color32::from_rgb(110, 190, 255)))
                        .on_hover_text("Import MP4, MKV, MOV, AVI, GIF or Image INSTANTLY (streaming native decoder, ZERO FFmpeg!)")
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("T-CreativeStudio — Import Video (MP4/MKV/MOV/AVI/GIF) or Image")
                            .add_filter("Media", &["mp4", "mkv", "mov", "m4v", "webm", "wmv", "avi", "gif", "png", "jpg", "jpeg", "webp"])
                            .pick_file()
                        {
                            let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Clip").to_string();
                            let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
                            let is_streamable = matches!(ext.as_str(), "mp4" | "mkv" | "mov" | "m4v" | "webm" | "wmv");
                            if is_streamable {
                                match crate::video::streaming::StreamingVideoHandle::open_native(&path) {
                                    Ok(handle) => {
                                        let dur = handle.duration_secs.max(0.5);
                                        let fps = handle.fps;
                                        let start = project.playhead_secs;
                                        let tr = project.find_non_overlapping_track(VideoTrackKind::Video, start, start + dur, 0);
                                        let clip = VideoClip::new(0, name.clone(), tr, start, dur, VideoClipSource::StreamingVideo(handle));
                                        let cid = project.add_clip(clip);
                                        signals.push(VideoStudioSignal::AttachClipAsLayer { clip_id: cid, name: name.clone() });
                                        signals.push(VideoStudioSignal::FocusVideoClip(cid));
                                        signals.push(VideoStudioSignal::Toast(format!("Opened '{name}' ({dur:.1}s @ {fps:.0}fps) instantly!")));
                                    }
                                    Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                                }
                            } else {
                                match video_io::import_video_file(&path, 240) {
                                    Ok((frames, fps, audio)) => {
                                        let is_still = frames.len() == 1;
                                        let dur = if is_still { 4.0 } else { (frames.len() as f64 / fps.max(1.0) as f64).max(0.5) };
                                        let start = project.playhead_secs;
                                        let tk = if is_still { VideoTrackKind::Drawing2D } else { VideoTrackKind::Video };
                                        let tr = project.find_non_overlapping_track(tk, start, start + dur, 0);
                                        let src = if is_still {
                                            VideoClipSource::Image(Arc::new(frames.into_iter().next().unwrap()))
                                        } else {
                                            VideoClipSource::FrameSequence { frames: Arc::new(frames), source_fps: fps }
                                        };
                                        let mut clip = VideoClip::new(0, name.clone(), tr, start, dur, src);
                                        if let Some((samps, sr)) = audio {
                                            clip.embedded_audio = Some((Arc::new(samps), sr));
                                        }
                                        let cid = project.add_clip(clip);
                                        signals.push(VideoStudioSignal::AttachClipAsLayer { clip_id: cid, name: name.clone() });
                                        if is_still {
                                            signals.push(VideoStudioSignal::Focus2DClip(cid));
                                        } else {
                                            signals.push(VideoStudioSignal::FocusVideoClip(cid));
                                        }
                                        signals.push(VideoStudioSignal::Toast(format!("Imported '{name}' ({dur:.1}s)!")));
                                    }
                                    Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                                }
                            }
                        }
                    }

                    if ui
                        .small_button(RichText::new("+ Draw Cel").color(TPX_EMERALD))
                        .on_hover_text("Create a 1-frame transparent drawing overlay at playhead (pull edges wider in timeline to show longer!)")
                        .clicked()
                    {
                        signals.push(VideoStudioSignal::CreateDrawingOverlayAtPlayhead);
                    }

                    if ui
                        .small_button(RichText::new("+ 2D Anim").strong().color(Color32::from_rgb(48, 228, 210)))
                        .on_hover_text("Create a new transparent 2D Frame-by-Frame Animation Group on a 2D Anim track (movable in 2D & 3D!)")
                        .clicked()
                    {
                        signals.push(VideoStudioSignal::CreateFbfGroupAtPlayhead);
                    }

                    if ui
                        .small_button(RichText::new("+ Audio").color(TPX_MINT))
                        .on_hover_text("Import WAV/MP3/OGG/FLAC/M4A onto an Audio Track")
                        .clicked()
                    {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("T-CreativeStudio — Import Audio")
                            .add_filter("Audio", &["wav", "mp3", "ogg", "flac", "m4a", "aac"])
                            .pick_file()
                        {
                            let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Audio").to_string();
                            match load_audio_file(&path, 44100) {
                                Ok((samples, sr)) => {
                                    let dur = (samples.len() as f64 / sr as f64).max(0.2);
                                    let peaks = Arc::new(AudioClip::build_peaks(&samples));
                                    let start = project.playhead_secs;
                                    let atrack = project.find_non_overlapping_track(VideoTrackKind::Audio, start, start + dur, 0);
                                    let clip = VideoClip::new(
                                        0,
                                        name.clone(),
                                        atrack,
                                        start,
                                        dur,
                                        VideoClipSource::AudioOnly {
                                            samples: Arc::new(samples),
                                            sample_rate: sr,
                                            peaks,
                                        },
                                    );
                                    project.add_clip(clip);
                                    signals.push(VideoStudioSignal::Toast(format!("Added audio '{name}' ({dur:.1}s)")));
                                }
                                Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                            }
                        }
                    }

                    if ui
                        .small_button(RichText::new("+ Text").color(Color32::from_rgb(255, 195, 70)))
                        .on_hover_text("Add animated CapCut-style Text clip")
                        .clicked()
                    {
                        let start = project.playhead_secs;
                        let tr = project.find_non_overlapping_track(VideoTrackKind::Text, start, start + 3.0, 0);
                        let clip = VideoClip::new(
                            0,
                            "Title Text",
                            tr,
                            start,
                            3.0,
                            VideoClipSource::Text(VideoTextData::default()),
                        );
                        let cid = project.add_clip(clip);
                        state.inspector_tab = VideoInspectorTab::Text;
                        state.show_inspector_window = true;
                        signals.push(VideoStudioSignal::AttachClipAsLayer {
                            clip_id: cid,
                            name: "Title Text".into(),
                        });
                        signals.push(VideoStudioSignal::FocusVideoClip(cid));
                    }

                    // UNLIMITED STACKED TRACKS OF ANY TYPE!
                    ui.menu_button(RichText::new("+ Track").color(TPX_EMERALD), |ui| {
                        if ui.button("+ Video Track").clicked() {
                            project.add_track(VideoTrackKind::Video, None);
                            ui.close_menu();
                        }
                        if ui.button("+ 2D Drawing / Image Track").clicked() {
                            project.add_track(VideoTrackKind::Drawing2D, None);
                            ui.close_menu();
                        }
                        if ui.button("+ 2D Frame-by-Frame Anim Track").clicked() {
                            project.add_track(VideoTrackKind::FrameByFrame2D, None);
                            ui.close_menu();
                        }
                        if ui.button("+ 3D Object Track").clicked() {
                            project.add_track(VideoTrackKind::Object3D, None);
                            ui.close_menu();
                        }
                        if ui.button("+ Text / Titles Track").clicked() {
                            project.add_track(VideoTrackKind::Text, None);
                            ui.close_menu();
                        }
                        if ui.button("+ Audio Track").clicked() {
                            project.add_track(VideoTrackKind::Audio, None);
                            ui.close_menu();
                        }
                    });

                    ui.separator();

                    // Clip Edit Tools
                    if ui.small_button("Split").on_hover_text("Split clip at playhead").clicked() {
                        if project.split_at_playhead() {
                            if let Some(c) = project.selected_clip() {
                                if !c.is_audio_only() && c.is_3d_object_ref().is_none() {
                                    signals.push(VideoStudioSignal::AttachClipAsLayer {
                                        clip_id: c.id,
                                        name: c.name.clone(),
                                    });
                                }
                            }
                        } else {
                            signals.push(VideoStudioSignal::Toast("Move playhead inside a clip to split.".into()));
                        }
                    }
                    if ui.small_button("Freeze").on_hover_text("Freeze current unified canvas frame to a new 2D layer").clicked() {
                        signals.push(VideoStudioSignal::FreezeUnifiedFrameToLayer);
                    }
                    if ui.small_button("Detach Audio").on_hover_text("Separate embedded audio from video clip").clicked() {
                        match project.detach_audio_from_selected() {
                            Ok(_) => signals.push(VideoStudioSignal::Toast("Separated Audio onto Audio Track!".into())),
                            Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                        }
                    }
                    if ui.small_button("Del").on_hover_text("Delete selected keyframe, FBF frame(s), or clip (Del / Entf)").clicked() {
                        if let Some((oid, ki)) = state.selected_3d_kf.take() {
                            if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                if ki < o.keyframes.len() {
                                    o.keyframes.remove(ki);
                                    scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                }
                            }
                        } else if let Some(ki) = state.selected_cam_kf.take() {
                            if ki < scene_3d.camera.keyframes.len() {
                                scene_3d.camera.keyframes.remove(ki);
                                scene_3d.revision = scene_3d.revision.wrapping_add(1);
                            }
                        } else if let Some(ki) = project.selected_keyframe_idx.take() {
                            if let Some(c) = project.selected_clip_mut() {
                                if ki < c.keyframes.len() {
                                    c.keyframes.remove(ki);
                                    project.revision = project.revision.wrapping_add(1);
                                }
                            }
                        } else if let Some(fbf_cid) = state.selected_fbf_clip_id {
                            if project.selected_clip_id == Some(fbf_cid) && !state.selected_fbf_cells.is_empty() {
                                let indices = state.selected_fbf_cells.clone();
                                signals.push(VideoStudioSignal::FbfDeleteCells { clip_id: fbf_cid, indices });
                            } else if let Some(cid) = project.selected_clip_id {
                                if project.delete_selected_clip(false) {
                                    signals.push(VideoStudioSignal::RemoveClipLayer(cid));
                                }
                            }
                        } else if let Some(cid) = project.selected_clip_id {
                            if let Some((did, fi)) = project
                                .clips
                                .iter()
                                .find(|c| c.id == cid)
                                .and_then(|c| c.is_anim_frame())
                            {
                                signals.push(VideoStudioSignal::DeleteLegacyAnimFrame { doc_id: did, frame_idx: fi });
                            } else if project.delete_selected_clip(false) {
                                signals.push(VideoStudioSignal::RemoveClipLayer(cid));
                            }
                        }
                    }

                    // Inline FBF Animation Group Quick Strip whenever an FBF Group is selected!
                    if let Some(sel_cid) = project.selected_clip_id {
                        let fbf_meta = project.clips.iter().find(|c| c.id == sel_cid).and_then(|c| {
                            c.fbf_group().map(|g| {
                                let cur_ci = g
                                    .cell_index_at((project.playhead_secs - c.start_secs).max(0.0))
                                    .unwrap_or(0);
                                (g.fps, g.cells.len(), g.onion_skin, g.loop_anim, cur_ci)
                            })
                        });
                        if let Some((mut fbf_fps, n_cells, mut onion, mut loop_a, cur_ci)) = fbf_meta {
                            ui.separator();
                            let fbf_col = Color32::from_rgb(48, 228, 210);
                            ui.label(RichText::new(format!("FBF {n_cells}f")).strong().size(10.0).color(fbf_col));
                            if ui
                                .add(egui::DragValue::new(&mut fbf_fps).range(1.0..=60.0).speed(0.25).suffix(" fps"))
                                .on_hover_text("Frame-by-Frame group FPS")
                                .changed()
                            {
                                project.fbf_set_fps(sel_cid, fbf_fps);
                            }
                            if ui.small_button(RichText::new("+Cel").color(fbf_col)).on_hover_text("Add transparent blank cel (Alt+N)").clicked() {
                                let after = if state.selected_fbf_clip_id == Some(sel_cid) {
                                    state.selected_fbf_cells.iter().copied().max().unwrap_or(cur_ci)
                                } else {
                                    cur_ci
                                };
                                signals.push(VideoStudioSignal::FbfAddCell { clip_id: sel_cid, after_idx: after });
                            }
                            if ui.small_button("Dup").on_hover_text("Duplicate current cel (Alt+D)").clicked() {
                                let target_i = if state.selected_fbf_clip_id == Some(sel_cid) {
                                    state.selected_fbf_cells.first().copied().unwrap_or(cur_ci)
                                } else {
                                    cur_ci
                                };
                                signals.push(VideoStudioSignal::FbfDuplicateCell { clip_id: sel_cid, cell_idx: target_i });
                            }
                            if ui.small_button("Pull Out").on_hover_text("Extract selected cel(s) to independent Image clips on 2D / Image track").clicked() {
                                let indices = if state.selected_fbf_clip_id == Some(sel_cid) && !state.selected_fbf_cells.is_empty() {
                                    state.selected_fbf_cells.clone()
                                } else {
                                    vec![cur_ci]
                                };
                                signals.push(VideoStudioSignal::FbfExtractCellsToImages {
                                    clip_id: sel_cid,
                                    indices,
                                    remove_from_group: true,
                                });
                            }
                            if ui.checkbox(&mut onion, "Onion").changed() {
                                if let Some(c) = project.clips.iter_mut().find(|c| c.id == sel_cid) {
                                    if let Some(g) = c.fbf_group_mut() {
                                        g.onion_skin = onion;
                                        project.revision = project.revision.wrapping_add(1);
                                    }
                                }
                            }
                            if ui.checkbox(&mut loop_a, "Loop").changed() {
                                if let Some(c) = project.clips.iter_mut().find(|c| c.id == sel_cid) {
                                    if let Some(g) = c.fbf_group_mut() {
                                        g.loop_anim = loop_a;
                                        project.revision = project.revision.wrapping_add(1);
                                    }
                                }
                            }
                        }
                    }
                    if ui.small_button("Ripple").on_hover_text("Ripple delete clip & close gap").clicked() {
                        if let Some(cid) = project.selected_clip_id {
                            if project.delete_selected_clip(true) {
                                signals.push(VideoStudioSignal::RemoveClipLayer(cid));
                            }
                        }
                    }

                    // 1-Click Keyframe button for ANY selected timeline clip (3D Object, Video, Image, 2D Drawing, Text!)
                    if let Some(sel_cid) = project.selected_clip_id {
                        let sel_info = project
                            .clips
                            .iter()
                            .find(|c| c.id == sel_cid)
                            .map(|c| (c.start_secs, c.duration_secs, c.is_3d_object_ref(), c.is_audio_only()));
                        if let Some((cs, cd, obj3d, is_aud)) = sel_info {
                            if !is_aud {
                                let local_t = (project.playhead_secs - cs).clamp(0.0, cd);
                                if ui
                                    .small_button(RichText::new("+KF").strong().color(Color32::from_rgb(255, 220, 75)))
                                    .on_hover_text("Add/Update Keyframe on selected object (sticks to clip!)")
                                    .clicked()
                                {
                                    if let Some(oid) = obj3d {
                                        scene_3d.selected_obj_id = Some(oid);
                                        if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                            o.add_or_update_keyframe(local_t, scene_3d.default_easing);
                                            scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                        }
                                    } else if let Some(c) = project.selected_clip_mut() {
                                        c.add_or_update_keyframe_with_easing(local_t, state.default_kf_easing);
                                        project.revision = project.revision.wrapping_add(1);
                                    }
                                }
                                if let Some(oid) = obj3d {
                                    if ui
                                        .small_button(RichText::new("360°").color(Color32::from_rgb(205, 130, 255)))
                                        .on_hover_text("Add smooth 360° Spin keyframes to selected 3D object (sticks to clip!)")
                                        .clicked()
                                    {
                                        scene_3d.selected_obj_id = Some(oid);
                                        scene_3d.add_spin_360_preset(local_t, (cd - local_t).min(4.0).max(0.5));
                                    }
                                }
                            }
                        }
                    }
                    ui.separator();
                }

                ui.checkbox(&mut project.snap_enabled, "Snap")
                    .on_hover_text("Magnetic snapping (hold Alt while dragging/trimming to bypass!)");
                if ctx.input(|i| i.modifiers.alt) && project.snap_enabled {
                    ui.label(RichText::new("No-Snap (Alt)").strong().size(9.5).color(Color32::from_rgb(255, 200, 70)));
                }
                ui.spacing_mut().slider_width = 64.0;
                ui.add(egui::Slider::new(&mut project.zoom_px_per_sec, 15.0..=360.0).show_value(false));
                if ui.small_button("Fit").on_hover_text("Zoom & scroll to fit entire timeline").clicked() {
                    let est_w = (ctx.screen_rect().width() - 280.0).max(320.0) as f64;
                    project.zoom_px_per_sec = ((est_w / unified_dur.max(2.0)) as f32).clamp(18.0, 240.0);
                    project.scroll_secs = 0.0;
                }
                ui.toggle_value(
                    &mut state.show_curve_drawer,
                    RichText::new("Curves").color(Color32::from_rgb(205, 130, 255)),
                )
                .on_hover_text("Toggle inline Cubic-Bezier Motion Curve Editor for selected Video / 3D Keyframe!");

                ui.menu_button(
                    RichText::new("Export...")
                        .strong()
                        .size(11.0)
                        .color(TPX_EMERALD),
                    |ui| {
                        if ui.button("Export Unified Video (MP4 / AVI / GIF)...").clicked() {
                            signals.push(VideoStudioSignal::ExportUnifiedVideo);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Export 2D Animation GIF...").clicked() {
                            anim_actions.push(TimelineAction::ExportGif);
                            ui.close_menu();
                        }
                        if ui.button("Export Game Sprite Sheet PNG...").clicked() {
                            anim_actions.push(TimelineAction::OpenSpriteSheetDialog);
                            ui.close_menu();
                        }
                        if ui.button("Export PNG Frame Sequence...").clicked() {
                            anim_actions.push(TimelineAction::ExportPngSequence);
                            ui.close_menu();
                        }
                    },
                );
            });

            // 1B. COMPACT 2D FRAME-BY-FRAME ANIMATION CONTROLS STRIP (No weird unmovable top track!
            //     Every 2D animation frame is a normal movable/stretchable clip on a `2D / Image` track!)
            if show_anim_lane {
                if let Some(d) = doc.as_deref_mut() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                        ui.label(RichText::new("2D Anim:").strong().size(10.0).color(TPX_EMERALD));
                        ui.add(
                            DragValue::new(&mut d.animation.fps)
                                .range(1.0..=60.0)
                                .speed(0.25)
                                .fixed_decimals(0)
                                .suffix("fps"),
                        );
                        if ui
                            .small_button(if d.animation.onion_skin { "Onion*" } else { "Onion" })
                            .on_hover_text("Toggle Onion Skinning (Shift+O)")
                            .clicked()
                        {
                            d.animation.onion_skin = !d.animation.onion_skin;
                            anim_actions.push(TimelineAction::OnionChanged);
                        }
                        ui.menu_button("Anim Options", |ui| {
                            let mut ch = false;
                            ch |= ui.checkbox(&mut d.animation.onion_on_top, "Onion On Top (over BG)").changed();
                            ch |= ui.checkbox(&mut d.animation.onion_skip_bg, "Smart Skip Opaque BG").changed();
                            if ch {
                                anim_actions.push(TimelineAction::OnionChanged);
                            }
                            ui.separator();
                            for m in PlaybackMode::ALL {
                                ui.selectable_value(&mut d.animation.playback_mode, m, m.name());
                            }
                            ui.separator();
                            if ui.button("Set Current Frame as Base Plate").clicked() {
                                anim_actions.push(TimelineAction::SetBaseFromFrame);
                                ui.close_menu();
                            }
                            if ui.button("Set Active Layer as Base Plate").clicked() {
                                anim_actions.push(TimelineAction::SetBaseFromLayer);
                                ui.close_menu();
                            }
                            if d.animation.base_layers.is_some() && ui.button("Clear Base Plate").clicked() {
                                anim_actions.push(TimelineAction::ClearBaseImage);
                                ui.close_menu();
                            }
                            if ui.button("Reverse Frame Order").clicked() {
                                anim_actions.push(TimelineAction::ReverseFrames);
                                ui.close_menu();
                            }
                        });
                        if d.animation.base_layers.is_some() {
                            if ui.small_button(RichText::new("+Base").color(TPX_EMERALD)).on_hover_text("New 2D frame from Base Plate").clicked() {
                                anim_actions.push(TimelineAction::AddFrameFromBase);
                            }
                        }
                        if ui.small_button(RichText::new("+ Frame (Alt+N)").color(TPX_EMERALD)).on_hover_text("Add new 2D animation frame clip on 2D / Image track").clicked() {
                            anim_actions.push(TimelineAction::AddBlankFrame);
                        }
                        if ui.small_button("+ Dup (Alt+D)").on_hover_text("Duplicate current 2D frame clip on 2D / Image track").clicked() {
                            anim_actions.push(TimelineAction::DuplicateFrame);
                        }
                        let cur_f = d.animation.current_frame;
                        if d.animation.frames.len() > 1 && ui.small_button("Del Frame").clicked() {
                            anim_actions.push(TimelineAction::DeleteFrame(cur_f));
                        }
                        ui.label(
                            RichText::new(format!("(F{}/{})", cur_f + 1, d.animation.frames.len()))
                                .weak()
                                .size(9.5),
                        );
                    });
                }
            }

            ui.add_space(2.0);

            // 2. SPLIT BODY: Unified CapCut Multi-Track Timeline (Left) + Optional Inline Bezier Curve Drawer (Right)
            // Capture the REAL remaining panel height BEFORE `horizontal_top` (which resets `available_height` to 18px)!
            let body_avail_h = ui.available_height().max(115.0);
            let curve_w = if state.show_curve_drawer { 244.0 } else { 0.0 };
            let full_avail = ui.available_width();
            let tracks_panel_w = (full_avail - curve_w - if state.show_curve_drawer { 12.0 } else { 0.0 }).max(320.0);

            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(tracks_panel_w, body_avail_h),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        let item_sy = ui.spacing().item_spacing.y;
                        let overhead_h = 20.0 + if show_3d { 23.0 + item_sy } else { 0.0 } + 14.0 + item_sy * 2.0 + 4.0;
                        let fixed_body_h = (body_avail_h - overhead_h).max(60.0);
                        let header_w = 192.0f32;
                        let vscroll_w = 11.0f32;
                        let track_h = 38.0f32;
                        let total_w = (tracks_panel_w - 4.0).max(260.0);
                        let lane_w = (total_w - header_w - vscroll_w - 4.0).max(120.0);
                        let pps = project.zoom_px_per_sec as f64;
                        let visible_secs = (lane_w as f64 / pps).max(0.5);
                        let max_timeline_secs = (unified_dur + 8.0).max(visible_secs + 4.0);
                        let max_scroll_secs = (max_timeline_secs - visible_secs).max(0.0);
                        project.scroll_secs = project.scroll_secs.clamp(0.0, max_scroll_secs);
                        let scroll = project.scroll_secs;

                        // Helper closure to stop playback immediately whenever the user scrubs the red playhead!
                        let stop_playback = |proj: &mut VideoProject, ae: &mut LiveAudioEngine| {
                            if proj.playing {
                                proj.playing = false;
                                ae.stop();
                            }
                        };

                        // ── MASTER UNIFIED TIME RULER ──
                        let (ruler_rect, ruler_resp) = ui.allocate_exact_size(vec2(total_w, 20.0), Sense::click_and_drag());
                        let rp = ui.painter_at(ruler_rect);
                        rp.rect_filled(ruler_rect, 0.0, Color32::from_rgb(16, 20, 22));
                        let x0_lane = ruler_rect.min.x + header_w;
                        let x1_lane = x0_lane + lane_w;

                        if ruler_resp.clicked() || ruler_resp.dragged() {
                            if let Some(pos) = ruler_resp.interact_pointer_pos() {
                                if pos.x >= x0_lane {
                                    stop_playback(project, audio_engine);
                                    let t = ((pos.x - x0_lane) as f64 / pps + scroll).max(0.0);
                                    project.playhead_secs = t;
                                    project.revision = project.revision.wrapping_add(1);
                                    scene_3d.camera_view_overridden = false;
                                }
                            }
                        }

                        let step = if pps > 160.0 { 0.5 } else if pps > 90.0 { 1.0 } else if pps > 42.0 { 2.0 } else { 5.0 };
                        let mut t = (scroll / step).floor() * step;
                        let end_t = scroll + lane_w as f64 / pps;
                        while t <= end_t {
                            let x = x0_lane + ((t - scroll) * pps) as f32;
                            if x >= x0_lane && x <= x1_lane {
                                rp.line_segment([pos2(x, ruler_rect.max.y - 7.0), pos2(x, ruler_rect.max.y)], Stroke::new(1.0, Color32::from_rgb(95, 115, 110)));
                                let lbl = if step < 1.0 { format!("{t:.1}s") } else { format!("{t:.0}s") };
                                rp.text(pos2(x + 3.0, ruler_rect.min.y + 3.0), egui::Align2::LEFT_TOP, lbl, egui::FontId::monospace(9.5), Color32::from_rgb(155, 172, 168));
                            }
                            t += step;
                        }
                        let ph_rx = x0_lane + ((project.playhead_secs - scroll) * pps) as f32;
                        if ph_rx >= x0_lane && ph_rx <= x1_lane {
                            rp.add(egui::Shape::convex_polygon(
                                vec![pos2(ph_rx - 5.5, ruler_rect.min.y + 2.0), pos2(ph_rx + 5.5, ruler_rect.min.y + 2.0), pos2(ph_rx, ruler_rect.max.y)],
                                Color32::from_rgb(255, 85, 105),
                                Stroke::NONE,
                            ));
                        }

                        // ── OPTIONAL COMPACT 3D CAMERA KEYFRAME BAR (NO duplicate 3D object lanes!) ──
                        if show_3d {
                            let def_ease = scene_3d.default_easing;
                            let ph = project.playhead_secs;
                            let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, 23.0), Sense::hover());
                            let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, 20.0));
                            let lane_rect = Rect::from_min_size(pos2(row_rect.min.x + header_w, row_rect.min.y), vec2(lane_w, 20.0));
                            ui.painter().rect_filled(hdr_rect, 3.0, Color32::from_rgb(20, 25, 34));
                            let mut hui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(2.0)));
                            hui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                ui.label(RichText::new("CAM").strong().size(9.0).color(Color32::from_rgb(130, 200, 255)));
                                ui.label(RichText::new("Camera").size(9.2));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("+CamKF").on_hover_text("Keyframe current 3D Camera view at playhead").clicked() {
                                        scene_3d.camera.add_or_update_keyframe(ph, def_ease);
                                        scene_3d.camera_view_overridden = false;
                                        scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                    }
                                    if ui.small_button("R").on_hover_text("Snap viewport back to keyframed camera (R)").clicked() {
                                        scene_3d.reset_view_to_actual_camera(ph);
                                    }
                                });
                            });
                            let lresp = ui.interact(lane_rect, ui.id().with("s3d_cam_lane"), Sense::click_and_drag());
                            let lp = ui.painter_at(lane_rect);
                            lp.rect_filled(lane_rect, 3.0, Color32::from_rgb(14, 17, 23));
                            if scene_3d.camera.keyframes.len() >= 2 {
                                let xa = lane_rect.min.x + ((scene_3d.camera.keyframes.first().unwrap().time_secs - scroll) * pps) as f32;
                                let xb = lane_rect.min.x + ((scene_3d.camera.keyframes.last().unwrap().time_secs - scroll) * pps) as f32;
                                lp.line_segment([pos2(xa, lane_rect.center().y), pos2(xb, lane_rect.center().y)], Stroke::new(1.5, Color32::from_rgb(80, 155, 225)));
                            }
                            for (ki, kf) in scene_3d.camera.keyframes.iter().enumerate() {
                                let kx = lane_rect.min.x + ((kf.time_secs - scroll) * pps) as f32;
                                let ky = lane_rect.center().y;
                                let sel = state.selected_cam_kf == Some(ki);
                                let pts = vec![pos2(kx, ky - 5.0), pos2(kx + 5.0, ky), pos2(kx, ky + 5.0), pos2(kx - 5.0, ky)];
                                lp.add(egui::Shape::convex_polygon(pts, if sel { TPX_EMERALD } else { Color32::from_rgb(120, 200, 255) }, Stroke::new(1.0, Color32::WHITE)));
                            }
                            if lresp.drag_started() || lresp.clicked() {
                                if let Some(pos) = lresp.interact_pointer_pos() {
                                    let hit = scene_3d
                                        .camera
                                        .keyframes
                                        .iter()
                                        .enumerate()
                                        .filter_map(|(ki, k)| {
                                            let kx = lane_rect.min.x + ((k.time_secs - scroll) * pps) as f32;
                                            let d = (pos.x - kx).abs();
                                            (d <= 9.0).then_some((ki, d))
                                        })
                                        .min_by(|a, b| a.1.total_cmp(&b.1))
                                        .map(|(ki, _)| ki);
                                    if let Some(ki) = hit {
                                        state.selected_cam_kf = Some(ki);
                                        state.selected_3d_kf = None;
                                        project.selected_keyframe_idx = None;
                                        if lresp.drag_started() {
                                            state.dragging_cam_kf = Some(ki);
                                        }
                                    } else if lresp.clicked() {
                                        state.selected_cam_kf = None;
                                        stop_playback(project, audio_engine);
                                        project.playhead_secs = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                                        project.revision = project.revision.wrapping_add(1);
                                        scene_3d.camera_view_overridden = false;
                                    }
                                }
                            }
                            if lresp.dragged() {
                                if let Some(ki) = state.dragging_cam_kf {
                                    if let Some(pos) = lresp.interact_pointer_pos() {
                                        let raw_t = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                                        if let Some(k) = scene_3d.camera.keyframes.get_mut(ki) {
                                            k.time_secs = project.snap_time(raw_t, 0);
                                            scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                        }
                                    }
                                }
                            }
                            if lresp.drag_stopped() {
                                if let Some(old_ki) = state.dragging_cam_kf.take() {
                                    let moved_t = scene_3d.camera.keyframes.get(old_ki).map(|k| k.time_secs);
                                    scene_3d.camera.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                                    if let Some(mt) = moved_t {
                                        state.selected_cam_kf = scene_3d
                                            .camera
                                            .keyframes
                                            .iter()
                                            .position(|k| (k.time_secs - mt).abs() < 1e-6);
                                    }
                                }
                            }
                            let ph_x = lane_rect.min.x + ((project.playhead_secs - scroll) * pps) as f32;
                            if ph_x >= lane_rect.min.x && ph_x <= lane_rect.max.x {
                                lp.line_segment([pos2(ph_x, lane_rect.min.y), pos2(ph_x, lane_rect.max.y)], Stroke::new(1.8, Color32::from_rgb(255, 85, 105)));
                            }
                        }

                        // ── UNIFIED CAPCUT TRACK STACK WITH DRAG-TO-TRACK + AUTO-CREATE + VERTICAL & HORIZONTAL SCROLLBARS! ──
                        let hscroll_h = 14.0f32;
                        let body_h = fixed_body_h;
                        let (body_rect, _) = ui.allocate_exact_size(vec2(total_w, body_h), Sense::hover());

                        let tracks_clip_rect = Rect::from_min_size(
                            body_rect.min,
                            vec2(total_w - vscroll_w - 2.0, body_h),
                        );
                        let lanes_full_rect = Rect::from_min_size(
                            pos2(body_rect.min.x + header_w, body_rect.min.y),
                            vec2(lane_w, body_h),
                        );
                        let vscroll_rect = Rect::from_min_size(
                            pos2(body_rect.max.x - vscroll_w, body_rect.min.y),
                            vec2(vscroll_w, body_h),
                        );

                        let num_tracks = project.tracks.len();
                        let drop_pad_h = 34.0f32; // Generous empty drop space below last track to create new tracks!
                        let content_h = (num_tracks as f32 * track_h + drop_pad_h).max(body_h);
                        let max_scroll_y = (content_h - body_h).max(0.0);
                        state.track_scroll_y = state.track_scroll_y.clamp(0.0, max_scroll_y);

                        // CAPCUT MOUSE-WHEEL BEHAVIOR:
                        // - Plain Wheel over Timeline -> Scroll SIDEWAYS through time!
                        // - Ctrl + Wheel -> Zoom Timeline in/out anchored at cursor!
                        // - Shift + Wheel (or Wheel over left track headers) -> Scroll Vertically through tracks!
                        let hover_ptr = ctx.input(|i| i.pointer.hover_pos());
                        let over_timeline = hover_ptr
                            .map(|p| body_rect.contains(p) || ruler_rect.contains(p))
                            .unwrap_or(false);
                        if over_timeline {
                            let (ctrl_k, shift_k, sd) = ctx.input(|i| {
                                (
                                    i.modifiers.ctrl || i.modifiers.command,
                                    i.modifiers.shift,
                                    i.smooth_scroll_delta,
                                )
                            });
                            let over_headers = hover_ptr
                                .map(|p| p.x < x0_lane && body_rect.contains(p))
                                .unwrap_or(false);
                            if ctrl_k && sd.y.abs() > 0.1 {
                                let anchor_x = hover_ptr.map(|p| p.x).unwrap_or(x0_lane + lane_w * 0.5);
                                let anchor_t = ((anchor_x - x0_lane) as f64 / pps + project.scroll_secs).max(0.0);
                                let new_pps = (project.zoom_px_per_sec * (1.0 + sd.y * 0.0024)).clamp(15.0, 360.0);
                                project.zoom_px_per_sec = new_pps;
                                let new_scroll = (anchor_t - (anchor_x - x0_lane) as f64 / new_pps as f64).max(0.0);
                                project.scroll_secs = new_scroll;
                            } else if shift_k || over_headers {
                                if sd.y.abs() > 0.1 {
                                    state.track_scroll_y = (state.track_scroll_y - sd.y).clamp(0.0, max_scroll_y);
                                }
                            } else {
                                // CapCut default: wheel scrolls SIDEWAYS through time!
                                let horiz = if sd.x.abs() > 0.1 { -sd.x } else { -sd.y };
                                if horiz.abs() > 0.1 {
                                    let dt_scroll = (horiz as f64 * 1.35) / pps;
                                    project.scroll_secs = (project.scroll_secs + dt_scroll).clamp(0.0, max_scroll_secs);
                                }
                            }
                        }
                        let scroll = project.scroll_secs;
                        let pps = project.zoom_px_per_sec as f64;

                        // Background of tracks body
                        let bp = ui.painter_at(tracks_clip_rect);
                        bp.rect_filled(tracks_clip_rect, 2.0, Color32::from_rgb(10, 12, 15));

                        if num_tracks == 0 {
                            bp.text(
                                lanes_full_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "Timeline is clean — drop MP4 / MKV / Images / Audio, click + Video/Img, + Draw Cel, or + Track!",
                                egui::FontId::proportional(11.0),
                                Color32::from_rgb(125, 140, 136),
                            );
                        }

                        // Render every track row (clipped cleanly inside `tracks_clip_rect`)
                        let mut del_track = None;
                        let mut swap_track: Option<(usize, usize)> = None;
                        let mut track_lane_rects: Vec<(usize, Rect)> = Vec::with_capacity(num_tracks);

                        let doc_id_opt = doc.as_ref().map(|d| d.id);
                        let active_anim_frame = doc.as_ref().map(|d| d.animation.current_frame);

                        for ti in 0..num_tracks {
                            let row_y = body_rect.min.y + ti as f32 * track_h - state.track_scroll_y;
                            let row_rect = Rect::from_min_size(pos2(body_rect.min.x, row_y), vec2(total_w - vscroll_w - 2.0, track_h));
                            let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, track_h - 3.0));
                            let lane_rect = Rect::from_min_size(pos2(row_rect.min.x + header_w, row_rect.min.y), vec2(lane_w, track_h - 3.0));

                            if row_rect.max.y < body_rect.min.y || row_rect.min.y > body_rect.max.y {
                                continue;
                            }
                            let vis_lane = lane_rect.intersect(tracks_clip_rect);
                            if vis_lane.height() >= 2.0 {
                                track_lane_rects.push((ti, vis_lane));
                            }

                            let tr_kind = project.tracks[ti].kind;
                            let z_label = if tr_kind != VideoTrackKind::Audio {
                                format!(" Z{:+.1}", project.track_base_z(ti))
                            } else {
                                String::new()
                            };
                            bp.rect_filled(hdr_rect, 3.0, Color32::from_rgb(22, 26, 28));
                            let vis_hdr = hdr_rect.intersect(tracks_clip_rect);
                            if vis_hdr.height() >= 14.0 {
                                let mut h_ui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(3.0)));
                                h_ui.set_clip_rect(tracks_clip_rect);
                                h_ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let tr = &mut project.tracks[ti];
                                    let badge = match tr.kind {
                                        VideoTrackKind::Video => ("V", Color32::from_rgb(95, 175, 255)),
                                        VideoTrackKind::Drawing2D => ("2D", TPX_EMERALD),
                                        VideoTrackKind::FrameByFrame2D => ("FBF", Color32::from_rgb(48, 228, 210)),
                                        VideoTrackKind::Object3D => ("3D", Color32::from_rgb(205, 130, 255)),
                                        VideoTrackKind::Text => ("T", Color32::from_rgb(255, 190, 65)),
                                        VideoTrackKind::Audio => ("A", TPX_MINT),
                                    };
                                    ui.label(RichText::new(badge.0).strong().size(9.5).color(badge.1));
                                    ui.label(RichText::new(format!("{}{}", tr.name, z_label)).size(9.0));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("x").on_hover_text("Delete track").clicked() {
                                            del_track = Some(ti);
                                        }
                                        if ti + 1 < num_tracks && ui.small_button("v").on_hover_text("Move track back (-Z)").clicked() {
                                            swap_track = Some((ti, ti + 1));
                                        }
                                        if ti > 0 && ui.small_button("^").on_hover_text("Move track forward (+Z)").clicked() {
                                            swap_track = Some((ti, ti - 1));
                                        }
                                        if tr.kind == VideoTrackKind::Audio {
                                            if ui.small_button(if tr.muted { "M*" } else { "M" }).clicked() {
                                                tr.muted = !tr.muted;
                                            }
                                        } else if ui.small_button(if tr.visible { "V" } else { "-" }).clicked() {
                                            tr.visible = !tr.visible;
                                            project.revision = project.revision.wrapping_add(1);
                                        }
                                    });
                                });
                            }

                            let lp = ui.painter_at(lane_rect.intersect(tracks_clip_rect));
                            let lane_bg = match tr_kind {
                                VideoTrackKind::Object3D => Color32::from_rgb(16, 14, 23),
                                VideoTrackKind::Drawing2D => Color32::from_rgb(12, 18, 16),
                                VideoTrackKind::FrameByFrame2D => Color32::from_rgb(11, 21, 23),
                                VideoTrackKind::Audio => Color32::from_rgb(12, 18, 20),
                                _ => Color32::from_rgb(13, 16, 19),
                            };
                            lp.rect_filled(lane_rect, 3.0, lane_bg);

                            for clip in project.clips.iter().filter(|c| c.track_idx == ti) {
                                let cx0 = lane_rect.min.x + ((clip.start_secs - scroll) * pps) as f32;
                                let cx1 = lane_rect.min.x + ((clip.end_secs() - scroll) * pps) as f32;
                                if cx1 < lane_rect.min.x || cx0 > lane_rect.max.x {
                                    continue;
                                }
                                let crect = Rect::from_min_max(
                                    pos2(cx0, lane_rect.min.y + 2.0),
                                    pos2(cx1.max(cx0 + 12.0), lane_rect.max.y - 2.0),
                                );
                                let col = Color32::from_rgb(clip.color_rgb[0], clip.color_rgb[1], clip.color_rgb[2]);
                                let bg = Color32::from_rgba_unmultiplied(clip.color_rgb[0] / 3, clip.color_rgb[1] / 3, clip.color_rgb[2] / 3, 225);
                                lp.rect_filled(crect, CornerRadius::same(4), bg);

                                // Clustered 2D Frame-by-Frame Animation Group Block (shows individual cels inside!)
                                if let VideoClipSource::FrameByFrameGroup(fbf) = &clip.source {
                                    let hdr_h = 13.0f32.min(crect.height() * 0.42);
                                    let hdr_r = Rect::from_min_max(crect.min, pos2(crect.max.x, crect.min.y + hdr_h));
                                    lp.rect_filled(hdr_r, CornerRadius::same(3), Color32::from_rgba_unmultiplied(24, 90, 88, 235));
                                    let cells_top = crect.min.y + hdr_h + 1.0;
                                    let cells_bot = (crect.max.y - 2.0).max(cells_top + 4.0);
                                    let fd = fbf.frame_dur_secs();
                                    let active_ci = if project.playhead_secs >= clip.start_secs - 1e-4 && project.playhead_secs <= clip.end_secs() + 1e-4 {
                                        fbf.cell_index_at((project.playhead_secs - clip.start_secs).max(0.0))
                                    } else {
                                        None
                                    };
                                    let mut acc = 0.0f64;
                                    for (ci, cell) in fbf.cells.iter().enumerate() {
                                        let cdur = cell.hold_frames.max(1) as f64 * fd;
                                        let bx0 = lane_rect.min.x + ((clip.start_secs + acc - scroll) * pps) as f32;
                                        let bx1 = lane_rect.min.x + ((clip.start_secs + acc + cdur - scroll) * pps) as f32;
                                        acc += cdur;
                                        if bx1 < crect.min.x || bx0 > crect.max.x {
                                            continue;
                                        }
                                        let cell_r = Rect::from_min_max(
                                            pos2(bx0 + 1.0, cells_top),
                                            pos2((bx1 - 1.0).max(bx0 + 4.0), cells_bot),
                                        );
                                        let is_multi_sel = state.selected_fbf_clip_id == Some(clip.id)
                                            && state.selected_fbf_cells.contains(&ci);
                                        let is_play_cell = active_ci == Some(ci);
                                        let cell_bg = if is_multi_sel {
                                            Color32::from_rgba_unmultiplied(48, 228, 210, 125)
                                        } else if is_play_cell {
                                            Color32::from_rgba_unmultiplied(30, 238, 118, 85)
                                        } else {
                                            Color32::from_rgba_unmultiplied(16, 40, 44, 215)
                                        };
                                        lp.rect_filled(cell_r, CornerRadius::same(2), cell_bg);
                                        let border_col = if is_multi_sel {
                                            Color32::WHITE
                                        } else if is_play_cell {
                                            TPX_EMERALD
                                        } else {
                                            Color32::from_rgba_unmultiplied(48, 228, 210, 120)
                                        };
                                        lp.rect_stroke(cell_r, CornerRadius::same(2), Stroke::new(if is_multi_sel { 1.4 } else { 0.8 }, border_col), egui::StrokeKind::Inside);
                                        if cell_r.width() >= 13.0 {
                                            lp.text(
                                                cell_r.center(),
                                                egui::Align2::CENTER_CENTER,
                                                format!("{}", ci + 1),
                                                egui::FontId::proportional(9.0),
                                                Color32::WHITE,
                                            );
                                        }
                                    }
                                    if state.absorb_target_fbf == Some(clip.id) {
                                        lp.rect_stroke(crect, CornerRadius::same(4), Stroke::new(2.5, Color32::from_rgb(255, 225, 80)), egui::StrokeKind::Inside);
                                        lp.text(crect.center(), egui::Align2::CENTER_CENTER, "+ Drop to Add Cel", egui::FontId::proportional(10.5), Color32::from_rgb(255, 230, 100));
                                    }
                                }

                                // Live GPU Thumbnail inside `AnimFrame` clips on `2D / Image` track!
                                if let Some((did, fi)) = clip.is_anim_frame() {
                                    let thumb_w = (crect.height() * 1.45).min(crect.width() - 4.0).max(8.0);
                                    let trect = Rect::from_min_size(pos2(crect.min.x + 2.0, crect.min.y + 2.0), vec2(thumb_w, crect.height() - 4.0));
                                    draw_checkerboard(&lp, trect, 4.0);
                                    if let Some(tex) = timeline_thumbs.get_thumb(did, fi) {
                                        lp.image(tex.id(), trect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                    }
                                }

                                // Live Audio Waveform inside Audio clips
                                if let VideoClipSource::AudioOnly { peaks, .. } = &clip.source {
                                    if !peaks.is_empty() {
                                        let mid = crect.center().y;
                                        let hh = crect.height() * 0.4;
                                        let vx0 = crect.min.x.max(lane_rect.min.x) as i32;
                                        let vx1 = crect.max.x.min(lane_rect.max.x) as i32;
                                        for px in (vx0..vx1).step_by(3) {
                                            let frac = ((px as f32 - crect.min.x) / crect.width().max(1.0)).clamp(0.0, 0.999);
                                            let (mn, mx) = peaks[(frac * peaks.len() as f32) as usize];
                                            lp.line_segment([pos2(px as f32, mid - mx * hh), pos2(px as f32, mid - mn * hh + 1.0)], Stroke::new(1.2, col));
                                        }
                                    }
                                }

                                // CLIP-LOCAL KEYFRAME DIAMONDS (STRICTLY STICK TO THE CLIP WHEN DRAGGED!)
                                if let Some(oid) = clip.is_3d_object_ref() {
                                    if let Some(obj) = scene_3d.objects.iter().find(|o| o.id == oid) {
                                        if obj.keyframes.len() >= 2 {
                                            let xa = lane_rect.min.x + ((clip.start_secs + obj.keyframes.first().unwrap().time_secs - scroll) * pps) as f32;
                                            let xb = lane_rect.min.x + ((clip.start_secs + obj.keyframes.last().unwrap().time_secs - scroll) * pps) as f32;
                                            lp.line_segment([pos2(xa, crect.max.y - 6.0), pos2(xb, crect.max.y - 6.0)], Stroke::new(1.6, Color32::from_rgb(175, 110, 245)));
                                        }
                                        for (ki, kf) in obj.keyframes.iter().enumerate() {
                                            let kx = lane_rect.min.x + ((clip.start_secs + kf.time_secs - scroll) * pps) as f32;
                                            let ky = crect.max.y - 6.5;
                                            let sel_kf = state.selected_3d_kf == Some((oid, ki));
                                            let pts = vec![pos2(kx, ky - 5.0), pos2(kx + 5.0, ky), pos2(kx, ky + 5.0), pos2(kx - 5.0, ky)];
                                            lp.add(egui::Shape::convex_polygon(
                                                pts,
                                                if sel_kf { TPX_EMERALD } else { Color32::from_rgb(225, 160, 255) },
                                                Stroke::new(1.0, Color32::BLACK),
                                            ));
                                        }
                                    }
                                } else {
                                    if clip.keyframes.len() >= 2 {
                                        let xa = lane_rect.min.x + ((clip.start_secs + clip.keyframes.first().unwrap().time_secs - scroll) * pps) as f32;
                                        let xb = lane_rect.min.x + ((clip.start_secs + clip.keyframes.last().unwrap().time_secs - scroll) * pps) as f32;
                                        lp.line_segment([pos2(xa, crect.max.y - 6.5), pos2(xb, crect.max.y - 6.5)], Stroke::new(1.5, Color32::from_rgb(235, 195, 65)));
                                    }
                                    for (ki, kf) in clip.keyframes.iter().enumerate() {
                                        let kx = lane_rect.min.x + ((clip.start_secs + kf.time_secs - scroll) * pps) as f32;
                                        let ky = crect.max.y - 6.5;
                                        let sel_kf = project.selected_clip_id == Some(clip.id) && project.selected_keyframe_idx == Some(ki);
                                        let pts = vec![pos2(kx, ky - 5.0), pos2(kx + 5.0, ky), pos2(kx, ky + 5.0), pos2(kx - 5.0, ky)];
                                        lp.add(egui::Shape::convex_polygon(
                                            pts,
                                            if sel_kf { TPX_EMERALD } else { Color32::from_rgb(255, 220, 75) },
                                            Stroke::new(1.0, Color32::BLACK),
                                        ));
                                    }
                                }

                                let is_active_anim = clip
                                    .is_anim_frame()
                                    .map(|(d, f)| doc_id_opt == Some(d) && active_anim_frame == Some(f))
                                    .unwrap_or(false);
                                let is_sel = project.selected_clip_id == Some(clip.id) || is_active_anim;
                                if project.selected_clip_id == Some(clip.id) {
                                    lp.rect_filled(Rect::from_min_size(crect.min, vec2(5.0, crect.height())), 2.0, Color32::WHITE);
                                    lp.rect_filled(Rect::from_min_size(pos2(crect.max.x - 5.0, crect.min.y), vec2(5.0, crect.height())), 2.0, Color32::WHITE);
                                }
                                let text_x = if clip.is_anim_frame().is_some() {
                                    crect.min.x + (crect.height() * 1.45).min(crect.width() - 4.0).max(8.0) + 6.0
                                } else {
                                    crect.min.x + 8.0
                                };
                                if text_x < crect.max.x - 6.0 {
                                    let label_txt = if let Some(fbf) = clip.fbf_group() {
                                        format!("{} ({:.0}fps · {}f)", clip.name, fbf.fps, fbf.cells.len())
                                    } else {
                                        clip.name.clone()
                                    };
                                    let label_y = if clip.is_fbf_group() {
                                        crect.min.y + 6.8
                                    } else {
                                        crect.min.y + 11.0
                                    };
                                    lp.text(pos2(text_x, label_y), egui::Align2::LEFT_CENTER, label_txt, egui::FontId::proportional(if clip.is_fbf_group() { 9.2 } else { 10.2 }), Color32::WHITE);
                                }
                                lp.rect_stroke(
                                    crect,
                                    CornerRadius::same(4),
                                    Stroke::new(if is_sel { 1.8 } else { 1.0 }, if project.selected_clip_id == Some(clip.id) { Color32::WHITE } else if is_active_anim { TPX_EMERALD } else { col }),
                                    egui::StrokeKind::Inside,
                                );
                            }
                        }

                        // ── UNIFIED POINTER INTERACTION OVER ALL TRACK LANES (CROSS-TRACK DRAG + AUTO-CREATE TRACKS + DIAMONDS!) ──
                        let lanes_resp = ui.interact(lanes_full_rect, ui.id().with("tcs_capcut_lanes_area"), Sense::click_and_drag());

                        // Find which track index (if any) a screen Y falls into
                        let track_at_y = |y: f32| -> Option<usize> {
                            track_lane_rects
                                .iter()
                                .find(|(_, r)| y >= r.min.y && y <= r.max.y)
                                .map(|(ti, _)| *ti)
                        };
                        let alt_no_snap = ctx.input(|i| i.modifiers.alt);
                        let ctrl_mod = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
                        let shift_mod = ctx.input(|i| i.modifiers.shift);
                        state.hovered_track_kind = ctx.input(|i| i.pointer.latest_pos())
                            .and_then(|p| track_at_y(p.y))
                            .and_then(|ti| project.tracks.get(ti).map(|t| t.kind));

                        // Double-click Audio clip -> open in Audacity Pop-Out; otherwise open Inspector!
                        if lanes_resp.double_clicked() {
                            if let Some(pos) = lanes_resp.interact_pointer_pos() {
                                let t_click = ((pos.x - x0_lane) as f64 / pps + scroll).max(0.0);
                                if let Some(ti) = track_at_y(pos.y) {
                                    if let Some(c) = project.clips.iter().find(|c| c.track_idx == ti && t_click >= c.start_secs && t_click <= c.end_secs()) {
                                        if let VideoClipSource::AudioOnly { samples, sample_rate, .. } = &c.source {
                                            signals.push(VideoStudioSignal::OpenClipInAudioPopout {
                                                clip_id: c.id,
                                                name: c.name.clone(),
                                                samples: (**samples).clone(),
                                                sample_rate: *sample_rate,
                                            });
                                        } else {
                                            state.show_inspector_window = true;
                                        }
                                    }
                                }
                            }
                        }

                        if lanes_resp.drag_started() {
                            if let Some(pos) = lanes_resp.interact_pointer_pos() {
                                let t_click = ((pos.x - x0_lane) as f64 / pps + scroll).max(0.0);
                                let kf_tol = 9.0 / pps;
                                let vis_pad = 2.0 / pps;
                                let min_vis_dur = 12.0 / pps;
                                if let Some(ti) = track_at_y(pos.y) {
                                    if let Some(c) = project.clips.iter().find(|c| {
                                        let vis_end = c.end_secs().max(c.start_secs + min_vis_dur);
                                        c.track_idx == ti && t_click >= c.start_secs - vis_pad && t_click <= vis_end + vis_pad
                                    }) {
                                        let cid = c.id;
                                        let cs = c.start_secs;
                                        let ce = c.end_secs();
                                        let cd = c.duration_secs;
                                        let csi = c.source_in_secs;
                                        let obj3d_id = c.is_3d_object_ref();
                                        let is_2d = c.is_drawing_overlay()
                                            || c.is_fbf_group()
                                            || matches!(c.source, VideoClipSource::Image(_) | VideoClipSource::AnimFrame { .. });
                                        let anim_fi = c.is_anim_frame().map(|(_, fi)| fi);
                                        // Adaptive edge trim tolerance: middle 50% of even 1-frame cels stays draggable!
                                        let clip_edge_tol = (8.0 / pps).min(cd * 0.25);

                                        // Check CLOSEST CLIP-LOCAL keyframe diamonds first (both 3D Object & Video/Image/2D clips!)
                                        let hit_3d_kf = obj3d_id.and_then(|oid| {
                                            scene_3d.objects.iter().find(|o| o.id == oid).and_then(|o| {
                                                o.keyframes
                                                    .iter()
                                                    .enumerate()
                                                    .filter_map(|(ki, k)| {
                                                        let d = ((cs + k.time_secs) - t_click).abs();
                                                        (d <= kf_tol).then_some((ki, d))
                                                    })
                                                    .min_by(|a, b| a.1.total_cmp(&b.1))
                                                    .map(|(ki, _)| (oid, ki))
                                            })
                                        });
                                        let kf_hit = c
                                            .keyframes
                                            .iter()
                                            .enumerate()
                                            .filter_map(|(ki, k)| {
                                                let d = ((cs + k.time_secs) - t_click).abs();
                                                (d <= kf_tol).then_some((ki, d))
                                            })
                                            .min_by(|a, b| a.1.total_cmp(&b.1))
                                            .map(|(ki, _)| ki);

                                        project.selected_clip_id = Some(cid);
                                        if let Some(fi) = anim_fi {
                                            signals.push(VideoStudioSignal::SwitchToAnimFrame(fi));
                                        }
                                        if let Some(oid) = obj3d_id {
                                            signals.push(VideoStudioSignal::Focus3DObject(oid));
                                        } else if is_2d {
                                            signals.push(VideoStudioSignal::Focus2DClip(cid));
                                        } else {
                                            signals.push(VideoStudioSignal::FocusVideoClip(cid));
                                        }
                                        project.push_undo();

                                        if let Some((oid, ki)) = hit_3d_kf {
                                            state.selected_3d_kf = Some((oid, ki));
                                            state.selected_cam_kf = None;
                                            project.selected_keyframe_idx = None;
                                            state.dragging_3d_kf = Some((oid, ki));
                                        } else if let Some(ki) = kf_hit {
                                            project.selected_keyframe_idx = Some(ki);
                                            state.selected_3d_kf = None;
                                            state.selected_cam_kf = None;
                                            state.dragging_keyframe = Some((cid, ki));
                                        } else if (t_click - cs).abs() <= clip_edge_tol {
                                            state.trimming_left = Some((cid, cs, cd, csi));
                                        } else if (t_click - ce).abs() <= clip_edge_tol {
                                            state.trimming_right = Some((cid, cd));
                                        } else {
                                            state.dragging_clip = Some((cid, (t_click - cs).clamp(0.0, cd), ti));
                                        }
                                    } else {
                                        state.selected_3d_kf = None;
                                        state.selected_cam_kf = None;
                                        project.selected_keyframe_idx = None;
                                        stop_playback(project, audio_engine);
                                        project.playhead_secs = t_click;
                                        project.revision = project.revision.wrapping_add(1);
                                        scene_3d.camera_view_overridden = false;
                                    }
                                } else {
                                    state.selected_3d_kf = None;
                                    state.selected_cam_kf = None;
                                    project.selected_keyframe_idx = None;
                                    stop_playback(project, audio_engine);
                                    project.playhead_secs = t_click;
                                    project.revision = project.revision.wrapping_add(1);
                                    scene_3d.camera_view_overridden = false;
                                }
                            }
                        } else if lanes_resp.dragged() {
                            if let Some(pos) = lanes_resp.interact_pointer_pos() {
                                let t_now = ((pos.x - x0_lane) as f64 / pps + scroll).max(0.0);
                                state.snap_guide_secs = None;
                                state.drop_preview = None;
                                state.absorb_target_fbf = None;
                                let snap_or_raw = |proj: &VideoProject, raw_t: f64, ignore_id: u64| -> f64 {
                                    if alt_no_snap { raw_t } else { proj.snap_time(raw_t, ignore_id) }
                                };

                                if let Some((oid, ki)) = state.dragging_3d_kf {
                                    // Clip-local 3D keyframe drag (strictly stays attached to the 3D clip!)
                                    let (cs, cd) = (
                                        project.clip_start_for_3d_object(oid),
                                        project.clip_duration_for_3d_object(oid),
                                    );
                                    let snapped_abs = snap_or_raw(project, t_now, 0);
                                    if !alt_no_snap && (snapped_abs - t_now).abs() > 1e-4 {
                                        state.snap_guide_secs = Some(snapped_abs);
                                    }
                                    if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                        if let Some(k) = o.keyframes.get_mut(ki) {
                                            k.time_secs = (snapped_abs - cs).clamp(0.0, cd);
                                            scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                        }
                                    }
                                } else if let Some((cid, ki)) = state.dragging_keyframe {
                                    let snapped_abs = snap_or_raw(project, t_now, cid);
                                    if !alt_no_snap && (snapped_abs - t_now).abs() > 1e-4 {
                                        state.snap_guide_secs = Some(snapped_abs);
                                    }
                                    if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                        if let Some(kf) = c.keyframes.get_mut(ki) {
                                            kf.time_secs = (snapped_abs - c.start_secs).clamp(0.0, c.duration_secs);
                                        }
                                        project.revision = project.revision.wrapping_add(1);
                                    }
                                } else if let Some((cid, grab_off, orig_ti)) = state.dragging_clip {
                                    let clip_meta = project.clips.iter().find(|c| c.id == cid).map(|c| {
                                        (
                                            !c.is_audio_only() && c.is_3d_object_ref().is_none(),
                                            c.duration_secs,
                                            c.preferred_track_kind(),
                                            matches!(c.source, VideoClipSource::Image(_) | VideoClipSource::DrawingOverlay(_)),
                                        )
                                    });
                                    if let Some((is_visual, dur, pref_kind, is_absorbable_img)) = clip_meta {
                                        if show_3d && is_visual && pos.y < ruler_rect.min.y - 12.0 {
                                            state.dragging_clip_outside_to_3d = Some(cid);
                                        } else {
                                            state.dragging_clip_outside_to_3d = None;
                                            // Check if dragging an Image/Drawing clip directly over an FBF Group -> offer Absorb drop!
                                            if is_absorbable_img {
                                                if let Some(hti) = track_at_y(pos.y) {
                                                    if let Some(fbf_c) = project.clips.iter().find(|c| {
                                                        c.track_idx == hti
                                                            && c.is_fbf_group()
                                                            && t_now >= c.start_secs
                                                            && t_now <= c.end_secs()
                                                    }) {
                                                        state.absorb_target_fbf = Some(fbf_c.id);
                                                    }
                                                }
                                            }
                                            let raw_start = (t_now - grab_off).max(0.0);
                                            let snapped = snap_or_raw(project, raw_start, cid);
                                            if !alt_no_snap && (snapped - raw_start).abs() > 1e-4 {
                                                state.snap_guide_secs = Some(snapped);
                                            }
                                            // Compute exact CapCut vertical drop target (same track / other track / gap between tracks / empty space)!
                                            // Never spawn a spurious new track when dragging horizontally along your own track!
                                            let mut insert_at: Option<usize> = None;
                                            let mut tgt_track: Option<usize> = None;
                                            if track_lane_rects.is_empty() {
                                                insert_at = Some(0);
                                            } else {
                                                let (first_ti, first_r) = track_lane_rects.first().copied().unwrap();
                                                let (last_ti, last_r) = track_lane_rects.last().copied().unwrap();
                                                if pos.y < first_r.min.y - 4.0
                                                    || (first_ti != orig_ti && pos.y < first_r.min.y + 4.0)
                                                {
                                                    insert_at = Some(first_ti);
                                                } else if pos.y > last_r.max.y + 4.0
                                                    || (last_ti != orig_ti && pos.y > last_r.max.y - 4.0)
                                                {
                                                    insert_at = Some((last_ti + 1).min(num_tracks));
                                                } else {
                                                    for &(ti, r) in &track_lane_rects {
                                                        if pos.y >= r.min.y && pos.y <= r.max.y + 3.0 {
                                                            let near_top = pos.y - r.min.y < 5.5 && ti != orig_ti;
                                                            let near_bot = r.max.y - pos.y < 5.5 && ti != orig_ti;
                                                            if near_top {
                                                                insert_at = Some(ti);
                                                            } else if near_bot {
                                                                insert_at = Some(ti + 1);
                                                            } else if project.tracks[ti].kind != pref_kind {
                                                                // Dropping onto an incompatible track kind -> insert a matching track right here!
                                                                insert_at = Some(ti);
                                                            } else {
                                                                tgt_track = Some(ti);
                                                            }
                                                            break;
                                                        }
                                                    }
                                                }
                                            }

                                            // Live horizontal preview when staying on the same track!
                                            if tgt_track == Some(orig_ti) && insert_at.is_none() {
                                                if let Some(valid_s) = project.resolve_non_overlapping_start(orig_ti, snapped, dur, cid) {
                                                    if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                                        c.start_secs = valid_s;
                                                        project.revision = project.revision.wrapping_add(1);
                                                    }
                                                    state.drop_preview = Some((None, Some(orig_ti), valid_s, dur, pref_kind));
                                                }
                                            } else {
                                                state.drop_preview = Some((insert_at, tgt_track, snapped, dur, pref_kind));
                                            }
                                        }
                                    }
                                } else if let Some((cid, orig_s, orig_d, orig_in)) = state.trimming_left {
                                    let cur_ti = project.clips.iter().find(|c| c.id == cid).map(|c| c.track_idx).unwrap_or(0);
                                    let snapped = snap_or_raw(project, t_now, cid);
                                    if !alt_no_snap && (snapped - t_now).abs() > 1e-4 {
                                        state.snap_guide_secs = Some(snapped);
                                    }
                                    let new_s = snapped.clamp(0.0, orig_s + orig_d - 0.03);
                                    let new_d = (orig_s + orig_d - new_s).max(0.03);
                                    if !project.has_overlap(cur_ti, new_s, new_s + new_d, cid) {
                                        let mut shifted_3d: Option<(u64, f64)> = None;
                                        if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                            let prev_s = c.start_secs;
                                            let step_delta = new_s - prev_s;
                                            let total_delta = new_s - orig_s;
                                            c.start_secs = new_s;
                                            c.duration_secs = new_d;
                                            // Keep clip-local keyframes anchored in world time during left trim!
                                            if step_delta.abs() > 1e-7 {
                                                for kf in &mut c.keyframes {
                                                    kf.time_secs -= step_delta;
                                                }
                                                if let Some(oid) = c.is_3d_object_ref() {
                                                    shifted_3d = Some((oid, step_delta));
                                                }
                                            }
                                            if !c.reversed {
                                                c.source_in_secs = (orig_in + total_delta * c.speed as f64).max(0.0);
                                            }
                                            project.revision = project.revision.wrapping_add(1);
                                        }
                                        if let Some((oid, step_delta)) = shifted_3d {
                                            if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                                for kf in &mut o.keyframes {
                                                    kf.time_secs -= step_delta;
                                                }
                                                scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                            }
                                        }
                                    }
                                } else if let Some((cid, _)) = state.trimming_right {
                                    let (cur_ti, cs) = project.clips.iter().find(|c| c.id == cid).map(|c| (c.track_idx, c.start_secs)).unwrap_or((0, 0.0));
                                    let snapped = snap_or_raw(project, t_now, cid);
                                    if !alt_no_snap && (snapped - t_now).abs() > 1e-4 {
                                        state.snap_guide_secs = Some(snapped);
                                    }
                                    let new_d = (snapped - cs).max(0.03);
                                    if !project.has_overlap(cur_ti, cs, cs + new_d, cid) {
                                        if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                            c.duration_secs = new_d;
                                            project.revision = project.revision.wrapping_add(1);
                                        }
                                    }
                                }
                            }
                        } else if lanes_resp.drag_stopped() {
                            if let Some(cid) = state.dragging_clip_outside_to_3d.take() {
                                let drop_pos = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()));
                                signals.push(VideoStudioSignal::BindVideoClipTo3D {
                                    clip_id: cid,
                                    target_obj_id: None,
                                    drop_screen_pos: drop_pos,
                                });
                            } else if let Some((cid, _, _)) = state.dragging_clip {
                                if let Some(fbf_cid) = state.absorb_target_fbf.take() {
                                    signals.push(VideoStudioSignal::FbfAbsorbImageClip {
                                        fbf_clip_id: fbf_cid,
                                        img_clip_id: cid,
                                    });
                                } else if let Some((insert_at, tgt_track, snapped, _, _)) = state.drop_preview.take() {
                                    project.move_clip_to_track_or_insert(cid, insert_at, tgt_track, snapped);
                                }
                            }
                            if let Some((cid, _, _, _)) = state.trimming_left {
                                // Clamp any keyframes shifted during left trim cleanly into [0..=duration_secs]
                                if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                    let d = c.duration_secs;
                                    for kf in &mut c.keyframes {
                                        kf.time_secs = kf.time_secs.clamp(0.0, d);
                                    }
                                    if let Some(oid) = c.is_3d_object_ref() {
                                        if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                            for kf in &mut o.keyframes {
                                                kf.time_secs = kf.time_secs.clamp(0.0, d);
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some((oid, old_ki)) = state.dragging_3d_kf.take() {
                                if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                    let moved_t = o.keyframes.get(old_ki).map(|k| k.time_secs);
                                    o.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                                    if let Some(mt) = moved_t {
                                        state.selected_3d_kf = o
                                            .keyframes
                                            .iter()
                                            .position(|k| (k.time_secs - mt).abs() < 1e-6)
                                            .map(|ni| (oid, ni));
                                    }
                                }
                            }
                            if let Some((cid, old_ki)) = state.dragging_keyframe.take() {
                                if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                    let moved_t = c.keyframes.get(old_ki).map(|k| k.time_secs);
                                    c.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                                    if let Some(mt) = moved_t {
                                        project.selected_keyframe_idx = c
                                            .keyframes
                                            .iter()
                                            .position(|k| (k.time_secs - mt).abs() < 1e-6);
                                    }
                                }
                            }
                            state.dragging_clip = None;
                            state.drop_preview = None;
                            state.absorb_target_fbf = None;
                            state.snap_guide_secs = None;
                            state.trimming_left = None;
                            state.trimming_right = None;
                        } else if lanes_resp.clicked() {
                            if let Some(pos) = lanes_resp.interact_pointer_pos() {
                                let t_click = ((pos.x - x0_lane) as f64 / pps + scroll).max(0.0);
                                let tol = 10.0 / pps;
                                let min_vis_dur = 12.0 / pps;
                                if let Some(ti) = track_at_y(pos.y) {
                                    if let Some(c) = project.clips.iter().find(|c| {
                                        let vis_end = c.end_secs().max(c.start_secs + min_vis_dur);
                                        c.track_idx == ti && t_click >= c.start_secs && t_click <= vis_end
                                    }) {
                                        let cid = c.id;
                                        let cs = c.start_secs;
                                        let obj3d_id = c.is_3d_object_ref();
                                        let fbf_cell_hit = c.fbf_group().and_then(|g| g.cell_index_at((t_click - cs).max(0.0)));
                                        let is_2d = c.is_drawing_overlay()
                                            || c.is_fbf_group()
                                            || matches!(c.source, VideoClipSource::Image(_) | VideoClipSource::AnimFrame { .. });
                                        let anim_fi = c.is_anim_frame().map(|(_, fi)| fi);
                                        project.selected_clip_id = Some(cid);

                                        if let Some(ci) = fbf_cell_hit {
                                            if ctrl_mod && state.selected_fbf_clip_id == Some(cid) {
                                                if let Some(pos_i) = state.selected_fbf_cells.iter().position(|&x| x == ci) {
                                                    state.selected_fbf_cells.remove(pos_i);
                                                } else {
                                                    state.selected_fbf_cells.push(ci);
                                                }
                                                state.fbf_select_anchor = Some(ci);
                                            } else if shift_mod && state.selected_fbf_clip_id == Some(cid) {
                                                let anchor = state.fbf_select_anchor.unwrap_or(ci);
                                                let (lo, hi) = if anchor <= ci { (anchor, ci) } else { (ci, anchor) };
                                                state.selected_fbf_cells = (lo..=hi).collect();
                                            } else {
                                                state.selected_fbf_clip_id = Some(cid);
                                                state.selected_fbf_cells = vec![ci];
                                                state.fbf_select_anchor = Some(ci);
                                            }
                                            signals.push(VideoStudioSignal::FbfSelectCell { clip_id: cid, cell_idx: ci });
                                        } else {
                                            state.selected_fbf_clip_id = None;
                                            state.selected_fbf_cells.clear();
                                            state.fbf_select_anchor = None;
                                        }

                                        if let Some(fi) = anim_fi {
                                            signals.push(VideoStudioSignal::SwitchToAnimFrame(fi));
                                        }
                                        if let Some(oid) = obj3d_id {
                                            let hit_kf = scene_3d.objects.iter().find(|o| o.id == oid).and_then(|o| {
                                                o.keyframes
                                                    .iter()
                                                    .enumerate()
                                                    .filter_map(|(ki, k)| {
                                                        let d = ((cs + k.time_secs) - t_click).abs();
                                                        (d <= tol).then_some((ki, d))
                                                    })
                                                    .min_by(|a, b| a.1.total_cmp(&b.1))
                                                    .map(|(ki, _)| ki)
                                            });
                                            state.selected_3d_kf = hit_kf.map(|ki| (oid, ki));
                                            state.selected_cam_kf = None;
                                            project.selected_keyframe_idx = None;
                                            signals.push(VideoStudioSignal::Focus3DObject(oid));
                                        } else {
                                            state.selected_3d_kf = None;
                                            state.selected_cam_kf = None;
                                            project.selected_keyframe_idx = c
                                                .keyframes
                                                .iter()
                                                .enumerate()
                                                .filter_map(|(ki, k)| {
                                                    let d = ((cs + k.time_secs) - t_click).abs();
                                                    (d <= tol).then_some((ki, d))
                                                })
                                                .min_by(|a, b| a.1.total_cmp(&b.1))
                                                .map(|(ki, _)| ki);
                                            if is_2d {
                                                signals.push(VideoStudioSignal::Focus2DClip(cid));
                                            } else {
                                                signals.push(VideoStudioSignal::FocusVideoClip(cid));
                                            }
                                        }
                                    } else {
                                        state.selected_3d_kf = None;
                                        state.selected_cam_kf = None;
                                        project.selected_keyframe_idx = None;
                                        stop_playback(project, audio_engine);
                                        project.playhead_secs = t_click;
                                        project.revision = project.revision.wrapping_add(1);
                                        scene_3d.camera_view_overridden = false;
                                    }
                                } else {
                                    state.selected_3d_kf = None;
                                    state.selected_cam_kf = None;
                                    project.selected_keyframe_idx = None;
                                    stop_playback(project, audio_engine);
                                    project.playhead_secs = t_click;
                                    project.revision = project.revision.wrapping_add(1);
                                    scene_3d.camera_view_overridden = false;
                                }
                            }
                        }

                        // ── DRAW CAPCUT DROP PREVIEW, GLOWING NEW-TRACK INSERTION LINE, SNAP GUIDE & RED PLAYHEAD! ──
                        let ov_p = ui.painter_at(lanes_full_rect);
                        if let Some((insert_at, tgt_track, prev_s, prev_d, kind)) = state.drop_preview {
                            let px0 = x0_lane + ((prev_s - scroll) * pps) as f32;
                            let px1 = x0_lane + ((prev_s + prev_d - scroll) * pps) as f32;
                            if let Some(ins_idx) = insert_at {
                                let line_y = if ins_idx == 0 {
                                    body_rect.min.y + 2.0
                                } else if ins_idx <= num_tracks {
                                    (body_rect.min.y + ins_idx as f32 * track_h - state.track_scroll_y - 1.5)
                                        .clamp(body_rect.min.y + 2.0, body_rect.max.y - 2.0)
                                } else {
                                    body_rect.max.y - 2.0
                                };
                                ov_p.line_segment(
                                    [pos2(x0_lane, line_y), pos2(x1_lane, line_y)],
                                    Stroke::new(3.0, TPX_EMERALD),
                                );
                                let kind_lbl = match kind {
                                    VideoTrackKind::Video => "Video",
                                    VideoTrackKind::Drawing2D => "2D / Image",
                                    VideoTrackKind::FrameByFrame2D => "2D Anim (FBF)",
                                    VideoTrackKind::Object3D => "3D",
                                    VideoTrackKind::Text => "Text",
                                    VideoTrackKind::Audio => "Audio",
                                };
                                ov_p.text(
                                    pos2(px0.clamp(x0_lane + 6.0, x1_lane - 140.0), (line_y - 9.0).max(body_rect.min.y + 8.0)),
                                    egui::Align2::LEFT_CENTER,
                                    format!("+ New {kind_lbl} Track"),
                                    egui::FontId::proportional(10.0),
                                    TPX_EMERALD,
                                );
                            } else if let Some(ti) = tgt_track {
                                if let Some((_, r)) = track_lane_rects.iter().find(|(i, _)| *i == ti) {
                                    let ghost = Rect::from_min_max(
                                        pos2(px0, r.min.y + 2.0),
                                        pos2(px1.max(px0 + 12.0), r.max.y - 2.0),
                                    );
                                    ov_p.rect_filled(ghost, CornerRadius::same(4), Color32::from_rgba_unmultiplied(30, 238, 118, 55));
                                    ov_p.rect_stroke(ghost, CornerRadius::same(4), Stroke::new(1.5, TPX_EMERALD), egui::StrokeKind::Inside);
                                }
                            }
                        }
                        if let Some(snap_t) = state.snap_guide_secs {
                            let sx = x0_lane + ((snap_t - scroll) * pps) as f32;
                            if sx >= x0_lane && sx <= x1_lane {
                                ov_p.line_segment([pos2(sx, body_rect.min.y), pos2(sx, body_rect.max.y)], Stroke::new(1.5, TPX_MINT));
                            }
                        }
                        let ph_x = x0_lane + ((project.playhead_secs - scroll) * pps) as f32;
                        if ph_x >= x0_lane && ph_x <= x1_lane {
                            ov_p.line_segment([pos2(ph_x, body_rect.min.y), pos2(ph_x, body_rect.max.y)], Stroke::new(1.8, Color32::from_rgb(255, 85, 105)));
                        }

                        // ── DEDICATED CAPCUT VERTICAL SCROLLBAR (Right Edge of Tracks) ──
                        let vp_sc = ui.painter_at(vscroll_rect);
                        vp_sc.rect_filled(vscroll_rect, 4.0, Color32::from_rgb(18, 22, 24));
                        let v_resp = ui.interact(vscroll_rect, ui.id().with("tcs_tl_vscroll"), Sense::click_and_drag());
                        if max_scroll_y > 1.0 {
                            let thumb_frac = (body_h / content_h).clamp(0.14, 1.0);
                            let thumb_h = (body_h * thumb_frac).max(20.0);
                            let avail_y = (body_h - thumb_h).max(1.0);
                            let thumb_y = vscroll_rect.min.y + (state.track_scroll_y / max_scroll_y) * avail_y;
                            let thumb_r = Rect::from_min_size(pos2(vscroll_rect.min.x + 2.0, thumb_y), vec2(vscroll_w - 4.0, thumb_h));
                            vp_sc.rect_filled(thumb_r, 3.0, if v_resp.hovered() || v_resp.dragged() { TPX_EMERALD } else { Color32::from_rgb(78, 96, 92) });
                            if v_resp.drag_started() {
                                if let Some(p) = v_resp.interact_pointer_pos() {
                                    state.dragging_v_scroll = Some((p.y, state.track_scroll_y));
                                }
                            } else if v_resp.dragged() {
                                if let (Some(p), Some((sy0, s0))) = (v_resp.interact_pointer_pos(), state.dragging_v_scroll) {
                                    state.track_scroll_y = (s0 + ((p.y - sy0) / avail_y) * max_scroll_y).clamp(0.0, max_scroll_y);
                                }
                            } else if v_resp.drag_stopped() {
                                state.dragging_v_scroll = None;
                            } else if v_resp.clicked() {
                                if let Some(p) = v_resp.interact_pointer_pos() {
                                    let f = ((p.y - vscroll_rect.min.y - thumb_h * 0.5) / avail_y).clamp(0.0, 1.0);
                                    state.track_scroll_y = f * max_scroll_y;
                                }
                            }
                        }

                        if let Some(i) = del_track {
                            let doomed: Vec<(u64, Option<u64>)> = project
                                .clips
                                .iter()
                                .filter(|c| c.track_idx == i)
                                .map(|c| (c.id, c.is_3d_object_ref()))
                                .collect();
                            project.remove_track(i);
                            for (cid, maybe_oid) in doomed {
                                signals.push(VideoStudioSignal::RemoveClipLayer(cid));
                                if let Some(oid) = maybe_oid {
                                    if state.selected_3d_kf.map(|(o, _)| o) == Some(oid) {
                                        state.selected_3d_kf = None;
                                    }
                                    if !project.clips.iter().any(|c| c.is_3d_object_ref() == Some(oid)) {
                                        scene_3d.objects.retain(|o| o.id != oid);
                                        if scene_3d.selected_obj_id == Some(oid) {
                                            scene_3d.selected_obj_id = scene_3d.objects.last().map(|o| o.id);
                                        }
                                        scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                    }
                                }
                            }
                        }
                        if let Some((a, b)) = swap_track {
                            project.move_track(a, b);
                        }

                        // ── DEDICATED CAPCUT HORIZONTAL SCROLLBAR (Bottom of Lanes) ──
                        let (hbar_row, _) = ui.allocate_exact_size(vec2(total_w, hscroll_h), Sense::hover());
                        let hbar_rect = Rect::from_min_size(pos2(hbar_row.min.x + header_w, hbar_row.min.y + 2.0), vec2(lane_w, hscroll_h - 3.0));
                        let hp = ui.painter_at(hbar_row);
                        hp.text(
                            pos2(hbar_row.min.x + 4.0, hbar_row.center().y),
                            egui::Align2::LEFT_CENTER,
                            "Wheel: Sideways · Ctrl: Zoom · Shift: Up/Dn",
                            egui::FontId::proportional(8.8),
                            Color32::from_rgb(120, 134, 130),
                        );
                        hp.rect_filled(hbar_rect, 4.0, Color32::from_rgb(18, 22, 24));
                        let h_resp = ui.interact(hbar_rect, ui.id().with("tcs_tl_hscroll"), Sense::click_and_drag());
                        let h_frac = (visible_secs / max_timeline_secs).clamp(0.08, 1.0) as f32;
                        let h_thumb_w = (hbar_rect.width() * h_frac).max(28.0);
                        let h_avail_x = (hbar_rect.width() - h_thumb_w).max(1.0);
                        let h_ratio = if max_scroll_secs > 1e-4 { (project.scroll_secs / max_scroll_secs) as f32 } else { 0.0 };
                        let h_thumb_x = hbar_rect.min.x + h_ratio * h_avail_x;
                        let h_thumb_r = Rect::from_min_size(pos2(h_thumb_x, hbar_rect.min.y + 1.5), vec2(h_thumb_w, hbar_rect.height() - 3.0));
                        hp.rect_filled(h_thumb_r, 3.5, if h_resp.hovered() || h_resp.dragged() { TPX_EMERALD } else { Color32::from_rgb(82, 102, 98) });
                        if h_resp.drag_started() {
                            if let Some(p) = h_resp.interact_pointer_pos() {
                                state.dragging_h_scroll = Some((p.x, project.scroll_secs));
                            }
                        } else if h_resp.dragged() {
                            if let (Some(p), Some((sx0, s0))) = (h_resp.interact_pointer_pos(), state.dragging_h_scroll) {
                                let delta_secs = ((p.x - sx0) / h_avail_x) as f64 * max_scroll_secs;
                                project.scroll_secs = (s0 + delta_secs).clamp(0.0, max_scroll_secs);
                            }
                        } else if h_resp.drag_stopped() {
                            state.dragging_h_scroll = None;
                        } else if h_resp.clicked() {
                            if let Some(p) = h_resp.interact_pointer_pos() {
                                let f = ((p.x - hbar_rect.min.x - h_thumb_w * 0.5) / h_avail_x).clamp(0.0, 1.0) as f64;
                                project.scroll_secs = f * max_scroll_secs;
                            }
                        }
                    },
                );

                // Optional INLINE CUBIC-BEZIER CURVE DRAWER (right side of Unified Timeline!)
                if state.show_curve_drawer {
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        vec2(curve_w, body_avail_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.label(RichText::new("Keyframe Motion Curve").strong().size(10.5).color(Color32::from_rgb(205, 130, 255)));
                            if let Some((oid, ki)) = state.selected_3d_kf {
                                if let Some(obj) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                    if let Some(kf) = obj.keyframes.get_mut(ki) {
                                        ui.label(RichText::new(format!("3D '{}' KF #{} ({:.2}s)", obj.name, ki + 1, kf.time_secs)).size(9.5).color(TPX_MINT));
                                        if render_curve_editor(ui, "tl_3d_kf_curve", &mut kf.easing) {
                                            scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                        }
                                    }
                                }
                            } else if let Some(ki) = state.selected_cam_kf {
                                if let Some(kf) = scene_3d.camera.keyframes.get_mut(ki) {
                                    ui.label(RichText::new(format!("3D Camera KF #{} ({:.2}s)", ki + 1, kf.time_secs)).size(9.5).color(Color32::from_rgb(130, 200, 255)));
                                    if render_curve_editor(ui, "tl_cam_kf_curve", &mut kf.easing) {
                                        scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                    }
                                }
                            } else if let Some(ki) = project.selected_keyframe_idx {
                                let mut edited = false;
                                if let Some(clip) = project.selected_clip_mut() {
                                    if let Some(kf) = clip.keyframes.get_mut(ki) {
                                        ui.label(RichText::new(format!("Clip '{}' KF #{} ({:.2}s)", clip.name, ki + 1, kf.time_secs)).size(9.5).color(TPX_EMERALD));
                                        if render_curve_editor(ui, "tl_vid_kf_curve", &mut kf.easing) {
                                            edited = true;
                                        }
                                    }
                                }
                                if edited {
                                    project.revision = project.revision.wrapping_add(1);
                                }
                            } else {
                                ui.label(RichText::new("Click any Video or 3D keyframe diamond to sculpt its Bezier curve!").weak().size(10.0));
                                render_curve_editor(ui, "tl_default_curve", &mut state.default_kf_easing);
                            }
                        },
                    );
                }
            });
        });

    state.panel_hovered = dock_resp.response.hovered()
        || ctx.input(|i| {
            i.pointer
                .latest_pos()
                .map(|p| dock_resp.response.rect.contains(p))
                .unwrap_or(false)
        });

    // Visual floating drag badge when dragging a video clip from the timeline onto the 3D scene!
    if let Some(cid) = state.dragging_clip_outside_to_3d {
        if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
            let cname = project
                .clips
                .iter()
                .find(|c| c.id == cid)
                .map(|c| c.name.as_str())
                .unwrap_or("Video");
            egui::Area::new(egui::Id::new("tcs_drag_vid_to_3d_badge"))
                .fixed_pos(ptr + vec2(14.0, -24.0))
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::NONE
                        .fill(Color32::from_rgba_unmultiplied(16, 36, 26, 235))
                        .stroke(Stroke::new(1.5, TPX_EMERALD))
                        .corner_radius(5.0)
                        .inner_margin(egui::Margin::symmetric(8, 4))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Drop '{cname}' onto 3D Object -> Live Video Texture!"))
                                    .strong()
                                    .size(11.0)
                                    .color(TPX_EMERALD),
                            );
                        });
                });
        }
    }

    // Centralized `Del / Entf` handling lives in `PaintItApp::handle_shortcuts` so pressing Delete
    // executes EXACTLY ONCE (never double-deleting both a keyframe and its clip!).
    let _ = dock_resp;
}

/// Optional Floating Pop-Out **Video & Keyframe Inspector** (ONLY shown when user clicks `Pop Out` from the docked panel!).
pub fn render_video_clip_inspector_floating_window(
    ctx: &Context,
    project: &mut VideoProject,
    show_3d: bool,
    state: &mut VideoStudioUiState,
    open_flag: &mut bool,
    docked_flag: &mut bool,
    signals: &mut Vec<VideoStudioSignal>,
) {
    if !*open_flag || *docked_flag {
        return;
    }
    let mut open = *open_flag;

    Window::new("Video & Keyframe Inspector (Pop-Out)")
        .id(egui::Id::new("tcs_video_clip_inspector_win"))
        .open(&mut open)
        .default_size(vec2(304.0, 420.0))
        .default_pos(egui::pos2(288.0, 108.0))
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Floating Video Inspector").strong().size(10.5).color(Color32::from_rgb(110, 190, 255)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("Dock Back")
                        .on_hover_text("Snap Video Inspector back into the integrated side panel")
                        .clicked()
                    {
                        *docked_flag = true;
                    }
                });
            });
            ui.separator();
            render_video_clip_inspector_contents(ui, project, show_3d, state, signals);
        });

    *open_flag = open;
}

/// Core Video Clip & Cubic-Bezier Keyframe Inspector — rendered **docked inside the integrated right panel by default**!
pub fn render_video_clip_inspector_contents(
    ui: &mut egui::Ui,
    project: &mut VideoProject,
    show_3d: bool,
    state: &mut VideoStudioUiState,
    signals: &mut Vec<VideoStudioSignal>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for tab in VideoInspectorTab::ALL {
            if ui
                .selectable_label(state.inspector_tab == tab, RichText::new(tab.name()).size(10.5))
                .clicked()
            {
                state.inspector_tab = tab;
            }
        }
    });
    ui.separator();

            let ph = project.playhead_secs;
            let sel_kf = project.selected_keyframe_idx;
            let Some(clip) = project.selected_clip_mut() else {
                ui.label(
                    RichText::new(
                        "Click any clip on the Timeline below (or drop a Video / Image / Audio file) to edit Transform, Cubic-Bezier Keyframes, In/Out Animations, Color, Effects & Chroma Key!",
                    )
                    .weak()
                    .size(11.0),
                );
                return;
            };

            let mut dirty = false;
            let mut detach_req = false;
            let mut bind_3d_req: Option<u64> = None;
            let mut open_audio_req: Option<(u64, String, Vec<(f32, f32)>, u32)> = None;

            ui.horizontal(|ui| {
                ui.label(RichText::new(&clip.name).strong().size(12.0).color(TPX_MINT));
                if show_3d && !clip.is_audio_only() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(RichText::new("-> Map onto 3D Cube").color(TPX_EMERALD))
                            .on_hover_text("Apply this live playing video as the texture of the selected 3D object!")
                            .clicked()
                        {
                            bind_3d_req = Some(clip.id);
                        }
                    });
                }
            });

            ScrollArea::vertical().id_salt("vid_insp_win_scroll").show(ui, |ui| {
                match state.inspector_tab {
                    VideoInspectorTab::Transform => {
                        // Sync evaluated animated values into the sliders so editing ONE slider on a keyframed clip
                        // NEVER snaps the other animated channels back to stale base values!
                        if !clip.keyframes.is_empty() {
                            let lt = (ph - clip.start_secs).max(0.0);
                            let (epx, epy, esc, erot, eop) = clip.eval_transform(lt);
                            let (ep3, er3, es3) = clip.eval_transform_3d(lt);
                            clip.pos_x = epx;
                            clip.pos_y = epy;
                            clip.scale = esc;
                            clip.rotation_deg = erot;
                            clip.opacity = eop;
                            clip.pos_3d = ep3;
                            clip.rot_3d_deg = er3;
                            clip.scale_3d = es3;
                        }
                        let mut tr_changed = false;
                        tr_changed |= ui.add(egui::Slider::new(&mut clip.pos_x, -1.0..=1.0).text("Pos X")).changed();
                        tr_changed |= ui.add(egui::Slider::new(&mut clip.pos_y, -1.0..=1.0).text("Pos Y")).changed();
                        tr_changed |= ui.add(egui::Slider::new(&mut clip.scale, 0.05..=4.0).text("Scale")).changed();
                        tr_changed |= ui.add(egui::Slider::new(&mut clip.rotation_deg, -360.0..=360.0).text("Rotate°")).changed();
                        tr_changed |= ui.add(egui::Slider::new(&mut clip.opacity, 0.0..=1.0).text("Opacity")).changed();
                        if tr_changed {
                            clip.auto_keyframe_if_animated(ph, state.default_kf_easing);
                            dirty = true;
                        }
                        dirty |= ui
                            .checkbox(&mut clip.perspective_3d, "3D Perspective Plane")
                            .on_hover_text("Unchecked (default): keeps 2D/Video flat & distortion-free (Z only controls front/back & 3D occlusion!). Checked: renders as perspective-distorted 3D plane.")
                            .changed();
                        dirty |= ui
                            .add(egui::Slider::new(&mut clip.z_offset, -4.0..=4.0).text("Z Offset"))
                            .on_hover_text("+Z = closer/front, -Z = further/back (overrides track Z order!)")
                            .changed();
                        if show_3d {
                            ui.separator();
                            ui.label(RichText::new("3D World Space Transform (Drag RGB Gizmo on Canvas!)").strong().size(10.5).color(Color32::from_rgb(205, 130, 255)));
                            let mut t3_ch = false;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Pos:").size(10.0));
                                t3_ch |= ui.add(DragValue::new(&mut clip.pos_3d[0]).speed(0.05).prefix("X:")).changed();
                                t3_ch |= ui.add(DragValue::new(&mut clip.pos_3d[1]).speed(0.05).prefix("Y:")).changed();
                                t3_ch |= ui.add(DragValue::new(&mut clip.pos_3d[2]).speed(0.05).prefix("Z:")).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Rot:").size(10.0));
                                t3_ch |= ui.add(DragValue::new(&mut clip.rot_3d_deg[0]).speed(1.0).prefix("X:")).changed();
                                t3_ch |= ui.add(DragValue::new(&mut clip.rot_3d_deg[1]).speed(1.0).prefix("Y:")).changed();
                                t3_ch |= ui.add(DragValue::new(&mut clip.rot_3d_deg[2]).speed(1.0).prefix("Z:")).changed();
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Scl:").size(10.0));
                                t3_ch |= ui.add(DragValue::new(&mut clip.scale_3d[0]).range(0.05..=15.0).speed(0.03).prefix("X:")).changed();
                                t3_ch |= ui.add(DragValue::new(&mut clip.scale_3d[1]).range(0.05..=15.0).speed(0.03).prefix("Y:")).changed();
                                t3_ch |= ui.add(DragValue::new(&mut clip.scale_3d[2]).range(0.05..=15.0).speed(0.03).prefix("Z:")).changed();
                            });
                            if t3_ch {
                                clip.auto_keyframe_if_animated(ph, state.default_kf_easing);
                                dirty = true;
                            }
                        }
                        ui.horizontal(|ui| {
                            dirty |= ui.checkbox(&mut clip.flip_h, "Flip H").changed();
                            dirty |= ui.checkbox(&mut clip.flip_v, "Flip V").changed();
                            dirty |= ui.checkbox(&mut clip.reversed, "Reverse").changed();
                        });
                        dirty |= ui.add(egui::Slider::new(&mut clip.speed, 0.1..=8.0).logarithmic(true).text("Speed x")).changed();
                        ComboBox::from_id_salt("vid_blend_win")
                            .selected_text(format!("Blend: {}", clip.blend_mode.name()))
                            .show_ui(ui, |ui| {
                                for m in BlendMode::ALL {
                                    dirty |= ui.selectable_value(&mut clip.blend_mode, m, m.name()).changed();
                                }
                            });
                        if ui.small_button("Reset Transform").clicked() {
                            clip.pos_x = 0.0;
                            clip.pos_y = 0.0;
                            clip.scale = 1.0;
                            clip.rotation_deg = 0.0;
                            clip.opacity = 1.0;
                            clip.z_offset = 0.0;
                            clip.pos_3d = [0.0, 0.0, 0.0];
                            clip.rot_3d_deg = [0.0, 0.0, 0.0];
                            clip.scale_3d = [1.0, 1.0, 1.0];
                            clip.perspective_3d = false;
                            clip.auto_keyframe_if_animated(ph, state.default_kf_easing);
                            dirty = true;
                        }
                    }

                    VideoInspectorTab::Keyframes => {
                        let local_t = (ph - clip.start_secs).clamp(0.0, clip.duration_secs);
                        ui.label(RichText::new(format!("Clip Keyframes ({}) @ local {:.2}s", clip.keyframes.len(), local_t)).strong().color(TPX_EMERALD));
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("+ Add/Update Keyframe").strong().color(Color32::from_rgb(12, 20, 16)))
                                        .fill(TPX_EMERALD),
                                )
                                .clicked()
                            {
                                clip.add_or_update_keyframe_with_easing(local_t, state.default_kf_easing);
                                dirty = true;
                            }
                            if ui.small_button("Del @ Playhead").clicked() {
                                if clip.remove_keyframe_near(local_t) {
                                    dirty = true;
                                }
                            }
                        });
                        ui.separator();

                        // Interactive Cubic-Bezier Motion Curve Editor for selected (or current segment) keyframe!
                        let active_kf_idx = sel_kf
                            .filter(|&i| i < clip.keyframes.len())
                            .or_else(|| {
                                clip.keyframes
                                    .iter()
                                    .rposition(|k| k.time_secs <= local_t + 0.05)
                            });

                        if let Some(ki) = active_kf_idx {
                            ui.label(RichText::new(format!("Curve from Keyframe #{} ({:.2}s) -> Next:", ki + 1, clip.keyframes[ki].time_secs)).size(10.5));
                            if render_curve_editor(ui, "vid_kf_curve", &mut clip.keyframes[ki].easing) {
                                state.default_kf_easing = clip.keyframes[ki].easing;
                                dirty = true;
                            }
                        } else {
                            ui.label(RichText::new("Default Easing for New Keyframes:").size(10.5).weak());
                            render_curve_editor(ui, "vid_kf_default_curve", &mut state.default_kf_easing);
                        }

                        if !clip.keyframes.is_empty() {
                            ui.separator();
                            let mut del_ki = None;
                            for (i, k) in clip.keyframes.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("#{}: {:.2}s · ({:.2},{:.2}) · {:.0}% · {}", i + 1, k.time_secs, k.pos_x, k.pos_y, k.scale * 100.0, k.easing.name())).size(10.0));
                                    if ui.small_button("x").clicked() {
                                        del_ki = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = del_ki {
                                clip.keyframes.remove(i);
                                dirty = true;
                            }
                        }
                    }

                    VideoInspectorTab::Animation => {
                        ui.label(RichText::new("In Animation").strong().color(TPX_EMERALD));
                        ComboBox::from_id_salt("vid_in_win")
                            .selected_text(clip.anim_in.name())
                            .show_ui(ui, |ui| {
                                for k in ClipAnimKind::ALL {
                                    dirty |= ui.selectable_value(&mut clip.anim_in, k, k.name()).changed();
                                }
                            });
                        dirty |= ui.add(egui::Slider::new(&mut clip.anim_in_secs, 0.0..=3.0).text("In Dur (s)")).changed();
                        ui.add_space(4.0);
                        ui.label(RichText::new("Out Animation").strong().color(TPX_MINT));
                        ComboBox::from_id_salt("vid_out_win")
                            .selected_text(clip.anim_out.name())
                            .show_ui(ui, |ui| {
                                for k in ClipAnimKind::ALL {
                                    dirty |= ui.selectable_value(&mut clip.anim_out, k, k.name()).changed();
                                }
                            });
                        dirty |= ui.add(egui::Slider::new(&mut clip.anim_out_secs, 0.0..=3.0).text("Out Dur (s)")).changed();
                        ComboBox::from_id_salt("vid_ease_win")
                            .selected_text(format!("Ease: {}", clip.anim_easing.name()))
                            .show_ui(ui, |ui| {
                                for e in EasingKind::ALL {
                                    dirty |= ui.selectable_value(&mut clip.anim_easing, e, e.name()).changed();
                                }
                            });
                    }

                    VideoInspectorTab::Text => {
                        if let VideoClipSource::Text(td) = &mut clip.source {
                            dirty |= ui.text_edit_multiline(&mut td.text).changed();
                            let fonts = system_fonts();
                            ComboBox::from_id_salt("vid_txt_font_win")
                                .selected_text(&td.font_family)
                                .show_ui(ui, |ui| {
                                    for f in fonts.families.iter().take(60) {
                                        dirty |= ui.selectable_value(&mut td.font_family, f.clone(), f).changed();
                                    }
                                });
                            dirty |= ui.add(egui::Slider::new(&mut td.font_size, 14.0..=200.0).text("Size px")).changed();
                            ui.horizontal(|ui| {
                                let mut c = td.color.to_egui();
                                if ui.color_edit_button_srgba(&mut c).changed() {
                                    td.color = ColorRgba::new(c.r(), c.g(), c.b(), c.a());
                                    dirty = true;
                                }
                                dirty |= ui.checkbox(&mut td.stroke_enabled, "Outline").changed();
                                dirty |= ui.checkbox(&mut td.shadow_enabled, "Shadow").changed();
                                dirty |= ui.checkbox(&mut td.bg_box_enabled, "Box").changed();
                            });
                            ComboBox::from_id_salt("vid_txt_in_w")
                                .selected_text(format!("In: {}", td.anim_in.name()))
                                .show_ui(ui, |ui| {
                                    for a in TextAnimKind::ALL {
                                        dirty |= ui.selectable_value(&mut td.anim_in, a, a.name()).changed();
                                    }
                                });
                            ComboBox::from_id_salt("vid_txt_out_w")
                                .selected_text(format!("Out: {}", td.anim_out.name()))
                                .show_ui(ui, |ui| {
                                    for a in TextAnimKind::ALL {
                                        dirty |= ui.selectable_value(&mut td.anim_out, a, a.name()).changed();
                                    }
                                });
                        } else {
                            ui.label(RichText::new("Select a Text clip (or click '+ Text' on the Timeline).").weak());
                        }
                    }

                    VideoInspectorTab::Adjust => {
                        ComboBox::from_id_salt("vid_flt_win")
                            .selected_text(clip.filter.name())
                            .show_ui(ui, |ui| {
                                for f in VideoFilterKind::ALL {
                                    dirty |= ui.selectable_value(&mut clip.filter, f, f.name()).changed();
                                }
                            });
                        if clip.filter != VideoFilterKind::None {
                            dirty |= ui.add(egui::Slider::new(&mut clip.filter_intensity, 0.0..=1.0).text("Strength")).changed();
                        }
                        ui.separator();
                        let a = &mut clip.adjustments;
                        dirty |= ui.add(egui::Slider::new(&mut a.exposure, -1.0..=1.0).text("Exposure")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut a.brightness, -1.0..=1.0).text("Brightness")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut a.contrast, -1.0..=1.0).text("Contrast")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut a.saturation, -1.0..=1.0).text("Saturation")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut a.temperature, -1.0..=1.0).text("Temp")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut a.vignette, 0.0..=1.0).text("Vignette")).changed();
                        if ui.small_button("Reset Color").clicked() {
                            clip.filter = VideoFilterKind::None;
                            clip.adjustments = VideoAdjustments::default();
                            dirty = true;
                        }
                    }

                    VideoInspectorTab::Effects => {
                        ComboBox::from_id_salt("vid_fx_win")
                            .selected_text(clip.effect.name())
                            .show_ui(ui, |ui| {
                                for e in VideoEffectKind::ALL {
                                    dirty |= ui.selectable_value(&mut clip.effect, e, e.name()).changed();
                                }
                            });
                        if clip.effect != VideoEffectKind::None {
                            dirty |= ui.add(egui::Slider::new(&mut clip.effect_intensity, 0.0..=1.0).text("Intensity")).changed();
                        }
                    }

                    VideoInspectorTab::Audio => {
                        ui.checkbox(&mut clip.audio_muted, "Mute Clip Audio");
                        ui.add(egui::Slider::new(&mut clip.audio_volume, 0.0..=3.0).text("Volume"));
                        ui.add(egui::Slider::new(&mut clip.audio_fade_in, 0.0..=3.0).text("Fade In (s)"));
                        ui.add(egui::Slider::new(&mut clip.audio_fade_out, 0.0..=3.0).text("Fade Out (s)"));
                        if clip.embedded_audio.is_some() && ui.button("Separate Audio from Video").clicked() {
                            detach_req = true;
                        }
                        let audio_ref = match &clip.source {
                            VideoClipSource::AudioOnly { samples, sample_rate, .. } => Some((samples.clone(), *sample_rate)),
                            _ => clip.embedded_audio.clone(),
                        };
                        if let Some((samps, sr)) = audio_ref {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("Edit in Audio Pop-Out (Noise Reduction / EQ)").strong().color(Color32::from_rgb(12, 20, 16)))
                                        .fill(TPX_MINT),
                                )
                                .clicked()
                            {
                                open_audio_req = Some((clip.id, clip.name.clone(), (*samps).clone(), sr));
                            }
                        }
                    }

                    VideoInspectorTab::MaskChroma => {
                        ComboBox::from_id_salt("vid_mask_w")
                            .selected_text(clip.mask_shape.name())
                            .show_ui(ui, |ui| {
                                for m in ClipMaskShape::ALL {
                                    dirty |= ui.selectable_value(&mut clip.mask_shape, m, m.name()).changed();
                                }
                            });
                        if clip.mask_shape != ClipMaskShape::None {
                            dirty |= ui.add(egui::Slider::new(&mut clip.mask_feather, 0.0..=0.35).text("Feather")).changed();
                            dirty |= ui.checkbox(&mut clip.mask_invert, "Invert Mask").changed();
                        }
                        ui.separator();
                        dirty |= ui.checkbox(&mut clip.chroma_key.enabled, "Chroma Key (Green/Blue Screen)").changed();
                        if clip.chroma_key.enabled {
                            ui.horizontal(|ui| {
                                let mut c = clip.chroma_key.key_color.to_egui();
                                if ui.color_edit_button_srgba(&mut c).changed() {
                                    clip.chroma_key.key_color = ColorRgba::new(c.r(), c.g(), c.b(), 255);
                                    dirty = true;
                                }
                                if ui.small_button("Green").clicked() {
                                    clip.chroma_key.key_color = ColorRgba::new(0, 220, 60, 255);
                                    dirty = true;
                                }
                                if ui.small_button("Blue").clicked() {
                                    clip.chroma_key.key_color = ColorRgba::new(20, 80, 235, 255);
                                    dirty = true;
                                }
                            });
                            dirty |= ui.add(egui::Slider::new(&mut clip.chroma_key.tolerance, 0.05..=0.75).text("Tolerance")).changed();
                            dirty |= ui.add(egui::Slider::new(&mut clip.chroma_key.softness, 0.01..=0.35).text("Softness")).changed();
                            dirty |= ui.add(egui::Slider::new(&mut clip.chroma_key.spill_suppress, 0.0..=1.0).text("Spill")).changed();
                        }
                    }
                }
            });

            if dirty {
                project.revision = project.revision.wrapping_add(1);
            }
            if detach_req {
                match project.detach_audio_from_selected() {
                    Ok(_) => signals.push(VideoStudioSignal::Toast("Separated Audio onto Audio Track!".into())),
                    Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                }
            }
            if let Some(cid) = bind_3d_req {
                signals.push(VideoStudioSignal::BindVideoClipTo3D {
                    clip_id: cid,
                    target_obj_id: None,
                    drop_screen_pos: None,
                });
            }
            if let Some((cid, name, samples, sr)) = open_audio_req {
                signals.push(VideoStudioSignal::OpenClipInAudioPopout {
                    clip_id: cid,
                    name,
                    samples,
                    sample_rate: sr,
                });
            }
}
