use std::f32::consts::PI;

use egui::{
    pos2, vec2, Color32, ColorImage, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    TextureOptions, Ui,
};

use crate::app::{AppAction, PaintItApp};
use crate::effects::{CurveChannel, EffectConfig};
use crate::engine::{BlendMode, ColorRgba, LayerKind};
use crate::tools::{BrushCategory, BrushPreset, ColorHarmony, ToolId};

use super::{draw_checkerboard, icons::paint_tool_icon, TPX_EMERALD, TPX_MINT};

pub fn render_side_panels(ctx: &egui::Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    if app.show_2d_workspace && (app.show_tools_panel || app.show_colors_panel || app.show_brushes_panel) {
        let left_width = if app.colors_expanded { 268.0 } else { 242.0 };
        egui::SidePanel::left("paintit_left_dock")
            .resizable(true)
            .default_width(left_width)
            .min_width(170.0)
            .max_width(360.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("left_dock_scroll")
                    .show(ui, |ui| {
                        if app.show_tools_panel {
                            render_tools_panel(ui, ctx, app, actions);
                            if app.show_brushes_panel || app.show_colors_panel {
                                ui.add_space(5.0);
                                ui.separator();
                                ui.add_space(4.0);
                            }
                        }
                        if app.show_brushes_panel {
                            render_brushes_panel(ui, ctx, app, actions);
                            if app.show_colors_panel {
                                ui.add_space(5.0);
                                ui.separator();
                                ui.add_space(4.0);
                            }
                        }
                        if app.show_colors_panel {
                            render_colors_panel(ui, ctx, app, actions);
                        }
                    });
            });
    }

    if app.show_layers_panel || app.show_history_panel {
        egui::SidePanel::right("paintit_right_dock")
            .resizable(true)
            .default_width(256.0)
            .min_width(205.0)
            .max_width(390.0)
            .show(ctx, |ui| {
                if app.show_history_panel && app.show_layers_panel {
                    let avail_h = ui.available_height();
                    ui.allocate_ui(vec2(ui.available_width(), (avail_h * 0.30).clamp(115.0, 240.0)), |ui| {
                        render_history_panel(ui, app, actions);
                    });
                    ui.separator();
                    render_layers_panel(ui, ctx, app, actions);
                } else if app.show_history_panel {
                    render_history_panel(ui, app, actions);
                } else if app.show_layers_panel {
                    render_layers_panel(ui, ctx, app, actions);
                }
            });
    }
    if app.show_navigator_panel {
        render_navigator_reference_window(ctx, app, actions);
    }
}

fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0)).round() as u8
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        lerp_u8(a.r(), b.r(), t),
        lerp_u8(a.g(), b.g(), t),
        lerp_u8(a.b(), b.b(), t),
        lerp_u8(a.a(), b.a(), t),
    )
}

fn render_tools_panel(
    ui: &mut Ui,
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Tools").strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("F5").weak().size(10.0));
        });
    });
    ui.add_space(3.0);

    let cols = if ui.available_width() >= 210.0 { 5 } else { 4 };
    let btn_size = vec2(34.0, 29.0);

    egui::Grid::new("tools_grid")
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            for (idx, &tool) in ToolId::ALL.iter().enumerate() {
                let active = app.active_tool == tool;
                let (rect, resp) = ui.allocate_exact_size(btn_size, Sense::click());

                // Smooth exponential micro-animation on hover & selection (sleeps at 0% CPU when settled!)
                let anim_active = ctx.animate_bool_with_time(
                    ui.make_persistent_id(("tool_act", tool)),
                    active,
                    0.13,
                );
                let anim_hover = ctx.animate_bool_with_time(
                    ui.make_persistent_id(("tool_hov", tool)),
                    resp.hovered(),
                    0.10,
                );

                let base_bg = if app.config.dark_mode {
                    Color32::from_rgb(35, 39, 46)
                } else {
                    Color32::from_rgb(232, 235, 240)
                };
                let hover_bg = if app.config.dark_mode {
                    Color32::from_rgb(50, 57, 68)
                } else {
                    Color32::from_rgb(218, 226, 236)
                };
                let act_bg = if app.config.dark_mode {
                    Color32::from_rgb(24, 74, 48)
                } else {
                    Color32::from_rgb(198, 238, 214)
                };
                let bg = lerp_color(lerp_color(base_bg, hover_bg, anim_hover), act_bg, anim_active);
                let border_col = lerp_color(
                    lerp_color(Color32::from_rgb(58, 64, 74), TPX_MINT, anim_hover * 0.65),
                    TPX_EMERALD,
                    anim_active,
                );
                let draw_rect = rect.expand(anim_hover * 0.8);

                ui.painter().rect_filled(draw_rect, 4.5, bg);
                ui.painter().rect_stroke(
                    draw_rect,
                    4.5,
                    Stroke::new(1.0 + anim_active * 0.7, border_col),
                    egui::StrokeKind::Inside,
                );
                paint_tool_icon(ui.painter(), draw_rect, tool, active, app.config.dark_mode);

                if resp
                    .on_hover_text(format!("{} ({})", tool.name(), tool.shortcut()))
                    .clicked()
                {
                    actions.push(AppAction::SelectTool(tool));
                }

                if (idx + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });
}

