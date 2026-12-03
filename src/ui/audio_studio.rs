use egui::{
    pos2, vec2, Color32, ColorImage, ComboBox, Context, CornerRadius, DragValue, Rect,
    RichText, ScrollArea, Sense, Stroke, TextureHandle, TextureOptions, Ui,
};

use crate::audio::{
    compute_spectrogram_rgba, export_wav_file, generate_audio, load_audio_file, AudioEffect,
    AudioGeneratorKind, AudioProject, EqPreset, FadeCurve, LiveAudioEngine, EQ_BAND_FREQS,
};

use super::{TPX_EMERALD, TPX_MINT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioEffectTab {
    NoiseReduction,
    Dynamics,
    Equalizer,
    Filters,
    TimeAndSpace,
    Generate,
}

impl AudioEffectTab {
    pub const ALL: [Self; 6] = [
        Self::NoiseReduction,
        Self::Dynamics,
        Self::Equalizer,
        Self::Filters,
        Self::TimeAndSpace,
        Self::Generate,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::NoiseReduction => "Noise Reduction",
            Self::Dynamics => "Dynamics",
            Self::Equalizer => "10-Band EQ",
            Self::Filters => "Filters",
            Self::TimeAndSpace => "Space / Speed",
            Self::Generate => "Generate",
        }
    }
}

pub enum AudioStudioSignal {
    Toast(String),
    SendMixToVideo { name: String, samples: Vec<(f32, f32)>, sample_rate: u32 },
    ApplyBackToTimelineClip { clip_id: u64, samples: Vec<(f32, f32)>, sample_rate: u32 },
}

pub struct AudioStudioUiState {
    pub effect_tab: AudioEffectTab,
    // Noise Reduction params (Audacity defaults!)
    pub nr_reduction_db: f32,
    pub nr_sensitivity: f32,
    pub nr_freq_smoothing: usize,
    // Dynamics params
    pub amplify_db: f32,
    pub amplify_soft_clip: bool,
    pub norm_peak_db: f32,
    pub norm_remove_dc: bool,
    pub comp_thresh_db: f32,
    pub comp_ratio: f32,
    pub comp_attack_ms: f32,
    pub comp_release_ms: f32,
    pub comp_makeup_db: f32,
    pub gate_thresh_db: f32,
    pub duck_db: f32,
    // 10-Band EQ
    pub eq_bands: [f32; 10],
    // Filters
    pub hp_cutoff: f32,
    pub lp_cutoff: f32,
    pub notch_freq: f32,
    pub notch_q: f32,
    // Time / Space
    pub fade_curve: FadeCurve,
    pub reverb_room: f32,
    pub reverb_damp: f32,
    pub reverb_wet: f32,
    pub echo_ms: f32,
    pub echo_fb: f32,
    pub echo_wet: f32,
    pub speed_factor: f32,
    pub tempo_factor: f32,
    pub pitch_semitones: f32,
    // Generator
    pub gen_kind: AudioGeneratorKind,
    pub gen_duration: f32,
    pub gen_freq: f32,
    pub gen_freq_end: f32,
    pub gen_amp: f32,
    pub gen_bpm: f32,
    /// Optional linked timeline clip ID when opened from a Video Timeline audio clip!
    pub linked_timeline_clip_id: Option<u64>,
    /// True while the Audio Pop-Out window is hovered (prevents global `Del` from also wiping the 2D canvas!).
    pub window_hovered: bool,
    /// True when the Audio Pop-Out started the shared `LiveAudioEngine` (prevents fighting Video Timeline playback!).
    pub owns_engine: bool,
    // Interaction state
    dragging_selection: bool,
    sel_anchor_secs: f64,
    dragging_clip: Option<(usize, u64, f64)>, // (track_idx, clip_id, grab_offset_secs)
    spectrogram_cache: Option<((u64, usize), TextureHandle)>,
}

impl Default for AudioStudioUiState {
    fn default() -> Self {
        Self {
            effect_tab: AudioEffectTab::NoiseReduction,
            nr_reduction_db: 18.0,
            nr_sensitivity: 6.0,
            nr_freq_smoothing: 3,
            amplify_db: 3.0,
            amplify_soft_clip: true,
            norm_peak_db: -1.0,
            norm_remove_dc: true,
            comp_thresh_db: -16.0,
            comp_ratio: 4.0,
            comp_attack_ms: 10.0,
            comp_release_ms: 120.0,
            comp_makeup_db: 3.0,
            gate_thresh_db: -42.0,
            duck_db: 12.0,
            eq_bands: [0.0; 10],
            hp_cutoff: 80.0,
            lp_cutoff: 12000.0,
            notch_freq: 60.0,
            notch_q: 8.0,
            fade_curve: FadeCurve::SCurve,
            reverb_room: 0.55,
            reverb_damp: 0.4,
            reverb_wet: 0.3,
            echo_ms: 260.0,
            echo_fb: 0.38,
            echo_wet: 0.32,
            speed_factor: 1.0,
            tempo_factor: 1.0,
            pitch_semitones: 0.0,
            gen_kind: AudioGeneratorKind::Sine,
            gen_duration: 2.0,
            gen_freq: 440.0,
            gen_freq_end: 880.0,
            gen_amp: 0.5,
            gen_bpm: 120.0,
            linked_timeline_clip_id: None,
            window_hovered: false,
            owns_engine: false,
            dragging_selection: false,
            sel_anchor_secs: 0.0,
            dragging_clip: None,
            spectrogram_cache: None,
        }
    }
}

fn format_timecode(secs: f64) -> String {
    let s = secs.max(0.0);
    let mins = (s / 60.0).floor() as u32;
    let rem = s - mins as f64 * 60.0;
    format!("{mins:02}:{rem:06.3}")
}

