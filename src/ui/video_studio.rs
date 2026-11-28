use std::sync::Arc;

use egui::{
    pos2, vec2, Color32, ComboBox, Context, CornerRadius, DragValue, Key, Rect, RichText,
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
    /// User clicked a 2D Drawing / Image clip on the unified timeline -> switch edit focus to 2D Canvas (NEVER touching 3D)!
    Focus2DClip(u64),
    /// User clicked a Video / Text clip on the unified timeline -> focus Video Clip Inspector!
    FocusVideoClip(u64),
    /// User clicked "+ Draw Frame" -> create a 1-frame transparent drawing overlay at playhead!
    CreateDrawingOverlayAtPlayhead,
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
    /// When dragging a clip in the timeline; if dragged ABOVE the timeline dock onto the canvas/3D panel,
    /// switches into "Drag Video Clip -> 3D Cube" payload mode!
    pub dragging_clip: Option<(u64, f64, usize)>, // (clip_id, grab_offset_secs, orig_track)
    pub dragging_clip_outside_to_3d: Option<u64>,
    pub trimming_left: Option<(u64, f64, f64, f64)>,
    pub trimming_right: Option<(u64, f64)>,
    pub dragging_keyframe: Option<(u64, usize)>,    // (clip_id, kf_idx)
    pub dragging_3d_kf: Option<(u64, usize)>,       // (obj_id, kf_idx)
    pub dragging_cam_kf: Option<usize>,             // cam kf_idx
    pub selected_3d_kf: Option<(u64, usize)>,       // (obj_id, kf_idx)
    pub selected_cam_kf: Option<usize>,             // cam kf_idx
}