/// Dedicated 26+ Brush, Pen, Pencil & Eraser Library with live stroke preview thumbnails!
fn render_brushes_panel(
    ui: &mut Ui,
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Brush & Pen Library").strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("+PNG").on_hover_text("Load Custom PNG Brush Tip").clicked() {
                actions.push(AppAction::LoadCustomBrushTip);
            }
            ui.label(RichText::new("F9").weak().size(10.0));
        });
    });
    ui.add_space(3.0);

    // Category pill tabs
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for cat in BrushCategory::ALL {
            let sel = app.brush_category_filter == cat;
            if ui
                .selectable_label(sel, RichText::new(cat.name()).size(11.0))
                .clicked()
            {
                app.brush_category_filter = cat;
            }
        }
    });
    ui.add_space(3.0);

    // Scrollable list of presets in the selected category with live rendered stroke previews
    let cat = app.brush_category_filter;
    let mut presets: Vec<BrushPreset> = BrushPreset::ALL
        .iter()
        .copied()
        .filter(|p| p.category() == cat)
        .collect();
    if cat == BrushCategory::Special && app.custom_brush_tip.is_some() {
        presets.push(BrushPreset::CustomTip);
    }

    let current_active = if app.active_tool == ToolId::Eraser {
        app.tool_settings.eraser_preset
    } else {
        app.tool_settings.brush_preset
    };

    egui::ScrollArea::vertical()
        .id_salt("brush_presets_scroll")
        .max_height(190.0)
        .show(ui, |ui| {
            for preset in presets {
                let is_sel = preset == current_active
                    && matches!(app.active_tool, ToolId::Paintbrush | ToolId::Eraser);
                let card_w = (ui.available_width() - 6.0).max(120.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(card_w, 34.0), Sense::click());

                let anim_sel = ctx.animate_bool_with_time(
                    ui.make_persistent_id(("br_sel", preset)),
                    is_sel,
                    0.14,
                );
                let anim_hov = ctx.animate_bool_with_time(
                    ui.make_persistent_id(("br_hov", preset)),
                    resp.hovered(),
                    0.10,
                );

                let base = if app.config.dark_mode {
                    Color32::from_rgb(33, 37, 44)
                } else {
                    Color32::from_rgb(234, 237, 242)
                };
                let hov = if app.config.dark_mode {
                    Color32::from_rgb(45, 52, 62)
                } else {
                    Color32::from_rgb(220, 228, 236)
                };
                let sel_c = if app.config.dark_mode {
                    Color32::from_rgb(22, 72, 46)
                } else {
                    Color32::from_rgb(200, 238, 214)
                };
                let fill = lerp_color(lerp_color(base, hov, anim_hov), sel_c, anim_sel);
                let border = lerp_color(
                    lerp_color(Color32::from_rgb(54, 60, 70), TPX_MINT, anim_hov * 0.5),
                    TPX_EMERALD,
                    anim_sel,
                );

                ui.painter().rect_filled(rect, 4.0, fill);
                ui.painter().rect_stroke(
                    rect,
                    4.0,
                    Stroke::new(0.9 + anim_sel * 0.8, border),
                    egui::StrokeKind::Inside,
                );

                // Preset Name (top-left) + live stroke preview (right side)
                let preview_w = 88.0;
                let preview_rect = Rect::from_min_max(
                    pos2(rect.max.x - preview_w - 4.0, rect.min.y + 5.0),
                    pos2(rect.max.x - 4.0, rect.max.y - 5.0),
                );
                if let Some(tex) = app.brush_previews.get(&preset) {
                    ui.painter().image(
                        tex.id(),
                        preview_rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }

                let text_col = if is_sel {
                    if app.config.dark_mode { Color32::WHITE } else { Color32::from_rgb(10, 80, 42) }
                } else if app.config.dark_mode {
                    Color32::from_rgb(220, 226, 234)
                } else {
                    Color32::from_rgb(32, 38, 46)
                };
                let label = if preset == BrushPreset::CustomTip {
                    app.custom_brush_tip
                        .as_ref()
                        .map(|t| t.name.as_str())
                        .unwrap_or("Custom PNG Tip")
                } else {
                    preset.name()
                };
                ui.painter().text(
                    pos2(rect.min.x + 7.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::proportional(11.0),
                    text_col,
                );

                if resp.clicked() {
                    actions.push(AppAction::SelectBrushPreset(preset));
                }
                ui.add_space(2.0);
            }
        });

    // Quick Nib Angle slider when Calligraphy/Marker/Fountain is active
    if matches!(
        app.tool_settings.brush_preset,
        BrushPreset::CalligraphyNib | BrushPreset::FeltMarker | BrushPreset::Highlighter | BrushPreset::FountainPen
    ) {
        ui.add(
            egui::Slider::new(&mut app.tool_settings.brush_angle_deg, 0.0..=180.0)
                .suffix("°")
                .text("Nib Angle"),
        );
    }
}

fn ensure_color_wheel_texture(ctx: &egui::Context, cache: &mut Option<TextureHandle>, value: f32) -> TextureHandle {
    let size = 160usize;
    let mut pixels = vec![0u8; size * size * 4];
    let center = size as f32 * 0.5;
    let radius = center - 2.0;

    for y in 0..size {
        let dy = y as f32 + 0.5 - center;
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dist = dx.hypot(dy);
            let i = (y * size + x) * 4;
            if dist <= radius + 1.0 {
                let sat = (dist / radius).clamp(0.0, 1.0);
                let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
                let cov = (radius + 0.5 - dist).clamp(0.0, 1.0);
                let col = ColorRgba::from_hsv(hue, sat, value, (cov * 255.0) as u8);
                pixels[i..i + 4].copy_from_slice(&col.to_array());
            }
        }
    }
    let ci = ColorImage::from_rgba_unmultiplied([size, size], &pixels);
    let tex = ctx.load_texture("paintit_hsv_wheel", ci, TextureOptions::LINEAR);
    *cache = Some(tex.clone());
    tex
}