/// Render the Audacity-grade Audio Studio as a **resizable Floating Pop-Out Window**
/// so it never hides or replaces your main 2D/Video/3D canvas! Supports `Del` / `Entf` key!
pub fn render_audio_studio_popout(
    ctx: &Context,
    open_flag: &mut bool,
    project: &mut AudioProject,
    engine: &mut LiveAudioEngine,
    state: &mut AudioStudioUiState,
    signals: &mut Vec<AudioStudioSignal>,
) {
    if !*open_flag {
        return;
    }
    let mut open = *open_flag;
    let max_win_w = (ctx.screen_rect().width() - 48.0).max(660.0);
    let max_win_h = (ctx.screen_rect().height() - 80.0).max(380.0);
    let init_w = 940.0f32.min(max_win_w);
    let init_h = 500.0f32.min(max_win_h);
    let win_resp = egui::Window::new("Audio Studio Pop-Out (Audacity DSP + Dynamic Noise Reduction)")
        .id(egui::Id::new("tcs_audio_popout_win_v2"))
        .open(&mut open)
        .default_pos(pos2(120.0, 96.0))
        .default_size(vec2(init_w, init_h))
        .min_size(vec2(640.0, 360.0))
        .max_size(vec2(max_win_w, max_win_h))
        .constrain(true)
        .resizable(true)
        .show(ctx, |ui| {
            if let Some(cid) = state.linked_timeline_clip_id {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Editing Timeline Audio Clip — apply Noise Reduction / EQ / DSP, then click:")
                            .strong()
                            .size(11.0)
                            .color(TPX_MINT),
                    );
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Apply Changes Back to Timeline Clip")
                                    .strong()
                                    .color(Color32::from_rgb(12, 20, 16)),
                            )
                            .fill(TPX_EMERALD),
                        )
                        .clicked()
                    {
                        let dur = project.total_duration_secs();
                        if dur > 0.01 {
                            let mix = project.mixdown(0.0, dur);
                            signals.push(AudioStudioSignal::ApplyBackToTimelineClip {
                                clip_id: cid,
                                samples: mix,
                                sample_rate: project.sample_rate,
                            });
                            state.linked_timeline_clip_id = None;
                        }
                    }
                });
                ui.separator();
            }
            render_audio_studio(ctx, ui, project, engine, state, signals);
        });

    // Del / Entf deletes selected audio range or selected audio clip cleanly!
    state.window_hovered = win_resp
        .as_ref()
        .map(|wr| wr.response.hovered())
        .unwrap_or(false);
    if state.window_hovered && !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
        if project.selection_secs.is_some() {
            project.delete_selection(true);
        } else if let Some(cid) = project.selected_clip_id.take() {
            project.push_undo();
            for tr in &mut project.tracks {
                tr.clips.retain(|c| c.id != cid);
            }
        }
    }

    if !open {
        engine.stop_recording();
        engine.stop();
        state.owns_engine = false;
        state.linked_timeline_clip_id = None;
        state.window_hovered = false;
        state.spectrogram_cache = None;
    }
    *open_flag = open;
}