impl Default for VideoStudioUiState {
    fn default() -> Self {
        Self {
            inspector_tab: VideoInspectorTab::Transform,
            show_inspector_window: true,
            show_curve_drawer: false,
            last_tick_time: 0.0,
            default_kf_easing: CurveEasing::EaseInOut,
            dragging_clip: None,
            dragging_clip_outside_to_3d: None,
            trimming_left: None,
            trimming_right: None,
            dragging_keyframe: None,
            dragging_3d_kf: None,
            dragging_cam_kf: None,
            selected_3d_kf: None,
            selected_cam_kf: None,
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

    let dock_resp = egui::TopBottomPanel::bottom("tcs_unified_video_timeline")
        .resizable(true)
        .default_height(262.0)
        .min_height(185.0)
        .max_height(480.0)
        .frame(
            egui::Frame::side_top_panel(ctx.style().as_ref())
                .inner_margin(egui::Margin::symmetric(8, 5)),
        )
        .show(ctx, |ui| {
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
                                        let tr = project.find_non_overlapping_track(VideoTrackKind::Video, start, start + dur, 0);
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
                                        signals.push(VideoStudioSignal::FocusVideoClip(cid));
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
                    if ui.small_button("Del").on_hover_text("Delete selected keyframe or clip (Del / Entf)").clicked() {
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
                        } else if let Some(cid) = project.selected_clip_id {
                            if project.delete_selected_clip(false) {
                                signals.push(VideoStudioSignal::RemoveClipLayer(cid));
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
                    ui.separator();
                }

                ui.checkbox(&mut project.snap_enabled, "Snap");
                ui.spacing_mut().slider_width = 64.0;
                ui.add(egui::Slider::new(&mut project.zoom_px_per_sec, 20.0..=320.0).show_value(false));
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

            ui.add_space(2.0);

            // 2. SPLIT BODY: Unified Multi-Track Lanes (Left) + Optional Inline Bezier Curve Drawer (Right)
            let curve_w = if state.show_curve_drawer { 244.0 } else { 0.0 };
            let full_avail = ui.available_width();
            let tracks_panel_w = (full_avail - curve_w - if state.show_curve_drawer { 12.0 } else { 0.0 }).max(320.0);

            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(tracks_panel_w, ui.available_height().max(115.0)),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        let header_w = 192.0f32;
                        let track_h = 34.0f32;
                        let total_w = (tracks_panel_w - 6.0).max(260.0);
                        let lane_w = (total_w - header_w - 6.0).max(120.0);
                        let pps = project.zoom_px_per_sec as f64;
                        let scroll = project.scroll_secs;

                        // Master Unified Time Ruler
                        let (ruler_rect, ruler_resp) = ui.allocate_exact_size(vec2(total_w, 20.0), Sense::click_and_drag());
                        let rp = ui.painter_at(ruler_rect);
                        rp.rect_filled(ruler_rect, 0.0, Color32::from_rgb(16, 20, 22));
                        let x0_lane = ruler_rect.min.x + header_w;

                        if ruler_resp.hovered() {
                            let (ctrl, scroll_y) = ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.smooth_scroll_delta.y));
                            if ctrl && scroll_y.abs() > 0.1 {
                                project.zoom_px_per_sec = (project.zoom_px_per_sec * (1.0 + scroll_y * 0.002)).clamp(20.0, 360.0);
                            }
                        }

                        if ruler_resp.clicked() || ruler_resp.dragged() {
                            if let Some(pos) = ruler_resp.interact_pointer_pos() {
                                if pos.x >= x0_lane {
                                    project.playhead_secs = ((pos.x - x0_lane) as f64 / pps + scroll).max(0.0);
                                    project.revision = project.revision.wrapping_add(1);
                                }
                            }
                        }

                        let step = if pps > 150.0 { 1.0 } else if pps > 55.0 { 2.0 } else { 5.0 };
                        let mut t = (scroll / step).floor() * step;
                        let end_t = scroll + lane_w as f64 / pps;
                        while t <= end_t {
                            let x = x0_lane + ((t - scroll) * pps) as f32;
                            if x >= x0_lane && x <= ruler_rect.max.x {
                                rp.line_segment([pos2(x, ruler_rect.max.y - 7.0), pos2(x, ruler_rect.max.y)], Stroke::new(1.0, Color32::from_rgb(95, 115, 110)));
                                rp.text(pos2(x + 3.0, ruler_rect.min.y + 3.0), egui::Align2::LEFT_TOP, format!("{t:.0}s"), egui::FontId::monospace(9.5), Color32::from_rgb(155, 172, 168));
                            }
                            t += step;
                        }
                        let ph_rx = x0_lane + ((project.playhead_secs - scroll) * pps) as f32;
                        if ph_rx >= x0_lane && ph_rx <= ruler_rect.max.x {
                            rp.add(egui::Shape::convex_polygon(
                                vec![pos2(ph_rx - 5.0, ruler_rect.min.y + 2.0), pos2(ph_rx + 5.0, ruler_rect.min.y + 2.0), pos2(ph_rx, ruler_rect.max.y)],
                                Color32::from_rgb(255, 85, 105),
                                Stroke::NONE,
                            ));
                        }

                        // UNIFIED SCROLLABLE TRACK STACK: 2D Frame Animation + 3D Objects/Camera KFs + Unlimited Video/Text/Audio!
                        let mut del_track = None;
                        let mut swap_track: Option<(usize, usize)> = None;
                        let num_tracks = project.tracks.len();

                        ScrollArea::vertical().id_salt("unified_tracks_scroll").show(ui, |ui| {
                            // ═══════════════════════════════════════════════════════════════
                            // TRACK GROUP A: 2D FRAME-BY-FRAME ANIMATION CEL FILMSTRIP!
                            // ═══════════════════════════════════════════════════════════════
                            if show_anim_lane {
                                if let Some(d) = doc.as_deref_mut() {
                                    let anim_h = 54.0f32;
                                    let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, anim_h), Sense::hover());
                                    let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, anim_h - 3.0));
                                    let lane_rect = Rect::from_min_size(pos2(row_rect.min.x + header_w, row_rect.min.y), vec2(lane_w, anim_h - 3.0));
                                    ui.painter().rect_filled(hdr_rect, 3.0, Color32::from_rgb(16, 30, 24));
                                    ui.painter().rect_stroke(hdr_rect, 3.0, Stroke::new(1.0, Color32::from_rgb(35, 85, 62)), egui::StrokeKind::Inside);

                                    let mut hui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(3.0)));
                                    hui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("2D").strong().size(9.5).color(TPX_EMERALD));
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
                                            ui.menu_button("...", |ui| {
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
                                        });
                                        ui.horizontal(|ui| {
                                            if d.animation.base_layers.is_some() {
                                                if ui.small_button(RichText::new("+Base").color(TPX_EMERALD)).on_hover_text("New frame from Base Plate").clicked() {
                                                    anim_actions.push(TimelineAction::AddFrameFromBase);
                                                }
                                            }
                                            if ui.small_button("+Cel").on_hover_text("Add new blank 2D animation frame").clicked() {
                                                anim_actions.push(TimelineAction::AddBlankFrame);
                                            }
                                            if ui.small_button("Dup").on_hover_text("Duplicate active frame").clicked() {
                                                anim_actions.push(TimelineAction::DuplicateFrame);
                                            }
                                            let cur_f = d.animation.current_frame;
                                            if d.animation.frames.len() > 1 && ui.small_button("Del").on_hover_text("Delete active frame").clicked() {
                                                anim_actions.push(TimelineAction::DeleteFrame(cur_f));
                                            }
                                        });
                                    });

                                    let lresp = ui.interact(lane_rect, ui.id().with("unified_2d_anim_lane"), Sense::click());
                                    let lp = ui.painter_at(lane_rect);
                                    lp.rect_filled(lane_rect, 3.0, Color32::from_rgb(12, 18, 16));

                                    let afps = d.animation.fps.max(1.0) as f64;
                                    let frame_secs = 1.0 / afps;
                                    let num_f = d.animation.frames.len();
                                    let mut clicked_frame: Option<usize> = None;

                                    for fi in 0..num_f {
                                        let fx0 = lane_rect.min.x + ((fi as f64 * frame_secs - scroll) * pps) as f32;
                                        let fx1 = lane_rect.min.x + (((fi + 1) as f64 * frame_secs - scroll) * pps) as f32;
                                        let cel_w = (fx1 - fx0).max(28.0);
                                        let crect = Rect::from_min_size(
                                            pos2(fx0, lane_rect.min.y + 2.0),
                                            vec2(cel_w - 2.0, lane_rect.height() - 4.0),
                                        );
                                        if crect.max.x < lane_rect.min.x || crect.min.x > lane_rect.max.x {
                                            continue;
                                        }
                                        draw_checkerboard(&lp, crect, 5.0);
                                        if let Some(tex) = timeline_thumbs.get_thumb(d.id, fi) {
                                            lp.image(
                                                tex.id(),
                                                crect,
                                                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                                Color32::WHITE,
                                            );
                                        }
                                        let active = fi == d.animation.current_frame;
                                        lp.rect_stroke(
                                            crect,
                                            2.0,
                                            Stroke::new(if active { 2.0 } else { 1.0 }, if active { TPX_EMERALD } else { Color32::from_rgb(55, 70, 64) }),
                                            egui::StrokeKind::Inside,
                                        );
                                        lp.text(
                                            pos2(crect.min.x + 3.0, crect.min.y + 2.0),
                                            egui::Align2::LEFT_TOP,
                                            format!("{}", fi + 1),
                                            egui::FontId::monospace(9.0),
                                            if active { TPX_EMERALD } else { Color32::WHITE },
                                        );
                                        if lresp.clicked() {
                                            if let Some(p) = lresp.interact_pointer_pos() {
                                                if crect.contains(p) {
                                                    clicked_frame = Some(fi);
                                                }
                                            }
                                        }
                                    }
                                    if let Some(fi) = clicked_frame {
                                        anim_actions.push(TimelineAction::SwitchFrame(fi));
                                        project.playhead_secs = fi as f64 * frame_secs;
                                        project.revision = project.revision.wrapping_add(1);
                                    }

                                    let ph_x = lane_rect.min.x + ((project.playhead_secs - scroll) * pps) as f32;
                                    if ph_x >= lane_rect.min.x && ph_x <= lane_rect.max.x {
                                        lp.line_segment([pos2(ph_x, lane_rect.min.y), pos2(ph_x, lane_rect.max.y)], Stroke::new(1.8, Color32::from_rgb(255, 85, 105)));
                                    }
                                }
                            }

                            // ═══════════════════════════════════════════════════════════════
                            // TRACK GROUP B: LIVE 3D OBJECTS & CAMERA KEYFRAME LANES!
                            // ═══════════════════════════════════════════════════════════════
                            if show_3d {
                                let obj_ids: Vec<(u64, String)> = scene_3d
                                    .objects
                                    .iter()
                                    .map(|o| (o.id, o.name.clone()))
                                    .collect();
                                let def_ease = scene_3d.default_easing;
                                let ph = project.playhead_secs;

                                for (oid, oname) in obj_ids {
                                    let is_sel_obj = scene_3d.selected_obj_id == Some(oid);
                                    let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, 28.0), Sense::hover());
                                    let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, 25.0));
                                    let lane_rect = Rect::from_min_size(pos2(row_rect.min.x + header_w, row_rect.min.y), vec2(lane_w, 25.0));
                                    ui.painter().rect_filled(
                                        hdr_rect,
                                        3.0,
                                        if is_sel_obj { Color32::from_rgb(42, 26, 62) } else { Color32::from_rgb(26, 20, 36) },
                                    );
                                    let mut hui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(3.0)));
                                    hui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        ui.label(RichText::new("3D").strong().size(9.5).color(Color32::from_rgb(205, 130, 255)));
                                        if ui
                                            .selectable_label(is_sel_obj, RichText::new(&oname).size(9.8))
                                            .clicked()
                                        {
                                            scene_3d.selected_obj_id = Some(oid);
                                            scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button("360°").on_hover_text("Add smooth 360° Spin keyframes").clicked() {
                                                scene_3d.selected_obj_id = Some(oid);
                                                scene_3d.add_spin_360_preset(ph, 4.0);
                                            }
                                            if ui.small_button("+KF").on_hover_text("Keyframe this 3D object at playhead").clicked() {
                                                scene_3d.selected_obj_id = Some(oid);
                                                if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                                    o.add_or_update_keyframe(ph, def_ease);
                                                    scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                                }
                                            }
                                        });
                                    });

                                    let lresp = ui.interact(lane_rect, ui.id().with(("s3d_obj_lane", oid)), Sense::click_and_drag());
                                    let lp = ui.painter_at(lane_rect);
                                    lp.rect_filled(lane_rect, 3.0, Color32::from_rgb(16, 13, 23));

                                    if let Some(obj) = scene_3d.objects.iter().find(|o| o.id == oid) {
                                        if obj.keyframes.len() >= 2 {
                                            let x_a = lane_rect.min.x + ((obj.keyframes.first().unwrap().time_secs - scroll) * pps) as f32;
                                            let x_b = lane_rect.min.x + ((obj.keyframes.last().unwrap().time_secs - scroll) * pps) as f32;
                                            lp.line_segment([pos2(x_a, lane_rect.center().y), pos2(x_b, lane_rect.center().y)], Stroke::new(2.0, Color32::from_rgb(155, 88, 235)));
                                        }
                                        for (ki, kf) in obj.keyframes.iter().enumerate() {
                                            let kx = lane_rect.min.x + ((kf.time_secs - scroll) * pps) as f32;
                                            let ky = lane_rect.center().y;
                                            let is_kf_sel = state.selected_3d_kf == Some((oid, ki));
                                            let pts = vec![pos2(kx, ky - 6.0), pos2(kx + 6.0, ky), pos2(kx, ky + 6.0), pos2(kx - 6.0, ky)];
                                            lp.add(egui::Shape::convex_polygon(
                                                pts,
                                                if is_kf_sel { TPX_EMERALD } else { Color32::from_rgb(220, 155, 255) },
                                                Stroke::new(1.0, Color32::WHITE),
                                            ));
                                        }
                                    }

                                    // Click or drag 3D Keyframe diamonds smoothly!
                                    if lresp.drag_started() || lresp.clicked() {
                                        if let Some(pos) = lresp.interact_pointer_pos() {
                                            let t_click = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                                            let hit_kf = scene_3d
                                                .objects
                                                .iter()
                                                .find(|o| o.id == oid)
                                                .and_then(|o| {
                                                    o.keyframes.iter().enumerate().find_map(|(ki, k)| {
                                                        let kx = lane_rect.min.x + ((k.time_secs - scroll) * pps) as f32;
                                                        ((pos.x - kx).abs() <= 9.0).then_some(ki)
                                                    })
                                                });
                                            if let Some(ki) = hit_kf {
                                                scene_3d.selected_obj_id = Some(oid);
                                                state.selected_3d_kf = Some((oid, ki));
                                                state.selected_cam_kf = None;
                                                project.selected_keyframe_idx = None;
                                                if lresp.drag_started() {
                                                    state.dragging_3d_kf = Some((oid, ki));
                                                }
                                            } else if lresp.clicked() {
                                                project.playhead_secs = t_click;
                                                project.revision = project.revision.wrapping_add(1);
                                            }
                                        }
                                    }
                                    if lresp.dragged() {
                                        if let Some((d_oid, d_ki)) = state.dragging_3d_kf {
                                            if d_oid == oid {
                                                if let Some(pos) = lresp.interact_pointer_pos() {
                                                    let raw_t = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                                                    let snapped = project.snap_time(raw_t, 0);
                                                    if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == oid) {
                                                        if let Some(k) = o.keyframes.get_mut(d_ki) {
                                                            k.time_secs = snapped;
                                                            scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if lresp.drag_stopped() {
                                        if let Some((d_oid, _)) = state.dragging_3d_kf.take() {
                                            if let Some(o) = scene_3d.objects.iter_mut().find(|o| o.id == d_oid) {
                                                o.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                                            }
                                        }
                                    }

                                    let ph_x = lane_rect.min.x + ((project.playhead_secs - scroll) * pps) as f32;
                                    if ph_x >= lane_rect.min.x && ph_x <= lane_rect.max.x {
                                        lp.line_segment([pos2(ph_x, lane_rect.min.y), pos2(ph_x, lane_rect.max.y)], Stroke::new(1.8, Color32::from_rgb(255, 85, 105)));
                                    }
                                }

                                // 3D Camera Keyframe Lane!
                                {
                                    let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, 26.0), Sense::hover());
                                    let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, 23.0));
                                    let lane_rect = Rect::from_min_size(pos2(row_rect.min.x + header_w, row_rect.min.y), vec2(lane_w, 23.0));
                                    ui.painter().rect_filled(hdr_rect, 3.0, Color32::from_rgb(22, 24, 34));
                                    let mut hui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(3.0)));
                                    hui.horizontal(|ui| {
                                        ui.label(RichText::new("CAM").strong().size(9.0).color(Color32::from_rgb(130, 200, 255)));
                                        ui.label(RichText::new("3D Camera").size(9.5));
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            if ui.small_button("+CamKF").on_hover_text("Keyframe current 3D Camera orbit/zoom at playhead").clicked() {
                                                scene_3d.camera.add_or_update_keyframe(ph, def_ease);
                                                scene_3d.revision = scene_3d.revision.wrapping_add(1);
                                            }
                                        });
                                    });
                                    let lresp = ui.interact(lane_rect, ui.id().with("s3d_cam_lane"), Sense::click_and_drag());
                                    let lp = ui.painter_at(lane_rect);
                                    lp.rect_filled(lane_rect, 3.0, Color32::from_rgb(14, 16, 22));
                                    for (ki, kf) in scene_3d.camera.keyframes.iter().enumerate() {
                                        let kx = lane_rect.min.x + ((kf.time_secs - scroll) * pps) as f32;
                                        let ky = lane_rect.center().y;
                                        let sel = state.selected_cam_kf == Some(ki);
                                        let pts = vec![pos2(kx, ky - 5.5), pos2(kx + 5.5, ky), pos2(kx, ky + 5.5), pos2(kx - 5.5, ky)];
                                        lp.add(egui::Shape::convex_polygon(pts, if sel { TPX_EMERALD } else { Color32::from_rgb(120, 200, 255) }, Stroke::new(1.0, Color32::WHITE)));
                                    }
                                    if lresp.drag_started() || lresp.clicked() {
                                        if let Some(pos) = lresp.interact_pointer_pos() {
                                            let hit = scene_3d.camera.keyframes.iter().enumerate().find_map(|(ki, k)| {
                                                let kx = lane_rect.min.x + ((k.time_secs - scroll) * pps) as f32;
                                                ((pos.x - kx).abs() <= 9.0).then_some(ki)
                                            });
                                            if let Some(ki) = hit {
                                                state.selected_cam_kf = Some(ki);
                                                state.selected_3d_kf = None;
                                                project.selected_keyframe_idx = None;
                                                if lresp.drag_started() {
                                                    state.dragging_cam_kf = Some(ki);
                                                }
                                            } else if lresp.clicked() {
                                                project.playhead_secs = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                                                project.revision = project.revision.wrapping_add(1);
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
                                    if lresp.drag_stopped() && state.dragging_cam_kf.take().is_some() {
                                        scene_3d.camera.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
                                    }
                                    let ph_x = lane_rect.min.x + ((project.playhead_secs - scroll) * pps) as f32;
                                    if ph_x >= lane_rect.min.x && ph_x <= lane_rect.max.x {
                                        lp.line_segment([pos2(ph_x, lane_rect.min.y), pos2(ph_x, lane_rect.max.y)], Stroke::new(1.8, Color32::from_rgb(255, 85, 105)));
                                    }
                                }
                            }

                            // ═══════════════════════════════════════════════════════════════
                            // TRACK GROUP C: UNLIMITED UNIVERSAL STACKED TRACKS!
                            // Every track type (Video, 2D Draw, 3D Object, Text, Audio) can sit
                            // above or below ANY other track — top = front (+Z), bottom = back (-Z)!
                            // Strict NO-OVERLAP within the same track!
                            // ═══════════════════════════════════════════════════════════════
                            if !project.tracks.is_empty() {
                                for ti in 0..num_tracks {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, track_h), Sense::hover());
                    let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, track_h - 3.0));
                    let lane_rect = Rect::from_min_size(pos2(row_rect.min.x + header_w, row_rect.min.y), vec2(lane_w, track_h - 3.0));

                    let tr_kind = project.tracks[ti].kind;
                    let z_label = if tr_kind != VideoTrackKind::Audio {
                        format!(" Z{:+.1}", project.track_base_z(ti))
                    } else {
                        String::new()
                    };
                    ui.painter().rect_filled(hdr_rect, 3.0, Color32::from_rgb(22, 26, 28));
                    let mut h_ui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(3.0)));
                    h_ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let tr = &mut project.tracks[ti];
                        let badge = match tr.kind {
                            VideoTrackKind::Video => ("V", Color32::from_rgb(95, 175, 255)),
                            VideoTrackKind::Drawing2D => ("2D", TPX_EMERALD),
                            VideoTrackKind::Object3D => ("3D", Color32::from_rgb(205, 130, 255)),
                            VideoTrackKind::Text => ("T", Color32::from_rgb(255, 190, 65)),
                            VideoTrackKind::Audio => ("A", TPX_MINT),
                        };
                        ui.label(RichText::new(badge.0).strong().size(9.5).color(badge.1));
                        ui.label(RichText::new(format!("{}{}", tr.name, z_label)).size(9.2));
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

                    let lane_resp = ui.interact(lane_rect, ui.id().with(("unified_lane", ti)), Sense::click_and_drag());
                    let lp = ui.painter_at(lane_rect);
                    lp.rect_filled(lane_rect, 3.0, Color32::from_rgb(13, 16, 19));

                    for clip in project.clips.iter().filter(|c| c.track_idx == ti) {
                        let cx0 = lane_rect.min.x + ((clip.start_secs - scroll) * pps) as f32;
                        let cx1 = lane_rect.min.x + ((clip.end_secs() - scroll) * pps) as f32;
                        if cx1 < lane_rect.min.x || cx0 > lane_rect.max.x {
                            continue;
                        }
                        let crect = Rect::from_min_max(
                            pos2(cx0, lane_rect.min.y + 2.0),
                            pos2(cx1.max(cx0 + 10.0), lane_rect.max.y - 2.0),
                        );
                        let col = Color32::from_rgb(clip.color_rgb[0], clip.color_rgb[1], clip.color_rgb[2]);
                        let bg = Color32::from_rgba_unmultiplied(clip.color_rgb[0] / 3, clip.color_rgb[1] / 3, clip.color_rgb[2] / 3, 220);
                        lp.rect_filled(crect, CornerRadius::same(4), bg);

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

                        // Keyframe diamonds on clip (including 3D object keyframes for Object3DRef stretches!)
                        if let Some(oid) = clip.is_3d_object_ref() {
                            if let Some(obj) = scene_3d.objects.iter().find(|o| o.id == oid) {
                                for (ki, kf) in obj.keyframes.iter().enumerate() {
                                    let kx = lane_rect.min.x + ((kf.time_secs - scroll) * pps) as f32;
                                    let ky = crect.max.y - 6.0;
                                    let sel_kf = state.selected_3d_kf == Some((oid, ki));
                                    let pts = vec![pos2(kx, ky - 4.5), pos2(kx + 4.5, ky), pos2(kx, ky + 4.5), pos2(kx - 4.5, ky)];
                                    lp.add(egui::Shape::convex_polygon(
                                        pts,
                                        if sel_kf { TPX_EMERALD } else { Color32::from_rgb(220, 155, 255) },
                                        Stroke::new(1.0, Color32::BLACK),
                                    ));
                                }
                            }
                        } else {
                            for (ki, kf) in clip.keyframes.iter().enumerate() {
                                let kx = lane_rect.min.x + ((clip.start_secs + kf.time_secs - scroll) * pps) as f32;
                                let ky = crect.max.y - 6.0;
                                let sel_kf = project.selected_clip_id == Some(clip.id) && project.selected_keyframe_idx == Some(ki);
                                let pts = vec![pos2(kx, ky - 4.5), pos2(kx + 4.5, ky), pos2(kx, ky + 4.5), pos2(kx - 4.5, ky)];
                                lp.add(egui::Shape::convex_polygon(
                                    pts,
                                    if sel_kf { TPX_EMERALD } else { Color32::from_rgb(255, 220, 75) },
                                    Stroke::new(1.0, Color32::BLACK),
                                ));
                            }
                        }

                        let is_sel = project.selected_clip_id == Some(clip.id);
                        if is_sel {
                            lp.rect_filled(Rect::from_min_size(crect.min, vec2(5.0, crect.height())), 2.0, Color32::WHITE);
                            lp.rect_filled(Rect::from_min_size(pos2(crect.max.x - 5.0, crect.min.y), vec2(5.0, crect.height())), 2.0, Color32::WHITE);
                        }
                        lp.text(pos2(crect.min.x + 8.0, crect.center().y), egui::Align2::LEFT_CENTER, &clip.name, egui::FontId::proportional(10.5), Color32::WHITE);
                        lp.rect_stroke(
                            crect,
                            CornerRadius::same(4),
                            Stroke::new(if is_sel { 1.8 } else { 1.0 }, if is_sel { Color32::WHITE } else { col }),
                            egui::StrokeKind::Inside,
                        );
                    }

                    let ph_x = lane_rect.min.x + ((project.playhead_secs - scroll) * pps) as f32;
                    if ph_x >= lane_rect.min.x && ph_x <= lane_rect.max.x {
                        lp.line_segment([pos2(ph_x, lane_rect.min.y), pos2(ph_x, lane_rect.max.y)], Stroke::new(1.8, Color32::from_rgb(255, 85, 105)));
                    }

                    // Double-click Audio clip -> open straight in Audacity Pop-Out Window!
                    if lane_resp.double_clicked() {
                        if let Some(pos) = lane_resp.interact_pointer_pos() {
                            let t_click = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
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

                    if lane_resp.drag_started() {
                        if let Some(pos) = lane_resp.interact_pointer_pos() {
                            let t_click = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                            let edge_tol = 9.0 / pps;
                            if let Some(c) = project.clips.iter().find(|c| c.track_idx == ti && t_click >= c.start_secs - edge_tol && t_click <= c.end_secs() + edge_tol) {
                                let cid = c.id;
                                let cs = c.start_secs;
                                let ce = c.end_secs();
                                let cd = c.duration_secs;
                                let csi = c.source_in_secs;
                                let obj3d_id = c.is_3d_object_ref();
                                let is_draw = c.is_drawing_overlay();
                                let kf_hit = c.keyframes.iter().enumerate().find(|(_, k)| {
                                    ((cs + k.time_secs) - t_click).abs() <= edge_tol
                                }).map(|(ki, _)| ki);
                                project.selected_clip_id = Some(cid);
                                if let Some(oid) = obj3d_id {
                                    signals.push(VideoStudioSignal::Focus3DObject(oid));
                                } else if is_draw {
                                    signals.push(VideoStudioSignal::Focus2DClip(cid));
                                } else {
                                    signals.push(VideoStudioSignal::FocusVideoClip(cid));
                                }
                                project.push_undo();
                                if let Some(ki) = kf_hit {
                                    project.selected_keyframe_idx = Some(ki);
                                    state.selected_3d_kf = None;
                                    state.selected_cam_kf = None;
                                    state.dragging_keyframe = Some((cid, ki));
                                } else if (t_click - cs).abs() <= edge_tol {
                                    state.trimming_left = Some((cid, cs, cd, csi));
                                } else if (t_click - ce).abs() <= edge_tol {
                                    state.trimming_right = Some((cid, cd));
                                } else {
                                    state.dragging_clip = Some((cid, t_click - cs, ti));
                                }
                            } else {
                                project.playhead_secs = t_click;
                                project.revision = project.revision.wrapping_add(1);
                            }
                        }
                    } else if lane_resp.dragged() {
                        if let Some(pos) = lane_resp.interact_pointer_pos() {
                            let t_now = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                            if let Some((cid, ki)) = state.dragging_keyframe {
                                if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                    if let Some(kf) = c.keyframes.get_mut(ki) {
                                        kf.time_secs = (t_now - c.start_secs).clamp(0.0, c.duration_secs);
                                    }
                                    project.revision = project.revision.wrapping_add(1);
                                }
                            } else if let Some((cid, grab_off, orig_ti)) = state.dragging_clip {
                                let is_visual = project
                                    .clips
                                    .iter()
                                    .find(|c| c.id == cid)
                                    .map(|c| !c.is_audio_only() && c.is_3d_object_ref().is_none())
                                    .unwrap_or(false);
                                if show_3d && is_visual && pos.y < ruler_rect.min.y - 12.0 {
                                    state.dragging_clip_outside_to_3d = Some(cid);
                                } else {
                                    state.dragging_clip_outside_to_3d = None;
                                    let snapped = project.snap_time((t_now - grab_off).max(0.0), cid);
                                    let dur = project.clips.iter().find(|c| c.id == cid).map(|c| c.duration_secs).unwrap_or(1.0);
                                    // ENFORCE STRICT NO SAME-TRACK OVERLAP!
                                    if let Some(valid_s) = project.resolve_non_overlapping_start(orig_ti, snapped, dur, cid) {
                                        if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                            c.start_secs = valid_s;
                                            project.revision = project.revision.wrapping_add(1);
                                        }
                                    }
                                }
                            } else if let Some((cid, orig_s, orig_d, orig_in)) = state.trimming_left {
                                let cur_ti = project.clips.iter().find(|c| c.id == cid).map(|c| c.track_idx).unwrap_or(ti);
                                let new_s = t_now.clamp(0.0, orig_s + orig_d - 0.03);
                                let new_d = (orig_s + orig_d - new_s).max(0.03);
                                if !project.has_overlap(cur_ti, new_s, new_s + new_d, cid) {
                                    if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                        let delta = new_s - orig_s;
                                        c.start_secs = new_s;
                                        c.duration_secs = new_d;
                                        c.source_in_secs = (orig_in + delta * c.speed as f64).max(0.0);
                                        project.revision = project.revision.wrapping_add(1);
                                    }
                                }
                            } else if let Some((cid, _)) = state.trimming_right {
                                let (cur_ti, cs) = project.clips.iter().find(|c| c.id == cid).map(|c| (c.track_idx, c.start_secs)).unwrap_or((ti, 0.0));
                                let new_d = (t_now - cs).max(0.03);
                                if !project.has_overlap(cur_ti, cs, cs + new_d, cid) {
                                    if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                                        c.duration_secs = new_d;
                                        project.revision = project.revision.wrapping_add(1);
                                    }
                                }
                            }
                        }
                    } else if lane_resp.drag_stopped() {
                        if let Some(cid) = state.dragging_clip_outside_to_3d.take() {
                            let drop_pos = ctx.input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()));
                            signals.push(VideoStudioSignal::BindVideoClipTo3D {
                                clip_id: cid,
                                target_obj_id: None,
                                drop_screen_pos: drop_pos,
                            });
                        }
                        state.dragging_clip = None;
                        state.trimming_left = None;
                        state.trimming_right = None;
                        state.dragging_keyframe = None;
                    } else if lane_resp.clicked() {
                        if let Some(pos) = lane_resp.interact_pointer_pos() {
                            let t_click = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                            if let Some(c) = project.clips.iter().find(|c| c.track_idx == ti && t_click >= c.start_secs && t_click <= c.end_secs()) {
                                let cid = c.id;
                                let obj3d_id = c.is_3d_object_ref();
                                let is_draw = c.is_drawing_overlay();
                                project.selected_clip_id = Some(cid);
                                let tol = 10.0 / pps;
                                project.selected_keyframe_idx = c
                                    .keyframes
                                    .iter()
                                    .enumerate()
                                    .find(|(_, k)| ((c.start_secs + k.time_secs) - t_click).abs() <= tol)
                                    .map(|(ki, _)| ki);
                                if project.selected_keyframe_idx.is_some() {
                                    state.selected_3d_kf = None;
                                    state.selected_cam_kf = None;
                                }
                                if let Some(oid) = obj3d_id {
                                    signals.push(VideoStudioSignal::Focus3DObject(oid));
                                } else if is_draw {
                                    signals.push(VideoStudioSignal::Focus2DClip(cid));
                                } else {
                                    signals.push(VideoStudioSignal::FocusVideoClip(cid));
                                }
                            } else {
                                project.playhead_secs = t_click;
                                project.revision = project.revision.wrapping_add(1);
                            }
                        }
                    }
                                }
                            }
                        });

                        if let Some(i) = del_track {
                            project.remove_track(i);
                        }
                        if let Some((a, b)) = swap_track {
                            project.move_track(a, b);
                        }

                        // Bottom scroll & helpful unified timeline hint
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Scroll:").size(9.5).weak());
                            let max_s = unified_dur.max(15.0);
                            ui.add(DragValue::new(&mut project.scroll_secs).range(0.0..=max_s).speed(0.2).suffix("s"));
                            ui.label(
                                RichText::new(if show_3d {
                                    "Unified Timeline: 2D Cels + 3D Keyframes + Video/Audio · Drag Video UP onto 3D Cube · Click/drag diamonds · Del/Entf deletes"
                                } else {
                                    "Unified Timeline: Drop MP4/MKV/MOV/AVI/GIF/Audio directly (no FFmpeg needed!) · Double-click Audio for Audacity Pop-Out · Del/Entf deletes"
                                })
                                .weak()
                                .size(9.5),
                            );
                        });
                    },
                );

                // Optional INLINE CUBIC-BEZIER CURVE DRAWER (right side of Unified Timeline!)
                if state.show_curve_drawer {
                    ui.separator();
                    ui.allocate_ui_with_layout(
                        vec2(curve_w, ui.available_height().max(115.0)),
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

    // Handle Del / Entf key cleanly across ALL unified timeline items (3D Object KFs, 3D Cam KFs, Video KFs, Video Clips)!
    let wants_kb = ctx.wants_keyboard_input();
    let del_pressed = !wants_kb && ctx.input(|i| i.key_pressed(Key::Delete));
    if del_pressed && dock_resp.response.hovered() {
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
        } else if let Some(cid) = project.selected_clip_id {
            if project.delete_selected_clip(false) {
                signals.push(VideoStudioSignal::RemoveClipLayer(cid));
            }
        }
    }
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