fn render_colors_panel(ui: &mut Ui, ctx: &egui::Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    let prev_pri = app.primary_color;
    let prev_sec = app.secondary_color;

    ui.horizontal(|ui| {
        ui.label(RichText::new("Colors").strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let toggle_txt = if app.colors_expanded { "Less <<" } else { "More >>" };
            if ui.small_button(toggle_txt).clicked() {
                app.colors_expanded = !app.colors_expanded;
            }
        });
    });
    ui.add_space(4.0);

    ui.horizontal(|ui| {
        let (swatch_area, resp) = ui.allocate_exact_size(vec2(54.0, 44.0), Sense::click());
        let sec_rect = Rect::from_min_size(swatch_area.min + vec2(20.0, 14.0), vec2(30.0, 28.0));
        let pri_rect = Rect::from_min_size(swatch_area.min + vec2(2.0, 2.0), vec2(30.0, 28.0));

        draw_checkerboard(ui.painter(), sec_rect, 5.0);
        ui.painter().rect_filled(sec_rect, 3.0, app.secondary_color.to_egui());
        ui.painter().rect_stroke(
            sec_rect,
            3.0,
            Stroke::new(
                if !app.editing_primary { 2.0 } else { 1.0 },
                if !app.editing_primary { TPX_EMERALD } else { Color32::GRAY },
            ),
            egui::StrokeKind::Outside,
        );

        draw_checkerboard(ui.painter(), pri_rect, 5.0);
        ui.painter().rect_filled(pri_rect, 3.0, app.primary_color.to_egui());
        ui.painter().rect_stroke(
            pri_rect,
            3.0,
            Stroke::new(
                if app.editing_primary { 2.0 } else { 1.0 },
                if app.editing_primary { TPX_EMERALD } else { Color32::GRAY },
            ),
            egui::StrokeKind::Outside,
        );

        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if pri_rect.contains(p) {
                    app.editing_primary = true;
                } else if sec_rect.contains(p) {
                    app.editing_primary = false;
                }
            }
        }

        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.editing_primary, true, "Primary");
                ui.selectable_value(&mut app.editing_primary, false, "Secondary");
            });
            ui.horizontal(|ui| {
                if ui.small_button("Swap (X)").clicked() {
                    std::mem::swap(&mut app.primary_color, &mut app.secondary_color);
                }
                if ui.small_button("B&W (D)").clicked() {
                    app.primary_color = ColorRgba::BLACK;
                    app.secondary_color = ColorRgba::WHITE;
                }
            });
        });
    });

    ui.add_space(4.0);

    let active_color = if app.editing_primary {
        app.primary_color
    } else {
        app.secondary_color
    };
    let (mut h, mut s, mut v) = active_color.to_hsv();
    let mut a = active_color.a;

    let wheel_tex = if let Some(tex) = &app.color_wheel_tex {
        tex.clone()
    } else {
        app.color_wheel_v_key = 100;
        ensure_color_wheel_texture(ctx, &mut app.color_wheel_tex, 1.0)
    };

    let wheel_dim = (ui.available_width() - 28.0).clamp(112.0, 148.0);
    let (wheel_rect, wheel_resp) = ui.allocate_exact_size(vec2(wheel_dim, wheel_dim), Sense::click_and_drag());
    ui.painter().image(
        wheel_tex.id(),
        wheel_rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );

    let center = wheel_rect.center();
    let radius = wheel_dim * 0.5 - 2.0;

    let mut color_changed = false;
    if wheel_resp.clicked() || wheel_resp.dragged() {
        if let Some(p) = wheel_resp.interact_pointer_pos() {
            let dx = p.x - center.x;
            let dy = p.y - center.y;
            let dist = dx.hypot(dy);
            h = dy.atan2(dx).to_degrees().rem_euclid(360.0);
            s = (dist / radius).clamp(0.0, 1.0);
            if v < 0.05 {
                v = 1.0;
            }
            color_changed = true;
        }
    }

    let rad = h * PI / 180.0;
    let marker = Pos2::new(center.x + rad.cos() * s * radius, center.y + rad.sin() * s * radius);

    // Feature #5: Color Harmony markers & connecting lines right on the HSV Wheel!
    let harmony = app.tool_settings.color_harmony;
    let harm_offsets = harmony.hue_offsets_deg();
    let mut harm_colors: Vec<ColorRgba> = Vec::with_capacity(harm_offsets.len());
    if !harm_offsets.is_empty() {
        let mut h_pts = Vec::with_capacity(harm_offsets.len() + 1);
        h_pts.push(marker);
        for &off in harm_offsets {
            let hh = (h + off).rem_euclid(360.0);
            let hrad = hh * PI / 180.0;
            let hp = Pos2::new(center.x + hrad.cos() * s * radius, center.y + hrad.sin() * s * radius);
            h_pts.push(hp);
            harm_colors.push(ColorRgba::from_hsv(hh, s, v, a));
            ui.painter().line_segment(
                [center, hp],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 110)),
            );
            ui.painter().circle_filled(hp, 4.0, ColorRgba::from_hsv(hh, s, v, 255).to_egui());
            ui.painter().circle_stroke(hp, 4.5, Stroke::new(1.3, Color32::WHITE));
        }
        if h_pts.len() >= 3 {
            ui.painter().add(egui::Shape::closed_line(
                h_pts,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
            ));
        }
    }

    ui.painter().circle_stroke(marker, 5.5, Stroke::new(2.0, Color32::BLACK));
    ui.painter().circle_stroke(marker, 4.0, Stroke::new(1.5, Color32::WHITE));

    // Harmony rule selector + clickable harmony swatches
    ui.horizontal(|ui| {
        ui.label(RichText::new("Harmony:").size(10.5));
        egui::ComboBox::from_id_salt("color_harmony_combo")
            .width(105.0)
            .selected_text(app.tool_settings.color_harmony.name())
            .show_ui(ui, |ui| {
                for m in ColorHarmony::ALL {
                    ui.selectable_value(&mut app.tool_settings.color_harmony, m, m.name());
                }
            });
    });
    if !harm_colors.is_empty() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.label(RichText::new("Harmonics:").weak().size(10.0));
            for hc in harm_colors {
                let (hr, hresp) = ui.allocate_exact_size(vec2(18.0, 14.0), Sense::click());
                ui.painter().rect_filled(hr, 2.5, hc.to_egui_opaque());
                ui.painter().rect_stroke(hr, 2.5, Stroke::new(1.0, Color32::from_gray(90)), egui::StrokeKind::Inside);
                let hresp = hresp.on_hover_text(format!("#{} (LMB=Pri, RMB=Sec)", hc.to_hex()));
                if hresp.clicked() {
                    app.primary_color = ColorRgba::new(hc.r, hc.g, hc.b, app.primary_color.a);
                }
                if hresp.secondary_clicked() {
                    app.secondary_color = ColorRgba::new(hc.r, hc.g, hc.b, app.secondary_color.a);
                }
            }
        });
    }

    ui.add_space(3.0);
    let mut v_pct = (v * 100.0).round() as u32;
    if ui.add(egui::Slider::new(&mut v_pct, 0..=100).text("V")).changed() {
        v = v_pct as f32 / 100.0;
        color_changed = true;
    }
    if ui.add(egui::Slider::new(&mut a, 0..=255).text("Alpha")).changed() {
        color_changed = true;
    }

    if color_changed {
        let updated = ColorRgba::from_hsv(h, s, v, a);
        if app.editing_primary {
            app.primary_color = updated;
        } else {
            app.secondary_color = updated;
        }
    }

    if app.colors_expanded {
        ui.separator();
        let target = if app.editing_primary {
            &mut app.primary_color
        } else {
            &mut app.secondary_color
        };
        ui.add(egui::Slider::new(&mut target.r, 0..=255).text("R"));
        ui.add(egui::Slider::new(&mut target.g, 0..=255).text("G"));
        ui.add(egui::Slider::new(&mut target.b, 0..=255).text("B"));

        ui.horizontal(|ui| {
            ui.label("Hex #");
            let current_hex = target.to_hex();
            if app.hex_input_synced != current_hex {
                app.hex_input = current_hex.clone();
                app.hex_input_synced = current_hex;
            }
            let r = ui.add(egui::TextEdit::singleline(&mut app.hex_input).desired_width(82.0));
            if r.changed() {
                if let Some(parsed) = ColorRgba::from_hex(&app.hex_input) {
                    *target = parsed;
                    app.hex_input_synced = parsed.to_hex();
                }
            }
        });
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("Palette (LMB=Pri, RMB=Sec)").weak().size(10.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("Extract")
                .on_hover_text("Extract 12 dominant colors from the active image into your palette!")
                .clicked()
            {
                actions.push(AppAction::ExtractImagePalette);
            }
        });
    });
    let cols = 8;
    let sw = ((ui.available_width() - 28.0) / cols as f32).clamp(14.0, 22.0);
    egui::Grid::new("palette_grid")
        .spacing(vec2(2.0, 2.0))
        .show(ui, |ui| {
            for (i, &col) in app.config.palette.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(sw, sw * 0.85), Sense::click());
                ui.painter().rect_filled(r, 2.0, col.to_egui());
                ui.painter().rect_stroke(
                    r,
                    2.0,
                    Stroke::new(
                        if resp.hovered() { 1.5 } else { 0.8 },
                        if resp.hovered() { TPX_MINT } else { Color32::from_gray(75) },
                    ),
                    egui::StrokeKind::Inside,
                );
                if resp.clicked() {
                    app.primary_color = ColorRgba::new(col.r, col.g, col.b, app.primary_color.a);
                }
                if resp.secondary_clicked() {
                    app.secondary_color = ColorRgba::new(col.r, col.g, col.b, app.secondary_color.a);
                }
                if (i + 1) % cols == 0 {
                    ui.end_row();
                }
            }
        });

    // Live-refresh active Gradient, Shape, Line/Curve, or Text preview whenever Primary/Secondary changes!
    if (app.primary_color != prev_pri || app.secondary_color != prev_sec) && app.has_active_interactive() {
        app.refresh_interactive_overlay();
    }
}