/// Render the full Audacity-grade **Audio Studio** workspace (runs with 0% CPU when closed!).
pub fn render_audio_studio(
    ctx: &Context,
    ui: &mut Ui,
    project: &mut AudioProject,
    engine: &mut LiveAudioEngine,
    state: &mut AudioStudioUiState,
    signals: &mut Vec<AudioStudioSignal>,
) {
    // Sync playhead ONLY when Audio Studio owns the shared playback engine (never fight Video Timeline!)
    if engine.is_playing() && state.owns_engine {
        project.playhead_secs = engine.current_time_secs();
        ctx.request_repaint();
    } else {
        if !engine.is_playing() {
            if state.owns_engine && engine.has_active_stream() {
                engine.stop();
            }
            state.owns_engine = false;
        }
        if engine.is_recording() {
            ctx.request_repaint();
        }
    }

    // 1. TOP TRANSPORT & FILE BAR
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);

        let playing = engine.is_playing() && state.owns_engine;
        let rec = engine.is_recording();

        if ui
            .add(
                egui::Button::new(
                    RichText::new(if playing { "|| Pause" } else { "> Play" })
                        .strong()
                        .color(if playing {
                            Color32::from_rgb(12, 20, 16)
                        } else {
                            TPX_EMERALD
                        }),
                )
                .fill(if playing { TPX_EMERALD } else { Color32::from_rgb(28, 36, 34) }),
            )
            .clicked()
        {
            if playing {
                engine.stop();
                state.owns_engine = false;
            } else {
                let dur = project.total_duration_secs();
                if dur > 0.01 {
                    let (start, end) = if let Some((a, b)) = project.selection_secs {
                        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                        if hi - lo > 0.05 {
                            (lo, hi)
                        } else {
                            (project.playhead_secs.min(dur), dur)
                        }
                    } else {
                        let st = if project.playhead_secs >= dur - 0.02 {
                            0.0
                        } else {
                            project.playhead_secs
                        };
                        (st, dur)
                    };
                    let mix = project.mixdown(start, end);
                    match engine.play(mix, project.sample_rate, start) {
                        Ok(()) => state.owns_engine = true,
                        Err(e) => signals.push(AudioStudioSignal::Toast(e)),
                    }
                } else {
                    signals.push(AudioStudioSignal::Toast(
                        "Import an audio file, record mic, or generate a tone first!".into(),
                    ));
                }
            }
        }

        if ui.button("[] Stop").clicked() {
            if rec {
                let (samps, sr) = engine.stop_recording();
                if !samps.is_empty() {
                    let ready = if sr != project.sample_rate && sr > 0 {
                        crate::audio::resample_speed(&samps, sr as f32 / project.sample_rate as f32)
                    } else {
                        samps
                    };
                    let dur = ready.len() as f64 / project.sample_rate as f64;
                    project.add_clip_to_track(
                        project.selected_track,
                        "Mic Recording",
                        project.playhead_secs,
                        ready,
                    );
                    signals.push(AudioStudioSignal::Toast(format!(
                        "Recorded {:.2}s onto Track {}",
                        dur,
                        project.selected_track + 1
                    )));
                }
            }
            engine.stop();
        }

        if ui
            .add(
                egui::Button::new(
                    RichText::new(if rec { "* REC..." } else { "* Record Mic" })
                        .strong()
                        .color(if rec { Color32::WHITE } else { Color32::from_rgb(255, 105, 115) }),
                )
                .fill(if rec {
                    Color32::from_rgb(210, 42, 58)
                } else {
                    Color32::from_rgb(42, 24, 28)
                }),
            )
            .clicked()
        {
            if rec {
                let (samps, sr) = engine.stop_recording();
                if !samps.is_empty() {
                    let ready = if sr != project.sample_rate && sr > 0 {
                        crate::audio::resample_speed(&samps, sr as f32 / project.sample_rate as f32)
                    } else {
                        samps
                    };
                    let dur = ready.len() as f64 / project.sample_rate as f64;
                    project.add_clip_to_track(
                        project.selected_track,
                        "Mic Recording",
                        project.playhead_secs,
                        ready,
                    );
                    signals.push(AudioStudioSignal::Toast(format!(
                        "Saved {:.2}s mic recording!",
                        dur
                    )));
                }
            } else {
                engine.stop();
                match engine.start_recording() {
                    Ok(sr) => signals.push(AudioStudioSignal::Toast(format!(
                        "Recording microphone ({sr} Hz)..."
                    ))),
                    Err(e) => signals.push(AudioStudioSignal::Toast(e)),
                }
            }
        }

        if ui.button("|<").on_hover_text("Rewind to 0:00").clicked() {
            project.playhead_secs = 0.0;
        }

        ui.separator();

        // Timecode + VU Meter
        ui.label(
            RichText::new(format_timecode(project.playhead_secs))
                .monospace()
                .strong()
                .size(13.0)
                .color(TPX_EMERALD),
        );
        let (pl, pr) = engine.vu_peaks();
        draw_vu_meter(ui, pl, pr);

        ui.separator();

        if ui.button("Import Audio...").on_hover_text("WAV, MP3, OGG, FLAC, AAC, M4A, MP4 audio").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("T-CreativeStudio — Import Audio")
                .add_filter("Audio / Video", &["wav", "mp3", "ogg", "flac", "m4a", "aac", "mp4"])
                .pick_file()
            {
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Audio Clip")
                    .to_string();
                match load_audio_file(&path, project.sample_rate) {
                    Ok((samples, _)) => {
                        let dur = samples.len() as f64 / project.sample_rate as f64;
                        project.add_clip_to_track(project.selected_track, name, project.playhead_secs, samples);
                        signals.push(AudioStudioSignal::Toast(format!("Imported audio ({dur:.2}s)")));
                    }
                    Err(e) => signals.push(AudioStudioSignal::Toast(format!("Import failed: {e}"))),
                }
            }
        }

        if ui.button("Export WAV...").clicked() {
            let dur = project.total_duration_secs();
            if dur <= 0.01 {
                signals.push(AudioStudioSignal::Toast("Nothing to export yet!".into()));
            } else if let Some(path) = rfd::FileDialog::new()
                .set_title("T-CreativeStudio — Export Audio WAV")
                .set_file_name("T-CreativeStudio_audio.wav")
                .add_filter("WAV Audio (16-bit PCM)", &["wav"])
                .save_file()
            {
                let mix = project.mixdown(0.0, dur);
                match export_wav_file(&path, &mix, project.sample_rate, false) {
                    Ok(bytes) => signals.push(AudioStudioSignal::Toast(format!(
                        "Exported WAV ({:.1} KB)",
                        bytes as f64 / 1024.0
                    ))),
                    Err(e) => signals.push(AudioStudioSignal::Toast(format!("Export failed: {e}"))),
                }
            }
        }

        if ui
            .button(RichText::new("-> Send to Video").color(TPX_MINT))
            .on_hover_text("Bounce audible audio mix straight onto a Video Editor audio track!")
            .clicked()
        {
            let dur = project.total_duration_secs();
            if dur > 0.01 {
                let mix = project.mixdown(0.0, dur);
                signals.push(AudioStudioSignal::SendMixToVideo {
                    name: "Audio Studio Mix".into(),
                    samples: mix,
                    sample_rate: project.sample_rate,
                });
            } else {
                signals.push(AudioStudioSignal::Toast("Add or record audio first!".into()));
            }
        }
    });

    ui.separator();

    // 2. EDIT TOOLBAR (Cut / Copy / Paste / Split / Trim / Noise Profile Quick Bar / Zoom)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
        if ui.add_enabled(project.can_undo(), egui::Button::new("Undo")).clicked() {
            project.undo();
        }
        if ui.add_enabled(project.can_redo(), egui::Button::new("Redo")).clicked() {
            project.redo();
        }
        ui.separator();
        let has_sel = project.selection_secs.is_some();
        let can_copy = has_sel || project.selected_clip_id.is_some();
        if ui.add_enabled(can_copy, egui::Button::new("Cut")).on_hover_text("Cut selection or clip (Ctrl+X)").clicked() {
            project.cut_selection();
        }
        if ui.add_enabled(can_copy, egui::Button::new("Copy")).on_hover_text("Copy selection or clip (Ctrl+C)").clicked() {
            if project.copy_selection() {
                signals.push(AudioStudioSignal::Toast("Copied audio to clipboard".into()));
            }
        }
        if ui.add_enabled(project.clipboard.is_some(), egui::Button::new("Paste")).on_hover_text("Paste at playhead (Ctrl+V)").clicked() {
            project.paste_at_playhead();
        }
        if ui.add_enabled(has_sel, egui::Button::new("Trim")).on_hover_text("Keep only selected range").clicked() {
            project.trim_to_selection();
        }
        if ui.add_enabled(has_sel, egui::Button::new("Del")).on_hover_text("Ripple delete selection").clicked() {
            project.delete_selection(true);
        }
        if ui.button("Split @ Playhead").clicked() {
            if !project.split_at_playhead() {
                signals.push(AudioStudioSignal::Toast("Place playhead inside a clip on the selected track to split.".into()));
            }
        }
        if ui.add_enabled(has_sel, egui::Button::new("Silence")).clicked() {
            let _ = project.apply_effect(&AudioEffect::Silence);
        }
        ui.separator();
        if ui.button("+ Track").clicked() {
            project.add_track(None);
        }
        ui.checkbox(&mut project.show_spectrogram, "Spectrogram");
        ui.separator();
        ui.label("Zoom:");
        ui.add(egui::Slider::new(&mut project.zoom_px_per_sec, 20.0..=800.0).show_value(false));
        if let Some((a, b)) = project.selection_secs {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            ui.label(
                RichText::new(format!("Sel: {:.2}s..{:.2}s ({:.2}s)", lo, hi, hi - lo))
                    .size(10.5)
                    .color(TPX_MINT),
            );
            if ui.small_button("Clear Sel").clicked() {
                project.selection_secs = None;
            }
        }
    });

    ui.separator();

    // 3. MAIN SPLIT: Multi-Track Waveform Area (Left/Center) + DSP Rack (Right)
    // IMPORTANT: Keep combined column width strictly <= avail.x so floating Window NEVER auto-widens!
    let avail = ui.available_size();
    let rack_w = 296.0f32.min((avail.x * 0.35).max(220.0));
    let left_w = (avail.x - rack_w - 28.0).max(220.0);
    let body_h = (avail.y - 8.0).max(200.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        // LEFT: Multi-Track Timeline & Waveform View
        ui.allocate_ui_with_layout(
            vec2(left_w, body_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_max_width(left_w);
                render_multitrack_timeline(ctx, ui, project, state, signals);
            },
        );

        ui.separator();

        // RIGHT: Audacity-Style DSP Effects & Generator Rack
        ui.allocate_ui_with_layout(
            vec2(rack_w, body_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.set_max_width(rack_w);
                render_dsp_rack(ui, project, state, signals);
            },
        );
    });
}

