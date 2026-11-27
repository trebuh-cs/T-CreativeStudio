use std::f32::consts::PI;

use egui::{
    pos2, vec2, Align, Color32, Key, Layout, Painter, PointerButton, Pos2, Rect, RichText, Sense,
    Shape, Stroke, Ui,
};

use crate::app::{AppAction, DragHandle, PaintItApp};
use crate::engine::{ColorRgba, FloatingOverlay, IntRect, Surface};
use crate::tools::{
    fill, raster, shapes::eval_cubic_bezier, FloatingPixels, InteractiveCurve, InteractiveGradient,
    InteractiveShape, InteractiveText, PickerSampleMode, ToolId,
};

use super::{draw_checkerboard_tiled, TPX_EMERALD, TPX_MINT};

const RULER_SIZE: f32 = 22.0;

pub fn render_canvas_and_status(
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
    // Bottom Status Bar first so CentralPanel gets exact remaining rect
    render_status_bar(ctx, app, actions);

    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE.fill(if app.config.dark_mode {
                Color32::from_rgb(17, 19, 23)
            } else {
                Color32::from_rgb(198, 204, 212)
            }),
        )
        .show(ctx, |ui| {
            if app.documents.is_empty() {
                render_welcome_empty_state(ui, app, actions);
                return;
            }
            render_viewport(ui, ctx, app, actions);
        });
}

fn render_welcome_empty_state(ui: &mut Ui, app: &PaintItApp, actions: &mut Vec<AppAction>) {
    ui.centered_and_justified(|ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(40.0);
            if let Some(tex) = &app.tpx_logo_tex {
                ui.image((tex.id(), vec2(128.0, 128.0)));
            }
            ui.add_space(12.0);
            ui.label(RichText::new("PaintIt").size(32.0).strong().color(TPX_EMERALD));
            ui.label(RichText::new("Super-fast native image editor · Powered by TPX").weak());
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 230.0).max(0.0) * 0.5);
                if ui.button(RichText::new("New Image (Ctrl+N)").size(14.0)).clicked() {
                    actions.push(AppAction::OpenNewDialog);
                }
                if ui.button(RichText::new("Open File (Ctrl+O)").size(14.0)).clicked() {
                    actions.push(AppAction::OpenFileDialog);
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new("Tip: Drag & drop any PNG, JPG, WebP, BMP, or .pit file onto this window!").weak().size(11.5));
        });
    });
}

