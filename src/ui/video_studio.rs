use std::sync::Arc;

use egui::{
    pos2, vec2, Color32, ColorImage, ComboBox, Context, CornerRadius, DragValue, Rect, RichText,
    ScrollArea, Sense, Stroke, TextureHandle, TextureOptions, Ui,
};

use crate::audio::{load_audio_file, AudioClip, LiveAudioEngine};
use crate::engine::{BlendMode, ColorRgba, Document, Surface};
use crate::tools::text::system_fonts;
use crate::video::{
    io as video_io,
    render::{compose_video_frame, VideoRenderContext},
    ClipAnimKind, ClipMaskShape, EasingKind, TextAnimKind, VideoAdjustments, VideoClip,
    VideoClipSource, VideoEffectKind, VideoFilterKind, VideoProject, VideoTextData, VideoTrackKind,
};

use super::{TPX_EMERALD, TPX_MINT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoInspectorTab {
    Basic,
    Animation,
    Text,
    Adjust,
    Effects,
    Audio,
    MaskChroma,
}

impl VideoInspectorTab {
    pub const ALL: [Self; 7] = [
        Self::Basic,
        Self::Animation,
        Self::Text,
        Self::Adjust,
        Self::Effects,
        Self::Audio,
        Self::MaskChroma,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Basic => "Transform",
            Self::Animation => "In/Out Anim",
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
    PaintFrameIn2D(Surface, String),
    SendAudioToAudioStudio { name: String, samples: Vec<(f32, f32)>, sample_rate: u32 },
}

pub struct VideoStudioUiState {
    pub inspector_tab: VideoInspectorTab,
    pub preview_tex: Option<TextureHandle>,
    pub last_render_key: (u64, u64, u32, u32), // (proj_rev, quantized_ms, w, h)
    pub last_tick_time: f64,
    pub preview_half_res: bool,
    pub dragging_clip: Option<(u64, f64, usize)>, // (clip_id, grab_offset, orig_track)
    pub trimming_left: Option<(u64, f64, f64, f64)>, // (clip_id, orig_start, orig_dur, orig_src_in)
    pub trimming_right: Option<(u64, f64)>, // (clip_id, orig_dur)
}

impl Default for VideoStudioUiState {
    fn default() -> Self {
        Self {
            inspector_tab: VideoInspectorTab::Basic,
            preview_tex: None,
            last_render_key: (0, u64::MAX, 0, 0),
            last_tick_time: 0.0,
            preview_half_res: true,
            dragging_clip: None,
            trimming_left: None,
            trimming_right: None,
        }
    }
}

fn fmt_vid_time(s: f64) -> String {
    let s = s.max(0.0);
    let m = (s / 60.0).floor() as u32;
    let rem = s - m as f64 * 60.0;
    format!("{m:02}:{rem:05.2}")
}

/// Render the integrated CapCut 3.x-style **Video Editor Studio**!
#[allow(clippy::too_many_arguments)]
pub fn render_video_studio(
    ctx: &Context,
    project: &mut VideoProject,
    audio_engine: &mut LiveAudioEngine,
    state: &mut VideoStudioUiState,
    documents: &[Document],
    active_doc_idx: usize,
    render_3d_frame: Option<&dyn Fn(u32, u32, f64) -> Surface>,
    signals: &mut Vec<VideoStudioSignal>,
) {
    let now = ctx.input(|i| i.time);
    let dt = if state.last_tick_time > 0.0 {
        (now - state.last_tick_time).clamp(0.0, 0.1)
    } else {
        0.0
    };
    state.last_tick_time = now;

    // Advance playhead while playing
    if project.playing {
        let total = project.total_duration_secs().max(1.0);
        if audio_engine.is_playing() {
            project.playhead_secs = audio_engine.current_time_secs();
        } else {
            project.playhead_secs += dt;
        }
        if project.playhead_secs >= total {
            project.playhead_secs = 0.0;
            project.playing = false;
            audio_engine.stop();
        } else {
            ctx.request_repaint();
        }
    }

    let rctx = VideoRenderContext {
        documents,
        render_3d_frame,
    };

    // 1. LOWER MULTI-TRACK TIMELINE DOCK (Must be declared BEFORE CentralPanel in egui!)
    egui::TopBottomPanel::bottom("tcs_video_timeline_dock")
        .resizable(true)
        .default_height(265.0)
        .min_height(195.0)
        .max_height(460.0)
        .frame(egui::Frame::side_top_panel(ctx.style().as_ref()).inner_margin(egui::Margin::symmetric(6, 5)))
        .show(ctx, |ui| {
            render_video_timeline(ui, project, state, &rctx, signals);
        });

    // 2. UPPER CENTRAL PANEL: Media Bar + Live Preview Monitor + CapCut Tabbed Inspector!
    egui::CentralPanel::default().show(ctx, |ui| {
    // TOP MEDIA & CROSS-STUDIO INTEGRATION BAR
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 4.0);

        // Resolution / Aspect Presets
        let cur_res_label = format!("{}x{} @ {:.0}fps", project.width, project.height, project.fps);
        ComboBox::from_id_salt("vid_res_preset")
            .width(142.0)
            .selected_text(cur_res_label)
            .show_ui(ui, |ui| {
                for &(lbl, w, h, fps) in &[
                    ("1080p YouTube (16:9)", 1920u32, 1080u32, 30.0f32),
                    ("720p Fast HD (16:9)", 1280, 720, 30.0),
                    ("1080x1920 Shorts/Reels (9:16)", 1080, 1920, 30.0),
                    ("1080x1080 Square (1:1)", 1080, 1080, 30.0),
                    ("720p 60 FPS Smooth", 1280, 720, 60.0),
                ] {
                    if ui.selectable_label(project.width == w && project.height == h && (project.fps - fps).abs() < 0.5, lbl).clicked() {
                        project.width = w;
                        project.height = h;
                        project.fps = fps;
                        project.revision = project.revision.wrapping_add(1);
                    }
                }
            });

        ui.separator();

        if ui.button("+ Import Video/Image").on_hover_text("Import AVI, GIF, MP4/MOV/MKV (via FFmpeg), PNG, JPG, WebP").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("T-CreativeStudio — Import Video or Image")
                .add_filter("Media", &["mp4", "avi", "mov", "mkv", "webm", "gif", "png", "jpg", "jpeg", "webp"])
                .pick_file()
            {
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Clip").to_string();
                match video_io::import_video_file(&path, 450) {
                    Ok((frames, fps, audio)) => {
                        let main_track = project.find_track_idx(VideoTrackKind::Video, true);
                        let is_still = frames.len() == 1;
                        let dur = if is_still { 4.0 } else { (frames.len() as f64 / fps.max(1.0) as f64).max(0.5) };
                        let src = if is_still {
                            VideoClipSource::Image(Arc::new(frames.into_iter().next().unwrap()))
                        } else {
                            VideoClipSource::FrameSequence { frames: Arc::new(frames), source_fps: fps }
                        };
                        let mut clip = VideoClip::new(0, name.clone(), main_track, project.playhead_secs, dur, src);
                        if let Some((samps, sr)) = audio {
                            clip.embedded_audio = Some((Arc::new(samps), sr));
                        }
                        project.add_clip(clip);
                        signals.push(VideoStudioSignal::Toast(format!("Imported '{name}' ({dur:.1}s)")));
                    }
                    Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                }
            }
        }

        if ui.button("+ Import Audio").on_hover_text("WAV, MP3, OGG, FLAC, M4A, AAC").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("T-CreativeStudio — Import Audio Track")
                .add_filter("Audio", &["wav", "mp3", "ogg", "flac", "m4a", "aac"])
                .pick_file()
            {
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Audio").to_string();
                match load_audio_file(&path, 44100) {
                    Ok((samples, sr)) => {
                        let dur = (samples.len() as f64 / sr as f64).max(0.2);
                        let peaks = Arc::new(AudioClip::build_peaks(&samples));
                        let atrack = project.find_track_idx(VideoTrackKind::Audio, false);
                        let clip = VideoClip::new(
                            0,
                            name.clone(),
                            atrack,
                            project.playhead_secs,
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

        ui.separator();

        // DEEP INTEGRATED CREATIVE STUDIO BRIDGES!
        if ui
            .button(RichText::new("+ 2D Canvas").color(TPX_EMERALD))
            .on_hover_text("Insert your active 2D Drawing/Logo as a LIVE-LINKED video clip! Edits in 2D update the video automatically.")
            .clicked()
        {
            if let Some(doc) = documents.get(active_doc_idx) {
                let tr = project.find_track_idx(VideoTrackKind::Video, false);
                let clip = VideoClip::new(
                    0,
                    format!("2D: {}", doc.title),
                    tr,
                    project.playhead_secs,
                    4.0,
                    VideoClipSource::LiveDocument { doc_id: doc.id },
                );
                project.add_clip(clip);
                signals.push(VideoStudioSignal::Toast(format!(
                    "Linked live 2D Canvas '{}' onto timeline!",
                    doc.title
                )));
            }
        }

        if ui
            .button(RichText::new("+ 2D Anim").color(TPX_MINT))
            .on_hover_text("Insert your 2D Animation Studio sequence directly onto the video timeline!")
            .clicked()
        {
            if let Some(doc) = documents.get(active_doc_idx) {
                let tr = project.find_track_idx(VideoTrackKind::Video, false);
                let dur = ((doc.animation.frames.len() as f64 / doc.animation.fps.max(1.0) as f64) * 2.0).max(2.0);
                let clip = VideoClip::new(
                    0,
                    format!("Anim: {} ({}f)", doc.title, doc.animation.frames.len()),
                    tr,
                    project.playhead_secs,
                    dur,
                    VideoClipSource::LiveAnimation { doc_id: doc.id },
                );
                project.add_clip(clip);
                signals.push(VideoStudioSignal::Toast("Linked 2D Animation Studio sequence!".into()));
            }
        }

        if ui
            .button(RichText::new("+ 3D Scene").color(Color32::from_rgb(205, 130, 255)))
            .on_hover_text("Insert your live 3D Studio scene (with animated objects & physics!) onto the video timeline!")
            .clicked()
        {
            let tr = project.find_track_idx(VideoTrackKind::Video, false);
            let clip = VideoClip::new(
                0,
                "Live 3D Studio Scene",
                tr,
                project.playhead_secs,
                5.0,
                VideoClipSource::Live3DScene,
            );
            project.add_clip(clip);
            signals.push(VideoStudioSignal::Toast("Added Live 3D Studio Scene clip!".into()));
        }

        if ui
            .button(RichText::new("+ Text").color(Color32::from_rgb(255, 195, 70)))
            .on_hover_text("Add CapCut-style animated Text / Title clip!")
            .clicked()
        {
            let tr = project.find_track_idx(VideoTrackKind::Text, false);
            let clip = VideoClip::new(
                0,
                "Title Text",
                tr,
                project.playhead_secs,
                3.0,
                VideoClipSource::Text(VideoTextData::default()),
            );
            project.add_clip(clip);
            state.inspector_tab = VideoInspectorTab::Text;
        }

        ui.separator();

        if ui
            .button("Paint Frame in 2D")
            .on_hover_text("Send current composited video frame directly into a new 2D Painting tab!")
            .clicked()
        {
            let frame = compose_video_frame(project, project.playhead_secs, project.width, project.height, &rctx);
            signals.push(VideoStudioSignal::PaintFrameIn2D(
                frame,
                format!("VideoFrame_{:.2}s", project.playhead_secs),
            ));
        }

        // EXPORT VIDEO
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new("Export Video...")
                            .strong()
                            .color(Color32::from_rgb(12, 20, 16)),
                    )
                    .fill(TPX_EMERALD),
                )
                .clicked()
            {
                let total = project.total_duration_secs();
                if total <= 0.05 {
                    signals.push(VideoStudioSignal::Toast("Add at least one clip before exporting!".into()));
                } else if let Some(path) = rfd::FileDialog::new()
                    .set_title("T-CreativeStudio — Export Video")
                    .set_file_name("T-CreativeStudio_video.mp4")
                    .add_filter("MP4 / AVI Video (with Audio)", &["mp4", "avi"])
                    .add_filter("Animated GIF", &["gif"])
                    .save_file()
                {
                    let fps = project.fps.clamp(10.0, 60.0);
                    let total_frames = ((total * fps as f64).ceil() as usize).clamp(1, 1800);
                    let mut rendered = Vec::with_capacity(total_frames);
                    for i in 0..total_frames {
                        let t = i as f64 / fps as f64;
                        rendered.push(compose_video_frame(project, t, project.width, project.height, &rctx));
                    }
                    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
                    if ext == "gif" {
                        match video_io::export_video_gif(&path, &rendered, fps.min(30.0)) {
                            Ok(b) => signals.push(VideoStudioSignal::Toast(format!(
                                "Exported GIF ({total_frames} frames, {:.1} KB)",
                                b as f64 / 1024.0
                            ))),
                            Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                        }
                    } else {
                        let audio_mix = project.mixdown_audio(0.0, total, 44100);
                        match video_io::export_video_mp4_or_avi(&path, &rendered, fps, &audio_mix, 44100) {
                            Ok((saved_path, bytes, used_mp4)) => {
                                let note = if used_mp4 { "H.264 MP4" } else { "MJPEG-AVI + PCM Audio" };
                                signals.push(VideoStudioSignal::Toast(format!(
                                    "Exported {note}: {} ({:.1} KB)",
                                    saved_path.file_name().and_then(|s| s.to_str()).unwrap_or("video"),
                                    bytes as f64 / 1024.0
                                )));
                            }
                            Err(e) => signals.push(VideoStudioSignal::Toast(e)),
                        }
                    }
                }
            }
            ui.checkbox(&mut state.preview_half_res, "Fast Preview");
        });
    });

    ui.separator();

    // 3. UPPER SECTION (Preview Monitor LEFT + CapCut Tabbed Inspector RIGHT) inside remaining space!
    let avail = ui.available_size();
    let upper_h = (avail.y - 6.0).max(160.0);
    let inspector_w = 325.0f32.min(avail.x * 0.36);
    let monitor_w = (avail.x - inspector_w - 14.0).max(280.0);

    ui.horizontal_top(|ui| {
        // LIVE PREVIEW MONITOR
        ui.vertical(|ui| {
            ui.set_width(monitor_w);
            ui.set_max_height(upper_h);

            let mon_h = (upper_h - 36.0).max(120.0);
            let (mon_rect, _) = ui.allocate_exact_size(vec2(monitor_w, mon_h), Sense::hover());
            let mp = ui.painter();
            mp.rect_filled(mon_rect, 4.0, Color32::from_rgb(8, 10, 12));

            // Render / reuse preview texture cleanly
            let (pw, ph) = if state.preview_half_res {
                let scale = (640.0 / project.width.max(1) as f32).min(360.0 / project.height.max(1) as f32).min(1.0);
                (((project.width as f32 * scale) as u32).max(64), ((project.height as f32 * scale) as u32).max(64))
            } else {
                (project.width.min(1280), project.height.min(720))
            };
            let q_ms = (project.playhead_secs * 1000.0).round() as u64;
            let key = (project.revision, q_ms, pw, ph);
            if state.last_render_key != key || state.preview_tex.is_none() {
                let surf = compose_video_frame(project, project.playhead_secs, pw, ph, &rctx);
                let ci = ColorImage::from_rgba_unmultiplied([surf.width as usize, surf.height as usize], &surf.data);
                if let Some(tex) = &mut state.preview_tex {
                    tex.set(ci, TextureOptions::LINEAR);
                } else {
                    state.preview_tex = Some(ctx.load_texture("tcs_vid_preview", ci, TextureOptions::LINEAR));
                }
                state.last_render_key = key;
            }

            if let Some(tex) = &state.preview_tex {
                let aspect = project.width as f32 / project.height.max(1) as f32;
                let mut fit_w = mon_rect.width() - 8.0;
                let mut fit_h = fit_w / aspect;
                if fit_h > mon_rect.height() - 8.0 {
                    fit_h = mon_rect.height() - 8.0;
                    fit_w = fit_h * aspect;
                }
                let img_rect = Rect::from_center_size(mon_rect.center(), vec2(fit_w, fit_h));
                mp.image(
                    tex.id(),
                    img_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                mp.rect_stroke(img_rect, 1.0, Stroke::new(1.0, Color32::from_rgb(45, 58, 56)), egui::StrokeKind::Outside);
            }

            // Playback Transport Bar directly under monitor
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button("|<").clicked() {
                    project.playhead_secs = 0.0;
                    project.playing = false;
                    audio_engine.stop();
                }
                if ui.button("<1f").on_hover_text("Step back 1 frame").clicked() {
                    project.playhead_secs = (project.playhead_secs - 1.0 / project.fps as f64).max(0.0);
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if project.playing { "|| Pause" } else { "> Play" })
                                .strong()
                                .color(if project.playing { Color32::from_rgb(12, 20, 16) } else { TPX_EMERALD }),
                        )
                        .fill(if project.playing { TPX_EMERALD } else { Color32::from_rgb(28, 36, 34) }),
                    )
                    .clicked()
                {
                    if project.playing {
                        project.playing = false;
                        audio_engine.stop();
                    } else {
                        let dur = project.total_duration_secs();
                        if dur > 0.05 {
                            if project.playhead_secs >= dur - 0.05 {
                                project.playhead_secs = 0.0;
                            }
                            project.playing = true;
                            let mix = project.mixdown_audio(project.playhead_secs, dur, 44100);
                            let has_signal = mix.iter().any(|&(l, r)| l.abs() > 1e-4 || r.abs() > 1e-4);
                            if has_signal {
                                let _ = audio_engine.play(mix, 44100, project.playhead_secs);
                            }
                        }
                    }
                }
                if ui.button("1f>").on_hover_text("Step forward 1 frame").clicked() {
                    project.playhead_secs += 1.0 / project.fps as f64;
                }
                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "{} / {}",
                        fmt_vid_time(project.playhead_secs),
                        fmt_vid_time(project.total_duration_secs())
                    ))
                    .monospace()
                    .strong()
                    .color(TPX_EMERALD),
                );
            });
        });

        ui.separator();

        // RIGHT: CAPCUT-STYLE CLIP INSPECTOR
        ui.vertical(|ui| {
            ui.set_width(inspector_w);
            ui.set_max_height(upper_h);
            render_video_inspector(ui, project, state, signals);
        });
    });
    });
}