fn render_history_panel(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("History").strong().size(13.0));
        if let Some(doc) = app.active_doc() {
            let bcount = doc.history.branches.len();
            if let Some(br) = doc.history.branch_by_id(doc.history.current_branch_id()) {
                let bcol = Color32::from_rgb(br.color_rgb[0], br.color_rgb[1], br.color_rgb[2]);
                ui.label(
                    RichText::new(format!("[{}{}]", br.name, if bcount > 1 { format!(" /{bcount}") } else { String::new() }))
                        .size(10.0)
                        .color(bcol),
                );
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button(RichText::new("Timelines...").color(TPX_EMERALD))
                .on_hover_text("Open Alternate History Version-Control Tree & Settings")
                .clicked()
            {
                actions.push(AppAction::OpenHistoryGraph);
            }
        });
    });

    let Some(doc) = app.active_doc() else {
        ui.label(RichText::new("No document").weak());
        return;
    };

    let can_undo = doc.history.can_undo();
    let can_redo = doc.history.can_redo();
    let current = doc.history.active_line_cursor;
    let undo_streak = doc.history.undo_streak;
    let fork_thresh = doc.history_settings.min_undo_for_branch;
    let items: Vec<(String, bool)> = doc
        .history
        .active_line
        .iter()
        .map(|nid| {
            if let Some(n) = doc.history.nodes.get(nid) {
                (n.action_name.clone(), n.children.len() > 1)
            } else {
                ("Snapshot".to_string(), false)
            }
        })
        .collect();

    let list_h = (ui.available_height() - 32.0).max(52.0);
    egui::ScrollArea::vertical()
        .id_salt("history_list_scroll")
        .max_height(list_h)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for (idx, (name, has_fork)) in items.iter().enumerate() {
                let is_cur = idx == current;
                let is_future = idx > current;
                let fork_mark = if *has_fork { " [Y]" } else { "" };
                let text = if is_cur {
                    RichText::new(format!("> {name}{fork_mark}")).strong().color(Color32::WHITE)
                } else if is_future {
                    RichText::new(format!("  {name}{fork_mark}")).weak()
                } else {
                    RichText::new(format!("  {name}{fork_mark}"))
                };
                if ui.selectable_label(is_cur, text).clicked() {
                    actions.push(AppAction::JumpHistory(idx));
                }
            }
        });

    ui.horizontal(|ui| {
        if ui.add_enabled(can_undo, egui::Button::new("Undo")).clicked() {
            actions.push(AppAction::Undo);
        }
        if ui.add_enabled(can_redo, egui::Button::new("Redo")).clicked() {
            actions.push(AppAction::Redo);
        }
        if ui
            .small_button("+Fork")
            .on_hover_text("Fork a new Alternate Timeline from this state right now")
            .clicked()
        {
            actions.push(AppAction::ForkHistoryBranch(None));
        }
        if undo_streak > 0 {
            let ready = undo_streak >= fork_thresh;
            ui.label(
                RichText::new(if ready {
                    format!("Fork ready ({undo_streak})")
                } else {
                    format!("{undo_streak}/{fork_thresh}")
                })
                .size(10.0)
                .color(if ready { TPX_EMERALD } else { Color32::from_gray(155) }),
            );
        }
    });
}

