use std::collections::HashMap;

use egui::{
    pos2, vec2, Align, Color32, ColorImage, Context, CornerRadius, DragValue, Layout, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui,
};

use crate::engine::{Document, PlaybackMode};

use super::{draw_checkerboard, TPX_EMERALD, TPX_MINT};

#[derive(Debug, Clone)]
pub enum TimelineAction {
    SwitchFrame(usize),
    AddBlankFrame,
    AddFrameFromBase,
    AddEmptyTransparentFrame,
    DuplicateFrame,
    DeleteFrame(usize),
    MoveFrame(usize, usize),
    ReverseFrames,
    SetBaseFromFrame,
    SetBaseFromLayer,
    ClearBaseImage,
    TogglePlay,
    ExportGif,
    OpenSpriteSheetDialog,
    ExportPngSequence,
    OnionChanged,
}

/// Persistent GPU thumbnail cache for the Animation Timeline filmstrip.
#[derive(Default)]
pub struct TimelineUiState {
    thumb_cache: HashMap<(u64, usize), TextureHandle>,
    cached_doc_id: u64,
    cached_rev: u64,
}

impl TimelineUiState {
    pub fn clear_cache(&mut self) {
        self.thumb_cache.clear();
        self.cached_doc_id = 0;
        self.cached_rev = 0;
    }

    pub fn sync_thumbs(&mut self, ctx: &Context, doc: &Document) {
        if self.cached_doc_id == doc.id && self.cached_rev == doc.animation.revision {
            return;
        }
        if self.cached_doc_id != doc.id {
            self.thumb_cache.clear();
        }
        let n_frames = doc.animation.frames.len();
        self.thumb_cache
            .retain(|&(did, idx), _| did == doc.id && idx < n_frames);
        for (idx, frame) in doc.animation.frames.iter().enumerate() {
            let t = &frame.thumb;
            if t.width == 0 || t.height == 0 {
                continue;
            }
            let ci = ColorImage::from_rgba_unmultiplied([t.width as usize, t.height as usize], &t.data);
            if let Some(handle) = self.thumb_cache.get_mut(&(doc.id, idx)) {
                handle.set(ci, TextureOptions::LINEAR);
            } else {
                let handle = ctx.load_texture(
                    format!("anim_thumb_{}_{}", doc.id, idx),
                    ci,
                    TextureOptions::LINEAR,
                );
                self.thumb_cache.insert((doc.id, idx), handle);
            }
        }
        self.cached_doc_id = doc.id;
        self.cached_rev = doc.animation.revision;
    }

    pub fn get_thumb(&self, doc_id: u64, idx: usize) -> Option<&TextureHandle> {
        self.thumb_cache.get(&(doc_id, idx))
    }