fn render_video_inspector(
    ui: &mut Ui,
    project: &mut VideoProject,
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
    let Some(clip) = project.selected_clip_mut() else {
        ui.add_space(16.0);
        ui.label(
            RichText::new(
                "Select a clip on the timeline (or add a Video, 2D Canvas, 2D Animation, 3D Scene, or Text clip above) to edit its properties!",
            )
            .weak()
            .size(11.0),
        );
        return;
    };

    let mut dirty = false;
    let mut detach_audio_req = false;
    let mut send_to_audio_studio: Option<(String, Vec<(f32, f32)>, u32)> = None;

    ui.label(RichText::new(&clip.name).strong().size(12.0).color(TPX_MINT));

    ScrollArea::vertical().id_salt("vid_inspector_scroll").show(ui, |ui| {
        match state.inspector_tab {
            VideoInspectorTab::Basic => {
                ui.add(egui::Slider::new(&mut clip.pos_x, -1.0..=1.0).text("Pos X")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut clip.pos_y, -1.0..=1.0).text("Pos Y")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut clip.scale, 0.05..=4.0).text("Scale")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut clip.rotation_deg, -360.0..=360.0).text("Rotate°")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut clip.opacity, 0.0..=1.0).text("Opacity")).changed().then(|| dirty = true);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut clip.flip_h, "Flip H").changed() { dirty = true; }
                    if ui.checkbox(&mut clip.flip_v, "Flip V").changed() { dirty = true; }
                    if ui.checkbox(&mut clip.reversed, "Reverse").changed() { dirty = true; }
                });
                ui.add(egui::Slider::new(&mut clip.speed, 0.1..=8.0).logarithmic(true).text("Speed x")).changed().then(|| dirty = true);
                ComboBox::from_id_salt("vid_blend_mode")
                    .selected_text(format!("Blend: {}", clip.blend_mode.name()))
                    .show_ui(ui, |ui| {
                        for m in BlendMode::ALL {
                            if ui.selectable_value(&mut clip.blend_mode, m, m.name()).changed() {
                                dirty = true;
                            }
                        }
                    });

                ui.separator();
                ui.label(RichText::new(format!("Keyframes ({})", clip.keyframes.len())).strong().color(TPX_EMERALD));
                let local_t = (ph - clip.start_secs).clamp(0.0, clip.duration_secs);
                ui.horizontal(|ui| {
                    if ui.button("+ Keyframe @ Playhead").clicked() {
                        clip.add_or_update_keyframe(local_t);
                        dirty = true;
                    }
                    if !clip.keyframes.is_empty() && ui.small_button("Clear").clicked() {
                        clip.keyframes.clear();
                        dirty = true;
                    }
                });
                if ui.small_button("Reset Transform").clicked() {
                    clip.pos_x = 0.0;
                    clip.pos_y = 0.0;
                    clip.scale = 1.0;
                    clip.rotation_deg = 0.0;
                    clip.opacity = 1.0;
                    dirty = true;
                }
            }

            VideoInspectorTab::Animation => {
                ui.label(RichText::new("In Animation (Clip Start)").strong().color(TPX_EMERALD));
                ComboBox::from_id_salt("vid_anim_in")
                    .selected_text(clip.anim_in.name())
                    .show_ui(ui, |ui| {
                        for k in ClipAnimKind::ALL {
                            if ui.selectable_value(&mut clip.anim_in, k, k.name()).changed() {
                                dirty = true;
                            }
                        }
                    });
                ui.add(egui::Slider::new(&mut clip.anim_in_secs, 0.0..=3.0).text("In Dur (s)")).changed().then(|| dirty = true);

                ui.add_space(6.0);
                ui.label(RichText::new("Out Animation (Clip End)").strong().color(TPX_MINT));
                ComboBox::from_id_salt("vid_anim_out")
                    .selected_text(clip.anim_out.name())
                    .show_ui(ui, |ui| {
                        for k in ClipAnimKind::ALL {
                            if ui.selectable_value(&mut clip.anim_out, k, k.name()).changed() {
                                dirty = true;
                            }
                        }
                    });
                ui.add(egui::Slider::new(&mut clip.anim_out_secs, 0.0..=3.0).text("Out Dur (s)")).changed().then(|| dirty = true);

                ui.add_space(6.0);
                ComboBox::from_id_salt("vid_anim_ease")
                    .selected_text(format!("Ease: {}", clip.anim_easing.name()))
                    .show_ui(ui, |ui| {
                        for e in EasingKind::ALL {
                            if ui.selectable_value(&mut clip.anim_easing, e, e.name()).changed() {
                                dirty = true;
                            }
                        }
                    });
            }

            VideoInspectorTab::Text => {
                if let VideoClipSource::Text(td) = &mut clip.source {
                    ui.label("Text Content:");
                    if ui.text_edit_multiline(&mut td.text).changed() {
                        dirty = true;
                    }
                    let fonts = system_fonts();
                    ComboBox::from_id_salt("vid_text_font")
                        .selected_text(&td.font_family)
                        .show_ui(ui, |ui| {
                            for f in fonts.families.iter().take(60) {
                                if ui.selectable_value(&mut td.font_family, f.clone(), f).changed() {
                                    dirty = true;
                                }
                            }
                        });
                    ui.add(egui::Slider::new(&mut td.font_size, 14.0..=200.0).text("Size px")).changed().then(|| dirty = true);
                    ui.horizontal(|ui| {
                        ui.label("Color:");
                        let mut c = td.color.to_egui();
                        if ui.color_edit_button_srgba(&mut c).changed() {
                            td.color = ColorRgba::new(c.r(), c.g(), c.b(), c.a());
                            dirty = true;
                        }
                        if ui.checkbox(&mut td.stroke_enabled, "Outline").changed() { dirty = true; }
                        let mut sc = td.stroke_color.to_egui();
                        if ui.color_edit_button_srgba(&mut sc).changed() {
                            td.stroke_color = ColorRgba::new(sc.r(), sc.g(), sc.b(), sc.a());
                            dirty = true;
                        }
                    });
                    if td.stroke_enabled {
                        ui.add(egui::Slider::new(&mut td.stroke_width, 1.0..=12.0).text("Outline px")).changed().then(|| dirty = true);
                    }
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut td.shadow_enabled, "Shadow").changed() { dirty = true; }
                        if ui.checkbox(&mut td.bg_box_enabled, "Caption Box").changed() { dirty = true; }
                        let mut bc = td.bg_box_color.to_egui();
                        if ui.color_edit_button_srgba(&mut bc).changed() {
                            td.bg_box_color = ColorRgba::new(bc.r(), bc.g(), bc.b(), bc.a());
                            dirty = true;
                        }
                    });
                    ComboBox::from_id_salt("vid_txt_in")
                        .selected_text(format!("In: {}", td.anim_in.name()))
                        .show_ui(ui, |ui| {
                            for a in TextAnimKind::ALL {
                                if ui.selectable_value(&mut td.anim_in, a, a.name()).changed() {
                                    dirty = true;
                                }
                            }
                        });
                    ComboBox::from_id_salt("vid_txt_out")
                        .selected_text(format!("Out: {}", td.anim_out.name()))
                        .show_ui(ui, |ui| {
                            for a in TextAnimKind::ALL {
                                if ui.selectable_value(&mut td.anim_out, a, a.name()).changed() {
                                    dirty = true;
                                }
                            }
                        });
                } else {
                    ui.label(RichText::new("Select a Text clip (or click '+ Text' in the top bar) to edit animated titles.").weak());
                }
            }

            VideoInspectorTab::Adjust => {
                ui.label(RichText::new("Curated Color Filter").strong().color(TPX_EMERALD));
                ComboBox::from_id_salt("vid_color_filter")
                    .selected_text(clip.filter.name())
                    .show_ui(ui, |ui| {
                        for f in VideoFilterKind::ALL {
                            if ui.selectable_value(&mut clip.filter, f, f.name()).changed() {
                                dirty = true;
                            }
                        }
                    });
                if clip.filter != VideoFilterKind::None {
                    ui.add(egui::Slider::new(&mut clip.filter_intensity, 0.0..=1.0).text("Strength")).changed().then(|| dirty = true);
                }
                ui.separator();
                ui.label(RichText::new("Manual Adjustments").strong());
                let a = &mut clip.adjustments;
                ui.add(egui::Slider::new(&mut a.exposure, -1.0..=1.0).text("Exposure")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut a.brightness, -1.0..=1.0).text("Brightness")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut a.contrast, -1.0..=1.0).text("Contrast")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut a.saturation, -1.0..=1.0).text("Saturation")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut a.temperature, -1.0..=1.0).text("Temp")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut a.tint, -1.0..=1.0).text("Tint")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut a.vignette, 0.0..=1.0).text("Vignette")).changed().then(|| dirty = true);
                ui.add(egui::Slider::new(&mut a.fade, 0.0..=1.0).text("Matte Fade")).changed().then(|| dirty = true);
                if ui.small_button("Reset Color").clicked() {
                    clip.filter = VideoFilterKind::None;
                    clip.adjustments = VideoAdjustments::default();
                    dirty = true;
                }
            }

            VideoInspectorTab::Effects => {
                ui.label(RichText::new("Video Effect (24 Curated Essentials)").strong().color(TPX_EMERALD));
                ComboBox::from_id_salt("vid_fx_kind")
                    .selected_text(clip.effect.name())
                    .show_ui(ui, |ui| {
                        for e in VideoEffectKind::ALL {
                            if ui.selectable_value(&mut clip.effect, e, e.name()).changed() {
                                dirty = true;
                            }
                        }
                    });
                if clip.effect != VideoEffectKind::None {
                    ui.add(egui::Slider::new(&mut clip.effect_intensity, 0.0..=1.0).text("Intensity")).changed().then(|| dirty = true);
                }
            }

            VideoInspectorTab::Audio => {
                ui.checkbox(&mut clip.audio_muted, "Mute Clip Audio");
                ui.add(egui::Slider::new(&mut clip.audio_volume, 0.0..=3.0).text("Volume"));
                ui.add(egui::Slider::new(&mut clip.audio_fade_in, 0.0..=3.0).text("Fade In (s)"));
                ui.add(egui::Slider::new(&mut clip.audio_fade_out, 0.0..=3.0).text("Fade Out (s)"));
                ui.separator();
                if clip.embedded_audio.is_some() {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Separate Audio from Video")
                                    .strong()
                                    .color(Color32::from_rgb(12, 20, 16)),
                            )
                            .fill(TPX_MINT),
                        )
                        .clicked()
                    {
                        detach_audio_req = true;
                    }
                }
                let audio_ref = match &clip.source {
                    VideoClipSource::AudioOnly { samples, sample_rate, .. } => Some((samples.clone(), *sample_rate)),
                    _ => clip.embedded_audio.clone(),
                };
                if let Some((samps, sr)) = audio_ref {
                    if ui
                        .button("Open in Audio Studio (Noise Reduction / EQ)")
                        .clicked()
                    {
                        send_to_audio_studio = Some((clip.name.clone(), (*samps).clone(), sr));
                    }
                }
            }

            VideoInspectorTab::MaskChroma => {
                ui.label(RichText::new("Clip Mask").strong());
                ComboBox::from_id_salt("vid_mask_shape")
                    .selected_text(clip.mask_shape.name())
                    .show_ui(ui, |ui| {
                        for m in ClipMaskShape::ALL {
                            if ui.selectable_value(&mut clip.mask_shape, m, m.name()).changed() {
                                dirty = true;
                            }
                        }
                    });
                if clip.mask_shape != ClipMaskShape::None {
                    ui.add(egui::Slider::new(&mut clip.mask_feather, 0.0..=0.35).text("Feather")).changed().then(|| dirty = true);
                    if ui.checkbox(&mut clip.mask_invert, "Invert Mask").changed() { dirty = true; }
                }
                ui.separator();
                ui.label(RichText::new("Chroma Key (Green/Blue Screen)").strong().color(TPX_EMERALD));
                if ui.checkbox(&mut clip.chroma_key.enabled, "Enable Chroma Key").changed() { dirty = true; }
                if clip.chroma_key.enabled {
                    ui.horizontal(|ui| {
                        ui.label("Key Color:");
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
                    ui.add(egui::Slider::new(&mut clip.chroma_key.tolerance, 0.05..=0.75).text("Tolerance")).changed().then(|| dirty = true);
                    ui.add(egui::Slider::new(&mut clip.chroma_key.softness, 0.01..=0.35).text("Edge Softness")).changed().then(|| dirty = true);
                    ui.add(egui::Slider::new(&mut clip.chroma_key.spill_suppress, 0.0..=1.0).text("Spill Suppress")).changed().then(|| dirty = true);
                }
            }
        }
    });

    if dirty {
        project.revision = project.revision.wrapping_add(1);
    }
    if detach_audio_req {
        match project.detach_audio_from_selected() {
            Ok(_) => signals.push(VideoStudioSignal::Toast("Separated Audio onto Audio Track!".into())),
            Err(e) => signals.push(VideoStudioSignal::Toast(e)),
        }
    }
    if let Some((name, samples, sr)) = send_to_audio_studio {
        signals.push(VideoStudioSignal::SendAudioToAudioStudio {
            name,
            samples,
            sample_rate: sr,
        });
    }
}