fn render_layers_panel(
    ui: &mut Ui,
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Layers").strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("F7").weak().size(10.0));
        });
    });

    if app.active_doc().is_none() {
        ui.label(RichText::new("No document").weak());
        return;
    }

    // Prominent Blend Mode + Smooth Layer Opacity Slider + 35% Trace Reference Dim button!
    let (active_blend, active_opacity, active_has_mask, active_clipped) = {
        let doc = app.active_doc().unwrap();
        let l = doc.active_layer_ref();
        (l.blend_mode, l.opacity, l.mask.is_some(), l.clipped)
    };
    let mut new_blend = active_blend;
    let mut opacity_pct = (active_opacity as f32 / 255.0 * 100.0).round() as u8;

    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("layer_quick_blend")
            .width(108.0)
            .selected_text(new_blend.name())
            .show_ui(ui, |ui| {
                for bm in BlendMode::ALL {
                    ui.selectable_value(&mut new_blend, bm, bm.name());
                }
            });
        // Quick 35% Onion-Skin / Trace toggle (lets you dim a reference layer in 1 click to sketch over it!)
        let is_dimmed = active_opacity <= 100 && active_opacity > 0;
        if ui
            .selectable_label(is_dimmed, RichText::new("35% Trace").size(10.5))
            .on_hover_text("Toggle active layer between 35% (for tracing/sketching) and 100% opacity")
            .clicked()
        {
            opacity_pct = if is_dimmed { 100 } else { 35 };
        }
    });

    // Smooth interactive Layer Opacity Slider (0% - 100%) right in the Layers panel!
    let opacity_resp = ui.add(
        egui::Slider::new(&mut opacity_pct, 0..=100)
            .suffix("%")
            .text("Opacity"),
    );
    let new_opacity = ((opacity_pct as f32 / 100.0) * 255.0).round().clamp(0.0, 255.0) as u8;

    if new_blend != active_blend || new_opacity != active_opacity {
        if let Some(doc) = app.active_doc_mut() {
            let l = doc.active_layer_mut();
            l.blend_mode = new_blend;
            l.opacity = new_opacity;
            doc.mark_dirty_all();
        }
    }
    if opacity_resp.drag_stopped() {
        if let Some(doc) = app.active_doc_mut() {
            doc.push_history("Layer Opacity");
        }
    }

    ui.add_space(3.0);

    // Top-to-bottom Layer Stack with Groups, Masks, Clipping, fx Badges, Smart Edit & Drag-and-Drop Reorder!
    let list_h = (ui.available_height() - 62.0).max(80.0);
    let mut select_layer = None;
    let mut toggle_vis = None;
    let mut toggle_group_collapse = None;
    let mut open_props = false;
    let mut edit_smart = None;
    let mut toggle_mask_edit = None;
    let mut reorder_req = None;
    let mut started_drag = None;

    // Build collapsed group set so children of collapsed groups hide cleanly
    let collapsed_groups: std::collections::HashSet<u64> = app
        .active_doc()
        .unwrap()
        .layers
        .iter()
        .filter_map(|l| match l.kind {
            LayerKind::Group { collapsed: true } => Some(l.id),
            _ => None,
        })
        .collect();

    let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
    let pointer_released = ctx.input(|i| i.pointer.primary_released());

    egui::ScrollArea::vertical()
        .id_salt("layers_list_scroll")
        .max_height(list_h)
        .show(ui, |ui| {
            let doc = app.active_doc().unwrap();
            let active_idx = doc.active_layer;

            for idx in (0..doc.layers.len()).rev() {
                let layer = &doc.layers[idx];
                if let Some(gid) = layer.group_id {
                    if collapsed_groups.contains(&gid) {
                        continue;
                    }
                }
                let is_active = idx == active_idx;
                let anim_act = ctx.animate_bool_with_time(
                    ui.make_persistent_id(("lyr_act", layer.id)),
                    is_active,
                    0.12,
                );
                let base_bg = if app.config.dark_mode {
                    Color32::from_rgb(33, 37, 44)
                } else {
                    Color32::from_rgb(232, 235, 240)
                };
                let act_bg = if app.config.dark_mode {
                    Color32::from_rgb(24, 68, 46)
                } else {
                    Color32::from_rgb(206, 238, 218)
                };
                let bg = lerp_color(base_bg, act_bg, anim_act);
                let stroke = Stroke::new(
                    0.9 + anim_act * 0.6,
                    lerp_color(Color32::from_rgb(56, 62, 72), TPX_EMERALD, anim_act),
                );

                let indent = if layer.group_id.is_some() { 14.0 } else { 0.0 };
                let row_resp = ui.horizontal(|ui| {
                    if indent > 0.0 {
                        ui.add_space(indent);
                    }
                    egui::Frame::NONE
                        .fill(bg)
                        .stroke(stroke)
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(5, 3))
                        .show(ui, |ui| {
                            ui.set_min_width((ui.available_width() - 4.0).max(120.0));
                            ui.horizontal(|ui| {
                                // Clipping mask arrow indicator
                                if layer.clipped {
                                    ui.label(RichText::new("->").strong().size(10.0).color(TPX_MINT))
                                        .on_hover_text("Clipped to layer below");
                                }

                                // Group collapse button OR live layer thumbnail
                                if let LayerKind::Group { collapsed } = layer.kind {
                                    let sym = if collapsed { "[+]" } else { "[-]" };
                                    if ui.small_button(sym).clicked() {
                                        toggle_group_collapse = Some(idx);
                                    }
                                } else {
                                    let thumb_sz = vec2(28.0, 23.0);
                                    let (r, resp) = ui.allocate_exact_size(thumb_sz, Sense::click_and_drag());
                                    draw_checkerboard(ui.painter(), r, 4.0);
                                    if let Some((_, tex)) = app.layer_thumbnails.get(&layer.id) {
                                        ui.painter().image(
                                            tex.id(),
                                            r,
                                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    }
                                    ui.painter().rect_stroke(
                                        r,
                                        1.0,
                                        Stroke::new(
                                            if is_active && !layer.editing_mask { 1.4 } else { 0.8 },
                                            if is_active && !layer.editing_mask { TPX_EMERALD } else { Color32::from_gray(90) },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    if resp.clicked() {
                                        select_layer = Some(idx);
                                    }
                                    if resp.double_clicked() {
                                        select_layer = Some(idx);
                                        if layer.is_adjustment() {
                                            actions.push(AppAction::EditAdjustmentLayer(idx));
                                        } else if layer.is_vector() {
                                            actions.push(AppAction::SelectTool(ToolId::VectorLogo));
                                        } else if layer.is_smart() {
                                            edit_smart = Some(idx);
                                        } else {
                                            open_props = true;
                                        }
                                    }
                                    if resp.drag_started() {
                                        started_drag = Some(idx);
                                    }
                                }

                                // Optional Layer Mask thumbnail (click to toggle mask-painting mode!)
                                if layer.mask.is_some() {
                                    let (mr, mresp) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::click());
                                    if let Some((_, mtex)) = app.mask_thumbnails.get(&layer.id) {
                                        ui.painter().image(
                                            mtex.id(),
                                            mr,
                                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    } else {
                                        ui.painter().rect_filled(mr, 1.0, Color32::WHITE);
                                    }
                                    ui.painter().rect_stroke(
                                        mr,
                                        1.0,
                                        Stroke::new(
                                            if layer.editing_mask { 1.8 } else { 1.0 },
                                            if layer.editing_mask {
                                                Color32::from_rgb(255, 200, 75)
                                            } else {
                                                Color32::from_gray(120)
                                            },
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                    if mresp
                                        .on_hover_text("Click to toggle painting on Layer Mask (Black=Hide, White=Reveal)")
                                        .clicked()
                                    {
                                        toggle_mask_edit = Some(idx);
                                    }
                                }

                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        let badge = layer.kind_badge();
                                        if !badge.is_empty() {
                                            ui.label(
                                                RichText::new(format!("[{badge}]"))
                                                    .strong()
                                                    .size(9.5)
                                                    .color(TPX_MINT),
                                            );
                                        }
                                        let name_resp = ui.selectable_label(
                                            is_active,
                                            RichText::new(&layer.name).size(11.5),
                                        );
                                        if name_resp.clicked() {
                                            select_layer = Some(idx);
                                        }
                                        if name_resp.double_clicked() {
                                            select_layer = Some(idx);
                                            if layer.is_adjustment() {
                                                actions.push(AppAction::EditAdjustmentLayer(idx));
                                            } else if layer.is_vector() {
                                                actions.push(AppAction::SelectTool(ToolId::VectorLogo));
                                            } else if layer.is_smart() {
                                                edit_smart = Some(idx);
                                            } else {
                                                open_props = true;
                                            }
                                        }
                                        if layer.style.is_active() {
                                            ui.label(RichText::new("fx").strong().size(10.0).color(TPX_EMERALD));
                                        }
                                    });
                                    let sub = format!(
                                        "{} · {}%",
                                        layer.blend_mode.name(),
                                        (layer.opacity as f32 / 255.0 * 100.0).round() as u32
                                    );
                                    ui.label(RichText::new(sub).weak().size(9.5));
                                });

                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let mut vis = layer.visible;
                                    if ui.checkbox(&mut vis, "").on_hover_text("Toggle visibility").changed() {
                                        toggle_vis = Some((idx, vis));
                                    }
                                });
                            });
                        });
                });

                // Drag-and-drop drop highlight & reorder trigger
                if let (Some(from), Some(mp)) = (app.drag_layer_idx, pointer_pos) {
                    if row_resp.response.rect.contains(mp) && from != idx {
                        ui.painter().line_segment(
                            [row_resp.response.rect.left_top(), row_resp.response.rect.right_top()],
                            Stroke::new(2.5, TPX_EMERALD),
                        );
                        if pointer_released {
                            reorder_req = Some((from, idx));
                        }
                    }
                }
                ui.add_space(2.0);
            }
        });

    if let Some(d) = started_drag {
        app.drag_layer_idx = Some(d);
    }
    if pointer_released {
        app.drag_layer_idx = None;
    }

    if let Some((from, to)) = reorder_req {
        actions.push(AppAction::ReorderLayer(from, to));
    }
    if let Some(idx) = toggle_group_collapse {
        if let Some(doc) = app.active_doc_mut() {
            if let Some(l) = doc.layers.get_mut(idx) {
                if let LayerKind::Group { collapsed } = &mut l.kind {
                    *collapsed = !*collapsed;
                }
            }
        }
    }
    if let Some(idx) = select_layer {
        actions.push(AppAction::SelectLayer(idx));
    }
    if let Some(idx) = edit_smart {
        actions.push(AppAction::EditSmartLayer(idx));
    }
    if let Some(idx) = toggle_mask_edit {
        actions.push(AppAction::ToggleMaskEdit(idx));
    }
    if let Some((idx, vis)) = toggle_vis {
        if let Some(doc) = app.active_doc_mut() {
            if let Some(l) = doc.layers.get_mut(idx) {
                l.visible = vis;
                doc.mark_dirty_all();
                doc.push_history("Toggle Layer Visibility");
            }
        }
    }
    if open_props {
        actions.push(AppAction::OpenLayerProperties);
    }

    ui.separator();
    // Row 1: Core layer stack controls
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        if ui.small_button("+").on_hover_text("Add New Layer (Ctrl+Shift+N)").clicked() {
            actions.push(AppAction::AddLayer);
        }
        if ui.small_button("Grp").on_hover_text("Add Layer Group / Folder (Ctrl+G)").clicked() {
            actions.push(AppAction::AddGroup);
        }
        if ui.small_button("×").on_hover_text("Delete Layer").clicked() {
            actions.push(AppAction::DeleteLayer);
        }
        if ui.small_button("Dup").on_hover_text("Duplicate Layer (Ctrl+Shift+D)").clicked() {
            actions.push(AppAction::DuplicateLayer);
        }
        if ui.small_button("Merge").on_hover_text("Merge Layer Down (Ctrl+M)").clicked() {
            actions.push(AppAction::MergeLayerDown);
        }
        if ui.small_button("Up").on_hover_text("Move Layer Up").clicked() {
            actions.push(AppAction::MoveLayerUp);
        }
        if ui.small_button("Dn").on_hover_text("Move Layer Down").clicked() {
            actions.push(AppAction::MoveLayerDown);
        }
    });
    // Row 2: Pro Layer Power-Ups (Styles fx, +Adj, Mask, Clip, Props)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        if ui.small_button("fx").on_hover_text("Layer Styles (Drop Shadow, Glow, Stroke, Bevel)").clicked() {
            actions.push(AppAction::OpenLayerStylesDialog);
        }
        ui.menu_button(RichText::new("+Adj").size(10.5).color(TPX_MINT), |ui| {
            ui.label(RichText::new("Non-Destructive Adjustment Layer").strong().size(11.0));
            ui.separator();
            if ui.button("Brightness / Contrast").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::BrightnessContrast { brightness: 10.0, contrast: 15.0 }));
                ui.close_menu();
            }
            if ui.button("Hue / Saturation").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::HueSaturation { hue: 0.0, saturation: 120.0, lightness: 0.0 }));
                ui.close_menu();
            }
            if ui.button("Curves").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::Curves {
                    points: vec![[0.0, 0.0], [0.5, 0.55], [1.0, 1.0]],
                    channel: CurveChannel::Rgb,
                }));
                ui.close_menu();
            }
            if ui.button("Levels").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::Levels {
                    in_black: 10, in_white: 245, gamma: 1.0, out_black: 0, out_white: 255,
                }));
                ui.close_menu();
            }
            if ui.button("Color Balance").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::ColorBalance {
                    shadows: [0.0; 3], midtones: [8.0, 0.0, -8.0], highlights: [0.0; 3],
                }));
                ui.close_menu();
            }
            if ui.button("Shadows / Highlights").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::ShadowsHighlights {
                    shadows_lift: 25.0, highlights_recover: 20.0,
                }));
                ui.close_menu();
            }
            if ui.button("Gradient Map").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::GradientMap {
                    dark: ColorRgba::from_rgb(16, 18, 42),
                    mid: ColorRgba::TPX_EMERALD,
                    light: ColorRgba::from_rgb(245, 250, 232),
                }));
                ui.close_menu();
            }
            if ui.button("Black & White").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::BlackAndWhite));
                ui.close_menu();
            }
            if ui.button("Invert Colors").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::InvertColors));
                ui.close_menu();
            }
            if ui.button("Sepia").clicked() {
                actions.push(AppAction::AddAdjustmentLayer(EffectConfig::Sepia));
                ui.close_menu();
            }
        });
        if active_has_mask {
            if ui.small_button("Mask").on_hover_text("Toggle editing Layer Mask").clicked() {
                if let Some(doc) = app.active_doc() {
                    actions.push(AppAction::ToggleMaskEdit(doc.active_layer));
                }
            }
        } else if ui.small_button("+Mask").on_hover_text("Add Non-Destructive Layer Mask").clicked() {
            actions.push(AppAction::AddLayerMask(true));
        }
        if ui
            .selectable_label(active_clipped, RichText::new("Clip").size(10.5))
            .on_hover_text("Clip alpha to layer below")
            .clicked()
        {
            actions.push(AppAction::ToggleClipMask);
        }
        if ui.small_button("Props").on_hover_text("Layer Properties (F4)").clicked() {
            actions.push(AppAction::OpenLayerProperties);
        }
    });
}