fn render_viewport(
    ui: &mut Ui,
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
    let full_rect = ui.available_rect_before_wrap();
    let show_rulers = app.config.show_rulers;
    let view_rect = if show_rulers {
        Rect::from_min_max(
            pos2(full_rect.min.x + RULER_SIZE, full_rect.min.y + RULER_SIZE),
            full_rect.max,
        )
    } else {
        full_rect
    };

    // Fit viewport on request
    if let Some(doc) = app.active_doc_mut() {
        if doc.viewport.fit_requested && view_rect.width() > 40.0 && view_rect.height() > 40.0 {
            let pad = 48.0;
            let zx = (view_rect.width() - pad) / doc.width.max(1) as f32;
            let zy = (view_rect.height() - pad) / doc.height.max(1) as f32;
            doc.viewport.zoom = zx.min(zy).clamp(0.05, 16.0);
            doc.viewport.pan = [0.0, 0.0];
            doc.viewport.fit_requested = false;
        }
    }

    let response = ui.allocate_rect(view_rect, Sense::click_and_drag());
    let painter = ui.painter_at(view_rect);

    let (doc_id, doc_w, doc_h, zoom, pan) = {
        let doc = app.active_doc().unwrap();
        (doc.id, doc.width, doc.height, doc.viewport.zoom, doc.viewport.pan)
    };

    let canvas_w = doc_w as f32 * zoom;
    let canvas_h = doc_h as f32 * zoom;
    let center = view_rect.center() + vec2(pan[0], pan[1]);
    let canvas_rect = Rect::from_center_size(center, vec2(canvas_w, canvas_h));

    let screen_to_canvas = |p: Pos2| -> [f32; 2] {
        [
            (p.x - canvas_rect.min.x) / zoom,
            (p.y - canvas_rect.min.y) / zoom,
        ]
    };
    let canvas_to_screen = |c: [f32; 2]| -> Pos2 {
        pos2(canvas_rect.min.x + c[0] * zoom, canvas_rect.min.y + c[1] * zoom)
    };

    // Subtle canvas drop shadow + GPU-tiled checkerboard (2 triangles!) + GPU composite texture
    let shadow_rect = canvas_rect.translate(vec2(4.0, 4.0));
    painter.rect_filled(shadow_rect, 2.0, Color32::from_black_alpha(90));
    let visible_canvas = canvas_rect.intersect(view_rect);
    if visible_canvas.is_positive() {
        draw_checkerboard_tiled(
            &painter,
            &app.checkerboard_tex,
            visible_canvas,
            (8.0 * zoom).clamp(8.0, 24.0),
        );
    }

    if let Some(tex) = app.canvas_textures.get(&doc_id) {
        painter.image(
            tex.id(),
            canvas_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    // Canvas border
    painter.rect_stroke(
        canvas_rect,
        0.0,
        Stroke::new(1.0, Color32::from_gray(95)),
        egui::StrokeKind::Outside,
    );

    // Optional Pixel Grid when zoomed >= 400%
    if app.config.show_pixel_grid && zoom >= 4.0 {
        draw_pixel_grid(&painter, view_rect, canvas_rect, doc_w, doc_h, zoom);
    }

    // Animated Marching Ants Selection Outline
    {
        let doc = app.active_doc().unwrap();
        if !doc.selection.outline_segments.is_empty() {
            let phase = (ctx.input(|i| i.time) * 14.0) as f32;
            draw_marching_ants(&painter, &doc.selection.outline_segments, canvas_to_screen, phase);
            ctx.request_repaint_after(std::time::Duration::from_millis(90));
        }
    }

    // Track cursor position in canvas coords
    let pointer_pos = ctx.input(|i| i.pointer.hover_pos());
    if let Some(p) = pointer_pos {
        if view_rect.contains(p) {
            app.cursor_canvas_pos = Some(screen_to_canvas(p));
        } else {
            app.cursor_canvas_pos = None;
        }
    }

    // Scroll-wheel zoom anchored at cursor!
    if response.hovered() {
        let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let factor = (1.0 + scroll * 0.0022).clamp(0.7, 1.45);
            if let Some(doc) = app.active_doc_mut() {
                let old_zoom = doc.viewport.zoom;
                let new_zoom = (old_zoom * factor).clamp(0.05, 32.0);
                if let Some(mouse) = pointer_pos {
                    let rel = mouse - (view_rect.center() + vec2(doc.viewport.pan[0], doc.viewport.pan[1]));
                    let scale = new_zoom / old_zoom;
                    doc.viewport.pan[0] += rel.x * (1.0 - scale);
                    doc.viewport.pan[1] += rel.y * (1.0 - scale);
                }
                doc.viewport.zoom = new_zoom;
            }
        }
    }

    // Middle mouse OR Space+drag panning (works from ANY tool!)
    let space_held = ctx.input(|i| i.key_down(Key::Space)) && app.interactive_text.is_none();
    let mid_drag = response.dragged_by(PointerButton::Middle);
    if mid_drag || (space_held && response.dragged_by(PointerButton::Primary)) {
        let delta = response.drag_delta();
        if let Some(doc) = app.active_doc_mut() {
            doc.viewport.pan[0] += delta.x;
            doc.viewport.pan[1] += delta.y;
        }
    } else if !app.has_modal_dialog() {
        // Dispatch active tool pointer events!
        handle_tool_input(
            ctx,
            &response,
            app,
            actions,
            screen_to_canvas,
            canvas_to_screen,
            zoom,
        );
    }

    // Draw live tool overlays, gizmos, rubberbands, handles, and brush cursor!
    draw_tool_overlays(
        ctx,
        &painter,
        app,
        pointer_pos,
        view_rect,
        canvas_to_screen,
        zoom,
    );

    // Draw Rulers on top of edges if enabled
    if show_rulers {
        draw_rulers(
            ui.painter(),
            full_rect,
            canvas_rect,
            zoom,
            app.cursor_canvas_pos,
            app.config.dark_mode,
        );
    }
}

fn draw_pixel_grid(
    painter: &Painter,
    view_rect: Rect,
    canvas_rect: Rect,
    doc_w: u32,
    doc_h: u32,
    zoom: f32,
) {
    let vis = view_rect.intersect(canvas_rect);
    if !vis.is_positive() {
        return;
    }
    let grid_col = Color32::from_rgba_unmultiplied(128, 138, 148, 70);
    let st = Stroke::new(1.0, grid_col);

    let x_start = ((vis.min.x - canvas_rect.min.x) / zoom).floor().max(0.0) as u32;
    let x_end = ((vis.max.x - canvas_rect.min.x) / zoom).ceil().min(doc_w as f32) as u32;
    for x in x_start..=x_end {
        let sx = canvas_rect.min.x + x as f32 * zoom;
        painter.line_segment([pos2(sx, vis.min.y), pos2(sx, vis.max.y)], st);
    }

    let y_start = ((vis.min.y - canvas_rect.min.y) / zoom).floor().max(0.0) as u32;
    let y_end = ((vis.max.y - canvas_rect.min.y) / zoom).ceil().min(doc_h as f32) as u32;
    for y in y_start..=y_end {
        let sy = canvas_rect.min.y + y as f32 * zoom;
        painter.line_segment([pos2(vis.min.x, sy), pos2(vis.max.x, sy)], st);
    }
}

fn draw_marching_ants(
    painter: &Painter,
    segments: &[((f32, f32), (f32, f32))],
    c2s: impl Fn([f32; 2]) -> Pos2,
    phase: f32,
) {
    let dash = 5.0f32;
    let black = Stroke::new(1.25, Color32::BLACK);
    let white = Stroke::new(1.25, Color32::WHITE);

    for &((x0, y0), (x1, y1)) in segments {
        let a = c2s([x0, y0]);
        let b = c2s([x1, y1]);
        painter.line_segment([a, b], black);
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1.0 {
            continue;
        }
        let ux = dx / len;
        let uy = dy / len;
        let mut s = -(phase % (dash * 2.0));
        while s < len {
            let s0 = s.max(0.0);
            let s1 = (s + dash).min(len);
            if s1 > s0 {
                painter.line_segment(
                    [pos2(a.x + ux * s0, a.y + uy * s0), pos2(a.x + ux * s1, a.y + uy * s1)],
                    white,
                );
            }
            s += dash * 2.0;
        }
    }
}

fn draw_rulers(
    painter: &Painter,
    full_rect: Rect,
    canvas_rect: Rect,
    zoom: f32,
    cursor: Option<[f32; 2]>,
    dark_mode: bool,
) {
    let bg = if dark_mode {
        Color32::from_rgb(28, 32, 38)
    } else {
        Color32::from_rgb(228, 232, 236)
    };
    let fg = if dark_mode {
        Color32::from_rgb(160, 170, 182)
    } else {
        Color32::from_rgb(65, 72, 80)
    };
    let border = Color32::from_rgb(60, 68, 78);

    let top_rect = Rect::from_min_max(
        pos2(full_rect.min.x + RULER_SIZE, full_rect.min.y),
        pos2(full_rect.max.x, full_rect.min.y + RULER_SIZE),
    );
    let left_rect = Rect::from_min_max(
        pos2(full_rect.min.x, full_rect.min.y + RULER_SIZE),
        pos2(full_rect.min.x + RULER_SIZE, full_rect.max.y),
    );
    let corner_rect = Rect::from_min_size(full_rect.min, vec2(RULER_SIZE, RULER_SIZE));

    painter.rect_filled(top_rect, 0.0, bg);
    painter.rect_filled(left_rect, 0.0, bg);
    painter.rect_filled(corner_rect, 0.0, bg);
    painter.text(
        corner_rect.center(),
        egui::Align2::CENTER_CENTER,
        "px",
        egui::FontId::proportional(9.5),
        fg,
    );

    // Adaptive tick step
    let step_px = [1, 2, 5, 10, 25, 50, 100, 200, 500, 1000]
        .into_iter()
        .find(|&s| s as f32 * zoom >= 52.0)
        .unwrap_or(1000) as f32;

    // Horizontal ruler ticks
    let min_cx = ((top_rect.min.x - canvas_rect.min.x) / zoom / step_px).floor() * step_px;
    let max_cx = ((top_rect.max.x - canvas_rect.min.x) / zoom / step_px).ceil() * step_px;
    let mut cx = min_cx;
    while cx <= max_cx {
        let sx = canvas_rect.min.x + cx * zoom;
        if sx >= top_rect.min.x && sx <= top_rect.max.x {
            painter.line_segment(
                [pos2(sx, top_rect.max.y - 8.0), pos2(sx, top_rect.max.y)],
                Stroke::new(1.0, fg),
            );
            painter.text(
                pos2(sx + 2.0, top_rect.min.y + 2.0),
                egui::Align2::LEFT_TOP,
                format!("{:.0}", cx),
                egui::FontId::proportional(9.0),
                fg,
            );
        }
        cx += step_px;
    }

    // Vertical ruler ticks
    let min_cy = ((left_rect.min.y - canvas_rect.min.y) / zoom / step_px).floor() * step_px;
    let max_cy = ((left_rect.max.y - canvas_rect.min.y) / zoom / step_px).ceil() * step_px;
    let mut cy = min_cy;
    while cy <= max_cy {
        let sy = canvas_rect.min.y + cy * zoom;
        if sy >= left_rect.min.y && sy <= left_rect.max.y {
            painter.line_segment(
                [pos2(left_rect.max.x - 8.0, sy), pos2(left_rect.max.x, sy)],
                Stroke::new(1.0, fg),
            );
            painter.text(
                pos2(left_rect.min.x + 1.0, sy + 2.0),
                egui::Align2::LEFT_TOP,
                format!("{:.0}", cy),
                egui::FontId::proportional(8.5),
                fg,
            );
        }
        cy += step_px;
    }

    // Live cursor marker on rulers
    if let Some([mx, my]) = cursor {
        let sx = canvas_rect.min.x + mx * zoom;
        let sy = canvas_rect.min.y + my * zoom;
        if sx >= top_rect.min.x && sx <= top_rect.max.x {
            painter.line_segment(
                [pos2(sx, top_rect.min.y), pos2(sx, top_rect.max.y)],
                Stroke::new(1.5, TPX_EMERALD),
            );
        }
        if sy >= left_rect.min.y && sy <= left_rect.max.y {
            painter.line_segment(
                [pos2(left_rect.min.x, sy), pos2(left_rect.max.x, sy)],
                Stroke::new(1.5, TPX_EMERALD),
            );
        }
    }

    painter.line_segment(
        [pos2(top_rect.min.x, top_rect.max.y), pos2(top_rect.max.x, top_rect.max.y)],
        Stroke::new(1.0, border),
    );
    painter.line_segment(
        [pos2(left_rect.max.x, left_rect.min.y), pos2(left_rect.max.x, left_rect.max.y)],
        Stroke::new(1.0, border),
    );
}

#[allow(clippy::too_many_arguments)]
fn handle_tool_input(
    ctx: &egui::Context,
    resp: &egui::Response,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) {
    let shift = ctx.input(|i| i.modifiers.shift);
    let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
    let primary_down = ctx.input(|i| i.pointer.primary_down());
    let secondary_down = ctx.input(|i| i.pointer.secondary_down());
    let primary_pressed = resp.hovered() && ctx.input(|i| i.pointer.primary_pressed());
    let secondary_pressed = resp.hovered() && ctx.input(|i| i.pointer.secondary_pressed());
    let primary_released = ctx.input(|i| i.pointer.primary_released());
    let secondary_released = ctx.input(|i| i.pointer.secondary_released());
    let pointer = ctx.input(|i| i.pointer.interact_pos());

    match app.active_tool {
        ToolId::Pan => {
            if resp.dragged_by(PointerButton::Primary) {
                let d = resp.drag_delta();
                if let Some(doc) = app.active_doc_mut() {
                    doc.viewport.pan[0] += d.x;
                    doc.viewport.pan[1] += d.y;
                }
            }
        }
        ToolId::Zoom => {
            if primary_pressed {
                actions.push(AppAction::ZoomIn);
            } else if secondary_pressed {
                actions.push(AppAction::ZoomOut);
            }
        }
        ToolId::Paintbrush | ToolId::Eraser | ToolId::Pencil | ToolId::Recolor => {
            let is_erase = app.active_tool == ToolId::Eraser;
            let params = raster::BrushParams {
                radius: (app.tool_settings.brush_width * 0.5).max(0.5),
                hardness: app.tool_settings.hardness,
                antialiasing: app.tool_settings.antialiasing,
                alpha_blending: app.tool_settings.alpha_blending,
            };

            if primary_pressed || secondary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let use_secondary = secondary_pressed;
                    app.stroke_active = true;
                    app.stroke_secondary = use_secondary;
                    app.stroke_last_pos = Some(c);
                    let col = if use_secondary { app.secondary_color } else { app.primary_color };
                    let target_col = if use_secondary { app.primary_color } else { app.secondary_color };
                    let tol = app.tool_settings.tolerance;
                    let tool = app.active_tool;
                    if let Some(doc) = app.active_doc_mut() {
                        let sel = doc.selection.clone();
                        let dirty = match tool {
                            ToolId::Pencil => raster::stroke_pencil_segment(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                [c[0].floor() as i32, c[1].floor() as i32],
                                [c[0].floor() as i32, c[1].floor() as i32],
                                col,
                                params.alpha_blending,
                            ),
                            ToolId::Recolor => raster::stroke_recolor_segment(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                c,
                                c,
                                col,
                                target_col,
                                tol,
                                params,
                            ),
                            _ => raster::stamp_brush_dab(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                c[0],
                                c[1],
                                col,
                                params,
                                is_erase,
                            ),
                        };
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_rect(dirty);
                    }
                }
            } else if app.stroke_active && (primary_down || secondary_down) {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let prev = app.stroke_last_pos.unwrap_or(c);
                    if ((c[0] - prev[0]).powi(2) + (c[1] - prev[1]).powi(2)) >= 0.04 {
                        app.stroke_last_pos = Some(c);
                        let col = if app.stroke_secondary { app.secondary_color } else { app.primary_color };
                        let target_col = if app.stroke_secondary { app.primary_color } else { app.secondary_color };
                        let tol = app.tool_settings.tolerance;
                        let tool = app.active_tool;
                        if let Some(doc) = app.active_doc_mut() {
                            let sel = doc.selection.clone();
                            let dirty = match tool {
                                ToolId::Pencil => raster::stroke_pencil_segment(
                                    &mut doc.active_layer_mut().surface,
                                    &sel,
                                    [prev[0].floor() as i32, prev[1].floor() as i32],
                                    [c[0].floor() as i32, c[1].floor() as i32],
                                    col,
                                    params.alpha_blending,
                                ),
                                ToolId::Recolor => raster::stroke_recolor_segment(
                                    &mut doc.active_layer_mut().surface,
                                    &sel,
                                    prev,
                                    c,
                                    col,
                                    target_col,
                                    tol,
                                    params,
                                ),
                                _ => raster::stroke_brush_segment(
                                    &mut doc.active_layer_mut().surface,
                                    &sel,
                                    prev,
                                    c,
                                    col,
                                    params,
                                    is_erase,
                                ),
                            };
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_rect(dirty);
                        }
                    }
                }
            } else if app.stroke_active && (primary_released || secondary_released || (!primary_down && !secondary_down)) {
                app.stroke_active = false;
                app.stroke_last_pos = None;
                let name = app.active_tool.name();
                if let Some(doc) = app.active_doc_mut() {
                    doc.push_history(name);
                }
            }
        }
        ToolId::CloneStamp => {
            let params = raster::BrushParams {
                radius: (app.tool_settings.brush_width * 0.5).max(1.0),
                hardness: app.tool_settings.hardness,
                antialiasing: app.tool_settings.antialiasing,
                alpha_blending: true,
            };
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    if ctrl {
                        app.clone_anchor = Some(c);
                        app.clone_offset = None;
                        app.set_toast(format!("Clone Stamp anchor set at ({:.0}, {:.0})", c[0], c[1]));
                    } else if let Some(anchor) = app.clone_anchor {
                        let offset = [anchor[0] - c[0], anchor[1] - c[1]];
                        app.clone_offset = Some(offset);
                        app.clone_source_snap = app.active_doc().map(|d| d.active_layer_ref().surface.clone());
                        app.stroke_active = true;
                        app.stroke_last_pos = Some(c);
                        if let (Some(src), Some(doc)) = (
                            app.clone_source_snap.as_ref(),
                            app.documents.get_mut(app.active_doc_idx),
                        ) {
                            let sel = doc.selection.clone();
                            let dirty = raster::stroke_clone_stamp_segment(
                                &mut doc.active_layer_mut().surface,
                                src,
                                &sel,
                                c,
                                c,
                                offset,
                                params,
                            );
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_rect(dirty);
                        }
                    } else {
                        app.set_toast("Ctrl+Click first to set Clone Stamp source anchor!".to_string());
                    }
                }
            } else if app.stroke_active && primary_down {
                if let (Some(p), Some(offset)) = (pointer, app.clone_offset) {
                    let c = s2c(p);
                    let prev = app.stroke_last_pos.unwrap_or(c);
                    app.stroke_last_pos = Some(c);
                    if let (Some(src), Some(doc)) = (
                        app.clone_source_snap.as_ref(),
                        app.documents.get_mut(app.active_doc_idx),
                    ) {
                        let sel = doc.selection.clone();
                        let dirty = raster::stroke_clone_stamp_segment(
                            &mut doc.active_layer_mut().surface,
                            src,
                            &sel,
                            prev,
                            c,
                            offset,
                            params,
                        );
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_rect(dirty);
                    }
                }
            } else if app.stroke_active && !primary_down {
                app.stroke_active = false;
                app.stroke_last_pos = None;
                app.clone_source_snap = None;
                if let Some(doc) = app.active_doc_mut() {
                    doc.push_history("Clone Stamp");
                }
            }
        }
        ToolId::PaintBucket => {
            if primary_pressed || secondary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let sx = c[0].floor() as i32;
                    let sy = c[1].floor() as i32;
                    let col = if secondary_pressed { app.secondary_color } else { app.primary_color };
                    let tol = app.tool_settings.tolerance;
                    let fmode = app.tool_settings.flood_mode;
                    let blend = app.tool_settings.alpha_blending;
                    if let Some(doc) = app.active_doc_mut() {
                        if sx >= 0 && sy >= 0 && sx < doc.width as i32 && sy < doc.height as i32 {
                            let sel = doc.selection.clone();
                            let dirty = fill::paint_bucket_fill(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                sx as u32,
                                sy as u32,
                                col,
                                tol,
                                fmode,
                                blend,
                            );
                            if !dirty.is_empty() {
                                doc.active_layer_mut().mark_modified();
                                doc.mark_dirty_rect(dirty);
                                doc.push_history("Paint Bucket");
                            }
                        }
                    }
                }
            }
        }
        ToolId::MagicWand => {
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let sx = c[0].floor() as i32;
                    let sy = c[1].floor() as i32;
                    let tol = app.tool_settings.tolerance;
                    let fmode = app.tool_settings.flood_mode;
                    let cmode = app.tool_settings.selection_mode;
                    if let Some(doc) = app.active_doc_mut() {
                        if sx >= 0 && sy >= 0 && sx < doc.width as i32 && sy < doc.height as i32 {
                            let surf = doc.active_layer_ref().surface.clone();
                            fill::magic_wand_select(&surf, &mut doc.selection, sx as u32, sy as u32, tol, fmode, cmode);
                            doc.push_history("Magic Wand");
                        }
                    }
                }
            }
        }
        ToolId::ColorPicker => {
            if primary_pressed || secondary_pressed || (resp.hovered() && (primary_down || secondary_down)) {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let sx = c[0].floor() as i32;
                    let sy = c[1].floor() as i32;
                    let sample_mode = app.tool_settings.picker_sample_mode;
                    let picked = app.active_doc().and_then(|doc| {
                        let surf = match sample_mode {
                            PickerSampleMode::Image => &doc.composite,
                            PickerSampleMode::Layer => &doc.active_layer_ref().surface,
                        };
                        surf.get_pixel_checked(sx, sy).map(ColorRgba::from_array)
                    });
                    if let Some(col) = picked {
                        if secondary_pressed || secondary_down {
                            app.secondary_color = col;
                        } else {
                            app.primary_color = col;
                        }
                    }
                }
            }
            if (primary_released || secondary_released) && app.tool_settings.picker_switch_back {
                if let Some(prev) = app.previous_tool {
                    app.active_tool = prev;
                }
            }
        }
        ToolId::RectSelect | ToolId::EllipseSelect => {
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    app.drag_start_canvas = Some(c);
                    app.drag_cur_canvas = Some(c);
                }
            } else if primary_down && app.drag_start_canvas.is_some() {
                if let Some(p) = pointer {
                    let mut c = s2c(p);
                    if shift {
                        let s = app.drag_start_canvas.unwrap();
                        let dx = c[0] - s[0];
                        let dy = c[1] - s[1];
                        let side = dx.abs().max(dy.abs());
                        c = [s[0] + side * dx.signum(), s[1] + side * dy.signum()];
                    }
                    app.drag_cur_canvas = Some(c);
                }
            } else if app.drag_start_canvas.is_some() && !primary_down {
                let s = app.drag_start_canvas.take().unwrap();
                let e = app.drag_cur_canvas.take().unwrap_or(s);
                let rect = IntRect::from_min_max(
                    s[0].round() as i32,
                    s[1].round() as i32,
                    e[0].round() as i32,
                    e[1].round() as i32,
                );
                let mode = app.tool_settings.selection_mode;
                let tool = app.active_tool;
                if let Some(doc) = app.active_doc_mut() {
                    if rect.w < 2 && rect.h < 2 {
                        doc.selection.clear();
                        doc.push_history("Deselect");
                    } else {
                        if tool == ToolId::RectSelect {
                            doc.selection.select_rect(rect, mode);
                            doc.push_history("Rectangle Select");
                        } else {
                            doc.selection.select_ellipse(rect, mode);
                            doc.push_history("Ellipse Select");
                        }
                    }
                }
            }
        }
        ToolId::LassoSelect => {
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    app.lasso_points.clear();
                    app.lasso_points.push((c[0], c[1]));
                }
            } else if primary_down && !app.lasso_points.is_empty() {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    if let Some(&last) = app.lasso_points.last() {
                        if (c[0] - last.0).hypot(c[1] - last.1) >= 2.0 {
                            app.lasso_points.push((c[0], c[1]));
                        }
                    }
                }
            } else if !app.lasso_points.is_empty() && !primary_down {
                let pts = std::mem::take(&mut app.lasso_points);
                let mode = app.tool_settings.selection_mode;
                if let Some(doc) = app.active_doc_mut() {
                    if pts.len() >= 3 {
                        doc.selection.select_polygon(&pts, mode);
                        doc.push_history("Lasso Select");
                    } else {
                        doc.selection.clear();
                    }
                }
            }
        }
        ToolId::MoveSelection => {
            if primary_pressed {
                if let Some(p) = pointer {
                    app.drag_start_canvas = Some(s2c(p));
                    app.move_sel_accum = [0.0, 0.0];
                }
            } else if primary_down && app.drag_start_canvas.is_some() {
                if let Some(p) = pointer {
                    let cur = s2c(p);
                    let start = app.drag_start_canvas.unwrap();
                    let dx = (cur[0] - start[0] - app.move_sel_accum[0]).round() as i32;
                    let dy = (cur[1] - start[1] - app.move_sel_accum[1]).round() as i32;
                    if dx != 0 || dy != 0 {
                        app.move_sel_accum[0] += dx as f32;
                        app.move_sel_accum[1] += dy as f32;
                        if let Some(doc) = app.active_doc_mut() {
                            doc.selection.translate(dx, dy);
                        }
                    }
                }
            } else if app.drag_start_canvas.is_some() && !primary_down {
                app.drag_start_canvas = None;
                if app.move_sel_accum[0].abs() > 0.5 || app.move_sel_accum[1].abs() > 0.5 {
                    if let Some(doc) = app.active_doc_mut() {
                        doc.push_history("Move Selection");
                    }
                }
            }
        }
        ToolId::MoveSelectedPixels => {
            handle_move_selected_pixels(app, actions, pointer, primary_pressed, primary_down, s2c, c2s, zoom);
        }
        ToolId::Gradient => {
            handle_gradient_tool(app, actions, pointer, primary_pressed, secondary_pressed, primary_down, secondary_down, s2c, c2s);
        }
        ToolId::Shapes => {
            handle_shapes_tool(app, actions, pointer, primary_pressed, primary_down, shift, s2c, c2s);
        }
        ToolId::LineCurve => {
            handle_curve_tool(app, actions, pointer, primary_pressed, primary_down, s2c, c2s);
        }
        ToolId::Text => {
            handle_text_tool(ctx, app, actions, pointer, primary_pressed, primary_down, s2c, c2s);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_move_selected_pixels(
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    primary_down: bool,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) {
    if primary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        // If no floating session yet, lift selected pixels (or entire active layer) right now!
        if app.floating_pixels.is_none() {
            if let Some(doc) = app.active_doc_mut() {
                let (surf, bounds) = doc.extract_selected_surface(false);
                let backup = doc.active_layer_ref().surface.clone();
                let layer_idx = doc.active_layer;
                // Erase lifted area from base layer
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
                app.floating_pixels = Some(FloatingPixels {
                    pixels: surf,
                    orig_bounds: bounds,
                    center: [bounds.x as f32 + bounds.w as f32 * 0.5, bounds.y as f32 + bounds.h as f32 * 0.5],
                    size: [bounds.w as f32, bounds.h as f32],
                    angle: 0.0,
                    layer_backup: backup,
                    layer_index: layer_idx,
                    is_paste: false,
                });
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }

        if let Some(fp) = &app.floating_pixels {
            // Check corner handles first
            let corners = floating_corners_screen(fp, &c2s);
            let mut hit = None;
            for (idx, cp) in corners.iter().enumerate() {
                if p.distance(*cp) <= 10.0 {
                    hit = Some(DragHandle::Corner(idx));
                    break;
                }
            }
            if hit.is_none() {
                // Inside box = Move, outside = Rotate!
                let dx = c[0] - fp.center[0];
                let dy = c[1] - fp.center[1];
                let (sin_a, cos_a) = fp.angle.sin_cos();
                let lx = dx * cos_a + dy * sin_a;
                let ly = -dx * sin_a + dy * cos_a;
                if lx.abs() <= fp.size[0] * 0.5 + 8.0 / zoom && ly.abs() <= fp.size[1] * 0.5 + 8.0 / zoom {
                    hit = Some(DragHandle::Move);
                } else {
                    hit = Some(DragHandle::Rotate);
                }
            }
            app.active_handle = hit;
            app.drag_start_canvas = Some(c);
            app.drag_start_angle = (c[1] - fp.center[1]).atan2(c[0] - fp.center[0]) - fp.angle;
        }
    } else if primary_down {
        if let (Some(p), Some(handle), Some(start)) = (pointer, app.active_handle, app.drag_start_canvas) {
            let c = s2c(p);
            let mut changed = false;
            if let Some(fp) = &mut app.floating_pixels {
                match handle {
                    DragHandle::Move => {
                        let dx = c[0] - start[0];
                        let dy = c[1] - start[1];
                        fp.center[0] += dx;
                        fp.center[1] += dy;
                        app.drag_start_canvas = Some(c);
                        changed = true;
                    }
                    DragHandle::Rotate => {
                        let a = (c[1] - fp.center[1]).atan2(c[0] - fp.center[0]);
                        fp.angle = a - app.drag_start_angle;
                        changed = true;
                    }
                    DragHandle::Corner(_) => {
                        let dx = c[0] - fp.center[0];
                        let dy = c[1] - fp.center[1];
                        let (sin_a, cos_a) = fp.angle.sin_cos();
                        let lx = (dx * cos_a + dy * sin_a).abs() * 2.0;
                        let ly = (-dx * sin_a + dy * cos_a).abs() * 2.0;
                        fp.size[0] = lx.max(4.0);
                        fp.size[1] = ly.max(4.0);
                        changed = true;
                    }
                    _ => {}
                }
            }
            if changed {
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else if !primary_down {
        app.active_handle = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_gradient_tool(
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    secondary_down: bool,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
) {
    if primary_pressed || secondary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        // Check if dragging an existing gradient nub
        if let Some(g) = &app.interactive_gradient {
            if p.distance(c2s(g.start)) <= 12.0 {
                app.active_handle = Some(DragHandle::Point(0));
                return;
            }
            if p.distance(c2s(g.end)) <= 12.0 {
                app.active_handle = Some(DragHandle::Point(1));
                return;
            }
            // Clicking elsewhere commits previous gradient and starts a new one
            app.commit_interactive();
        }
        app.interactive_gradient = Some(InteractiveGradient {
            start: c,
            end: [c[0] + 1.0, c[1]],
            primary: app.primary_color,
            secondary: app.secondary_color,
            kind: app.tool_settings.gradient_kind,
            mode: app.tool_settings.gradient_mode,
            swapped: secondary_pressed,
        });
        app.active_handle = Some(DragHandle::Point(1));
        actions.push(AppAction::RefreshInteractiveOverlay);
    } else if primary_down || secondary_down {
        if let (Some(p), Some(DragHandle::Point(idx))) = (pointer, app.active_handle) {
            let c = s2c(p);
            if let Some(g) = &mut app.interactive_gradient {
                if idx == 0 {
                    g.start = c;
                } else {
                    g.end = c;
                }
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else {
        app.active_handle = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_shapes_tool(
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    primary_down: bool,
    shift: bool,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
) {
    if primary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        if let Some(sh) = &app.interactive_shape {
            let corners = [
                [sh.rect[0], sh.rect[1]],
                [sh.rect[2], sh.rect[1]],
                [sh.rect[2], sh.rect[3]],
                [sh.rect[0], sh.rect[3]],
            ];
            for (i, pt) in corners.iter().enumerate() {
                if p.distance(c2s(*pt)) <= 10.0 {
                    app.active_handle = Some(DragHandle::Corner(i));
                    app.drag_start_canvas = Some(c);
                    return;
                }
            }
            let min_x = sh.rect[0].min(sh.rect[2]);
            let max_x = sh.rect[0].max(sh.rect[2]);
            let min_y = sh.rect[1].min(sh.rect[3]);
            let max_y = sh.rect[1].max(sh.rect[3]);
            if c[0] >= min_x && c[0] <= max_x && c[1] >= min_y && c[1] <= max_y {
                app.active_handle = Some(DragHandle::Move);
                app.drag_start_canvas = Some(c);
                return;
            }
            app.commit_interactive();
        }
        app.interactive_shape = Some(InteractiveShape {
            rect: [c[0], c[1], c[0] + 1.0, c[1] + 1.0],
            kind: app.tool_settings.shape_kind,
            draw_mode: app.tool_settings.shape_draw_mode,
            stroke_color: app.primary_color,
            fill_color: app.secondary_color,
            stroke_width: app.tool_settings.brush_width,
            corner_radius: app.tool_settings.corner_radius,
            antialiasing: app.tool_settings.antialiasing,
        });
        app.active_handle = Some(DragHandle::Corner(2));
        app.drag_start_canvas = Some(c);
        actions.push(AppAction::RefreshInteractiveOverlay);
    } else if primary_down {
        if let (Some(p), Some(handle)) = (pointer, app.active_handle) {
            let mut c = s2c(p);
            if let Some(sh) = &mut app.interactive_shape {
                match handle {
                    DragHandle::Move => {
                        if let Some(prev) = app.drag_start_canvas {
                            let dx = c[0] - prev[0];
                            let dy = c[1] - prev[1];
                            sh.rect[0] += dx;
                            sh.rect[1] += dy;
                            sh.rect[2] += dx;
                            sh.rect[3] += dy;
                            app.drag_start_canvas = Some(c);
                        }
                    }
                    DragHandle::Corner(i) => {
                        if shift && i == 2 {
                            let dx = c[0] - sh.rect[0];
                            let dy = c[1] - sh.rect[1];
                            let side = dx.abs().max(dy.abs());
                            c = [sh.rect[0] + side * dx.signum(), sh.rect[1] + side * dy.signum()];
                        }
                        match i {
                            0 => {
                                sh.rect[0] = c[0];
                                sh.rect[1] = c[1];
                            }
                            1 => {
                                sh.rect[2] = c[0];
                                sh.rect[1] = c[1];
                            }
                            2 => {
                                sh.rect[2] = c[0];
                                sh.rect[3] = c[1];
                            }
                            _ => {
                                sh.rect[0] = c[0];
                                sh.rect[3] = c[1];
                            }
                        }
                    }
                    _ => {}
                }
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else {
        app.active_handle = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_curve_tool(
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    primary_down: bool,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
) {
    if primary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        if let Some(cv) = &app.interactive_curve {
            for (i, pt) in cv.pts.iter().enumerate() {
                if p.distance(c2s(*pt)) <= 12.0 {
                    app.active_handle = Some(DragHandle::Point(i));
                    return;
                }
            }
            app.commit_interactive();
        }
        app.interactive_curve = Some(InteractiveCurve {
            pts: [c, c, c, c],
            color: app.primary_color,
            width: app.tool_settings.brush_width,
            dash: app.tool_settings.dash_style,
            arrow_start: app.tool_settings.arrow_start,
            arrow_end: app.tool_settings.arrow_end,
            antialiasing: app.tool_settings.antialiasing,
        });
        app.active_handle = Some(DragHandle::Point(99)); // Initial straight-line drag
        actions.push(AppAction::RefreshInteractiveOverlay);
    } else if primary_down {
        if let (Some(p), Some(DragHandle::Point(idx))) = (pointer, app.active_handle) {
            let c = s2c(p);
            if let Some(cv) = &mut app.interactive_curve {
                if idx == 99 {
                    let s = cv.pts[0];
                    cv.pts[3] = c;
                    cv.pts[1] = [s[0] + (c[0] - s[0]) * 0.333, s[1] + (c[1] - s[1]) * 0.333];
                    cv.pts[2] = [s[0] + (c[0] - s[0]) * 0.667, s[1] + (c[1] - s[1]) * 0.667];
                } else if idx < 4 {
                    cv.pts[idx] = c;
                }
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else {
        app.active_handle = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_text_tool(
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    primary_down: bool,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
) {
    if primary_pressed {
        if let Some(p) = pointer {
            let c = s2c(p);
            if let Some(txt) = &app.interactive_text {
                let nub = c2s([txt.pos[0] - 10.0, txt.pos[1] - 10.0]);
                if p.distance(nub) <= 14.0 {
                    app.active_handle = Some(DragHandle::Move);
                    app.drag_start_canvas = Some(c);
                    return;
                }
                app.commit_interactive();
            }
            app.interactive_text = Some(InteractiveText {
                pos: c,
                text: String::new(),
                color: app.primary_color,
            });
            actions.push(AppAction::RefreshInteractiveOverlay);
        }
    } else if primary_down && app.active_handle == Some(DragHandle::Move) {
        if let (Some(p), Some(prev)) = (pointer, app.drag_start_canvas) {
            let c = s2c(p);
            if let Some(txt) = &mut app.interactive_text {
                txt.pos[0] += c[0] - prev[0];
                txt.pos[1] += c[1] - prev[1];
                app.drag_start_canvas = Some(c);
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else if !primary_down {
        app.active_handle = None;
    }

    // Capture typed characters directly when interactive text is active and no egui widget has focus
    if app.interactive_text.is_some() && !ctx.wants_keyboard_input() {
        let mut changed = false;
        ctx.input(|i| {
            for ev in &i.events {
                match ev {
                    egui::Event::Text(s) => {
                        if let Some(t) = &mut app.interactive_text {
                            t.text.push_str(s);
                            changed = true;
                        }
                    }
                    egui::Event::Key {
                        key: Key::Backspace,
                        pressed: true,
                        ..
                    } => {
                        if let Some(t) = &mut app.interactive_text {
                            t.text.pop();
                            changed = true;
                        }
                    }
                    egui::Event::Key {
                        key: Key::Enter,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        if modifiers.shift {
                            if let Some(t) = &mut app.interactive_text {
                                t.text.push('\n');
                                changed = true;
                            }
                        }
                    }
                    _ => {}
                }
            }
        });
        if changed {
            actions.push(AppAction::RefreshInteractiveOverlay);
        }
    }
}

fn floating_corners_screen(fp: &FloatingPixels, c2s: &impl Fn([f32; 2]) -> Pos2) -> [Pos2; 4] {
    let hw = fp.size[0] * 0.5;
    let hh = fp.size[1] * 0.5;
    let (s, c) = fp.angle.sin_cos();
    let local = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    let mut out = [Pos2::ZERO; 4];
    for (i, (lx, ly)) in local.iter().enumerate() {
        out[i] = c2s([fp.center[0] + lx * c - ly * s, fp.center[1] + lx * s + ly * c]);
    }
    out
}

fn draw_nub(painter: &Painter, pos: Pos2, accent: Color32) {
    painter.circle_filled(pos, 5.5, Color32::WHITE);
    painter.circle_stroke(pos, 5.5, Stroke::new(1.8, Color32::BLACK));
    painter.circle_filled(pos, 2.5, accent);
}

#[allow(clippy::too_many_arguments)]
fn draw_tool_overlays(
    ctx: &egui::Context,
    painter: &Painter,
    app: &PaintItApp,
    pointer_pos: Option<Pos2>,
    view_rect: Rect,
    c2s: impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) {
    // 1. Live brush circle cursor
    if matches!(
        app.active_tool,
        ToolId::Paintbrush | ToolId::Eraser | ToolId::CloneStamp | ToolId::Recolor
    ) {
        if let Some(p) = pointer_pos {
            if view_rect.contains(p) {
                let r = (app.tool_settings.brush_width * 0.5 * zoom).max(2.0);
                painter.circle_stroke(p, r, Stroke::new(1.5, Color32::BLACK));
                painter.circle_stroke(p, (r - 1.0).max(1.0), Stroke::new(1.0, Color32::WHITE));
            }
        }
    }

    // Clone stamp source anchor reticle
    if app.active_tool == ToolId::CloneStamp {
        if let Some(anchor) = app.clone_anchor {
            let sp = c2s(anchor);
            painter.circle_stroke(sp, 7.0, Stroke::new(1.5, TPX_EMERALD));
            painter.line_segment([pos2(sp.x - 10.0, sp.y), pos2(sp.x + 10.0, sp.y)], Stroke::new(1.2, TPX_EMERALD));
            painter.line_segment([pos2(sp.x, sp.y - 10.0), pos2(sp.x, sp.y + 10.0)], Stroke::new(1.2, TPX_EMERALD));
        }
    }

    // 2. Selection drag rubberband
    if let (Some(s), Some(e)) = (app.drag_start_canvas, app.drag_cur_canvas) {
        if app.active_tool == ToolId::RectSelect {
            let r = Rect::from_two_pos(c2s(s), c2s(e));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(30, 238, 118, 30));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, TPX_EMERALD), egui::StrokeKind::Middle);
        } else if app.active_tool == ToolId::EllipseSelect {
            let r = Rect::from_two_pos(c2s(s), c2s(e));
            let c = r.center();
            let rx = r.width() * 0.5;
            let ry = r.height() * 0.5;
            let pts: Vec<Pos2> = (0..48)
                .map(|i| {
                    let a = i as f32 * 2.0 * PI / 48.0;
                    pos2(c.x + a.cos() * rx, c.y + a.sin() * ry)
                })
                .collect();
            painter.add(Shape::closed_line(pts, Stroke::new(1.5, TPX_EMERALD)));
        }
    }
    if !app.lasso_points.is_empty() {
        let pts: Vec<Pos2> = app.lasso_points.iter().map(|&(x, y)| c2s([x, y])).collect();
        painter.add(Shape::line(pts, Stroke::new(1.5, TPX_EMERALD)));
    }

    // 3. Floating Pixels Transform Box
    if let Some(fp) = &app.floating_pixels {
        let corners = floating_corners_screen(fp, &c2s);
        painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(1.5, TPX_EMERALD)));
        for cp in corners {
            draw_nub(painter, cp, TPX_EMERALD);
        }
    }

    // 4. Interactive Shape Box
    if let Some(sh) = &app.interactive_shape {
        let corners = [
            c2s([sh.rect[0], sh.rect[1]]),
            c2s([sh.rect[2], sh.rect[1]]),
            c2s([sh.rect[2], sh.rect[3]]),
            c2s([sh.rect[0], sh.rect[3]]),
        ];
        painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(1.2, TPX_MINT)));
        for cp in corners {
            draw_nub(painter, cp, TPX_MINT);
        }
    }

    // 5. Interactive Cubic Bézier Curve Nubs
    if let Some(cv) = &app.interactive_curve {
        let p0 = c2s(cv.pts[0]);
        let p1 = c2s(cv.pts[1]);
        let p2 = c2s(cv.pts[2]);
        let p3 = c2s(cv.pts[3]);
        painter.line_segment([p0, p1], Stroke::new(1.0, Color32::from_rgba_unmultiplied(73, 236, 193, 150)));
        painter.line_segment([p3, p2], Stroke::new(1.0, Color32::from_rgba_unmultiplied(73, 236, 193, 150)));
        // Light guide polyline
        let guide: Vec<Pos2> = (0..=24).map(|i| c2s(eval_cubic_bezier(cv.pts, i as f32 / 24.0))).collect();
        painter.add(Shape::line(guide, Stroke::new(1.0, Color32::from_rgba_unmultiplied(30, 238, 118, 130))));
        for (i, sp) in [p0, p1, p2, p3].into_iter().enumerate() {
            draw_nub(painter, sp, if i == 0 || i == 3 { TPX_EMERALD } else { TPX_MINT });
        }
    }

    // 6. Interactive Gradient Nubs
    if let Some(g) = &app.interactive_gradient {
        let a = c2s(g.start);
        let b = c2s(g.end);
        painter.line_segment([a, b], Stroke::new(1.5, Color32::BLACK));
        painter.line_segment([a, b], Stroke::new(1.0, Color32::WHITE));
        draw_nub(painter, a, TPX_EMERALD);
        draw_nub(painter, b, TPX_MINT);
    }

    // 7. Interactive Text Anchor & Blinking Caret
    if let Some(t) = &app.interactive_text {
        let nub = c2s([t.pos[0] - 10.0, t.pos[1] - 10.0]);
        draw_nub(painter, nub, TPX_EMERALD);
        let blink = (ctx.input(|i| i.time) * 2.0) as i64 % 2 == 0;
        if blink {
            let p_top = c2s(t.pos);
            let p_bot = c2s([t.pos[0], t.pos[1] + app.tool_settings.font_size]);
            painter.line_segment([p_top, p_bot], Stroke::new(2.0, TPX_EMERALD));
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(350));
    }
}

fn render_status_bar(ctx: &egui::Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    egui::TopBottomPanel::bottom("paintit_status_bar")
        .exact_height(26.0)
        .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(8, 3)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Toast or Tool Hint
                if let Some((msg, until)) = &app.toast {
                    if ctx.input(|i| i.time) < *until {
                        ui.label(RichText::new(msg).strong().color(TPX_EMERALD).size(11.5));
                    } else {
                        ui.label(RichText::new(app.active_tool.status_hint()).weak().size(11.5));
                    }
                } else {
                    ui.label(RichText::new(app.active_tool.status_hint()).weak().size(11.5));
                }

                let cursor_canvas = app.cursor_canvas_pos;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(doc) = app.active_doc_mut() {
                        if ui.small_button("Fit").on_hover_text("Fit to Window (Ctrl+B)").clicked() {
                            actions.push(AppAction::ZoomFit);
                        }
                        if ui.small_button("100%").on_hover_text("Actual Size (Ctrl+0)").clicked() {
                            actions.push(AppAction::Zoom100);
                        }
                        let mut zoom_pct = (doc.viewport.zoom * 100.0).round();
                        if ui
                            .add(
                                egui::Slider::new(&mut zoom_pct, 5.0..=3200.0)
                                    .logarithmic(true)
                                    .show_value(false),
                            )
                            .changed()
                        {
                            doc.viewport.zoom = zoom_pct / 100.0;
                        }
                        ui.label(RichText::new(format!("{:.0}%", doc.viewport.zoom * 100.0)).monospace().size(11.5));
                        ui.separator();

                        // Canvas size
                        ui.label(
                            RichText::new(format!("{} × {} px", doc.width, doc.height))
                                .monospace()
                                .size(11.5),
                        );
                        ui.separator();

                        // Selection size if active
                        if let Some(b) = doc.selection.bounds {
                            ui.label(
                                RichText::new(format!("Sel: {} × {}", b.w, b.h))
                                    .monospace()
                                    .color(TPX_MINT)
                                    .size(11.5),
                            );
                            ui.separator();
                        }

                        // Live Cursor X, Y + pixel color under cursor
                        if let Some([cx, cy]) = cursor_canvas {
                            let ix = cx.floor() as i32;
                            let iy = cy.floor() as i32;
                            if let Some(px) = doc.composite.get_pixel_checked(ix, iy) {
                                let c = ColorRgba::from_array(px);
                                ui.label(
                                    RichText::new(format!("#{}", c.to_hex()))
                                        .monospace()
                                        .size(11.0),
                                );
                                let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                ui.painter().rect_filled(r, 2.0, c.to_egui_opaque());
                                ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside);
                            }
                            ui.label(
                                RichText::new(format!("{ix}, {iy}"))
                                    .monospace()
                                    .size(11.5),
                            );
                        }
                    }
                });
            });
        });
}

/// Helper to build an overlay Surface for active interactive tools.
pub fn build_interactive_overlay(app: &PaintItApp) -> Option<FloatingOverlay> {
    let doc = app.active_doc()?;
    let target = doc.active_layer;

    if let Some(fp) = &app.floating_pixels {
        let mut surf = Surface::new(doc.width, doc.height);
        fp.render_into(&mut surf);
        return Some(FloatingOverlay {
            target_layer_index: fp.layer_index,
            replace_layer: false,
            surface: surf,
        });
    }

    if let Some(g) = &app.interactive_gradient {
        let base = &doc.active_layer_ref().surface;
        let mut out = Surface::new(doc.width, doc.height);
        crate::tools::gradient::render_gradient(base, &mut out, &doc.selection, g);
        return Some(FloatingOverlay {
            target_layer_index: target,
            replace_layer: true,
            surface: out,
        });
    }

    if let Some(sh) = &app.interactive_shape {
        let mut surf = Surface::new(doc.width, doc.height);
        crate::tools::shapes::render_shape(&mut surf, &doc.selection, sh);
        return Some(FloatingOverlay {
            target_layer_index: target,
            replace_layer: false,
            surface: surf,
        });
    }

    if let Some(cv) = &app.interactive_curve {
        let mut surf = Surface::new(doc.width, doc.height);
        crate::tools::shapes::render_curve(&mut surf, &doc.selection, cv);
        return Some(FloatingOverlay {
            target_layer_index: target,
            replace_layer: false,
            surface: surf,
        });
    }

    if let Some(txt) = &app.interactive_text {
        let mut surf = Surface::new(doc.width, doc.height);
        crate::tools::text::render_text(
            &mut surf,
            &doc.selection,
            &txt.text,
            txt.pos,
            app.primary_color,
            &app.tool_settings.font_family,
            app.tool_settings.font_size,
            app.tool_settings.font_bold,
            app.tool_settings.font_italic,
            app.tool_settings.font_underline,
            app.tool_settings.text_align,
            app.tool_settings.antialiasing,
        );
        return Some(FloatingOverlay {
            target_layer_index: target,
            replace_layer: false,
            surface: surf,
        });
    }

    None
}