fn render_video_timeline(
    ui: &mut Ui,
    project: &mut VideoProject,
    state: &mut VideoStudioUiState,
    rctx: &VideoRenderContext<'_>,
    signals: &mut Vec<VideoStudioSignal>,
) {
    // Timeline action toolbar
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
        if ui.add_enabled(project.can_undo(), egui::Button::new("Undo")).clicked() {
            project.undo();
        }
        if ui.add_enabled(project.can_redo(), egui::Button::new("Redo")).clicked() {
            project.redo();
        }
        ui.separator();
        if ui.button("Split (B)").on_hover_text("Split selected clip at playhead").clicked() {
            if !project.split_at_playhead() {
                signals.push(VideoStudioSignal::Toast("Move playhead inside a clip to split it.".into()));
            }
        }
        if ui.button("Dup").clicked() {
            project.duplicate_selected_clip();
        }
        if ui.button("Freeze Frame").on_hover_text("Insert a 2s freeze frame of the current video frame!").clicked() {
            let snap = compose_video_frame(project, project.playhead_secs, project.width, project.height, rctx);
            let tr = project.find_track_idx(VideoTrackKind::Video, false);
            let clip = VideoClip::new(
                0,
                format!("Freeze @{:.1}s", project.playhead_secs),
                tr,
                project.playhead_secs,
                2.0,
                VideoClipSource::Image(Arc::new(snap)),
            );
            project.add_clip(clip);
            signals.push(VideoStudioSignal::Toast("Inserted 2.0s Freeze Frame!".into()));
        }
        if ui.button("Detach Audio").clicked() {
            match project.detach_audio_from_selected() {
                Ok(_) => signals.push(VideoStudioSignal::Toast("Detached audio onto Audio Track!".into())),
                Err(e) => signals.push(VideoStudioSignal::Toast(e)),
            }
        }
        if ui.button("Delete").clicked() {
            project.delete_selected_clip(false);
        }
        if ui.button("Ripple Del").clicked() {
            project.delete_selected_clip(true);
        }
        ui.separator();
        ui.label("Zoom:");
        ui.add(egui::Slider::new(&mut project.zoom_px_per_sec, 20.0..=300.0).show_value(false));
        let max_s = project.total_duration_secs().max(15.0);
        ui.label("Scroll:");
        ui.add(DragValue::new(&mut project.scroll_secs).range(0.0..=max_s).speed(0.2).suffix("s"));
    });

    let header_w = 152.0f32;
    let track_h = 36.0f32;
    let total_w = ui.available_width();
    let lane_w = (total_w - header_w - 6.0).max(160.0);
    let pps = project.zoom_px_per_sec as f64;
    let scroll = project.scroll_secs;

    // Time Ruler
    let (ruler_rect, ruler_resp) = ui.allocate_exact_size(vec2(total_w, 20.0), Sense::click_and_drag());
    let rp = ui.painter_at(ruler_rect);
    rp.rect_filled(ruler_rect, 0.0, Color32::from_rgb(18, 22, 24));
    let x0_lane = ruler_rect.min.x + header_w;

    if ruler_resp.clicked() || ruler_resp.dragged() {
        if let Some(pos) = ruler_resp.interact_pointer_pos() {
            if pos.x >= x0_lane {
                project.playhead_secs = ((pos.x - x0_lane) as f64 / pps + scroll).max(0.0);
            }
        }
    }

    let step = if pps > 140.0 { 1.0 } else if pps > 55.0 { 2.0 } else { 5.0 };
    let mut t = (scroll / step).floor() * step;
    let end_t = scroll + lane_w as f64 / pps;
    while t <= end_t {
        let x = x0_lane + ((t - scroll) * pps) as f32;
        if x >= x0_lane && x <= ruler_rect.max.x {
            rp.line_segment([pos2(x, ruler_rect.max.y - 7.0), pos2(x, ruler_rect.max.y)], Stroke::new(1.0, Color32::from_rgb(100, 118, 114)));
            rp.text(pos2(x + 3.0, ruler_rect.min.y + 3.0), egui::Align2::LEFT_TOP, format!("{t:.0}s"), egui::FontId::monospace(9.5), Color32::from_rgb(160, 175, 172));
        }
        t += step;
    }

    // Track Lanes
    ScrollArea::vertical().id_salt("vid_tracks_scroll").show(ui, |ui| {
        for ti in 0..project.tracks.len() {
            let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, track_h), Sense::hover());
            let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, track_h - 3.0));
            let lane_rect = Rect::from_min_size(pos2(row_rect.min.x + header_w, row_rect.min.y), vec2(lane_w, track_h - 3.0));

            let p = ui.painter();
            p.rect_filled(hdr_rect, 3.0, Color32::from_rgb(22, 26, 28));
            let mut h_ui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(4.0)));
            h_ui.horizontal(|ui| {
                let tr = &mut project.tracks[ti];
                let badge = match tr.kind {
                    VideoTrackKind::Video => ("V", Color32::from_rgb(95, 175, 255)),
                    VideoTrackKind::Text => ("T", Color32::from_rgb(255, 190, 65)),
                    VideoTrackKind::Audio => ("A", TPX_MINT),
                };
                ui.label(RichText::new(badge.0).strong().size(10.5).color(badge.1));
                ui.label(RichText::new(&tr.name).size(10.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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

            // Lane background + interactive drag/trim
            let lane_resp = ui.interact(lane_rect, ui.id().with(("vid_lane", ti)), Sense::click_and_drag());
            let lp = ui.painter_at(lane_rect);
            lp.rect_filled(lane_rect, 3.0, Color32::from_rgb(13, 16, 19));

            // Draw clips on this track
            for clip in project.clips.iter().filter(|c| c.track_idx == ti) {
                let cx0 = lane_rect.min.x + ((clip.start_secs - scroll) * pps) as f32;
                let cx1 = lane_rect.min.x + ((clip.end_secs() - scroll) * pps) as f32;
                if cx1 < lane_rect.min.x || cx0 > lane_rect.max.x {
                    continue;
                }
                let crect = Rect::from_min_max(
                    pos2(cx0, lane_rect.min.y + 2.0),
                    pos2(cx1.max(cx0 + 8.0), lane_rect.max.y - 2.0),
                );
                let col = Color32::from_rgb(clip.color_rgb[0], clip.color_rgb[1], clip.color_rgb[2]);
                let bg = Color32::from_rgba_unmultiplied(clip.color_rgb[0] / 3, clip.color_rgb[1] / 3, clip.color_rgb[2] / 3, 215);
                lp.rect_filled(crect, CornerRadius::same(4), bg);

                // Mini waveform inside audio clips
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

                // Keyframe diamonds on clip
                for kf in &clip.keyframes {
                    let kx = lane_rect.min.x + ((clip.start_secs + kf.time_secs - scroll) * pps) as f32;
                    let ky = crect.max.y - 6.0;
                    lp.circle_filled(pos2(kx, ky), 3.0, Color32::from_rgb(255, 220, 75));
                }

                let is_sel = project.selected_clip_id == Some(clip.id);
                // Left/Right trim edge handles
                if is_sel {
                    lp.rect_filled(Rect::from_min_size(crect.min, vec2(5.0, crect.height())), 2.0, Color32::WHITE);
                    lp.rect_filled(Rect::from_min_size(pos2(crect.max.x - 5.0, crect.min.y), vec2(5.0, crect.height())), 2.0, Color32::WHITE);
                }

                lp.text(
                    pos2(crect.min.x + 8.0, crect.center().y),
                    egui::Align2::LEFT_CENTER,
                    &clip.name,
                    egui::FontId::proportional(10.5),
                    Color32::WHITE,
                );
                lp.rect_stroke(
                    crect,
                    CornerRadius::same(4),
                    Stroke::new(if is_sel { 1.8 } else { 1.0 }, if is_sel { Color32::WHITE } else { col }),
                    egui::StrokeKind::Inside,
                );
            }

            // Playhead vertical indicator
            let ph_x = lane_rect.min.x + ((project.playhead_secs - scroll) * pps) as f32;
            if ph_x >= lane_rect.min.x && ph_x <= lane_rect.max.x {
                lp.line_segment([pos2(ph_x, lane_rect.min.y), pos2(ph_x, lane_rect.max.y)], Stroke::new(1.8, Color32::from_rgb(255, 85, 105)));
            }

            // Handle clip selection, moving, and edge-trimming!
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
                        project.selected_clip_id = Some(cid);
                        project.push_undo();
                        if (t_click - cs).abs() <= edge_tol {
                            state.trimming_left = Some((cid, cs, cd, csi));
                        } else if (t_click - ce).abs() <= edge_tol {
                            state.trimming_right = Some((cid, cd));
                        } else {
                            state.dragging_clip = Some((cid, t_click - cs, ti));
                        }
                    } else {
                        project.playhead_secs = t_click;
                    }
                }
            } else if lane_resp.dragged() {
                if let Some(pos) = lane_resp.interact_pointer_pos() {
                    let t_now = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                    if let Some((cid, grab_off, _)) = state.dragging_clip {
                        if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                            c.start_secs = (t_now - grab_off).max(0.0);
                            project.revision = project.revision.wrapping_add(1);
                        }
                    } else if let Some((cid, orig_s, orig_d, orig_in)) = state.trimming_left {
                        if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                            let new_s = t_now.clamp(0.0, orig_s + orig_d - 0.15);
                            let delta = new_s - orig_s;
                            c.start_secs = new_s;
                            c.duration_secs = (orig_d - delta).max(0.15);
                            c.source_in_secs = (orig_in + delta * c.speed as f64).max(0.0);
                            project.revision = project.revision.wrapping_add(1);
                        }
                    } else if let Some((cid, _)) = state.trimming_right {
                        if let Some(c) = project.clips.iter_mut().find(|c| c.id == cid) {
                            c.duration_secs = (t_now - c.start_secs).max(0.15);
                            project.revision = project.revision.wrapping_add(1);
                        }
                    }
                }
            } else if lane_resp.drag_stopped() {
                state.dragging_clip = None;
                state.trimming_left = None;
                state.trimming_right = None;
            } else if lane_resp.clicked() {
                if let Some(pos) = lane_resp.interact_pointer_pos() {
                    let t_click = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                    if let Some(c) = project.clips.iter().find(|c| c.track_idx == ti && t_click >= c.start_secs && t_click <= c.end_secs()) {
                        project.selected_clip_id = Some(c.id);
                    } else {
                        project.playhead_secs = t_click;
                    }
                }
            }
        }
    });
}