/// Feature #3: Floating **Navigator Minimap & Reference Image Window (F10)**!
/// - Navigator tab: live zoomed-out overview with interactive draggable viewport box!
/// - Reference tab: load any external reference image, zoom/pan/flip, and click directly to eyedropper colors!
fn render_navigator_reference_window(
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
    let mut open = app.show_navigator_panel;
    egui::Window::new("Navigator & Reference (F10)")
        .id(egui::Id::new("paintit_nav_ref_window"))
        .open(&mut open)
        .default_size(vec2(260.0, 290.0))
        .default_pos(pos2(280.0, 100.0))
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut app.ref_window_tab, 0, RichText::new("Navigator").strong());
                ui.selectable_value(&mut app.ref_window_tab, 1, RichText::new("Reference").strong());
            });
            ui.separator();

            if app.ref_window_tab == 0 {
                // Live Minimap Navigator
                let Some(doc_id) = app.active_doc().map(|d| d.id) else {
                    ui.label("No active document");
                    return;
                };
                let (dw, dh, zoom, pan) = {
                    let d = app.active_doc().unwrap();
                    (d.width as f32, d.height as f32, d.viewport.zoom, d.viewport.pan)
                };
                let avail = ui.available_size() - vec2(4.0, 32.0);
                let box_w = avail.x.max(120.0);
                let box_h = avail.y.max(110.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(box_w, box_h), Sense::click_and_drag());
                ui.painter().rect_filled(rect, 3.0, Color32::from_rgb(18, 20, 24));

                let scale = (rect.width() / dw.max(1.0)).min(rect.height() / dh.max(1.0)) * 0.94;
                let img_sz = vec2(dw * scale, dh * scale);
                let img_rect = Rect::from_center_size(rect.center(), img_sz);
                draw_checkerboard(ui.painter(), img_rect, 6.0);
                if let Some(tex) = app.canvas_textures.get(&doc_id) {
                    ui.painter().image(
                        tex.id(),
                        img_rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.painter().rect_stroke(img_rect, 0.0, Stroke::new(1.0, Color32::from_gray(90)), egui::StrokeKind::Outside);

                // Compute approximate visible viewport rect on canvas and draw interactive emerald frame!
                let view_w_c = app.last_viewport_size[0] / zoom.max(0.05);
                let view_h_c = app.last_viewport_size[1] / zoom.max(0.05);
                let center_c = [dw * 0.5 - pan[0] / zoom.max(0.05), dh * 0.5 - pan[1] / zoom.max(0.05)];
                let vx0 = img_rect.min.x + (center_c[0] - view_w_c * 0.5) * scale;
                let vy0 = img_rect.min.y + (center_c[1] - view_h_c * 0.5) * scale;
                let vp_rect = Rect::from_min_size(pos2(vx0, vy0), vec2(view_w_c * scale, view_h_c * scale))
                    .intersect(img_rect.expand(2.0));
                if vp_rect.is_positive() {
                    ui.painter().rect_stroke(vp_rect, 1.0, Stroke::new(1.8, TPX_EMERALD), egui::StrokeKind::Middle);
                }

                // Clicking or dragging on the minimap immediately centers the canvas viewport there!
                if resp.clicked() || resp.dragged() {
                    if let Some(mp) = resp.interact_pointer_pos() {
                        let cx = ((mp.x - img_rect.min.x) / scale).clamp(0.0, dw);
                        let cy = ((mp.y - img_rect.min.y) / scale).clamp(0.0, dh);
                        if let Some(doc) = app.active_doc_mut() {
                            doc.viewport.target_pan = None;
                            doc.viewport.pan = [
                                (dw * 0.5 - cx) * doc.viewport.zoom,
                                (dh * 0.5 - cy) * doc.viewport.zoom,
                            ];
                        }
                    }
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.small_button("-").clicked() { actions.push(AppAction::ZoomOut); }
                    if ui.small_button("Fit").clicked() { actions.push(AppAction::ZoomFit); }
                    if ui.small_button("100%").clicked() { actions.push(AppAction::Zoom100); }
                    if ui.small_button("+").clicked() { actions.push(AppAction::ZoomIn); }
                    ui.label(RichText::new(format!("{:.0}%", zoom * 100.0)).monospace().size(11.0));
                });
            } else {
                // External Reference Image Viewer + Direct Eyedropper!
                ui.horizontal(|ui| {
                    if ui.small_button("Load Image...").clicked() {
                        actions.push(AppAction::LoadReferenceImage);
                    }
                    if app.ref_image.is_some() {
                        ui.toggle_value(&mut app.ref_flip_h, "Flip H");
                        if ui.small_button("Reset").clicked() {
                            app.ref_zoom = 1.0;
                            app.ref_pan = [0.0, 0.0];
                        }
                    }
                });

                if let (Some(surf), Some(tex)) = (&app.ref_image, &app.ref_image_tex) {
                    let avail = ui.available_size() - vec2(4.0, 26.0);
                    let (rect, resp) = ui.allocate_exact_size(
                        vec2(avail.x.max(120.0), avail.y.max(110.0)),
                        Sense::click_and_drag(),
                    );
                    let painter = ui.painter_at(rect);
                    painter.rect_filled(rect, 3.0, Color32::from_rgb(18, 20, 24));

                    let fit_scale = (rect.width() / surf.width.max(1) as f32)
                        .min(rect.height() / surf.height.max(1) as f32);
                    let scale = fit_scale * app.ref_zoom;
                    let draw_sz = vec2(surf.width as f32 * scale, surf.height as f32 * scale);
                    let img_rect = Rect::from_center_size(
                        rect.center() + vec2(app.ref_pan[0], app.ref_pan[1]),
                        draw_sz,
                    );
                    let uv = if app.ref_flip_h {
                        Rect::from_min_max(pos2(1.0, 0.0), pos2(0.0, 1.0))
                    } else {
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
                    };
                    painter.image(tex.id(), img_rect, uv, Color32::WHITE);

                    // Middle/Right-drag pans; Left-click samples Primary color, Alt+Click or Secondary-click samples Secondary!
                    if resp.dragged_by(egui::PointerButton::Middle) {
                        let d = resp.drag_delta();
                        app.ref_pan[0] += d.x;
                        app.ref_pan[1] += d.y;
                    }
                    if resp.hovered() {
                        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
                        if scroll.abs() > 0.1 {
                            app.ref_zoom = (app.ref_zoom * (1.0 + scroll * 0.002)).clamp(0.25, 6.0);
                        }
                    }
                    if resp.clicked() || resp.secondary_clicked() {
                        if let Some(mp) = resp.interact_pointer_pos() {
                            let mut u = (mp.x - img_rect.min.x) / img_rect.width().max(1.0);
                            let v = (mp.y - img_rect.min.y) / img_rect.height().max(1.0);
                            if app.ref_flip_h {
                                u = 1.0 - u;
                            }
                            if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                                let px = (u * (surf.width - 1) as f32).round() as u32;
                                let py = (v * (surf.height - 1) as f32).round() as u32;
                                let c = ColorRgba::from_array(surf.get_pixel(px, py));
                                if resp.secondary_clicked() {
                                    app.secondary_color = c;
                                } else {
                                    app.primary_color = c;
                                }
                            }
                        }
                    }
                    ui.label(RichText::new("LMB/RMB: Pick Color · Scroll: Zoom · MMB: Pan").weak().size(9.5));
                } else {
                    ui.add_space(24.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("Load any reference photo or concept art").weak());
                        ui.label(RichText::new("Click directly on it to pick colors!").weak().size(11.0));
                    });
                }
            }
        });
    app.show_navigator_panel = open;
}