    #[allow(dead_code)]
    pub fn draw(
        &mut self,
        ctx: &Context,
        doc: &mut Document,
        dark_mode: bool,
        open: &mut bool,
    ) -> Vec<TimelineAction> {
        let mut actions = Vec::new();
        if !*open {
            return actions;
        }

        self.sync_thumbs(ctx, doc);

        let panel_bg = if dark_mode {
            Color32::from_rgb(22, 25, 30)
        } else {
            Color32::from_rgb(232, 236, 240)
        };

        egui::TopBottomPanel::bottom("animation_timeline_panel")
            .resizable(true)
            .default_height(150.0)
            .min_height(126.0)
            .max_height(240.0)
            .frame(
                egui::Frame::NONE
                    .fill(panel_bg)
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(52, 60, 70))),
            )
            .show(ctx, |ui| {
                // --- Row 1: Studio Transport, FPS, Onion Skinning & Export Controls ---
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    ui.label(
                        RichText::new("ANIMATION STUDIO")
                            .strong()
                            .size(11.5)
                            .color(TPX_EMERALD),
                    );
                    ui.separator();

                    let cur = doc.animation.current_frame;
                    let total = doc.animation.frames.len();

                    if ui.small_button("|<").on_hover_text("First Frame").clicked() {
                        actions.push(TimelineAction::SwitchFrame(0));
                    }
                    if ui.small_button("<").on_hover_text("Previous Frame (,)").clicked() {
                        let prev = if cur == 0 { total - 1 } else { cur - 1 };
                        actions.push(TimelineAction::SwitchFrame(prev));
                    }

                    let play_label = if doc.animation.playing { "Stop" } else { "Play" };
                    let play_btn = egui::Button::new(
                        RichText::new(play_label)
                            .strong()
                            .color(if doc.animation.playing {
                                Color32::from_rgb(12, 20, 16)
                            } else {
                                TPX_EMERALD
                            }),
                    )
                    .fill(if doc.animation.playing {
                        TPX_EMERALD
                    } else {
                        Color32::from_rgb(36, 46, 42)
                    })
                    .min_size(vec2(48.0, 22.0));
                    if ui.add(play_btn).on_hover_text("Play / Stop Animation Preview").clicked() {
                        actions.push(TimelineAction::TogglePlay);
                    }

                    if ui.small_button(">").on_hover_text("Next Frame (.)").clicked() {
                        actions.push(TimelineAction::SwitchFrame((cur + 1) % total));
                    }
                    if ui.small_button(">|").on_hover_text("Last Frame").clicked() {
                        actions.push(TimelineAction::SwitchFrame(total.saturating_sub(1)));
                    }

                    ui.separator();

                    // Playback Mode
                    egui::ComboBox::from_id_salt("anim_play_mode")
                        .width(82.0)
                        .selected_text(doc.animation.playback_mode.name())
                        .show_ui(ui, |ui| {
                            for m in PlaybackMode::ALL {
                                ui.selectable_value(&mut doc.animation.playback_mode, m, m.name());
                            }
                        });

                    ui.label(RichText::new("FPS:").size(11.0));
                    ui.add(
                        DragValue::new(&mut doc.animation.fps)
                            .range(1.0..=60.0)
                            .speed(0.25)
                            .fixed_decimals(0),
                    );

                    // Frame duration override for current frame
                    if let Some(frame) = doc.animation.frames.get_mut(cur) {
                        let mut hold_ms = frame
                            .duration_ms
                            .unwrap_or_else(|| (1000.0 / doc.animation.fps.max(1.0)).round() as u32);
                        let is_custom = frame.duration_ms.is_some();
                        ui.label(
                            RichText::new(if is_custom { "Hold*:" } else { "Hold:" })
                                .size(11.0)
                                .color(if is_custom { TPX_MINT } else { ui.visuals().text_color() }),
                        );
                        if ui
                            .add(
                                DragValue::new(&mut hold_ms)
                                    .range(16..=5000)
                                    .speed(5)
                                    .suffix("ms"),
                            )
                            .on_hover_text("Per-frame duration override in milliseconds")
                            .changed()
                        {
                            frame.duration_ms = Some(hold_ms);
                        }
                        if is_custom && ui.small_button("Auto").on_hover_text("Use global FPS").clicked() {
                            frame.duration_ms = None;
                        }
                    }

                    ui.separator();

                    // Onion Skinning Studio Controls
                    let onion_on = doc.animation.onion_skin;
                    let onion_btn = egui::Button::new(
                        RichText::new(if onion_on { "Onion ON" } else { "Onion Skin" })
                            .size(11.0)
                            .color(if onion_on {
                                Color32::from_rgb(12, 20, 16)
                            } else {
                                ui.visuals().text_color()
                            }),
                    )
                    .fill(if onion_on {
                        TPX_MINT
                    } else {
                        ui.visuals().widgets.inactive.bg_fill
                    });
                    if ui
                        .add(onion_btn)
                        .on_hover_text("Toggle Onion Skinning (Blue = previous frames, Coral = next frames)")
                        .clicked()
                    {
                        doc.animation.onion_skin = !doc.animation.onion_skin;
                        actions.push(TimelineAction::OnionChanged);
                    }

                    if doc.animation.onion_skin {
                        ui.label(RichText::new("Prev:").size(10.5).color(Color32::from_rgb(90, 180, 255)));
                        if ui
                            .add(DragValue::new(&mut doc.animation.onion_prev_count).range(0..=3))
                            .changed()
                        {
                            actions.push(TimelineAction::OnionChanged);
                        }
                        ui.label(RichText::new("Next:").size(10.5).color(Color32::from_rgb(255, 110, 130)));
                        if ui
                            .add(DragValue::new(&mut doc.animation.onion_next_count).range(0..=3))
                            .changed()
                        {
                            actions.push(TimelineAction::OnionChanged);
                        }
                        let mut op_pct = (doc.animation.onion_opacity * 100.0).round() as u32;
                        if ui
                            .add(DragValue::new(&mut op_pct).range(5..=65).suffix("%"))
                            .on_hover_text("Onion Skin Ghost Opacity")
                            .changed()
                        {
                            doc.animation.onion_opacity = op_pct as f32 / 100.0;
                            actions.push(TimelineAction::OnionChanged);
                        }
                        if ui
                            .checkbox(&mut doc.animation.onion_tint_colors, "Tint")
                            .on_hover_text("Cool Blue / Warm Coral tint vs natural frame colors")
                            .changed()
                        {
                            actions.push(TimelineAction::OnionChanged);
                        }
                        if ui
                            .checkbox(&mut doc.animation.onion_on_top, "On Top")
                            .on_hover_text("Draw onion ghosts on top of active frame (essential when using an opaque background!)")
                            .changed()
                        {
                            actions.push(TimelineAction::OnionChanged);
                        }
                        if ui
                            .checkbox(&mut doc.animation.onion_skip_bg, "Skip BG")
                            .on_hover_text("Automatically hide static background layers / Base Image from onion ghosts")
                            .changed()
                        {
                            actions.push(TimelineAction::OnionChanged);
                        }
                    }

                    ui.separator();

                    // Base Image controls (create new frames starting from a Base Image!)
                    let has_base = doc.animation.base_layers.is_some();
                    ui.menu_button(
                        RichText::new(if has_base { "Base [ON]" } else { "Base Image" })
                            .size(11.0)
                            .color(if has_base { TPX_EMERALD } else { ui.visuals().text_color() }),
                        |ui| {
                            if ui.button("Set Current Frame as Base Image").clicked() {
                                actions.push(TimelineAction::SetBaseFromFrame);
                                ui.close_menu();
                            }
                            if ui.button("Set Active Layer as Base Image").clicked() {
                                actions.push(TimelineAction::SetBaseFromLayer);
                                ui.close_menu();
                            }
                            ui.separator();
                            ui.checkbox(
                                &mut doc.animation.new_frame_uses_base,
                                "'+ Frame' starts from Base Image",
                            );
                            if has_base {
                                ui.separator();
                                if ui.button("Clear Base Image").clicked() {
                                    actions.push(TimelineAction::ClearBaseImage);
                                    ui.close_menu();
                                }
                            }
                        },
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("x").on_hover_text("Hide Animation Timeline (F11)").clicked() {
                            *open = false;
                        }
                        if ui
                            .small_button("PNG Seq")
                            .on_hover_text("Export every frame as numbered PNG files")
                            .clicked()
                        {
                            actions.push(TimelineAction::ExportPngSequence);
                        }
                        if ui
                            .small_button("Sprite Sheet")
                            .on_hover_text("Pack all frames into a Game Sprite Sheet PNG")
                            .clicked()
                        {
                            actions.push(TimelineAction::OpenSpriteSheetDialog);
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Export GIF")
                                        .size(11.0)
                                        .strong()
                                        .color(Color32::from_rgb(12, 20, 16)),
                                )
                                .fill(TPX_EMERALD),
                            )
                            .on_hover_text("Export full animation as Animated GIF")
                            .clicked()
                        {
                            actions.push(TimelineAction::ExportGif);
                        }
                    });
                });

                ui.add_space(4.0);

                // --- Row 2: Frame Operations Strip + Scrollable Filmstrip ---
                ui.horizontal(|ui| {
                    // Left compact vertical action column
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        let has_base = doc.animation.base_layers.is_some();
                        ui.horizontal(|ui| {
                            if has_base {
                                if ui
                                    .button(RichText::new("+ Base").size(11.0).strong().color(TPX_EMERALD))
                                    .on_hover_text("Add new frame starting from your Base Image + fresh Ink layer!")
                                    .clicked()
                                {
                                    actions.push(TimelineAction::AddFrameFromBase);
                                }
                                if ui
                                    .button(RichText::new("+ Blank").size(11.0))
                                    .on_hover_text("Add completely empty transparent frame")
                                    .clicked()
                                {
                                    actions.push(TimelineAction::AddEmptyTransparentFrame);
                                }
                            } else if ui
                                .button(RichText::new("+ Frame").size(11.0).strong().color(TPX_EMERALD))
                                .on_hover_text("Add a new animation frame (set a Base Image above to start frames from a scene!)")
                                .clicked()
                            {
                                actions.push(TimelineAction::AddBlankFrame);
                            }
                            if ui
                                .button(RichText::new("Dup").size(11.0))
                                .on_hover_text("Duplicate current frame (keeps all layers!)")
                                .clicked()
                            {
                                actions.push(TimelineAction::DuplicateFrame);
                            }
                        });
                        ui.horizontal(|ui| {
                            let cur = doc.animation.current_frame;
                            let len = doc.animation.frames.len();
                            if ui
                                .add_enabled(cur > 0, egui::Button::new(RichText::new("<-").size(11.0)))
                                .on_hover_text("Move frame left")
                                .clicked()
                            {
                                actions.push(TimelineAction::MoveFrame(cur, cur - 1));
                            }
                            if ui
                                .add_enabled(cur + 1 < len, egui::Button::new(RichText::new("->").size(11.0)))
                                .on_hover_text("Move frame right")
                                .clicked()
                            {
                                actions.push(TimelineAction::MoveFrame(cur, cur + 1));
                            }
                            if ui
                                .add_enabled(len > 1, egui::Button::new(RichText::new("Rev").size(11.0)))
                                .on_hover_text("Reverse all frames")
                                .clicked()
                            {
                                actions.push(TimelineAction::ReverseFrames);
                            }
                            if ui
                                .add_enabled(len > 1, egui::Button::new(RichText::new("Del").size(11.0)))
                                .on_hover_text("Delete current frame")
                                .clicked()
                            {
                                actions.push(TimelineAction::DeleteFrame(cur));
                            }
                        });
                        let total_secs: f64 = (0..doc.animation.frames.len())
                            .map(|i| doc.animation.frame_duration_secs(i))
                            .sum();
                        ui.label(
                            RichText::new(format!(
                                "F {}/{}  ({:.2}s)",
                                doc.animation.current_frame + 1,
                                doc.animation.frames.len(),
                                total_secs
                            ))
                            .size(10.5)
                            .weak(),
                        );
                    });

                    ui.separator();

                    // Horizontal Scrollable Filmstrip of Live Frame Thumbnails!
                    ScrollArea::horizontal()
                        .id_salt("anim_filmstrip_scroll")
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let cur = doc.animation.current_frame;
                                let len = doc.animation.frames.len();
                                let onion = doc.animation.onion_skin;
                                let prev_c = doc.animation.onion_prev_count;
                                let next_c = doc.animation.onion_next_count;

                                for idx in 0..len {
                                    let is_active = idx == cur;
                                    let is_onion_prev = onion && idx < cur && (cur - idx) <= prev_c;
                                    let is_onion_next = onion && idx > cur && (idx - cur) <= next_c;
                                    let dur_ms = (doc.animation.frame_duration_secs(idx) * 1000.0).round() as u32;
                                    let layer_cnt = doc.animation.frames[idx].layers.len();
                                    let tex = self.thumb_cache.get(&(doc.id, idx));

                                    draw_frame_card(
                                        ui,
                                        idx,
                                        is_active,
                                        is_onion_prev,
                                        is_onion_next,
                                        dur_ms,
                                        layer_cnt,
                                        tex,
                                        dark_mode,
                                        len,
                                        &mut actions,
                                    );
                                }

                                // Quick "+" Ghost Card at end of filmstrip
                                let (plus_rect, plus_resp) =
                                    ui.allocate_exact_size(vec2(56.0, 74.0), Sense::click());
                                let hov = plus_resp.hovered();
                                let fill = if hov {
                                    Color32::from_rgba_unmultiplied(30, 238, 118, 35)
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 8)
                                };
                                ui.painter().rect(
                                    plus_rect,
                                    CornerRadius::same(6),
                                    fill,
                                    Stroke::new(
                                        1.2,
                                        if hov { TPX_EMERALD } else { Color32::from_rgb(72, 82, 94) },
                                    ),
                                    StrokeKind::Middle,
                                );
                                ui.painter().text(
                                    plus_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "+",
                                    egui::FontId::proportional(24.0),
                                    if hov { TPX_EMERALD } else { Color32::from_gray(165) },
                                );
                                if plus_resp
                                    .on_hover_text("Add New Blank Frame")
                                    .clicked()
                                {
                                    actions.push(TimelineAction::AddBlankFrame);
                                }
                            });
                        });
                });
            });

        actions
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_frame_card(
    ui: &mut Ui,
    idx: usize,
    is_active: bool,
    is_onion_prev: bool,
    is_onion_next: bool,
    dur_ms: u32,
    layer_cnt: usize,
    tex: Option<&TextureHandle>,
    dark_mode: bool,
    total_frames: usize,
    actions: &mut Vec<TimelineAction>,
) {
    let card_size = vec2(78.0, 74.0);
    let (rect, resp) = ui.allocate_exact_size(card_size, Sense::click());
    let hovered = resp.hovered();

    let border_col = if is_active {
        TPX_EMERALD
    } else if is_onion_prev {
        Color32::from_rgb(75, 175, 255)
    } else if is_onion_next {
        Color32::from_rgb(255, 100, 120)
    } else if hovered {
        TPX_MINT
    } else if dark_mode {
        Color32::from_rgb(60, 68, 78)
    } else {
        Color32::from_rgb(175, 182, 192)
    };

    let bg = if is_active {
        if dark_mode {
            Color32::from_rgb(28, 56, 44)
        } else {
            Color32::from_rgb(205, 240, 220)
        }
    } else if dark_mode {
        Color32::from_rgb(32, 37, 44)
    } else {
        Color32::from_rgb(245, 247, 250)
    };

    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(6),
        bg,
        Stroke::new(if is_active { 2.0 } else { 1.1 }, border_col),
        StrokeKind::Middle,
    );

    // Top playhead notch on active frame
    if is_active {
        p.rect_filled(
            egui::Rect::from_min_size(pos2(rect.min.x + 12.0, rect.min.y), vec2(rect.width() - 24.0, 3.0)),
            CornerRadius::same(1),
            TPX_EMERALD,
        );
    }

    // Thumbnail area
    let thumb_rect = egui::Rect::from_min_size(pos2(rect.min.x + 5.0, rect.min.y + 6.0), vec2(68.0, 48.0));
    draw_checkerboard(p, thumb_rect, 6.0);
    if let Some(t) = tex {
        let sz = t.size_vec2();
        let scale = (thumb_rect.width() / sz.x.max(1.0)).min(thumb_rect.height() / sz.y.max(1.0));
        let draw_sz = sz * scale;
        let img_rect = egui::Rect::from_center_size(thumb_rect.center(), draw_sz);
        p.image(
            t.id(),
            img_rect,
            egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    p.rect_stroke(thumb_rect, 2.0, Stroke::new(0.8, Color32::from_black_alpha(110)), StrokeKind::Middle);

    // Bottom info bar: Frame # + duration ms
    let label_y = rect.max.y - 11.0;
    p.text(
        pos2(rect.min.x + 6.0, label_y),
        egui::Align2::LEFT_CENTER,
        format!("#{}", idx + 1),
        egui::FontId::proportional(10.5),
        if is_active { TPX_EMERALD } else { ui.visuals().text_color() },
    );
    p.text(
        pos2(rect.max.x - 5.0, label_y),
        egui::Align2::RIGHT_CENTER,
        format!("{dur_ms}ms"),
        egui::FontId::proportional(9.5),
        Color32::from_gray(155),
    );

    if resp.clicked() {
        actions.push(TimelineAction::SwitchFrame(idx));
    }
    resp.context_menu(|ui| {
        ui.label(RichText::new(format!("Frame #{} ({layer_cnt} layers)", idx + 1)).strong());
        ui.separator();
        if ui.button("Duplicate Frame").clicked() {
            actions.push(TimelineAction::SwitchFrame(idx));
            actions.push(TimelineAction::DuplicateFrame);
            ui.close_menu();
        }
        if idx > 0 && ui.button("Move Left").clicked() {
            actions.push(TimelineAction::MoveFrame(idx, idx - 1));
            ui.close_menu();
        }
        if idx + 1 < total_frames && ui.button("Move Right").clicked() {
            actions.push(TimelineAction::MoveFrame(idx, idx + 1));
            ui.close_menu();
        }
        if total_frames > 1 && ui.button("Delete Frame").clicked() {
            actions.push(TimelineAction::DeleteFrame(idx));
            ui.close_menu();
        }
    });
}