fn draw_vu_meter(ui: &mut Ui, peak_l: f32, peak_r: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(96.0, 18.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, Color32::from_rgb(14, 18, 20));
    let draw_bar = |y0: f32, h: f32, val: f32| {
        let frac = val.clamp(0.0, 1.0);
        let fill_w = (rect.width() - 4.0) * frac;
        let col = if frac > 0.92 {
            Color32::from_rgb(255, 68, 78)
        } else if frac > 0.72 {
            Color32::from_rgb(255, 195, 55)
        } else {
            TPX_EMERALD
        };
        if fill_w > 0.5 {
            p.rect_filled(
                Rect::from_min_size(pos2(rect.min.x + 2.0, y0), vec2(fill_w, h)),
                2.0,
                col,
            );
        }
    };
    draw_bar(rect.min.y + 3.0, 5.0, peak_l);
    draw_bar(rect.min.y + 10.0, 5.0, peak_r);
    p.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, Color32::from_rgb(45, 58, 56)),
        egui::StrokeKind::Inside,
    );
}

fn render_multitrack_timeline(
    ctx: &Context,
    ui: &mut Ui,
    project: &mut AudioProject,
    state: &mut AudioStudioUiState,
    signals: &mut Vec<AudioStudioSignal>,
) {
    let header_w = 152.0f32;
    let track_h = 112.0f32;
    let total_w = (ui.available_width() - 14.0).max(200.0);
    let wave_w = (total_w - header_w - 6.0).max(120.0);

    // Time Ruler
    let (ruler_rect, ruler_resp) = ui.allocate_exact_size(vec2(total_w, 22.0), Sense::click_and_drag());
    let rp = ui.painter_at(ruler_rect);
    rp.rect_filled(ruler_rect, 0.0, Color32::from_rgb(20, 24, 26));
    let wave_x0 = ruler_rect.min.x + header_w;
    let pps = project.zoom_px_per_sec as f64;
    let scroll = project.scroll_secs;

    if ruler_resp.clicked() || ruler_resp.dragged() {
        if let Some(pos) = ruler_resp.interact_pointer_pos() {
            if pos.x >= wave_x0 {
                project.playhead_secs = ((pos.x - wave_x0) as f64 / pps + scroll).max(0.0);
            }
        }
    }

    // Ruler ticks
    let sec_step = if pps > 220.0 {
        0.5
    } else if pps > 90.0 {
        1.0
    } else if pps > 40.0 {
        2.0
    } else {
        5.0
    };
    let start_tick = (scroll / sec_step).floor() * sec_step;
    let end_time = scroll + wave_w as f64 / pps;
    let mut t = start_tick;
    while t <= end_time {
        let x = wave_x0 + ((t - scroll) * pps) as f32;
        if x >= wave_x0 && x <= ruler_rect.max.x {
            rp.line_segment(
                [pos2(x, ruler_rect.max.y - 8.0), pos2(x, ruler_rect.max.y)],
                Stroke::new(1.0, Color32::from_rgb(95, 115, 110)),
            );
            rp.text(
                pos2(x + 3.0, ruler_rect.min.y + 3.0),
                egui::Align2::LEFT_TOP,
                format!("{t:.1}s"),
                egui::FontId::monospace(9.5),
                Color32::from_rgb(150, 165, 162),
            );
        }
        t += sec_step;
    }

    // Rebuild spectrogram preview for selected track if enabled (keyed by revision + selected_track, reuses GPU texture!)
    if project.show_spectrogram {
        let spec_key = (project.revision, project.selected_track);
        let need_rebuild = state
            .spectrogram_cache
            .as_ref()
            .map(|(k, _)| *k != spec_key)
            .unwrap_or(true);
        if need_rebuild {
            let dur = project.total_duration_secs().clamp(1.0, 120.0);
            let buf = project.render_track_range(project.selected_track, 0.0, dur);
            let w = 512u32;
            let h = 96u32;
            let rgba = compute_spectrogram_rgba(&buf, w, h);
            let ci = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
            if let Some((k, tex)) = &mut state.spectrogram_cache {
                tex.set(ci, TextureOptions::LINEAR);
                *k = spec_key;
            } else {
                let tex = ctx.load_texture("tcs_audio_spec", ci, TextureOptions::LINEAR);
                state.spectrogram_cache = Some((spec_key, tex));
            }
        }
    } else if state.spectrogram_cache.is_some() {
        state.spectrogram_cache = None;
    }

    // Track Rows
    let mut delete_track_idx: Option<usize> = None;
    let track_count = project.tracks.len();

    ScrollArea::vertical()
        .id_salt("audio_tracks_scroll")
        .show(ui, |ui| {
            for ti in 0..track_count {
                let is_sel_track = project.selected_track == ti;
                let (row_rect, _) = ui.allocate_exact_size(vec2(total_w, track_h), Sense::hover());

                let hdr_rect = Rect::from_min_size(row_rect.min, vec2(header_w - 4.0, track_h - 4.0));
                let lane_rect = Rect::from_min_size(
                    pos2(row_rect.min.x + header_w, row_rect.min.y),
                    vec2(wave_w, track_h - 4.0),
                );

                // Track header background
                let p = ui.painter();
                p.rect_filled(
                    hdr_rect,
                    4.0,
                    if is_sel_track {
                        Color32::from_rgb(24, 38, 34)
                    } else {
                        Color32::from_rgb(22, 25, 28)
                    },
                );
                if is_sel_track {
                    p.rect_stroke(
                        hdr_rect,
                        4.0,
                        Stroke::new(1.5, TPX_EMERALD),
                        egui::StrokeKind::Inside,
                    );
                }

                // Track header controls inside child_ui
                let mut hdr_ui = ui.new_child(egui::UiBuilder::new().max_rect(hdr_rect.shrink(6.0)));
                hdr_ui.horizontal(|ui| {
                    let tr = &project.tracks[ti];
                    let col = Color32::from_rgb(tr.color_rgb[0], tr.color_rgb[1], tr.color_rgb[2]);
                    if ui
                        .selectable_label(is_sel_track, RichText::new(&tr.name).strong().size(11.0).color(col))
                        .clicked()
                    {
                        project.selected_track = ti;
                    }
                    if track_count > 1 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("x").clicked() {
                                delete_track_idx = Some(ti);
                            }
                        });
                    }
                });
                hdr_ui.horizontal(|ui| {
                    let tr = &mut project.tracks[ti];
                    let m_btn = ui.add(
                        egui::Button::new(RichText::new("M").strong().size(10.0))
                            .fill(if tr.mute { Color32::from_rgb(195, 60, 65) } else { Color32::from_rgb(36, 40, 44) }),
                    );
                    if m_btn.on_hover_text("Mute Track").clicked() {
                        tr.mute = !tr.mute;
                    }
                    let s_btn = ui.add(
                        egui::Button::new(RichText::new("S").strong().size(10.0))
                            .fill(if tr.solo { Color32::from_rgb(220, 170, 35) } else { Color32::from_rgb(36, 40, 44) }),
                    );
                    if s_btn.on_hover_text("Solo Track").clicked() {
                        tr.solo = !tr.solo;
                    }
                    ui.label(RichText::new(format!("{:+.0}dB", tr.gain_db)).size(10.0).weak());
                });
                hdr_ui.horizontal(|ui| {
                    let tr = &mut project.tracks[ti];
                    ui.label(RichText::new("Vol").size(9.5).weak());
                    ui.add(
                        egui::Slider::new(&mut tr.gain_db, -24.0..=12.0)
                            .show_value(false)
                            .trailing_fill(true),
                    );
                });
                hdr_ui.horizontal(|ui| {
                    let tr = &mut project.tracks[ti];
                    ui.label(RichText::new("Pan").size(9.5).weak());
                    ui.add(egui::Slider::new(&mut tr.pan, -1.0..=1.0).show_value(false));
                });

                // Waveform Lane interaction
                let lane_resp = ui.interact(
                    lane_rect,
                    ui.id().with(("audio_lane", ti)),
                    Sense::click_and_drag(),
                );
                let lp = ui.painter_at(lane_rect);
                lp.rect_filled(lane_rect, 4.0, Color32::from_rgb(14, 17, 20));

                // Center zero line
                let mid_y = lane_rect.center().y;
                lp.line_segment(
                    [pos2(lane_rect.min.x, mid_y), pos2(lane_rect.max.x, mid_y)],
                    Stroke::new(1.0, Color32::from_rgb(34, 42, 46)),
                );

                // Optional spectrogram overlay for selected track
                if project.show_spectrogram && is_sel_track {
                    if let Some((_, tex)) = &state.spectrogram_cache {
                        let dur = project.total_duration_secs().max(1.0);
                        let x0 = lane_rect.min.x + ((0.0 - scroll) * pps) as f32;
                        let x1 = lane_rect.min.x + ((dur - scroll) * pps) as f32;
                        let spec_rect = Rect::from_min_max(
                            pos2(x0, lane_rect.min.y + 2.0),
                            pos2(x1, lane_rect.max.y - 2.0),
                        );
                        lp.image(
                            tex.id(),
                            spec_rect,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::from_rgba_unmultiplied(255, 255, 255, 190),
                        );
                    }
                }

                // Draw clips & crisp mipmap waveforms
                let sr = project.sample_rate;
                for clip in &project.tracks[ti].clips {
                    let cs = clip.start_secs;
                    let ce = clip.end_secs(sr);
                    let x0 = lane_rect.min.x + ((cs - scroll) * pps) as f32;
                    let x1 = lane_rect.min.x + ((ce - scroll) * pps) as f32;
                    if x1 < lane_rect.min.x || x0 > lane_rect.max.x {
                        continue;
                    }
                    let clip_rect = Rect::from_min_max(
                        pos2(x0, lane_rect.min.y + 2.0),
                        pos2(x1.max(x0 + 4.0), lane_rect.max.y - 2.0),
                    );
                    let col = Color32::from_rgb(clip.color_rgb[0], clip.color_rgb[1], clip.color_rgb[2]);
                    let fill_bg = Color32::from_rgba_unmultiplied(
                        clip.color_rgb[0] / 5,
                        clip.color_rgb[1] / 5,
                        clip.color_rgb[2] / 5,
                        180,
                    );
                    lp.rect_filled(clip_rect, CornerRadius::same(4), fill_bg);

                    // Top clip title header bar (drag here to move clip!)
                    let bar_rect = Rect::from_min_size(clip_rect.min, vec2(clip_rect.width(), 16.0));
                    lp.rect_filled(
                        bar_rect,
                        CornerRadius::same(3),
                        Color32::from_rgba_unmultiplied(clip.color_rgb[0], clip.color_rgb[1], clip.color_rgb[2], 70),
                    );
                    lp.text(
                        pos2(bar_rect.min.x + 5.0, bar_rect.min.y + 2.0),
                        egui::Align2::LEFT_TOP,
                        format!("{} ({:.1}s)", clip.name, clip.duration_secs(sr)),
                        egui::FontId::proportional(10.0),
                        Color32::WHITE,
                    );

                    // Waveform peaks inside body
                    let wave_top = clip_rect.min.y + 18.0;
                    let wave_bot = clip_rect.max.y - 3.0;
                    let wave_mid = 0.5 * (wave_top + wave_bot);
                    let half_h = (wave_bot - wave_top) * 0.48;
                    let vis_x0 = clip_rect.min.x.max(lane_rect.min.x) as i32;
                    let vis_x1 = clip_rect.max.x.min(lane_rect.max.x) as i32;
                    let num_peaks = clip.peaks.len();
                    if num_peaks > 0 && vis_x1 > vis_x0 {
                        let c_dur = (ce - cs).max(1e-6);
                        for px in (vis_x0..vis_x1).step_by(2) {
                            let t_sec = scroll + (px as f64 - lane_rect.min.x as f64) / pps;
                            let frac = ((t_sec - cs) / c_dur).clamp(0.0, 0.9999);
                            let idx = (frac * num_peaks as f64) as usize;
                            let (mn, mx) = clip.peaks[idx.min(num_peaks - 1)];
                            let y_hi = wave_mid - mx * half_h;
                            let y_lo = wave_mid - mn * half_h;
                            lp.line_segment(
                                [pos2(px as f32, y_hi), pos2(px as f32, y_lo.max(y_hi + 1.0))],
                                Stroke::new(1.5, col),
                            );
                        }
                    }

                    let is_clip_sel = project.selected_clip_id == Some(clip.id);
                    lp.rect_stroke(
                        clip_rect,
                        CornerRadius::same(4),
                        Stroke::new(if is_clip_sel { 1.8 } else { 1.0 }, if is_clip_sel { Color32::WHITE } else { col }),
                        egui::StrokeKind::Inside,
                    );
                }

                // Selection highlight overlay
                if let Some((a, b)) = project.selection_secs {
                    if is_sel_track {
                        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                        let sx0 = lane_rect.min.x + ((lo - scroll) * pps) as f32;
                        let sx1 = lane_rect.min.x + ((hi - scroll) * pps) as f32;
                        let sel_r = Rect::from_min_max(
                            pos2(sx0.max(lane_rect.min.x), lane_rect.min.y),
                            pos2(sx1.min(lane_rect.max.x), lane_rect.max.y),
                        );
                        if sel_r.width() > 0.5 {
                            lp.rect_filled(sel_r, 0.0, Color32::from_rgba_unmultiplied(73, 236, 193, 45));
                            lp.rect_stroke(
                                sel_r,
                                0.0,
                                Stroke::new(1.0, TPX_MINT),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                }

                // Playhead vertical line
                let ph_x = lane_rect.min.x + ((project.playhead_secs - scroll) * pps) as f32;
                if ph_x >= lane_rect.min.x && ph_x <= lane_rect.max.x {
                    lp.line_segment(
                        [pos2(ph_x, lane_rect.min.y), pos2(ph_x, lane_rect.max.y)],
                        Stroke::new(1.8, Color32::from_rgb(255, 85, 105)),
                    );
                }

                // Lane mouse handling: drag top header of a clip to reposition, or drag body to select range!
                if lane_resp.drag_started() {
                    project.selected_track = ti;
                    if let Some(pos) = lane_resp.interact_pointer_pos() {
                        let t_click = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                        let in_clip_bar = pos.y <= lane_rect.min.y + 20.0;
                        let hit_clip = project.tracks[ti]
                            .clips
                            .iter()
                            .find(|c| t_click >= c.start_secs && t_click <= c.end_secs(project.sample_rate))
                            .map(|c| (c.id, c.start_secs));
                        if let Some((cid, cstart)) = hit_clip {
                            project.selected_clip_id = Some(cid);
                            if in_clip_bar {
                                project.push_undo();
                                state.dragging_clip = Some((ti, cid, t_click - cstart));
                                state.dragging_selection = false;
                            } else {
                                state.dragging_selection = true;
                                state.sel_anchor_secs = t_click;
                                project.playhead_secs = t_click;
                                project.selection_secs = Some((t_click, t_click));
                            }
                        } else {
                            state.dragging_selection = true;
                            state.sel_anchor_secs = t_click;
                            project.playhead_secs = t_click;
                            project.selection_secs = Some((t_click, t_click));
                        }
                    }
                } else if lane_resp.dragged() {
                    if let Some(pos) = lane_resp.interact_pointer_pos() {
                        let t_now = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                        let alt_no_snap = ctx.input(|i| i.modifiers.alt);
                        if let Some((d_ti, d_id, grab_off)) = state.dragging_clip {
                            if d_ti == ti {
                                let raw_s = (t_now - grab_off).max(0.0);
                                let final_s = if alt_no_snap {
                                    raw_s
                                } else {
                                    // Gentle magnetic snap to playhead & other clip edges (hold Alt to bypass!)
                                    let thresh = (10.0 / pps).clamp(0.02, 0.25);
                                    let mut best = raw_s;
                                    let mut best_d = thresh;
                                    let d_ph = (raw_s - project.playhead_secs).abs();
                                    if d_ph < best_d {
                                        best_d = d_ph;
                                        best = project.playhead_secs;
                                    }
                                    for other in &project.tracks[ti].clips {
                                        if other.id == d_id {
                                            continue;
                                        }
                                        for cand in [other.start_secs, other.end_secs(project.sample_rate)] {
                                            let d = (raw_s - cand).abs();
                                            if d < best_d {
                                                best_d = d;
                                                best = cand;
                                            }
                                        }
                                    }
                                    best
                                };
                                if let Some(c) = project.tracks[ti].clips.iter_mut().find(|c| c.id == d_id) {
                                    c.start_secs = final_s;
                                }
                            }
                        } else if state.dragging_selection {
                            project.selection_secs = Some((state.sel_anchor_secs, t_now));
                        }
                    }
                } else if lane_resp.drag_stopped() {
                    state.dragging_clip = None;
                    state.dragging_selection = false;
                } else if lane_resp.clicked() {
                    project.selected_track = ti;
                    if let Some(pos) = lane_resp.interact_pointer_pos() {
                        let t_click = ((pos.x - lane_rect.min.x) as f64 / pps + scroll).max(0.0);
                        project.playhead_secs = t_click;
                        project.selection_secs = None;
                        if let Some(c) = project.tracks[ti]
                            .clips
                            .iter()
                            .find(|c| t_click >= c.start_secs && t_click <= c.end_secs(project.sample_rate))
                        {
                            project.selected_clip_id = Some(c.id);
                        }
                    }
                }
            }
        });

    if let Some(idx) = delete_track_idx {
        project.delete_track(idx);
    }

    // Horizontal Scrollbar if timeline extends beyond viewport
    let total_dur = project.total_duration_secs().max(10.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Scroll:").size(10.0).weak());
        ui.add(
            egui::Slider::new(&mut project.scroll_secs, 0.0..=(total_dur.max(1.0)))
                .suffix("s")
                .fixed_decimals(1),
        );
        ui.label(
            RichText::new("Tip: Drag waveform to select range · Drag clip title bar to move")
                .weak()
                .size(10.0),
        );
    });
    let _ = signals;
}

