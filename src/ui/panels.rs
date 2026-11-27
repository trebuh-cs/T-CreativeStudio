use std::f32::consts::PI;

use egui::{
    pos2, vec2, Color32, ColorImage, Pos2, Rect, RichText, Sense, Stroke, TextureHandle,
    TextureOptions, Ui,
};

use crate::app::{AppAction, PaintItApp};
use crate::engine::{BlendMode, ColorRgba};
use crate::tools::ToolId;

use super::{draw_checkerboard, icons::paint_tool_icon, TPX_EMERALD, TPX_MINT};

/// Render the left dock (Tools + Colors) and right dock (History + Layers),
/// modeled directly on classic Paint.NET's clean 4-panel workspace!
pub fn render_side_panels(ctx: &egui::Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    if app.show_tools_panel || app.show_colors_panel {
        let left_width = if app.show_colors_panel && app.colors_expanded {
            248.0
        } else if app.show_colors_panel {
            210.0
        } else {
            86.0
        };
        egui::SidePanel::left("paintit_left_dock")
            .resizable(true)
            .default_width(left_width)
            .min_width(82.0)
            .max_width(320.0)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().id_salt("left_dock_scroll").show(ui, |ui| {
                    if app.show_tools_panel {
                        render_tools_panel(ui, app, actions);
                        if app.show_colors_panel {
                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);
                        }
                    }
                    if app.show_colors_panel {
                        render_colors_panel(ui, ctx, app);
                    }
                });
            });
    }

    if app.show_layers_panel || app.show_history_panel {
        egui::SidePanel::right("paintit_right_dock")
            .resizable(true)
            .default_width(232.0)
            .min_width(180.0)
            .max_width(360.0)
            .show(ctx, |ui| {
                if app.show_history_panel && app.show_layers_panel {
                    let avail_h = ui.available_height();
                    ui.allocate_ui(vec2(ui.available_width(), avail_h * 0.42), |ui| {
                        render_history_panel(ui, app, actions);
                    });
                    ui.separator();
                    render_layers_panel(ui, app, actions);
                } else if app.show_history_panel {
                    render_history_panel(ui, app, actions);
                } else if app.show_layers_panel {
                    render_layers_panel(ui, app, actions);
                }
            });
    }
}