fn render_dsp_rack(
    ui: &mut Ui,
    project: &mut AudioProject,
    state: &mut AudioStudioUiState,
    signals: &mut Vec<AudioStudioSignal>,
) {
    ui.label(
        RichText::new("Audio Effects & DSP Rack")
            .strong()
            .size(13.0)
            .color(TPX_EMERALD),
    );
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for tab in AudioEffectTab::ALL {
            if ui
                .selectable_label(state.effect_tab == tab, RichText::new(tab.name()).size(10.5))
                .clicked()
            {
                state.effect_tab = tab;
            }
        }
    });
    ui.separator();

    let apply = |eff: AudioEffect, proj: &mut AudioProject, sigs: &mut Vec<AudioStudioSignal>| {
        match proj.apply_effect(&eff) {
            Ok(msg) => sigs.push(AudioStudioSignal::Toast(msg)),
            Err(e) => sigs.push(AudioStudioSignal::Toast(e)),
        }
    };

    ScrollArea::vertical().id_salt("audio_dsp_rack_scroll").show(ui, |ui| {
        match state.effect_tab {
            AudioEffectTab::NoiseReduction => {
                ui.label(
                    RichText::new("Audacity-Style Dynamic Spectral Noise Reduction")
                        .strong()
                        .size(11.5)
                        .color(TPX_MINT),
                );
                ui.label(
                    RichText::new(
                        "Step 1: Drag across a quiet/hissy section (room tone, fan, mic hum) and click 'Get Noise Profile'.\n\
                         Step 2: Clear selection (or select target) and apply!",
                    )
                    .weak()
                    .size(10.5),
                );
                ui.add_space(6.0);

                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Step 1: Get Noise Profile")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_MINT),
                    )
                    .clicked()
                {
                    match project.capture_noise_profile_from_selection() {
                        Ok(msg) => signals.push(AudioStudioSignal::Toast(msg)),
                        Err(e) => signals.push(AudioStudioSignal::Toast(e)),
                    }
                }

                if let Some(prof) = &project.noise_profile {
                    ui.label(
                        RichText::new(format!("Profile Ready: {}", prof.source_label))
                            .size(10.5)
                            .color(TPX_EMERALD),
                    );
                } else {
                    ui.label(RichText::new("No noise profile captured yet.").weak().size(10.5));
                }

                ui.add_space(6.0);
                ui.add(egui::Slider::new(&mut state.nr_reduction_db, 0.0..=48.0).text("Reduction (dB)"));
                ui.add(egui::Slider::new(&mut state.nr_sensitivity, 0.0..=24.0).text("Sensitivity"));
                ui.add(egui::Slider::new(&mut state.nr_freq_smoothing, 0..=12).text("Freq Smooth"));
                ui.add_space(6.0);

                if ui
                    .add_enabled(
                        project.noise_profile.is_some(),
                        egui::Button::new(
                            RichText::new("Step 2: Apply Noise Reduction")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    apply(
                        AudioEffect::NoiseReduction {
                            reduction_db: state.nr_reduction_db,
                            sensitivity: state.nr_sensitivity,
                            freq_smoothing: state.nr_freq_smoothing,
                        },
                        project,
                        signals,
                    );
                }
            }

            AudioEffectTab::Dynamics => {
                ui.group(|ui| {
                    ui.label(RichText::new("Amplify").strong());
                    ui.add(egui::Slider::new(&mut state.amplify_db, -30.0..=30.0).text("Gain (dB)"));
                    ui.checkbox(&mut state.amplify_soft_clip, "Soft Limiter (Prevent Clipping)");
                    if ui.button("Apply Amplify").clicked() {
                        apply(
                            AudioEffect::Amplify {
                                gain_db: state.amplify_db,
                                soft_clip: state.amplify_soft_clip,
                            },
                            project,
                            signals,
                        );
                    }
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Normalize").strong());
                    ui.add(egui::Slider::new(&mut state.norm_peak_db, -18.0..=0.0).text("Peak (dB)"));
                    ui.checkbox(&mut state.norm_remove_dc, "Remove DC Offset");
                    if ui.button("Apply Normalize").clicked() {
                        apply(
                            AudioEffect::Normalize {
                                peak_db: state.norm_peak_db,
                                remove_dc: state.norm_remove_dc,
                            },
                            project,
                            signals,
                        );
                    }
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Compressor / Limiter").strong());
                    ui.add(egui::Slider::new(&mut state.comp_thresh_db, -48.0..=0.0).text("Threshold dB"));
                    ui.add(egui::Slider::new(&mut state.comp_ratio, 1.0..=20.0).text("Ratio :1"));
                    ui.add(egui::Slider::new(&mut state.comp_attack_ms, 1.0..=100.0).text("Attack ms"));
                    ui.add(egui::Slider::new(&mut state.comp_release_ms, 20.0..=600.0).text("Release ms"));
                    ui.add(egui::Slider::new(&mut state.comp_makeup_db, 0.0..=18.0).text("Makeup dB"));
                    if ui.button("Apply Compressor").clicked() {
                        apply(
                            AudioEffect::Compressor {
                                threshold_db: state.comp_thresh_db,
                                ratio: state.comp_ratio,
                                attack_ms: state.comp_attack_ms,
                                release_ms: state.comp_release_ms,
                                makeup_db: state.comp_makeup_db,
                            },
                            project,
                            signals,
                        );
                    }
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Noise Gate & Auto-Duck").strong());
                    ui.add(egui::Slider::new(&mut state.gate_thresh_db, -72.0..=-10.0).text("Gate dB"));
                    if ui.button("Apply Noise Gate").clicked() {
                        apply(
                            AudioEffect::NoiseGate {
                                threshold_db: state.gate_thresh_db,
                                attack_ms: 5.0,
                                release_ms: 80.0,
                            },
                            project,
                            signals,
                        );
                    }
                    ui.separator();
                    ui.add(egui::Slider::new(&mut state.duck_db, 3.0..=24.0).text("Duck Depth dB"));
                    if ui
                        .button("Auto-Duck Track Under Voice")
                        .on_hover_text("Lowers selected track whenever another track has speech!")
                        .clicked()
                    {
                        match project.auto_duck_selected_track(state.duck_db, -28.0) {
                            Ok(msg) => signals.push(AudioStudioSignal::Toast(msg)),
                            Err(e) => signals.push(AudioStudioSignal::Toast(e)),
                        }
                    }
                });
            }

            AudioEffectTab::Equalizer => {
                ui.label(RichText::new("10-Band Graphic Equalizer").strong());
                ui.horizontal_wrapped(|ui| {
                    for preset in EqPreset::ALL {
                        if ui.small_button(preset.name()).clicked() {
                            state.eq_bands = preset.bands();
                        }
                    }
                });
                ui.add_space(4.0);
                for (i, &freq) in EQ_BAND_FREQS.iter().enumerate() {
                    let lbl = if freq >= 1000.0 {
                        format!("{:.0}k", freq / 1000.0)
                    } else {
                        format!("{:.0}Hz", freq)
                    };
                    ui.add(egui::Slider::new(&mut state.eq_bands[i], -18.0..=18.0).text(lbl));
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Apply 10-Band EQ")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    apply(AudioEffect::GraphicEq { bands_db: state.eq_bands }, project, signals);
                }
            }

            AudioEffectTab::Filters => {
                ui.group(|ui| {
                    ui.label(RichText::new("High-Pass (Rumble / Plosive Cut)").strong());
                    ui.add(egui::Slider::new(&mut state.hp_cutoff, 20.0..=2000.0).logarithmic(true).text("Hz"));
                    if ui.button("Apply High-Pass").clicked() {
                        apply(AudioEffect::HighPass { cutoff_hz: state.hp_cutoff, q: 0.707 }, project, signals);
                    }
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Low-Pass (De-Harsh / Muffle)").strong());
                    ui.add(egui::Slider::new(&mut state.lp_cutoff, 200.0..=18000.0).logarithmic(true).text("Hz"));
                    if ui.button("Apply Low-Pass").clicked() {
                        apply(AudioEffect::LowPass { cutoff_hz: state.lp_cutoff, q: 0.707 }, project, signals);
                    }
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Notch Filter (50Hz / 60Hz Mains Hum Killer)").strong());
                    ui.horizontal(|ui| {
                        if ui.small_button("50 Hz (EU)").clicked() {
                            state.notch_freq = 50.0;
                        }
                        if ui.small_button("60 Hz (US)").clicked() {
                            state.notch_freq = 60.0;
                        }
                    });
                    ui.add(egui::Slider::new(&mut state.notch_freq, 30.0..=8000.0).logarithmic(true).text("Freq Hz"));
                    ui.add(egui::Slider::new(&mut state.notch_q, 1.0..=30.0).text("Q Width"));
                    if ui.button("Apply Notch").clicked() {
                        apply(AudioEffect::Notch { freq_hz: state.notch_freq, q: state.notch_q }, project, signals);
                    }
                });
            }

            AudioEffectTab::TimeAndSpace => {
                ui.group(|ui| {
                    ui.label(RichText::new("Fades & Utility").strong());
                    ComboBox::from_id_salt("audio_fade_curve")
                        .selected_text(state.fade_curve.name())
                        .show_ui(ui, |ui| {
                            for c in FadeCurve::ALL {
                                ui.selectable_value(&mut state.fade_curve, c, c.name());
                            }
                        });
                    ui.horizontal(|ui| {
                        if ui.button("Fade In").clicked() {
                            apply(AudioEffect::FadeIn { curve: state.fade_curve }, project, signals);
                        }
                        if ui.button("Fade Out").clicked() {
                            apply(AudioEffect::FadeOut { curve: state.fade_curve }, project, signals);
                        }
                        if ui.button("Reverse").clicked() {
                            apply(AudioEffect::Reverse, project, signals);
                        }
                        if ui.button("Invert").clicked() {
                            apply(AudioEffect::InvertPhase, project, signals);
                        }
                    });
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Studio Reverb").strong());
                    ui.add(egui::Slider::new(&mut state.reverb_room, 0.0..=1.0).text("Room Size"));
                    ui.add(egui::Slider::new(&mut state.reverb_damp, 0.0..=0.95).text("Damping"));
                    ui.add(egui::Slider::new(&mut state.reverb_wet, 0.0..=1.0).text("Wet Mix"));
                    if ui.button("Apply Reverb").clicked() {
                        apply(
                            AudioEffect::Reverb {
                                room_size: state.reverb_room,
                                damping: state.reverb_damp,
                                wet: state.reverb_wet,
                            },
                            project,
                            signals,
                        );
                    }
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Echo / Delay").strong());
                    ui.add(egui::Slider::new(&mut state.echo_ms, 20.0..=1200.0).text("Delay ms"));
                    ui.add(egui::Slider::new(&mut state.echo_fb, 0.0..=0.88).text("Feedback"));
                    ui.add(egui::Slider::new(&mut state.echo_wet, 0.0..=1.0).text("Wet Mix"));
                    if ui.button("Apply Echo").clicked() {
                        apply(
                            AudioEffect::Echo {
                                delay_ms: state.echo_ms,
                                feedback: state.echo_fb,
                                wet: state.echo_wet,
                            },
                            project,
                            signals,
                        );
                    }
                });
                ui.group(|ui| {
                    ui.label(RichText::new("Speed / Tempo / Pitch").strong());
                    ui.add(egui::Slider::new(&mut state.speed_factor, 0.25..=3.0).text("Speed x"));
                    if ui.button("Apply Speed").clicked() {
                        apply(AudioEffect::ChangeSpeed { factor: state.speed_factor }, project, signals);
                    }
                    ui.add(egui::Slider::new(&mut state.tempo_factor, 0.5..=2.0).text("Tempo x (Keep Pitch)"));
                    if ui.button("Apply Tempo").clicked() {
                        apply(AudioEffect::ChangeTempo { factor: state.tempo_factor }, project, signals);
                    }
                    ui.add(egui::Slider::new(&mut state.pitch_semitones, -12.0..=12.0).text("Pitch (st)"));
                    if ui.button("Apply Pitch").clicked() {
                        apply(AudioEffect::ChangePitch { semitones: state.pitch_semitones }, project, signals);
                    }
                });
            }

            AudioEffectTab::Generate => {
                ui.label(RichText::new("Synthesize / Generate Audio").strong());
                ComboBox::from_id_salt("audio_gen_kind")
                    .selected_text(state.gen_kind.name())
                    .show_ui(ui, |ui| {
                        for k in AudioGeneratorKind::ALL {
                            ui.selectable_value(&mut state.gen_kind, k, k.name());
                        }
                    });
                ui.add(DragValue::new(&mut state.gen_duration).range(0.1..=60.0).speed(0.1).prefix("Duration: ").suffix(" s"));
                ui.add(egui::Slider::new(&mut state.gen_amp, 0.01..=1.0).text("Amplitude"));
                if matches!(
                    state.gen_kind,
                    AudioGeneratorKind::Sine
                        | AudioGeneratorKind::Square
                        | AudioGeneratorKind::Sawtooth
                        | AudioGeneratorKind::Triangle
                        | AudioGeneratorKind::Chirp
                ) {
                    ui.add(egui::Slider::new(&mut state.gen_freq, 40.0..=4000.0).logarithmic(true).text("Freq Hz"));
                }
                if state.gen_kind == AudioGeneratorKind::Chirp {
                    ui.add(egui::Slider::new(&mut state.gen_freq_end, 40.0..=8000.0).logarithmic(true).text("End Hz"));
                }
                if state.gen_kind == AudioGeneratorKind::ClickTrack {
                    ui.add(egui::Slider::new(&mut state.gen_bpm, 40.0..=240.0).text("BPM"));
                }
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ Insert at Playhead")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    let samps = generate_audio(
                        state.gen_kind,
                        project.sample_rate,
                        state.gen_duration,
                        state.gen_freq,
                        state.gen_freq_end,
                        state.gen_amp,
                        state.gen_bpm,
                    );
                    project.add_clip_to_track(
                        project.selected_track,
                        state.gen_kind.name(),
                        project.playhead_secs,
                        samps,
                    );
                    signals.push(AudioStudioSignal::Toast(format!(
                        "Generated {} ({:.1}s)",
                        state.gen_kind.name(),
                        state.gen_duration
                    )));
                }
            }
        }
    });
}