fn render_tools_panel(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Tools").strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("F5").weak().size(10.0));
        });
    });
    ui.add_space(3.0);

    let cols = if ui.available_width() >= 190.0 { 4 } else { 2 };
    let btn_size = vec2(34.0, 30.0);

    egui::Grid::new("tools_grid")
        .spacing(vec2(4.0, 4.0))
        .show(ui, |ui| {
            for (idx, &tool) in ToolId::ALL.iter().enumerate() {
                let active = app.active_tool == tool;
                let (rect, resp) = ui.allocate_exact_size(btn_size, Sense::click());
                let bg = if active {
                    if app.config.dark_mode {
                        Color32::from_rgb(30, 68, 48)
                    } else {
                        Color32::from_rgb(205, 240, 220)
                    }
                } else if resp.hovered() {
                    if app.config.dark_mode {
                        Color32::from_rgb(48, 54, 64)
                    } else {
                        Color32::from_rgb(220, 226, 234)
                    }
                } else if app.config.dark_mode {
                    Color32::from_rgb(35, 39, 46)
                } else {
                    Color32::from_rgb(232, 235, 240)
                };
                let stroke = if active {
                    Stroke::new(1.5, TPX_EMERALD)
                } else {
                    Stroke::new(1.0, Color32::from_rgb(60, 66, 76))
                };
                ui.painter().rect_filled(rect, 4.0, bg);
                ui.painter().rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
                paint_tool_icon(ui.painter(), rect, tool, active, app.config.dark_mode);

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

fn ensure_color_wheel_texture(ctx: &egui::Context, cache: &mut Option<TextureHandle>, value: f32) -> TextureHandle {
    // Render crisp 160x160 HSV wheel texture with anti-aliased outer edge
    let size = 160usize;
    let mut pixels = vec![0u8; size * size * 4];
    let center = size as f32 * 0.5;
    let radius = center - 2.0;

    for y in 0..size {
        let dy = y as f32 + 0.5 - center;
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dist = (dx * dx + dy * dy).sqrt();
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

fn render_colors_panel(ui: &mut Ui, ctx: &egui::Context, app: &mut PaintItApp) {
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

    // Primary / Secondary Swatches + Swap + Reset
    ui.horizontal(|ui| {
        let (swatch_area, resp) = ui.allocate_exact_size(vec2(54.0, 44.0), Sense::click());
        let sec_rect = Rect::from_min_size(swatch_area.min + vec2(20.0, 14.0), vec2(30.0, 28.0));
        let pri_rect = Rect::from_min_size(swatch_area.min + vec2(2.0, 2.0), vec2(30.0, 28.0));

        // Secondary behind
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

        // Primary in front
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

    // Paint.NET HSV Color Wheel
    let active_color = if app.editing_primary {
        app.primary_color
    } else {
        app.secondary_color
    };
    let (mut h, mut s, mut v) = active_color.to_hsv();
    let mut a = active_color.a;

    // Always render the Paint.NET HSV wheel at full brightness (V=1.0) so colors are always vividly pickable!
    let wheel_tex = if let Some(tex) = &app.color_wheel_tex {
        tex.clone()
    } else {
        app.color_wheel_v_key = 100;
        ensure_color_wheel_texture(ctx, &mut app.color_wheel_tex, 1.0)
    };

    let wheel_dim = (ui.available_width() - 12.0).clamp(116.0, 164.0);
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
            let dist = (dx * dx + dy * dy).sqrt();
            h = dy.atan2(dx).to_degrees().rem_euclid(360.0);
            s = (dist / radius).clamp(0.0, 1.0);
            if v < 0.05 {
                v = 1.0;
            }
            color_changed = true;
        }
    }

    // Draw current color marker on the wheel
    let rad = h * PI / 180.0;
    let marker = Pos2::new(center.x + rad.cos() * s * radius, center.y + rad.sin() * s * radius);
    ui.painter().circle_stroke(marker, 5.5, Stroke::new(2.0, Color32::BLACK));
    ui.painter().circle_stroke(marker, 4.0, Stroke::new(1.5, Color32::WHITE));

    // Value (Brightness) & Alpha quick sliders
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

    // Expanded More >> RGB/HSV + Hex editor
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

    // 32-color Paint.NET + TPX Palette Grid
    ui.add_space(4.0);
    ui.label(RichText::new("Palette (LMB=Pri, RMB=Sec)").weak().size(10.5));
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
}

fn render_history_panel(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("History").strong().size(13.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("F6").weak().size(10.0));
        });
    });

    let Some(doc) = app.active_doc() else {
        ui.label(RichText::new("No document").weak());
        return;
    };

    let can_undo = doc.history.can_undo();
    let can_redo = doc.history.can_redo();
    let current = doc.history.current;
    let items: Vec<String> = doc
        .history
        .entries
        .iter()
        .map(|e| e.action_name.clone())
        .collect();

    let list_h = (ui.available_height() - 28.0).max(60.0);
    egui::ScrollArea::vertical()
        .id_salt("history_list_scroll")
        .max_height(list_h)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            for (idx, name) in items.iter().enumerate() {
                let is_cur = idx == current;
                let is_future = idx > current;
                let text = if is_cur {
                    RichText::new(format!("> {name}")).strong().color(Color32::WHITE)
                } else if is_future {
                    RichText::new(format!("  {name}")).weak()
                } else {
                    RichText::new(format!("  {name}"))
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
    });
}

fn render_layers_panel(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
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

    // Quick Blend Mode & Opacity strip for the active layer
    let (active_blend, active_opacity) = {
        let doc = app.active_doc().unwrap();
        let l = doc.active_layer_ref();
        (l.blend_mode, l.opacity)
    };
    let mut new_blend = active_blend;
    let mut new_opacity = active_opacity;

    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("layer_quick_blend")
            .width(105.0)
            .selected_text(new_blend.name())
            .show_ui(ui, |ui| {
                for bm in BlendMode::ALL {
                    ui.selectable_value(&mut new_blend, bm, bm.name());
                }
            });
        ui.add(
            egui::DragValue::new(&mut new_opacity)
                .range(0..=255)
                .prefix("α:"),
        );
    });
    if new_blend != active_blend || new_opacity != active_opacity {
        if let Some(doc) = app.active_doc_mut() {
            let l = doc.active_layer_mut();
            l.blend_mode = new_blend;
            l.opacity = new_opacity;
            doc.mark_dirty_all();
        }
    }

    ui.add_space(3.0);

    // Top-to-bottom layer stack
    let list_h = (ui.available_height() - 36.0).max(80.0);
    let mut select_layer = None;
    let mut toggle_vis = None;
    let mut open_props = false;

    egui::ScrollArea::vertical()
        .id_salt("layers_list_scroll")
        .max_height(list_h)
        .show(ui, |ui| {
            let doc = app.active_doc().unwrap();
            let active_idx = doc.active_layer;
            for idx in (0..doc.layers.len()).rev() {
                let layer = &doc.layers[idx];
                let is_active = idx == active_idx;
                let bg = if is_active {
                    if app.config.dark_mode {
                        Color32::from_rgb(32, 62, 46)
                    } else {
                        Color32::from_rgb(208, 238, 220)
                    }
                } else if app.config.dark_mode {
                    Color32::from_rgb(34, 38, 45)
                } else {
                    Color32::from_rgb(232, 235, 240)
                };
                let stroke = if is_active {
                    Stroke::new(1.3, TPX_EMERALD)
                } else {
                    Stroke::new(0.8, Color32::from_rgb(56, 62, 72))
                };

                egui::Frame::NONE
                    .fill(bg)
                    .stroke(stroke)
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(5, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            // Live layer thumbnail
                            let thumb_sz = vec2(32.0, 26.0);
                            let (r, resp) = ui.allocate_exact_size(thumb_sz, Sense::click());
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
                                Stroke::new(0.8, Color32::from_gray(90)),
                                egui::StrokeKind::Inside,
                            );
                            if resp.clicked() {
                                select_layer = Some(idx);
                            }
                            if resp.double_clicked() {
                                select_layer = Some(idx);
                                open_props = true;
                            }

                            ui.vertical(|ui| {
                                let name_resp = ui.selectable_label(
                                    is_active,
                                    RichText::new(&layer.name).size(12.0),
                                );
                                if name_resp.clicked() {
                                    select_layer = Some(idx);
                                }
                                if name_resp.double_clicked() {
                                    select_layer = Some(idx);
                                    open_props = true;
                                }
                                let sub = format!(
                                    "{} · {}%",
                                    layer.blend_mode.name(),
                                    (layer.opacity as f32 / 255.0 * 100.0).round() as u32
                                );
                                ui.label(RichText::new(sub).weak().size(10.0));
                            });

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let mut vis = layer.visible;
                                if ui.checkbox(&mut vis, "").on_hover_text("Toggle visibility").changed() {
                                    toggle_vis = Some((idx, vis));
                                }
                            });
                        });
                    });
                ui.add_space(2.0);
            }
        });

    if let Some(idx) = select_layer {
        actions.push(AppAction::SelectLayer(idx));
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
    // Classic Paint.NET Layer Action Strip
    ui.horizontal(|ui| {
        if ui.small_button("+").on_hover_text("Add New Layer (Ctrl+Shift+N)").clicked() {
            actions.push(AppAction::AddLayer);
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
        if ui.small_button("Props").on_hover_text("Layer Properties (F4)").clicked() {
            actions.push(AppAction::OpenLayerProperties);
        }
    });
}
