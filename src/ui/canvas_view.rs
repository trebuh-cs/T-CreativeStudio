use std::f32::consts::PI;

use egui::{
    pos2, vec2, Align, Color32, CursorIcon, Key, Layout, Painter, PointerButton, Pos2, Rect,
    RichText, Sense, Shape, Stroke, Ui,
};

use crate::app::{AppAction, DragHandle, PaintItApp};
use crate::engine::{
    ColorRgba, FloatingOverlay, Guide, GuideAxis, IntRect, Layer, LayerKind, SelectionCombineMode,
    Surface,
};
use crate::tools::{
    apply_box_corner_drag, apply_box_edge_drag, apply_box_rotate_around_pivot,
    brushes::{self, StrokeContext},
    fill, raster, retouch,
    shapes::{eval_cubic_bezier, spline4_to_bezier},
    snap_angle_15deg, BooleanOp, BrushPreset, FloatingPixels, FloatingSelection, FloodMode,
    InteractiveCurve, InteractiveGradient, InteractiveShape, InteractiveText, LogoNode, PenNode,
    PickerAfterClick, PickerSampleMode, RecolorSamplingMode, SelectionConstraint, ShapeDrawMode,
    SymmetryMode, ToolId, VectorEditMode, VectorLayerData,
};

use super::{draw_checkerboard_tiled, TPX_EMERALD, TPX_MINT};

const RULER_SIZE: f32 = 22.0;

pub fn render_canvas_and_status(
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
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
                ui.image((tex.id(), vec2(156.0, 156.0)));
            }
            ui.add_space(12.0);
            ui.label(RichText::new("T-CreativeStudio").size(32.0).strong().color(TPX_EMERALD));
            ui.label(RichText::new("Super-fast native studio for Painting, SVG Logos & Animation · Powered by TPX").weak());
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
            ui.label(RichText::new("Drag & drop any PNG, JPG, WebP, PSD, SVG, .tcs or .pit file onto this window!").weak().size(11.5));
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

    // Smooth animated fit-to-window on request
    let is_first_frames = app.frame_count <= 2;
    if let Some(doc) = app.active_doc_mut() {
        if doc.viewport.fit_requested && view_rect.width() > 40.0 && view_rect.height() > 40.0 {
            let pad = 48.0;
            let zx = (view_rect.width() - pad) / doc.width.max(1) as f32;
            let zy = (view_rect.height() - pad) / doc.height.max(1) as f32;
            let target_z = zx.min(zy).clamp(0.05, 16.0);
            if is_first_frames {
                doc.viewport.zoom = target_z;
                doc.viewport.pan = [0.0, 0.0];
            } else {
                doc.viewport.animate_to(target_z, [0.0, 0.0]);
            }
            doc.viewport.fit_requested = false;
        }
    }

    let response = ui.allocate_rect(view_rect, Sense::click_and_drag());
    app.last_viewport_size = [view_rect.width().max(1.0), view_rect.height().max(1.0)];
    let painter = ui.painter_at(view_rect);

    let (doc_id, doc_w, doc_h, zoom, pan, seamless_tile, quick_mask) = {
        let doc = app.active_doc().unwrap();
        (
            doc.id,
            doc.width,
            doc.height,
            doc.viewport.zoom,
            doc.viewport.pan,
            doc.seamless_tile_mode,
            doc.quick_mask_mode,
        )
    };

    let canvas_w = doc_w as f32 * zoom;
    let canvas_h = doc_h as f32 * zoom;
    let center = view_rect.center() + vec2(pan[0], pan[1]);
    let canvas_rect = Rect::from_center_size(center, vec2(canvas_w, canvas_h));

    // Precompute active 3D paint plane transform so 2D tools can ray-map strokes pixel-accurately onto moved/tilted/zoomed 3D planes!
    let paint_plane_3d = if !app.edit_focus_3d {
        app.active_paint_plane_3d_transform()
    } else {
        None
    };
    let aspect_2d = doc_w as f32 / doc_h.max(1) as f32;
    let scene_3d_cam_snapshot = if paint_plane_3d.is_some() {
        Some(app.scene_3d.camera.clone())
    } else {
        None
    };

    let screen_to_canvas = |p: Pos2| -> [f32; 2] {
        let raw_x = (p.x - canvas_rect.min.x) / zoom;
        let raw_y = (p.y - canvas_rect.min.y) / zoom;
        if let (Some((pos3, rot3, scl3, flat_locked)), Some(cam)) = (&paint_plane_3d, &scene_3d_cam_snapshot) {
            if !cam.is_front_default() || !flat_locked {
                let nx = raw_x / doc_w.max(1) as f32;
                let ny = raw_y / doc_h.max(1) as f32;
                if let Some((_, uv)) = crate::studio3d::raycast_plane_uv_cam(
                    cam,
                    nx,
                    ny,
                    aspect_2d,
                    *pos3,
                    *rot3,
                    *scl3,
                    *flat_locked,
                ) {
                    return [uv[0] * doc_w as f32, uv[1] * doc_h as f32];
                }
                // Cursor missed the moved/tilted 3D plane: return off-canvas sentinel so painting doesn't streak random pixels!
                return [-1.0e6, -1.0e6];
            }
        }
        [raw_x, raw_y]
    };
    let canvas_to_screen = |c: [f32; 2]| -> Pos2 {
        if let (Some((pos3, rot3, scl3, flat_locked)), Some(cam)) = (&paint_plane_3d, &scene_3d_cam_snapshot) {
            if !cam.is_front_default() || !flat_locked {
                let uv = [c[0] / doc_w.max(1) as f32, c[1] / doc_h.max(1) as f32];
                if let Some((nx, ny)) = crate::studio3d::project_plane_uv_to_norm(
                    cam,
                    uv,
                    aspect_2d,
                    *pos3,
                    *rot3,
                    *scl3,
                    *flat_locked,
                ) {
                    return pos2(
                        canvas_rect.min.x + nx * doc_w as f32 * zoom,
                        canvas_rect.min.y + ny * doc_h as f32 * zoom,
                    );
                }
            }
        }
        pos2(canvas_rect.min.x + c[0] * zoom, canvas_rect.min.y + c[1] * zoom)
    };

    // Drop shadow + GPU-tiled checkerboard (2 triangles!) + GPU composite texture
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
        // Feature #12: Seamless 3x3 Wrap-Around Tile Mode surrounding preview!
        if seamless_tile {
            let tile_tint = Color32::from_rgba_unmultiplied(255, 255, 255, 175);
            for ty in -1..=1 {
                for tx in -1..=1 {
                    if tx == 0 && ty == 0 {
                        continue;
                    }
                    let tr = canvas_rect.translate(vec2(tx as f32 * canvas_w, ty as f32 * canvas_h));
                    if tr.intersects(view_rect) {
                        painter.image(
                            tex.id(),
                            tr,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            tile_tint,
                        );
                    }
                }
            }
        }
        painter.image(
            tex.id(),
            canvas_rect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }

    // Feature #10: Quick Mask ruby-red overlay!
    if quick_mask {
        if let Some(qtex) = &app.quick_mask_tex {
            painter.image(
                qtex.id(),
                canvas_rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    painter.rect_stroke(
        canvas_rect,
        0.0,
        Stroke::new(
            if seamless_tile { 1.6 } else { 1.0 },
            if seamless_tile { TPX_MINT } else { Color32::from_gray(95) },
        ),
        egui::StrokeKind::Outside,
    );

    // Optional Pixel Grid at >= 400% zoom
    if app.config.show_pixel_grid && zoom >= 4.0 {
        draw_pixel_grid(&painter, view_rect, canvas_rect, doc_w, doc_h, zoom);
    }
    app.last_canvas_screen_rect = Some(canvas_rect);

    // Symmetry Axis Overlay when Symmetry mode is active on Paintbrush/Eraser!
    if matches!(app.active_tool, ToolId::Paintbrush | ToolId::Eraser)
        && app.tool_settings.symmetry != SymmetryMode::Off
    {
        draw_symmetry_axes(
            &painter,
            doc_w as f32,
            doc_h as f32,
            app.tool_settings.symmetry,
            app.tool_settings.symmetry_radial_axes,
            &canvas_to_screen,
        );
    }

    // Draggable User Guides (Feature #10)
    {
        let doc = app.active_doc().unwrap();
        if doc.show_guides {
            let guide_col = Color32::from_rgba_unmultiplied(73, 236, 193, 185);
            for g in &doc.guides {
                match g.axis {
                    GuideAxis::Horizontal => {
                        let sy = canvas_to_screen([0.0, g.pos]).y;
                        painter.line_segment([pos2(view_rect.min.x, sy), pos2(view_rect.max.x, sy)], Stroke::new(1.1, guide_col));
                    }
                    GuideAxis::Vertical => {
                        let sx = canvas_to_screen([g.pos, 0.0]).x;
                        painter.line_segment([pos2(sx, view_rect.min.y), pos2(sx, view_rect.max.y)], Stroke::new(1.1, guide_col));
                    }
                }
            }
        }
    }

    // Live Smart-Snap Flash Lines!
    if let Some(sx_c) = app.active_snap_lines.0 {
        let sx = canvas_to_screen([sx_c, 0.0]).x;
        painter.line_segment([pos2(sx, view_rect.min.y), pos2(sx, view_rect.max.y)], Stroke::new(1.5, TPX_EMERALD));
    }
    if let Some(sy_c) = app.active_snap_lines.1 {
        let sy = canvas_to_screen([0.0, sy_c]).y;
        painter.line_segment([pos2(view_rect.min.x, sy), pos2(view_rect.max.x, sy)], Stroke::new(1.5, TPX_EMERALD));
    }

    // Animated Marching Ants Selection Outline
    {
        let doc = app.active_doc().unwrap();
        if !doc.selection.outline_segments.is_empty() {
            let phase = (ctx.input(|i| i.time) * 14.0) as f32;
            draw_marching_ants(&painter, &doc.selection.outline_segments, &canvas_to_screen, phase);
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

    // Feature #12: Draggable Split-Screen Before/After Divider on Canvas!
    let mut split_consumed_drag = false;
    if let Some(ed) = &mut app.effect_dialog {
        if ed.split_preview {
            let split_sx = canvas_to_screen([doc_w as f32 * ed.split_ratio, 0.0]).x;
            painter.line_segment(
                [pos2(split_sx, canvas_rect.min.y), pos2(split_sx, canvas_rect.max.y)],
                Stroke::new(2.0, TPX_EMERALD),
            );
            let handle_center = pos2(split_sx, canvas_rect.center().y.clamp(view_rect.min.y + 30.0, view_rect.max.y - 30.0));
            painter.circle_filled(handle_center, 11.0, Color32::from_rgb(22, 74, 46));
            painter.circle_stroke(handle_center, 11.0, Stroke::new(1.8, TPX_EMERALD));
            painter.text(handle_center, egui::Align2::CENTER_CENTER, "<>", egui::FontId::proportional(10.0), Color32::WHITE);

            // Before / After badges
            let badge_y = (canvas_rect.min.y + 14.0).max(view_rect.min.y + 14.0);
            painter.text(pos2(split_sx - 10.0, badge_y), egui::Align2::RIGHT_CENTER, "BEFORE", egui::FontId::proportional(10.5), Color32::WHITE);
            painter.text(pos2(split_sx + 10.0, badge_y), egui::Align2::LEFT_CENTER, "AFTER", egui::FontId::proportional(10.5), TPX_EMERALD);

            let p_down = ctx.input(|i| i.pointer.primary_down());
            let p_pressed = ctx.input(|i| i.pointer.primary_pressed());
            if let Some(mp) = ctx.input(|i| i.pointer.interact_pos()) {
                if p_pressed && (mp.x - split_sx).abs() <= 14.0 && view_rect.contains(mp) {
                    app.dragging_split_preview = true;
                }
                if app.dragging_split_preview && p_down {
                    let c = screen_to_canvas(mp);
                    ed.split_ratio = (c[0] / doc_w.max(1) as f32).clamp(0.0, 1.0);
                    ed.dirty_preview = true;
                    split_consumed_drag = true;
                }
            }
            if !p_down {
                app.dragging_split_preview = false;
            }
        }
    }

    // Feature #10: Dragging Guides out from Rulers (top -> Horizontal, left -> Vertical)
    let mut guide_consumed = false;
    if show_rulers {
        let top_ruler = Rect::from_min_max(pos2(full_rect.min.x + RULER_SIZE, full_rect.min.y), pos2(full_rect.max.x, full_rect.min.y + RULER_SIZE));
        let left_ruler = Rect::from_min_max(pos2(full_rect.min.x, full_rect.min.y + RULER_SIZE), pos2(full_rect.min.x + RULER_SIZE, full_rect.max.y));
        let p_pressed = ctx.input(|i| i.pointer.primary_pressed());
        let p_down = ctx.input(|i| i.pointer.primary_down());
        if let Some(mp) = ctx.input(|i| i.pointer.interact_pos()) {
            if p_pressed {
                if top_ruler.contains(mp) {
                    app.dragging_guide = Some((GuideAxis::Horizontal, None));
                } else if left_ruler.contains(mp) {
                    app.dragging_guide = Some((GuideAxis::Vertical, None));
                }
            }
            if let Some((axis, existing_idx)) = app.dragging_guide {
                guide_consumed = true;
                let c = screen_to_canvas(mp);
                if p_down {
                    // Live preview of dragged guide
                    match axis {
                        GuideAxis::Horizontal => {
                            painter.line_segment([pos2(view_rect.min.x, mp.y), pos2(view_rect.max.x, mp.y)], Stroke::new(1.6, TPX_EMERALD));
                        }
                        GuideAxis::Vertical => {
                            painter.line_segment([pos2(mp.x, view_rect.min.y), pos2(mp.x, view_rect.max.y)], Stroke::new(1.6, TPX_EMERALD));
                        }
                    }
                } else {
                    // Released: commit guide if inside view_rect, else delete!
                    let inside = view_rect.contains(mp);
                    if let Some(doc) = app.active_doc_mut() {
                        let pos = match axis {
                            GuideAxis::Horizontal => c[1].round(),
                            GuideAxis::Vertical => c[0].round(),
                        };
                        if inside {
                            if let Some(i) = existing_idx {
                                if let Some(g) = doc.guides.get_mut(i) {
                                    g.pos = pos;
                                }
                            } else {
                                doc.guides.push(Guide { axis, pos });
                            }
                        } else if let Some(i) = existing_idx {
                            if i < doc.guides.len() {
                                doc.guides.remove(i);
                            }
                        }
                    }
                    app.dragging_guide = None;
                }
            }
        }
    }

    // Scroll-wheel:
    // - When 3D is toggled ON (on a doc with a visible 3D scene, NOT in Flat 2D Edit, without Ctrl), scroll dollies 3D Camera IN / OUT!
    // - Otherwise (2D mode, Flat 2D Edit, or Ctrl+Scroll), scroll zooms the 2D canvas anchored at cursor!
    if response.hovered() {
        let (scroll, ctrl_held) = ctx.input(|i| (i.smooth_scroll_delta.y, i.modifiers.ctrl || i.modifiers.command));
        if scroll.abs() > 0.1 {
            let has_vis_3d = app
                .active_doc()
                .map(|d| d.layers.iter().any(|l| l.is_scene3d() && l.visible))
                .unwrap_or(false);
            if app.show_3d_overlay && has_vis_3d && !app.flat_edit_2d && !ctrl_held {
                let factor = (1.0 - scroll * 0.0024).clamp(0.72, 1.38);
                app.scene_3d.camera.distance = (app.scene_3d.camera.distance * factor).clamp(0.6, 60.0);
                app.scene_3d.camera_view_overridden = true;
                app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
            } else {
                let factor = (1.0 + scroll * 0.0022).clamp(0.7, 1.45);
                if let Some(doc) = app.active_doc_mut() {
                    doc.viewport.target_zoom = None;
                    doc.viewport.target_pan = None;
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
    }

    // Middle mouse OR Space+drag panning
    let space_held = ctx.input(|i| i.key_down(Key::Space)) && app.interactive_text.is_none();
    let mid_drag = response.dragged_by(PointerButton::Middle);
    if !split_consumed_drag && !guide_consumed {
        if mid_drag || (space_held && response.dragged_by(PointerButton::Primary)) {
            let delta = response.drag_delta();
            if let Some(doc) = app.active_doc_mut() {
                doc.viewport.target_pan = None;
                doc.viewport.target_pan = None;
                doc.viewport.pan[0] += delta.x;
                doc.viewport.pan[1] += delta.y;
            }
        } else if !app.has_modal_dialog() && app.effect_dialog.is_none() {
            handle_tool_input(
                ctx,
                &response,
                app,
                actions,
                screen_to_canvas,
                canvas_to_screen,
                view_rect,
                zoom,
            );
        }
    }

    // Tool overlays, gizmos, handles, brush cursor
    draw_tool_overlays(
        ctx,
        &painter,
        app,
        pointer_pos,
        view_rect,
        &canvas_to_screen,
        zoom,
    );

    // Zero-Friction Floating Canvas Mode Pill (Top-Center of Viewport whenever 3D or Flat 2D Edit is active!)
    // Always shows in plain English whether your next click moves 3D gizmos OR paints on a 2D target, with 1-click switches!
    if app.show_3d_overlay || app.flat_edit_2d {
        let mode_pill_pos = pos2(view_rect.center().x, view_rect.min.y + 8.0);
        egui::Area::new(egui::Id::new("tcs_canvas_mode_pill"))
            .fixed_pos(mode_pill_pos)
            .pivot(egui::Align2::CENTER_TOP)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(15, 20, 24, 232))
                    .stroke(Stroke::new(
                        1.2,
                        if app.flat_edit_2d {
                            TPX_MINT
                        } else if app.edit_focus_3d {
                            Color32::from_rgb(205, 130, 255)
                        } else {
                            TPX_EMERALD
                        },
                    ))
                    .corner_radius(14.0)
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if app.flat_edit_2d {
                                let tgt = app.active_paint_target_name();
                                ui.label(
                                    RichText::new(format!("Flat 2D Edit: {tgt}"))
                                        .strong()
                                        .size(10.5)
                                        .color(TPX_MINT),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Back to 3D Space")
                                                .strong()
                                                .size(10.0)
                                                .color(Color32::from_rgb(12, 20, 16)),
                                        )
                                        .fill(Color32::from_rgb(205, 130, 255)),
                                    )
                                    .clicked()
                                {
                                    app.flat_edit_2d = false;
                                    app.edit_focus_3d = true;
                                    app.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                                }
                            } else if app.edit_focus_3d {
                                let target_lbl = if let Some(cid) = app.active_3d_clip_id {
                                    app.video_project
                                        .clips
                                        .iter()
                                        .find(|c| c.id == cid)
                                        .map(|c| c.name.clone())
                                        .unwrap_or_else(|| "Plane".into())
                                } else {
                                    app.scene_3d
                                        .selected_object()
                                        .map(|o| o.name.clone())
                                        .unwrap_or_else(|| "3D Scene".into())
                                };
                                ui.label(
                                    RichText::new(format!("3D Gizmo: {target_lbl}"))
                                        .strong()
                                        .size(10.5)
                                        .color(Color32::from_rgb(205, 130, 255)),
                                );
                                if ui
                                    .small_button(RichText::new("Paint 2D (B)").color(TPX_EMERALD))
                                    .on_hover_text("Paint directly onto the selected 2D Canvas / Image (auto ray-mapped in 3D!)")
                                    .clicked()
                                {
                                    actions.push(AppAction::SelectTool(ToolId::Paintbrush));
                                }
                                if ui
                                    .small_button(RichText::new("Edit Flat 2D").color(TPX_MINT))
                                    .on_hover_text("Temporarily view 2D Canvas flat & 1:1 full-screen for detailed drawing/selections")
                                    .clicked()
                                {
                                    app.flat_edit_2d = true;
                                    app.edit_focus_3d = false;
                                    app.focus_paintable_2d_target();
                                    app.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                                }
                            } else {
                                let tgt = app.active_paint_target_name();
                                ui.label(
                                    RichText::new(format!("Drawing on: {tgt} (3D Ray-Mapped)"))
                                        .strong()
                                        .size(10.5)
                                        .color(TPX_EMERALD),
                                );
                                if ui
                                    .small_button(RichText::new("3D Gizmo").color(Color32::from_rgb(205, 130, 255)))
                                    .on_hover_text("Switch back to 3D Move/Rotate/Scale Gizmos")
                                    .clicked()
                                {
                                    app.edit_focus_3d = true;
                                    app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                                }
                                if ui
                                    .small_button(RichText::new("Edit Flat 2D").color(TPX_MINT))
                                    .on_hover_text("Temporarily view 2D Canvas flat & 1:1 full-screen")
                                    .clicked()
                                {
                                    app.flat_edit_2d = true;
                                    app.last_unified_sync_key = (u64::MAX, u64::MAX, u64::MAX, false, false);
                                }
                            }
                        });
                    });
            });
    }

    // Animated Floating Toast Pill at bottom-center of canvas!
    draw_animated_toast(ctx, &painter, app, view_rect);

    // Rulers on top of edges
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

fn draw_symmetry_axes(
    painter: &Painter,
    w: f32,
    h: f32,
    mode: SymmetryMode,
    radial_axes: u32,
    c2s: &impl Fn([f32; 2]) -> Pos2,
) {
    let st = Stroke::new(1.2, Color32::from_rgba_unmultiplied(73, 236, 193, 145));
    match mode {
        SymmetryMode::Off => {}
        SymmetryMode::Vertical => {
            painter.line_segment([c2s([w * 0.5, 0.0]), c2s([w * 0.5, h])], st);
        }
        SymmetryMode::Horizontal => {
            painter.line_segment([c2s([0.0, h * 0.5]), c2s([w, h * 0.5])], st);
        }
        SymmetryMode::Quad => {
            painter.line_segment([c2s([w * 0.5, 0.0]), c2s([w * 0.5, h])], st);
            painter.line_segment([c2s([0.0, h * 0.5]), c2s([w, h * 0.5])], st);
        }
        SymmetryMode::Radial => {
            let n = radial_axes.clamp(3, 12);
            let cx = w * 0.5;
            let cy = h * 0.5;
            let rad = cx.hypot(cy);
            for i in 0..n {
                let a = i as f32 * 2.0 * PI / n as f32;
                painter.line_segment(
                    [c2s([cx, cy]), c2s([cx + a.cos() * rad, cy + a.sin() * rad])],
                    st,
                );
            }
            painter.circle_filled(c2s([cx, cy]), 3.5, TPX_MINT);
        }
    }
}

fn draw_animated_toast(ctx: &egui::Context, painter: &Painter, app: &PaintItApp, view_rect: Rect) {
    let Some((msg, start_t, end_t)) = &app.toast else {
        return;
    };
    let now = ctx.input(|i| i.time);
    if now >= *end_t {
        return;
    }
    let fade_in = ((now - *start_t) / 0.18).clamp(0.0, 1.0) as f32;
    let fade_out = ((*end_t - now) / 0.35).clamp(0.0, 1.0) as f32;
    let alpha = fade_in.min(fade_out);
    if alpha < 0.02 {
        return;
    }
    // Only request repaint during active fade-in or fade-out (sleeps while steady!)
    if fade_in < 0.99 || fade_out < 0.99 {
        ctx.request_repaint();
    } else {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }

    let slide_y = (1.0 - fade_in) * 14.0;
    let galley = painter.layout_no_wrap(
        msg.clone(),
        egui::FontId::proportional(12.0),
        Color32::from_rgba_unmultiplied(240, 250, 245, (alpha * 255.0) as u8),
    );
    let pill_size = galley.size() + vec2(22.0, 10.0);
    let pill_center = pos2(view_rect.center().x, view_rect.max.y - 24.0 + slide_y);
    let pill_rect = Rect::from_center_size(pill_center, pill_size);

    painter.rect_filled(
        pill_rect,
        14.0,
        Color32::from_rgba_unmultiplied(18, 36, 28, (alpha * 230.0) as u8),
    );
    painter.rect_stroke(
        pill_rect,
        14.0,
        Stroke::new(1.2, Color32::from_rgba_unmultiplied(30, 238, 118, (alpha * 220.0) as u8)),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        pill_rect.center() - galley.size() * 0.5,
        galley,
        Color32::WHITE,
    );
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
    let st = Stroke::new(1.0, Color32::from_rgba_unmultiplied(128, 138, 148, 70));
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
    c2s: &impl Fn([f32; 2]) -> Pos2,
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
        let len = dx.hypot(dy);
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
    let bg = if dark_mode { Color32::from_rgb(28, 32, 38) } else { Color32::from_rgb(228, 232, 236) };
    let fg = if dark_mode { Color32::from_rgb(160, 170, 182) } else { Color32::from_rgb(65, 72, 80) };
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
    painter.text(corner_rect.center(), egui::Align2::CENTER_CENTER, "px", egui::FontId::proportional(9.5), fg);

    let step_px = [1, 2, 5, 10, 25, 50, 100, 200, 500, 1000]
        .into_iter()
        .find(|&s| s as f32 * zoom >= 52.0)
        .unwrap_or(1000) as f32;

    let min_cx = ((top_rect.min.x - canvas_rect.min.x) / zoom / step_px).floor() * step_px;
    let max_cx = ((top_rect.max.x - canvas_rect.min.x) / zoom / step_px).ceil() * step_px;
    let mut cx = min_cx;
    while cx <= max_cx {
        let sx = canvas_rect.min.x + cx * zoom;
        if sx >= top_rect.min.x && sx <= top_rect.max.x {
            painter.line_segment([pos2(sx, top_rect.max.y - 8.0), pos2(sx, top_rect.max.y)], Stroke::new(1.0, fg));
            painter.text(pos2(sx + 2.0, top_rect.min.y + 2.0), egui::Align2::LEFT_TOP, format!("{:.0}", cx), egui::FontId::proportional(9.0), fg);
        }
        cx += step_px;
    }

    let min_cy = ((left_rect.min.y - canvas_rect.min.y) / zoom / step_px).floor() * step_px;
    let max_cy = ((left_rect.max.y - canvas_rect.min.y) / zoom / step_px).ceil() * step_px;
    let mut cy = min_cy;
    while cy <= max_cy {
        let sy = canvas_rect.min.y + cy * zoom;
        if sy >= left_rect.min.y && sy <= left_rect.max.y {
            painter.line_segment([pos2(left_rect.max.x - 8.0, sy), pos2(left_rect.max.x, sy)], Stroke::new(1.0, fg));
            painter.text(pos2(left_rect.min.x + 1.0, sy + 2.0), egui::Align2::LEFT_TOP, format!("{:.0}", cy), egui::FontId::proportional(8.5), fg);
        }
        cy += step_px;
    }

    if let Some([mx, my]) = cursor {
        let sx = canvas_rect.min.x + mx * zoom;
        let sy = canvas_rect.min.y + my * zoom;
        if sx >= top_rect.min.x && sx <= top_rect.max.x {
            painter.line_segment([pos2(sx, top_rect.min.y), pos2(sx, top_rect.max.y)], Stroke::new(1.5, TPX_EMERALD));
        }
        if sy >= left_rect.min.y && sy <= left_rect.max.y {
            painter.line_segment([pos2(left_rect.min.x, sy), pos2(left_rect.max.x, sy)], Stroke::new(1.5, TPX_EMERALD));
        }
    }

    painter.line_segment([pos2(top_rect.min.x, top_rect.max.y), pos2(top_rect.max.x, top_rect.max.y)], Stroke::new(1.0, border));
    painter.line_segment([pos2(left_rect.max.x, left_rect.min.y), pos2(left_rect.max.x, left_rect.max.y)], Stroke::new(1.0, border));
}

fn ensure_paintable_2d_layer(app: &mut PaintItApp, quick_mask: bool) -> bool {
    if quick_mask {
        return true;
    }
    let is_bad = |app: &PaintItApp| {
        app.active_doc()
            .map(|d| {
                let l = d.active_layer_ref();
                l.is_scene3d()
                    || l.is_video()
                    || l.is_group()
                    || matches!(l.kind, crate::engine::LayerKind::Adjustment(_))
            })
            .unwrap_or(true)
    };
    if !is_bad(app) {
        return true;
    }
    app.focus_paintable_2d_target();
    if is_bad(app) {
        app.set_toast(
            "Select a raster 2D layer to edit (Adjustment/Group/3D/Video layers cannot be painted directly)".into(),
        );
        return false;
    }
    true
}

fn sample_picker_color(app: &PaintItApp, sx: i32, sy: i32) -> Option<ColorRgba> {
    let sample_mode = app.tool_settings.picker_sample_mode;
    let rad = app.tool_settings.picker_sample_radius.min(2) as i32;
    let doc = app.active_doc()?;
    let surf = match sample_mode {
        PickerSampleMode::Image => &doc.composite,
        PickerSampleMode::Layer => &doc.active_layer_ref().surface,
    };
    if rad == 0 {
        return surf.get_pixel_checked(sx, sy).map(ColorRgba::from_array);
    }
    let (mut sr, mut sg, mut sb, mut sa, mut cnt) = (0u32, 0u32, 0u32, 0u32, 0u32);
    for dy in -rad..=rad {
        for dx in -rad..=rad {
            if let Some(px) = surf.get_pixel_checked(sx + dx, sy + dy) {
                sr += px[0] as u32;
                sg += px[1] as u32;
                sb += px[2] as u32;
                sa += px[3] as u32;
                cnt += 1;
            }
        }
    }
    if cnt == 0 {
        return None;
    }
    Some(ColorRgba::new(
        (sr / cnt) as u8,
        (sg / cnt) as u8,
        (sb / cnt) as u8,
        (sa / cnt) as u8,
    ))
}

fn effective_selection_mode(
    base: SelectionCombineMode,
    ctrl: bool,
    alt: bool,
) -> SelectionCombineMode {
    match (ctrl, alt) {
        (true, true) => SelectionCombineMode::Intersect,
        (true, false) => SelectionCombineMode::Add,
        (false, true) => SelectionCombineMode::Subtract,
        (false, false) => base,
    }
}

fn resize_cursor_for_angle(rad: f32) -> CursorIcon {
    // Normalize into [0, PI)
    let a = rad.rem_euclid(PI);
    if a < PI * 0.125 || a >= PI * 0.875 {
        CursorIcon::ResizeHorizontal
    } else if a < PI * 0.375 {
        CursorIcon::ResizeNwSe
    } else if a < PI * 0.625 {
        CursorIcon::ResizeVertical
    } else {
        CursorIcon::ResizeNeSw
    }
}

fn snap_line_15deg(origin: [f32; 2], target: [f32; 2]) -> [f32; 2] {
    let dx = target[0] - origin[0];
    let dy = target[1] - origin[1];
    let dist = dx.hypot(dy);
    if dist < 1e-4 {
        return target;
    }
    let snapped = snap_angle_15deg(dy.atan2(dx));
    [origin[0] + dist * snapped.cos(), origin[1] + dist * snapped.sin()]
}

#[allow(clippy::too_many_arguments)]
fn handle_tool_input(
    ctx: &egui::Context,
    resp: &egui::Response,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
    view_rect: Rect,
    zoom: f32,
) {
    let shift = ctx.input(|i| i.modifiers.shift);
    let ctrl = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
    let alt = ctx.input(|i| i.modifiers.alt);
    let primary_down = ctx.input(|i| i.pointer.primary_down());
    let secondary_down = ctx.input(|i| i.pointer.secondary_down());
    let primary_pressed = resp.hovered() && ctx.input(|i| i.pointer.primary_pressed());
    let secondary_pressed = resp.hovered() && ctx.input(|i| i.pointer.secondary_pressed());
    let primary_released = ctx.input(|i| i.pointer.primary_released());
    let secondary_released = ctx.input(|i| i.pointer.secondary_released());
    let pointer = ctx.input(|i| i.pointer.interact_pos());

    // LIVE DIRECT 3D INTERACTION ON THE UNIFIED CANVAS — ONLY when `edit_focus_3d` is active!
    // Supports moving/rotating/scaling BOTH 3D Objects AND ANY Timeline Clip (2D Image, Drawing, Video, Text) freely in 3D space!
    // Clicking ANY 2D paint tool switches `edit_focus_3d = false` so 2D painting NEVER accidentally touches 3D!
    let has_vis_3d = app
        .active_doc()
        .map(|d| d.layers.iter().any(|l| l.is_scene3d() && l.visible))
        .unwrap_or(false);
    let is_3d_layer_active = app.show_3d_overlay && has_vis_3d && app.edit_focus_3d && !app.flat_edit_2d;
    if is_3d_layer_active {
        let (active_doc_id, doc_w, doc_h) = app
            .active_doc()
            .map(|d| (d.id, d.width as f32, d.height as f32))
            .unwrap_or((0, 1280.0, 720.0));
        let aspect = doc_w / doc_h.max(1.0);
        let ph = app.video_project.playhead_secs;
        let def_ease = app.scene_3d.default_easing;

        // Build active 3D object Z-map from Unified Timeline
        let mut active_z_map = std::collections::HashMap::new();
        for o in &app.scene_3d.objects {
            if let Some(bz) = app.video_project.eval_3d_object_visibility_and_base_z(o.id, ph) {
                active_z_map.insert(o.id, bz);
            }
        }
        let sel_base_z = app
            .scene_3d
            .selected_obj_id
            .and_then(|id| active_z_map.get(&id).copied())
            .unwrap_or(0.0);

        // Resolve active 3D gizmo world origin using EVALUATED animated 3D position at current playhead!
        let active_clip_pos: Option<(u64, crate::studio3d::Vec3)> = app.active_3d_clip_id.and_then(|cid| {
            let c = app.video_project.clips.iter().find(|c| c.id == cid)?;
            if c.is_audio_only() || c.is_3d_object_ref().is_some() {
                return None;
            }
            if ph < c.start_secs - 1e-4 || ph >= c.end_secs() + 1e-4 {
                return None;
            }
            let lt = (ph - c.start_secs).max(0.0);
            let (p3, _, _) = c.eval_transform_3d(lt);
            let bz = app.video_project.track_base_z(c.track_idx) + c.z_offset;
            Some((cid, crate::studio3d::Vec3::new(p3[0], p3[1], bz + p3[2])))
        });

        let gizmo_origin = active_clip_pos
            .map(|(_, p)| p)
            .or_else(|| {
                app.scene_3d
                    .selected_object()
                    .map(|o| crate::studio3d::Vec3::new(o.position.x, o.position.y, o.position.z + sel_base_z))
            });

        // Blender-style G/S gizmo mode hotkeys (`R` and `Ctrl+R` are strictly reserved for 3D Camera Reset!)
        if !ctx.wants_keyboard_input() {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::G) && !ctrl {
                    app.scene_3d.gizmo_mode = crate::studio3d::GizmoMode3D::Move;
                    app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                } else if i.key_pressed(egui::Key::S) && !ctrl {
                    app.scene_3d.gizmo_mode = crate::studio3d::GizmoMode3D::Scale;
                    app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                }
            });
        }

        if primary_pressed {
            if let Some(p) = pointer {
                let c = s2c(p);
                let nx = (c[0] / doc_w).clamp(0.0, 1.0);
                let ny = (c[1] / doc_h).clamp(0.0, 1.0);
                if app.scene_3d.paint_3d_mode && active_clip_pos.is_none() {
                    if let Some(hit) = crate::studio3d::renderer::raycast_scene_with_z(
                        &app.scene_3d,
                        nx,
                        ny,
                        aspect,
                        Some(&active_z_map),
                    ) {
                        app.scene_3d.selected_obj_id = Some(hit.object_id);
                        let radius = app.tool_settings.brush_width.clamp(4.0, 64.0);
                        app.scene_3d.objects[hit.object_idx].paint_at_uv(hit.uv, app.primary_color, radius);
                        app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                    }
                } else if let Some(handle) = gizmo_origin.and_then(|go| {
                    crate::studio3d::pick_gizmo_handle_at(&app.scene_3d, go, nx, ny, aspect)
                }) {
                    app.studio3d_ui.active_gizmo_handle = Some(handle);
                    app.studio3d_ui.gizmo_last_norm = Some((nx, ny));
                } else {
                    // Raycast BOTH all 3D Objects AND all active 2D/Image/Video/Drawing planes in 3D space!
                    // Select whichever one is CLOSEST to the camera under the cursor!
                    let hit_obj = crate::studio3d::renderer::raycast_scene_with_z(
                        &app.scene_3d,
                        nx,
                        ny,
                        aspect,
                        Some(&active_z_map),
                    );
                    let mut best_plane: Option<(u64, f32)> = None;
                    for clip in &app.video_project.clips {
                        if clip.is_audio_only() || clip.is_3d_object_ref().is_some() {
                            continue;
                        }
                        if let Some((did, _)) = clip.is_anim_frame() {
                            if did != active_doc_id {
                                continue;
                            }
                        }
                        let tr_vis = app.video_project.tracks.get(clip.track_idx).map(|t| t.visible).unwrap_or(false);
                        if !tr_vis || ph < clip.start_secs - 1e-4 || ph >= clip.end_secs() + 1e-4 {
                            continue;
                        }
                        let lt = (ph - clip.start_secs).max(0.0);
                        let (p3, r3, s3) = clip.eval_transform_3d(lt);
                        let zw = app.video_project.track_base_z(clip.track_idx) + clip.z_offset + p3[2];
                        let pos = crate::studio3d::Vec3::new(p3[0], p3[1], zw);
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
                        if let Some((dist, _uv)) = crate::studio3d::raycast_plane_uv(
                            &app.scene_3d,
                            nx,
                            ny,
                            aspect,
                            pos,
                            rot,
                            scl,
                            flat_locked,
                        ) {
                            if best_plane.map(|(_, bd)| dist < bd).unwrap_or(true) {
                                best_plane = Some((clip.id, dist));
                            }
                        }
                    }

                    let pick_plane = match (hit_obj, best_plane) {
                        (Some(ho), Some((cid, pd))) => {
                            if pd + 0.02 < ho.distance { Some(cid) } else { None }
                        }
                        (None, Some((cid, _))) => Some(cid),
                        _ => None,
                    };

                    if let Some(cid) = pick_plane {
                        app.active_3d_clip_id = Some(cid);
                        app.video_project.selected_clip_id = Some(cid);
                        app.docked_inspector_focus_3d = false;
                        app.studio3d_ui.active_gizmo_handle = None;
                        app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                    } else if let Some(hit) = hit_obj {
                        app.active_3d_clip_id = None;
                        app.scene_3d.selected_obj_id = Some(hit.object_id);
                        app.docked_inspector_focus_3d = true;
                        app.studio3d_ui.active_gizmo_handle = None;
                        app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                    }
                }
            }
        } else if resp.dragged() {
            app.is_3d_interacting = true;
            let delta = resp.drag_delta();
            if secondary_down {
                // Free 360° 3D Viewport Work Camera Orbit (RMB) or Camera-Space Pan (Shift+RMB)!
                if shift {
                    let eye = app.scene_3d.camera.eye_position();
                    let fwd = app.scene_3d.camera.target.sub(eye).normalized();
                    let right = fwd.cross(crate::studio3d::Vec3::UP).normalized();
                    let up = right.cross(fwd).normalized();
                    let sp = app.scene_3d.camera.distance * 0.0022;
                    app.scene_3d.camera.target = app
                        .scene_3d
                        .camera
                        .target
                        .sub(right.scale(delta.x * sp))
                        .add(up.scale(delta.y * sp));
                } else {
                    app.scene_3d.camera.yaw_deg -= delta.x * 0.45;
                    app.scene_3d.camera.pitch_deg =
                        (app.scene_3d.camera.pitch_deg + delta.y * 0.45).clamp(-84.0, 84.0);
                }
                app.scene_3d.camera_view_overridden = true;
                app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
            } else if primary_down {
                if app.scene_3d.paint_3d_mode && active_clip_pos.is_none() {
                    if let Some(p) = pointer {
                        let c = s2c(p);
                        let nx = (c[0] / doc_w).clamp(0.0, 1.0);
                        let ny = (c[1] / doc_h).clamp(0.0, 1.0);
                        if let Some(hit) = crate::studio3d::renderer::raycast_scene_with_z(
                            &app.scene_3d,
                            nx,
                            ny,
                            aspect,
                            Some(&active_z_map),
                        ) {
                            let radius = app.tool_settings.brush_width.clamp(4.0, 64.0);
                            app.scene_3d.objects[hit.object_idx].paint_at_uv(hit.uv, app.primary_color, radius);
                            app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                        }
                    }
                } else if let Some(handle) = app.studio3d_ui.active_gizmo_handle {
                    // 100% BLENDER-ACCURATE SCREEN-PROJECTED AXIS / RING GIZMO MATH!
                    use crate::studio3d::{GizmoHandle, Vec3};
                    let world_origin = gizmo_origin.unwrap_or(Vec3::ZERO);
                    let eye = app.scene_3d.camera.eye_position();
                    let view_vec = eye.sub(world_origin).normalized();
                    let world_per_px = (app.scene_3d.camera.distance * 0.0024).clamp(0.002, 0.06);

                    let dir_x = crate::studio3d::project_axis_screen_dir(
                        &app.scene_3d,
                        world_origin,
                        Vec3::new(1.0, 0.0, 0.0),
                        aspect,
                    );
                    let dir_y = crate::studio3d::project_axis_screen_dir(
                        &app.scene_3d,
                        world_origin,
                        Vec3::new(0.0, 1.0, 0.0),
                        aspect,
                    );
                    let dir_z = crate::studio3d::project_axis_screen_dir(
                        &app.scene_3d,
                        world_origin,
                        Vec3::new(0.0, 0.0, 1.0),
                        aspect,
                    );
                    let project_drag = |dir: Option<(f32, f32)>| -> f32 {
                        if let Some((ax, ay)) = dir {
                            delta.x * ax + delta.y * ay
                        } else {
                            delta.x - delta.y
                        }
                    };

                    // Angular drag around projected center for Rotate rings!
                    let screen_center = crate::studio3d::project_world_to_norm(&app.scene_3d, world_origin, aspect);
                    let prev_norm = app.studio3d_ui.gizmo_last_norm;
                    let cur_norm = pointer.map(|p| {
                        let c = s2c(p);
                        ((c[0] / doc_w).clamp(0.0, 1.0), (c[1] / doc_h).clamp(0.0, 1.0))
                    });
                    if cur_norm.is_some() {
                        app.studio3d_ui.gizmo_last_norm = cur_norm;
                    }
                    let ring_angle_deg = |axis_dir: Vec3| -> f32 {
                        if let (Some((cx, cy)), Some((nx, ny)), Some((px, py))) =
                            (screen_center, cur_norm, prev_norm)
                        {
                            let a0 = (py - cy).atan2((px - cx) * aspect);
                            let a1 = (ny - cy).atan2((nx - cx) * aspect);
                            let mut da = a1 - a0;
                            if da > std::f32::consts::PI {
                                da -= std::f32::consts::TAU;
                            } else if da < -std::f32::consts::PI {
                                da += std::f32::consts::TAU;
                            }
                            let sign = if view_vec.dot(axis_dir) >= 0.0 { -1.0 } else { 1.0 };
                            da.to_degrees() * sign
                        } else {
                            delta.x * 0.65
                        }
                    };

                    if let Some((cid, _)) = active_clip_pos {
                        // Move / Rotate / Scale ANY 2D Image, Drawing, Video, or Text Clip freely in 3D space!
                        if let Some(clip) = app.video_project.clips.iter_mut().find(|c| c.id == cid) {
                            if !clip.keyframes.is_empty() {
                                let lt = (ph - clip.start_secs).max(0.0);
                                let (ep, er, es) = clip.eval_transform_3d(lt);
                                clip.pos_3d = ep;
                                clip.rot_3d_deg = er;
                                clip.scale_3d = es;
                            }
                            match handle {
                                GizmoHandle::MoveX => clip.pos_3d[0] += project_drag(dir_x) * world_per_px,
                                GizmoHandle::MoveY => clip.pos_3d[1] += project_drag(dir_y) * world_per_px,
                                GizmoHandle::MoveZ => clip.pos_3d[2] += project_drag(dir_z) * world_per_px,
                                GizmoHandle::RotateX => clip.rot_3d_deg[0] += ring_angle_deg(Vec3::new(1.0, 0.0, 0.0)),
                                GizmoHandle::RotateY => clip.rot_3d_deg[1] += ring_angle_deg(Vec3::new(0.0, 1.0, 0.0)),
                                GizmoHandle::RotateZ => clip.rot_3d_deg[2] += ring_angle_deg(Vec3::new(0.0, 0.0, 1.0)),
                                GizmoHandle::ScaleX => {
                                    let ds = project_drag(dir_x) * 0.008;
                                    clip.scale_3d[0] = (clip.scale_3d[0] + ds).clamp(0.05, 15.0);
                                }
                                GizmoHandle::ScaleY => {
                                    let ds = project_drag(dir_y) * 0.008;
                                    clip.scale_3d[1] = (clip.scale_3d[1] + ds).clamp(0.05, 15.0);
                                }
                                GizmoHandle::ScaleZ => {
                                    let ds = project_drag(dir_z) * 0.008;
                                    clip.scale_3d[2] = (clip.scale_3d[2] + ds).clamp(0.05, 15.0);
                                }
                                GizmoHandle::ScaleUniform => {
                                    let factor = (1.0 + (delta.x - delta.y) * 0.006).clamp(0.5, 2.0);
                                    clip.scale_3d[0] = (clip.scale_3d[0] * factor).clamp(0.05, 15.0);
                                    clip.scale_3d[1] = (clip.scale_3d[1] * factor).clamp(0.05, 15.0);
                                    clip.scale_3d[2] = (clip.scale_3d[2] * factor).clamp(0.05, 15.0);
                                }
                            }
                            clip.auto_keyframe_if_animated(ph, def_ease);
                            app.video_project.revision = app.video_project.revision.wrapping_add(1);
                            app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                        }
                    } else {
                        // Clip-local 3D Object keyframe time so keyframes strictly stick to the object!
                        let obj_clip_start = app
                            .scene_3d
                            .selected_obj_id
                            .map(|oid| app.video_project.clip_start_for_3d_object(oid))
                            .unwrap_or(0.0);
                        let local_t = (ph - obj_clip_start).max(0.0);
                        if let Some(obj) = app.scene_3d.selected_object_mut() {
                            match handle {
                                GizmoHandle::MoveX => obj.position.x += project_drag(dir_x) * world_per_px,
                                GizmoHandle::MoveY => obj.position.y += project_drag(dir_y) * world_per_px,
                                GizmoHandle::MoveZ => obj.position.z += project_drag(dir_z) * world_per_px,
                                GizmoHandle::RotateX => obj.rotation_deg.x += ring_angle_deg(Vec3::new(1.0, 0.0, 0.0)),
                                GizmoHandle::RotateY => obj.rotation_deg.y += ring_angle_deg(Vec3::new(0.0, 1.0, 0.0)),
                                GizmoHandle::RotateZ => obj.rotation_deg.z += ring_angle_deg(Vec3::new(0.0, 0.0, 1.0)),
                                GizmoHandle::ScaleX => {
                                    let ds = project_drag(dir_x) * 0.008;
                                    obj.scale.x = (obj.scale.x + ds).clamp(0.05, 25.0);
                                }
                                GizmoHandle::ScaleY => {
                                    let ds = project_drag(dir_y) * 0.008;
                                    obj.scale.y = (obj.scale.y + ds).clamp(0.05, 25.0);
                                }
                                GizmoHandle::ScaleZ => {
                                    let ds = project_drag(dir_z) * 0.008;
                                    obj.scale.z = (obj.scale.z + ds).clamp(0.05, 25.0);
                                }
                                GizmoHandle::ScaleUniform => {
                                    let factor = (1.0 + (delta.x - delta.y) * 0.006).clamp(0.5, 2.0);
                                    obj.scale.x = (obj.scale.x * factor).clamp(0.05, 25.0);
                                    obj.scale.y = (obj.scale.y * factor).clamp(0.05, 25.0);
                                    obj.scale.z = (obj.scale.z * factor).clamp(0.05, 25.0);
                                }
                            }
                            obj.auto_keyframe_if_animated(local_t, def_ease);
                            app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                        }
                    }
                } else {
                    // Free camera-plane drag of active 3D Clip OR selected 3D Object!
                    let eye = app.scene_3d.camera.eye_position();
                    let fwd = app.scene_3d.camera.target.sub(eye).normalized();
                    let right = fwd.cross(crate::studio3d::Vec3::UP).normalized();
                    let up = right.cross(fwd).normalized();
                    let sp = app.scene_3d.camera.distance * 0.0022;
                    let dp = right.scale(delta.x * sp).add(up.scale(-delta.y * sp));
                    if let Some((cid, _)) = active_clip_pos {
                        if let Some(clip) = app.video_project.clips.iter_mut().find(|c| c.id == cid) {
                            if !clip.keyframes.is_empty() {
                                let lt = (ph - clip.start_secs).max(0.0);
                                let (ep, er, es) = clip.eval_transform_3d(lt);
                                clip.pos_3d = ep;
                                clip.rot_3d_deg = er;
                                clip.scale_3d = es;
                            }
                            clip.pos_3d[0] += dp.x;
                            clip.pos_3d[1] += dp.y;
                            clip.pos_3d[2] += dp.z;
                            clip.auto_keyframe_if_animated(ph, def_ease);
                            app.video_project.revision = app.video_project.revision.wrapping_add(1);
                            app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                        }
                    } else {
                        let obj_clip_start = app
                            .scene_3d
                            .selected_obj_id
                            .map(|oid| app.video_project.clip_start_for_3d_object(oid))
                            .unwrap_or(0.0);
                        let local_t = (ph - obj_clip_start).max(0.0);
                        if let Some(obj) = app.scene_3d.selected_object_mut() {
                            obj.position = obj.position.add(dp);
                            obj.auto_keyframe_if_animated(local_t, def_ease);
                            app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
                        }
                    }
                }
            }
        } else if primary_released || resp.drag_stopped() {
            app.studio3d_ui.active_gizmo_handle = None;
            app.studio3d_ui.gizmo_last_norm = None;
            if app.is_3d_interacting {
                app.is_3d_interacting = false;
                // Trigger one crisp 100% full-res final pass on release!
                app.scene_3d.revision = app.scene_3d.revision.wrapping_add(1);
            }
        }
        return;
    }

    // Global temporary Eyedropper (`Alt + Click` / drag) on paint/draw tools — ONLY when not actively dragging a handle/stroke
    // (so holding `Alt` mid-drag cleanly disables magnetic snapping instead of triggering the eyedropper!).
    if alt
        && !ctrl
        && app.active_handle.is_none()
        && !app.stroke_active
        && matches!(
            app.active_tool,
            ToolId::Paintbrush
                | ToolId::Pencil
                | ToolId::PaintBucket
                | ToolId::Gradient
                | ToolId::Shapes
                | ToolId::LineCurve
                | ToolId::Recolor
        )
    {
        if resp.hovered() {
            ctx.set_cursor_icon(CursorIcon::Crosshair);
        }
        if primary_pressed || secondary_pressed || (resp.hovered() && (primary_down || secondary_down)) {
            if let Some(p) = pointer {
                let c = s2c(p);
                if let Some(col) = sample_picker_color(app, c[0].floor() as i32, c[1].floor() as i32) {
                    if secondary_pressed || secondary_down {
                        app.secondary_color = col;
                    } else {
                        app.primary_color = col;
                    }
                    if app.has_active_interactive() {
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
            }
        }
        return;
    }

    match app.active_tool {
        ToolId::Pan => {
            if resp.hovered() {
                ctx.set_cursor_icon(if primary_down {
                    CursorIcon::Grabbing
                } else {
                    CursorIcon::Grab
                });
            }
            if resp.dragged_by(PointerButton::Primary) {
                let d = resp.drag_delta();
                if let Some(doc) = app.active_doc_mut() {
                    doc.viewport.target_pan = None;
                    doc.viewport.pan[0] += d.x;
                    doc.viewport.pan[1] += d.y;
                }
            }
        }
        ToolId::Zoom => {
            if resp.hovered() {
                ctx.set_cursor_icon(if secondary_down {
                    CursorIcon::ZoomOut
                } else {
                    CursorIcon::ZoomIn
                });
            }
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    app.drag_start_canvas = Some(c);
                    app.drag_cur_canvas = Some(c);
                }
            } else if primary_down && app.drag_start_canvas.is_some() {
                if let Some(p) = pointer {
                    app.drag_cur_canvas = Some(s2c(p));
                }
            } else if app.drag_start_canvas.is_some() && !primary_down {
                let s = app.drag_start_canvas.take().unwrap();
                let e = app.drag_cur_canvas.take().unwrap_or(s);
                let screen_dist = c2s(s).distance(c2s(e));
                if screen_dist >= 8.0 {
                    // Paint.NET Marquee Zoom: fit dragged rectangle cleanly into viewport!
                    let rw = (e[0] - s[0]).abs().max(2.0);
                    let rh = (e[1] - s[1]).abs().max(2.0);
                    let mid = [(s[0] + e[0]) * 0.5, (s[1] + e[1]) * 0.5];
                    if let Some(doc) = app.active_doc_mut() {
                        let nz = ((view_rect.width() * 0.92) / rw)
                            .min((view_rect.height() * 0.92) / rh)
                            .clamp(0.05, 32.0);
                        let np = [
                            -(mid[0] - doc.width as f32 * 0.5) * nz,
                            -(mid[1] - doc.height as f32 * 0.5) * nz,
                        ];
                        doc.viewport.animate_to(nz, np);
                    }
                } else if let Some(p) = pointer {
                    // Click-anchored Zoom In directly at clicked pixel!
                    if let Some(doc) = app.active_doc_mut() {
                        let nz = (doc.viewport.zoom * 1.45).clamp(0.05, 32.0);
                        let np = [
                            (p.x - view_rect.center().x) - (s[0] - doc.width as f32 * 0.5) * nz,
                            (p.y - view_rect.center().y) - (s[1] - doc.height as f32 * 0.5) * nz,
                        ];
                        doc.viewport.animate_to(nz, np);
                    }
                }
            } else if secondary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    if let Some(doc) = app.active_doc_mut() {
                        let nz = (doc.viewport.zoom / 1.45).clamp(0.05, 32.0);
                        let np = [
                            (p.x - view_rect.center().x) - (c[0] - doc.width as f32 * 0.5) * nz,
                            (p.y - view_rect.center().y) - (c[1] - doc.height as f32 * 0.5) * nz,
                        ];
                        doc.viewport.animate_to(nz, np);
                    }
                }
            }
        }
        // --- 26+ Procedural Brush, Pen, Pencil & Eraser Engine with Stabilizer, Taper, Symmetry & Mask Painting! ---
        ToolId::Paintbrush | ToolId::Eraser => {
            let preset = if app.active_tool == ToolId::Eraser {
                app.tool_settings.eraser_preset
            } else {
                app.tool_settings.brush_preset
            };
            fn make_ctx<'a>(
                ts: &crate::tools::ToolSettings,
                preset: BrushPreset,
                pressure: f32,
                target: Option<[u8; 4]>,
                tip: Option<&'a crate::tools::CustomBrushTip>,
                wrap_tile: bool,
            ) -> StrokeContext<'a> {
                StrokeContext {
                    preset,
                    radius: (ts.brush_width * 0.5).max(0.5),
                    hardness: ts.hardness,
                    opacity: ts.brush_opacity,
                    antialiasing: ts.antialiasing,
                    alpha_blending: ts.alpha_blending,
                    angle_deg: ts.brush_angle_deg,
                    pressure,
                    symmetry: ts.symmetry,
                    radial_axes: ts.symmetry_radial_axes,
                    smart_erase_target: target,
                    smart_erase_tolerance: ts.tolerance,
                    custom_tip: tip,
                    wrap_tile,
                }
            }

            let wrap_tile = app.active_doc().map(|d| d.seamless_tile_mode).unwrap_or(false);
            let quick_mask = app.active_doc().map(|d| d.quick_mask_mode).unwrap_or(false);

            if primary_pressed || secondary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    if c[0] < -1.0e5 || c[1] < -1.0e5 {
                        return;
                    }
                    if !ensure_paintable_2d_layer(app, quick_mask) {
                        return;
                    }
                    let line_start = if shift {
                        app.last_brush_click_pos.unwrap_or(c)
                    } else {
                        c
                    };
                    app.stroke_active = true;
                    app.stroke_secondary = secondary_pressed;
                    app.stroke_last_pos = Some(c);
                    app.stabilized_pos = Some(c);
                    app.last_brush_click_pos = Some(c);
                    app.stroke_pressure = if app.tool_settings.velocity_pressure { 0.85 } else { 1.0 };
                    if preset == BrushPreset::BackgroundSmartEraser {
                        app.smart_erase_target = app
                            .active_doc()
                            .and_then(|d| d.active_layer_ref().surface.get_pixel_checked(c[0].floor() as i32, c[1].floor() as i32));
                    }
                    let col = if secondary_pressed { app.secondary_color } else { app.primary_color };
                    let sctx = make_ctx(&app.tool_settings, preset, app.stroke_pressure, app.smart_erase_target, app.custom_brush_tip.as_ref(), wrap_tile);
                    if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                        if quick_mask {
                            let val = if preset.is_eraser() || secondary_pressed { 0u8 } else { 255u8 };
                            brushes::stroke_quick_mask_segment(&mut doc.selection, line_start, c, val, sctx);
                            app.quick_mask_dirty = true;
                        } else {
                            let sel = doc.selection.clone();
                            doc.active_layer_mut().rasterize();
                            let dirty = brushes::stroke_layer_segment(doc.active_layer_mut(), &sel, line_start, c, col, sctx);
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_rect(dirty);
                        }
                    }
                }
            } else if app.stroke_active && (primary_down || secondary_down) {
                if let Some(p) = pointer {
                    let raw_c = s2c(p);
                    let stab = app.tool_settings.stabilizer.clamp(0.0, 0.92);
                    let prev_stab = app.stabilized_pos.unwrap_or(raw_c);
                    let alpha = 1.0 - stab;
                    let c = [
                        prev_stab[0] + (raw_c[0] - prev_stab[0]) * alpha,
                        prev_stab[1] + (raw_c[1] - prev_stab[1]) * alpha,
                    ];
                    let prev = app.stroke_last_pos.unwrap_or(c);
                    let step_dist = (c[0] - prev[0]).hypot(c[1] - prev[1]);
                    if step_dist >= 0.2 {
                        app.stabilized_pos = Some(c);
                        app.stroke_last_pos = Some(c);
                        app.last_brush_click_pos = Some(c);
                        if app.tool_settings.velocity_pressure {
                            let target_p = (1.0 - (step_dist / 42.0).min(0.75)).clamp(0.22, 1.0);
                            app.stroke_pressure += (target_p - app.stroke_pressure) * 0.35;
                        } else {
                            app.stroke_pressure = 1.0;
                        }
                        let col = if app.stroke_secondary { app.secondary_color } else { app.primary_color };
                        let sctx = make_ctx(&app.tool_settings, preset, app.stroke_pressure, app.smart_erase_target, app.custom_brush_tip.as_ref(), wrap_tile);
                        if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                            if quick_mask {
                                let val = if preset.is_eraser() || app.stroke_secondary { 0u8 } else { 255u8 };
                                brushes::stroke_quick_mask_segment(&mut doc.selection, prev, c, val, sctx);
                                app.quick_mask_dirty = true;
                            } else {
                                let sel = doc.selection.clone();
                                let dirty = brushes::stroke_layer_segment(doc.active_layer_mut(), &sel, prev, c, col, sctx);
                                doc.active_layer_mut().mark_modified();
                                doc.mark_dirty_rect(dirty);
                            }
                        }
                    }
                }
            } else if app.stroke_active && (primary_released || secondary_released || (!primary_down && !secondary_down)) {
                app.stroke_active = false;
                app.stroke_last_pos = None;
                app.stabilized_pos = None;
                app.smart_erase_target = None;
                if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                    if quick_mask {
                        doc.selection.recompute_cache();
                        app.quick_mask_dirty = true;
                        doc.push_history("Quick Mask Paint");
                    } else {
                        doc.push_history(preset.name());
                    }
                }
            }
        }
        ToolId::Pencil | ToolId::Recolor => {
            let params = raster::BrushParams {
                radius: (app.tool_settings.brush_width * 0.5).max(0.5),
                hardness: app.tool_settings.hardness,
                antialiasing: app.tool_settings.antialiasing,
                alpha_blending: app.tool_settings.alpha_blending,
            };
            if primary_pressed || secondary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    if c[0] < -1.0e5 || c[1] < -1.0e5 {
                        return;
                    }
                    if !ensure_paintable_2d_layer(app, false) {
                        return;
                    }
                    let tool = app.active_tool;
                    let line_start = if shift && tool == ToolId::Pencil {
                        app.last_brush_click_pos.unwrap_or(c)
                    } else {
                        c
                    };
                    app.stroke_active = true;
                    app.stroke_secondary = secondary_pressed;
                    app.stroke_last_pos = Some(c);
                    app.last_brush_click_pos = Some(c);
                    let col = if secondary_pressed { app.secondary_color } else { app.primary_color };
                    // Paint.NET Recolor Sampling Once samples the exact pixel color under initial click!
                    let target_col = if tool == ToolId::Recolor
                        && app.tool_settings.recolor_mode == RecolorSamplingMode::SamplingOnce
                    {
                        let sampled = app
                            .active_doc()
                            .and_then(|d| {
                                d.active_layer_ref()
                                    .surface
                                    .get_pixel_checked(c[0].floor() as i32, c[1].floor() as i32)
                                    .map(ColorRgba::from_array)
                            })
                            .unwrap_or(if secondary_pressed { app.primary_color } else { app.secondary_color });
                        app.recolor_sampled_target = Some(sampled);
                        sampled
                    } else {
                        app.recolor_sampled_target = None;
                        if secondary_pressed { app.primary_color } else { app.secondary_color }
                    };
                    let tol = app.tool_settings.tolerance;
                    if let Some(doc) = app.active_doc_mut() {
                        let sel = doc.selection.clone();
                        doc.active_layer_mut().rasterize();
                        let dirty = if tool == ToolId::Pencil {
                            raster::stroke_pencil_segment_ex(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                [line_start[0].floor() as i32, line_start[1].floor() as i32],
                                [c[0].floor() as i32, c[1].floor() as i32],
                                col,
                                params.alpha_blending,
                                shift && line_start != c,
                            )
                        } else {
                            raster::stroke_recolor_segment(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                c,
                                c,
                                col,
                                target_col,
                                tol,
                                params,
                            )
                        };
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_rect(dirty);
                    }
                }
            } else if app.stroke_active && (primary_down || secondary_down) {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let prev = app.stroke_last_pos.unwrap_or(c);
                    let tool = app.active_tool;
                    if tool == ToolId::Pencil {
                        let p0 = [prev[0].floor() as i32, prev[1].floor() as i32];
                        let p1 = [c[0].floor() as i32, c[1].floor() as i32];
                        if p0 == p1 {
                            return;
                        }
                    }
                    app.stroke_last_pos = Some(c);
                    app.last_brush_click_pos = Some(c);
                    let col = if app.stroke_secondary { app.secondary_color } else { app.primary_color };
                    let target_col = app.recolor_sampled_target.unwrap_or(if app.stroke_secondary {
                        app.primary_color
                    } else {
                        app.secondary_color
                    });
                    let tol = app.tool_settings.tolerance;
                    if let Some(doc) = app.active_doc_mut() {
                        let sel = doc.selection.clone();
                        let dirty = if tool == ToolId::Pencil {
                            raster::stroke_pencil_segment_ex(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                [prev[0].floor() as i32, prev[1].floor() as i32],
                                [c[0].floor() as i32, c[1].floor() as i32],
                                col,
                                params.alpha_blending,
                                true,
                            )
                        } else {
                            raster::stroke_recolor_segment(
                                &mut doc.active_layer_mut().surface,
                                &sel,
                                prev,
                                c,
                                col,
                                target_col,
                                tol,
                                params,
                            )
                        };
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_rect(dirty);
                    }
                }
            } else if app.stroke_active && !primary_down && !secondary_down {
                app.stroke_active = false;
                app.stroke_last_pos = None;
                app.recolor_sampled_target = None;
                let name = app.active_tool.name();
                if let Some(doc) = app.active_doc_mut() {
                    doc.push_history(name);
                }
            }
        }
        ToolId::CloneStamp | ToolId::HealingBrush => {
            let is_heal = app.active_tool == ToolId::HealingBrush;
            let r = (app.tool_settings.brush_width * 0.5).max(2.0);
            let params = raster::BrushParams {
                radius: r,
                hardness: app.tool_settings.hardness,
                antialiasing: app.tool_settings.antialiasing,
                alpha_blending: app.tool_settings.alpha_blending,
            };
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    if ctrl || alt {
                        app.clone_anchor = Some(c);
                        app.clone_offset = None;
                        app.set_toast(format!("Source anchor set at ({:.0}, {:.0})", c[0], c[1]));
                    } else if let Some(anchor) = app.clone_anchor {
                        if !ensure_paintable_2d_layer(app, false) {
                            return;
                        }
                        // Paint.NET Aligned mode keeps the same offset across subsequent strokes until re-anchored!
                        let offset = if app.tool_settings.clone_aligned && !is_heal {
                            if let Some(existing) = app.clone_offset {
                                existing
                            } else {
                                let off = [anchor[0] - c[0], anchor[1] - c[1]];
                                app.clone_offset = Some(off);
                                off
                            }
                        } else {
                            let off = [anchor[0] - c[0], anchor[1] - c[1]];
                            app.clone_offset = Some(off);
                            off
                        };
                        let sample_all = app.tool_settings.clone_sample_all && !is_heal;
                        app.clone_source_snap = app.active_doc().map(|d| {
                            if sample_all {
                                d.composite.clone()
                            } else {
                                d.active_layer_ref().surface.clone()
                            }
                        });
                        app.stroke_active = true;
                        app.stroke_last_pos = Some(c);
                        if let (Some(src), Some(doc)) = (
                            app.clone_source_snap.as_ref(),
                            app.documents.get_mut(app.active_doc_idx),
                        ) {
                            let sel = doc.selection.clone();
                            doc.active_layer_mut().rasterize();
                            let dirty = if is_heal {
                                retouch::healing_brush_segment(&mut doc.active_layer_mut().surface, src, &sel, c, c, offset, r)
                            } else {
                                raster::stroke_clone_stamp_segment(&mut doc.active_layer_mut().surface, src, &sel, c, c, offset, params)
                            };
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_rect(dirty);
                        }
                    } else {
                        app.set_toast("Ctrl+Click (or Alt+Click) first to set clean source anchor!".to_string());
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
                        let dirty = if is_heal {
                            retouch::healing_brush_segment(&mut doc.active_layer_mut().surface, src, &sel, prev, c, offset, r)
                        } else {
                            raster::stroke_clone_stamp_segment(&mut doc.active_layer_mut().surface, src, &sel, prev, c, offset, params)
                        };
                        doc.active_layer_mut().mark_modified();
                        doc.mark_dirty_rect(dirty);
                    }
                }
            } else if app.stroke_active && !primary_down {
                app.stroke_active = false;
                app.stroke_last_pos = None;
                app.clone_source_snap = None;
                let name = if is_heal { "Healing Brush" } else { "Clone Stamp" };
                if let Some(doc) = app.active_doc_mut() {
                    doc.push_history(name);
                }
            }
        }
        ToolId::ContentAwareRemove => {
            let r = (app.tool_settings.brush_width * 0.5).max(3.0);
            if primary_pressed {
                if let (Some(p), Some(doc)) = (pointer, app.active_doc()) {
                    let c = s2c(p);
                    let mut mask = vec![0u8; (doc.width as usize) * (doc.height as usize)];
                    paint_inpaint_mask_dab(&mut mask, doc.width, doc.height, c, c, r);
                    app.inpaint_mask = Some(mask);
                    app.stroke_active = true;
                    app.stroke_last_pos = Some(c);
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            } else if app.stroke_active && primary_down {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let prev = app.stroke_last_pos.unwrap_or(c);
                    app.stroke_last_pos = Some(c);
                    if let (Some(mask), Some(doc)) = (app.inpaint_mask.as_mut(), app.documents.get(app.active_doc_idx)) {
                        paint_inpaint_mask_dab(mask, doc.width, doc.height, prev, c, r);
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
            } else if app.stroke_active && !primary_down {
                app.stroke_active = false;
                app.stroke_last_pos = None;
                if let Some(mask) = app.inpaint_mask.take() {
                    if let Some(doc) = app.active_doc_mut() {
                        doc.set_overlay(None);
                        doc.active_layer_mut().rasterize();
                        let dirty = retouch::content_aware_inpaint(&mut doc.active_layer_mut().surface, &mask);
                        if !dirty.is_empty() {
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_rect(dirty);
                            doc.push_history("Content-Aware Remove");
                            app.set_toast("Object seamlessly removed!".to_string());
                        }
                    }
                }
            }
        }
        ToolId::Smudge | ToolId::Liquify | ToolId::DodgeBurn | ToolId::BlurSharpen => {
            let r = (app.tool_settings.brush_width * 0.5).max(3.0);
            let strength = app.tool_settings.retouch_strength;
            let liq_mode = app.tool_settings.liquify_mode;
            let tool = app.active_tool;

            if primary_pressed || secondary_pressed {
                if let Some(p) = pointer {
                    if !ensure_paintable_2d_layer(app, false) {
                        return;
                    }
                    let c = s2c(p);
                    app.stroke_active = true;
                    app.stroke_secondary = secondary_pressed;
                    app.stroke_last_pos = Some(c);
                    if let Some(doc) = app.active_doc_mut() {
                        doc.active_layer_mut().rasterize();
                        let sel = doc.selection.clone();
                        let dirty = match tool {
                            ToolId::DodgeBurn => retouch::dodge_burn_segment(&mut doc.active_layer_mut().surface, &sel, c, c, r, strength, secondary_pressed),
                            ToolId::BlurSharpen => retouch::blur_sharpen_segment(&mut doc.active_layer_mut().surface, &sel, c, c, r, strength, secondary_pressed),
                            ToolId::Liquify => retouch::liquify_dab(&mut doc.active_layer_mut().surface, &sel, c, c, r, strength, liq_mode),
                            _ => IntRect::default(),
                        };
                        if !dirty.is_empty() {
                            doc.active_layer_mut().mark_modified();
                            doc.mark_dirty_rect(dirty);
                        }
                    }
                }
            } else if app.stroke_active && (primary_down || secondary_down) {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let prev = app.stroke_last_pos.unwrap_or(c);
                    if (c[0] - prev[0]).hypot(c[1] - prev[1]) >= 0.4 || tool == ToolId::Liquify {
                        app.stroke_last_pos = Some(c);
                        let sec = app.stroke_secondary;
                        if let Some(doc) = app.active_doc_mut() {
                            let sel = doc.selection.clone();
                            let dirty = match tool {
                                ToolId::Smudge => retouch::smudge_segment(&mut doc.active_layer_mut().surface, &sel, prev, c, r, strength),
                                ToolId::Liquify => retouch::liquify_dab(&mut doc.active_layer_mut().surface, &sel, prev, c, r, strength, liq_mode),
                                ToolId::DodgeBurn => retouch::dodge_burn_segment(&mut doc.active_layer_mut().surface, &sel, prev, c, r, strength, sec),
                                ToolId::BlurSharpen => retouch::blur_sharpen_segment(&mut doc.active_layer_mut().surface, &sel, prev, c, r, strength, sec),
                                _ => IntRect::default(),
                            };
                            if !dirty.is_empty() {
                                doc.active_layer_mut().mark_modified();
                                doc.mark_dirty_rect(dirty);
                            }
                        }
                    }
                }
            } else if app.stroke_active && !primary_down && !secondary_down {
                app.stroke_active = false;
                app.stroke_last_pos = None;
                let name = tool.name();
                if let Some(doc) = app.active_doc_mut() {
                    doc.push_history(name);
                }
            }
        }
        ToolId::PerspectiveWarp => {
            if primary_pressed {
                if let (Some(p), Some(pt)) = (pointer, &app.perspective_transform) {
                    for (i, corner) in pt.corners.iter().enumerate() {
                        if p.distance(c2s(*corner)) <= 14.0 {
                            app.active_handle = Some(DragHandle::Corner(i));
                            return;
                        }
                    }
                }
            } else if primary_down {
                if let (Some(p), Some(DragHandle::Corner(idx))) = (pointer, app.active_handle) {
                    let c = s2c(p);
                    if let Some(pt) = &mut app.perspective_transform {
                        pt.corners[idx] = c;
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
            } else {
                app.active_handle = None;
            }
        }
        ToolId::PaintBucket => {
            if primary_pressed || secondary_pressed {
                if let Some(p) = pointer {
                    if !ensure_paintable_2d_layer(app, false) {
                        return;
                    }
                    let c = s2c(p);
                    let sx = c[0].floor() as i32;
                    let sy = c[1].floor() as i32;
                    let (pcol, scol) = if secondary_pressed {
                        (app.secondary_color, app.primary_color)
                    } else {
                        (app.primary_color, app.secondary_color)
                    };
                    let tol = app.tool_settings.tolerance;
                    // Paint.NET: Shift+Click toggles Contiguous <-> Global flood on the fly!
                    let fmode = if shift {
                        match app.tool_settings.flood_mode {
                            FloodMode::Contiguous => FloodMode::Global,
                            FloodMode::Global => FloodMode::Contiguous,
                        }
                    } else {
                        app.tool_settings.flood_mode
                    };
                    let blend = app.tool_settings.alpha_blending;
                    let sample_all = app.tool_settings.bucket_sample_all;
                    let close_gap = app.tool_settings.bucket_close_gap;
                    let expand_px = app.tool_settings.bucket_expand_px;
                    let pattern = app.tool_settings.bucket_pattern;
                    if let Some(doc) = app.active_doc_mut() {
                        if sx >= 0 && sy >= 0 && sx < doc.width as i32 && sy < doc.height as i32 {
                            let sel = doc.selection.clone();
                            let sample_surf = if sample_all {
                                doc.composite.clone()
                            } else {
                                doc.active_layer_ref().surface.clone()
                            };
                            doc.active_layer_mut().rasterize();
                            let dirty = fill::paint_bucket_fill_patterned(
                                &mut doc.active_layer_mut().surface,
                                &sample_surf,
                                &sel,
                                sx as u32,
                                sy as u32,
                                pcol,
                                scol,
                                pattern,
                                tol,
                                fmode,
                                blend,
                                close_gap,
                                expand_px,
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
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    let sx = c[0].floor() as i32;
                    let sy = c[1].floor() as i32;
                    let tol = app.tool_settings.tolerance;
                    let fmode = if shift {
                        match app.tool_settings.flood_mode {
                            FloodMode::Contiguous => FloodMode::Global,
                            FloodMode::Global => FloodMode::Contiguous,
                        }
                    } else {
                        app.tool_settings.flood_mode
                    };
                    let cmode = effective_selection_mode(app.tool_settings.selection_mode, ctrl, alt);
                    let sample_all = app.tool_settings.wand_sample_all;
                    if let Some(doc) = app.active_doc_mut() {
                        if sx >= 0 && sy >= 0 && sx < doc.width as i32 && sy < doc.height as i32 {
                            let surf = if sample_all {
                                doc.composite.clone()
                            } else {
                                doc.active_layer_ref().surface.clone()
                            };
                            fill::magic_wand_select(&surf, &mut doc.selection, sx as u32, sy as u32, tol, fmode, cmode);
                            doc.push_history("Magic Wand");
                        }
                    }
                }
            }
        }
        ToolId::ColorPicker => {
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
            if primary_pressed || secondary_pressed || (resp.hovered() && (primary_down || secondary_down)) {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    if let Some(col) = sample_picker_color(app, c[0].floor() as i32, c[1].floor() as i32) {
                        if secondary_pressed || secondary_down {
                            app.secondary_color = col;
                        } else {
                            app.primary_color = col;
                        }
                    }
                }
            }
            if primary_released || secondary_released {
                match app.tool_settings.picker_after_click {
                    PickerAfterClick::DoNotSwitch => {
                        if app.tool_settings.picker_switch_back {
                            if let Some(prev) = app.previous_tool {
                                app.active_tool = prev;
                            }
                        }
                    }
                    PickerAfterClick::PreviousTool => {
                        if let Some(prev) = app.previous_tool {
                            app.active_tool = prev;
                        }
                    }
                    PickerAfterClick::SwitchToPencil => {
                        app.active_tool = ToolId::Pencil;
                    }
                }
            }
        }
        ToolId::RectSelect | ToolId::EllipseSelect => {
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
            let constraint = app.tool_settings.selection_constraint;
            let fw = app.tool_settings.selection_fixed_w.max(1.0);
            let fh = app.tool_settings.selection_fixed_h.max(1.0);
            if primary_pressed {
                if let Some(p) = pointer {
                    let c = s2c(p);
                    app.drag_start_canvas = Some(c);
                    if constraint == SelectionConstraint::FixedSize {
                        app.drag_cur_canvas = Some([c[0] + fw, c[1] + fh]);
                    } else {
                        app.drag_cur_canvas = Some(c);
                    }
                }
            } else if primary_down && app.drag_start_canvas.is_some() {
                if let Some(p) = pointer {
                    let mut c = s2c(p);
                    let s = app.drag_start_canvas.unwrap();
                    match constraint {
                        SelectionConstraint::FixedSize => {
                            // Drag moves the fixed-size selection box cleanly!
                            app.drag_start_canvas = Some(c);
                            app.drag_cur_canvas = Some([c[0] + fw, c[1] + fh]);
                        }
                        SelectionConstraint::FixedRatio => {
                            let ratio = (fw / fh).max(1e-4);
                            let dx = c[0] - s[0];
                            let dy = c[1] - s[1];
                            let sx = if dx < 0.0 { -1.0 } else { 1.0 };
                            let sy = if dy < 0.0 { -1.0 } else { 1.0 };
                            let (nw, nh) = if dx.abs() / ratio >= dy.abs() {
                                (dx.abs(), dx.abs() / ratio)
                            } else {
                                (dy.abs() * ratio, dy.abs())
                            };
                            app.drag_cur_canvas = Some([s[0] + nw * sx, s[1] + nh * sy]);
                        }
                        SelectionConstraint::Normal => {
                            if shift {
                                let dx = c[0] - s[0];
                                let dy = c[1] - s[1];
                                let side = dx.abs().max(dy.abs());
                                c = [s[0] + side * dx.signum(), s[1] + side * dy.signum()];
                            }
                            app.drag_cur_canvas = Some(c);
                        }
                    }
                }
            } else if app.drag_start_canvas.is_some() && !primary_down {
                let s = app.drag_start_canvas.take().unwrap();
                let e = app.drag_cur_canvas.take().unwrap_or(s);
                let rect = IntRect::from_min_max(s[0].round() as i32, s[1].round() as i32, e[0].round() as i32, e[1].round() as i32);
                let mode = effective_selection_mode(app.tool_settings.selection_mode, ctrl, alt);
                let tool = app.active_tool;
                if let Some(doc) = app.active_doc_mut() {
                    if rect.w < 2 && rect.h < 2 {
                        if mode == SelectionCombineMode::Replace {
                            doc.selection.clear();
                            doc.push_history("Deselect");
                        }
                    } else if tool == ToolId::RectSelect {
                        doc.selection.select_rect(rect, mode);
                        doc.push_history("Rectangle Select");
                    } else {
                        doc.selection.select_ellipse(rect, mode);
                        doc.push_history("Ellipse Select");
                    }
                }
            }
        }
        ToolId::LassoSelect => {
            if resp.hovered() {
                ctx.set_cursor_icon(CursorIcon::Crosshair);
            }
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
                let mode = effective_selection_mode(app.tool_settings.selection_mode, ctrl, alt);
                if let Some(doc) = app.active_doc_mut() {
                    if pts.len() >= 3 {
                        doc.selection.select_polygon(&pts, mode);
                        doc.push_history("Lasso Select");
                    } else if mode == SelectionCombineMode::Replace {
                        doc.selection.clear();
                    }
                }
            }
        }
        ToolId::MoveSelection => {
            handle_move_selection(
                ctx,
                resp.hovered(),
                app,
                actions,
                pointer,
                primary_pressed,
                secondary_pressed,
                primary_down,
                secondary_down,
                shift,
                &s2c,
                &c2s,
                zoom,
            );
        }
        ToolId::MoveSelectedPixels => {
            handle_move_selected_pixels(
                ctx,
                resp.hovered(),
                app,
                actions,
                pointer,
                primary_pressed,
                secondary_pressed,
                primary_down,
                secondary_down,
                shift,
                &s2c,
                &c2s,
                zoom,
            );
        }
        ToolId::Gradient => {
            handle_gradient_tool(
                app,
                actions,
                pointer,
                primary_pressed,
                secondary_pressed,
                primary_down,
                secondary_down,
                shift,
                ctrl,
                &s2c,
                &c2s,
            );
        }
        ToolId::Shapes => {
            handle_shapes_tool(
                ctx,
                resp.hovered(),
                app,
                actions,
                pointer,
                primary_pressed,
                secondary_pressed,
                primary_down,
                secondary_down,
                shift,
                ctrl,
                &s2c,
                &c2s,
                zoom,
            );
        }
        ToolId::LineCurve => {
            handle_curve_tool(
                app,
                actions,
                pointer,
                primary_pressed,
                secondary_pressed,
                primary_down,
                secondary_down,
                shift,
                ctrl,
                &s2c,
                &c2s,
            );
        }
        ToolId::Text => {
            handle_text_tool(
                ctx,
                app,
                actions,
                pointer,
                primary_pressed,
                secondary_pressed,
                primary_down,
                &s2c,
                &c2s,
            );
        }
        ToolId::VectorPen => {
            handle_vector_pen_tool(app, pointer, primary_pressed, secondary_pressed, primary_down, s2c, c2s);
        }
        ToolId::MeshWarp => {
            handle_mesh_warp_tool(app, actions, pointer, primary_pressed, primary_down, s2c, c2s);
        }
        ToolId::VectorLogo => {
            let dbl = resp.double_clicked();
            handle_vector_logo_tool(
                app,
                pointer,
                primary_pressed,
                secondary_pressed,
                primary_down,
                dbl,
                s2c,
                c2s,
            );
        }
    }
}

fn paint_inpaint_mask_dab(mask: &mut [u8], w: u32, h: u32, p0: [f32; 2], p1: [f32; 2], r: f32) {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = dx.hypot(dy);
    let steps = (dist / (r * 0.3).max(1.0)).ceil().max(1.0) as usize;
    let r2 = r * r;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = p0[0] + dx * t;
        let cy = p0[1] + dy * t;
        let pad = r.ceil() as i32 + 1;
        let x0 = (cx.floor() as i32 - pad).clamp(0, w as i32);
        let y0 = (cy.floor() as i32 - pad).clamp(0, h as i32);
        let x1 = (cx.ceil() as i32 + pad).clamp(0, w as i32);
        let y1 = (cy.ceil() as i32 + pad).clamp(0, h as i32);
        for y in y0..y1 {
            let ldy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let ldx = x as f32 + 0.5 - cx;
                if ldx * ldx + ldy * ldy <= r2 {
                    mask[y as usize * w as usize + x as usize] = 255;
                }
            }
        }
    }
}

/// Shared hit-testing helper for Paint.NET's 8-handle rotated transform box (Pivot -> 4 Corners -> 4 Side Edges -> Inside -> Outside).
fn hit_test_8handle_box(
    p: Pos2,
    c: [f32; 2],
    center: [f32; 2],
    size: [f32; 2],
    angle: f32,
    pivot_world: [f32; 2],
    corners_world: [[f32; 2]; 4],
    edges_world: [[f32; 2]; 4],
    c2s: &impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) -> DragHandle {
    // 1. Movable rotation pivot crosshair (highest priority when near it, only if box isn't tiny)
    let box_screen_min = (size[0].min(size[1])) * zoom;
    if box_screen_min >= 34.0 && p.distance(c2s(pivot_world)) <= 9.0 {
        return DragHandle::Pivot;
    }
    // 2. 4 corner resize handles (0=TL, 1=TR, 2=BR, 3=BL)
    for (idx, cw) in corners_world.iter().enumerate() {
        if p.distance(c2s(*cw)) <= 10.5 {
            return DragHandle::Corner(idx);
        }
    }
    // 3. 4 side-edge resize handles (0=Top, 1=Right, 2=Bottom, 3=Left)
    for (idx, ew) in edges_world.iter().enumerate() {
        if p.distance(c2s(*ew)) <= 10.5 {
            return DragHandle::Edge(idx);
        }
    }
    // 4. Inside rotated box -> Move; Outside -> Rotate
    let dx = c[0] - center[0];
    let dy = c[1] - center[1];
    let (sin_a, cos_a) = angle.sin_cos();
    let lx = dx * cos_a + dy * sin_a;
    let ly = -dx * sin_a + dy * cos_a;
    if lx.abs() <= size[0] * 0.5 + 6.0 / zoom && ly.abs() <= size[1] * 0.5 + 6.0 / zoom {
        DragHandle::Move
    } else {
        DragHandle::Rotate
    }
}

fn set_8handle_hover_cursor(
    ctx: &egui::Context,
    handle: DragHandle,
    angle: f32,
) {
    let icon = match handle {
        DragHandle::Pivot => CursorIcon::Crosshair,
        DragHandle::Move => CursorIcon::Move,
        DragHandle::Rotate => CursorIcon::Grab,
        DragHandle::Edge(0) | DragHandle::Edge(2) => resize_cursor_for_angle(angle + PI * 0.5),
        DragHandle::Edge(_) => resize_cursor_for_angle(angle),
        DragHandle::Corner(0) | DragHandle::Corner(2) => resize_cursor_for_angle(angle + PI * 0.25),
        DragHandle::Corner(_) => resize_cursor_for_angle(angle + PI * 0.75),
        DragHandle::Point(_) => CursorIcon::Grab,
    };
    ctx.set_cursor_icon(icon);
}

#[allow(clippy::too_many_arguments)]
fn handle_move_selection(
    ctx: &egui::Context,
    hovered: bool,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    secondary_down: bool,
    shift: bool,
    s2c: &impl Fn(Pos2) -> [f32; 2],
    c2s: &impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) {
    // Auto-lift existing selection into FloatingSelection on hover/press so 8 handles are immediately interactive!
    if app.floating_selection.is_none() {
        let can_lift = app
            .active_doc()
            .map(|d| d.selection.is_active())
            .unwrap_or(false);
        if can_lift {
            if let Some(doc) = app.active_doc() {
                app.floating_selection = FloatingSelection::from_selection(&doc.selection);
            }
        }
    }

    // Hover cursor feedback
    if hovered && app.active_handle.is_none() {
        if let (Some(p), Some(fs)) = (pointer, &app.floating_selection) {
            let c = s2c(p);
            let h = hit_test_8handle_box(
                p,
                c,
                fs.center,
                fs.size,
                fs.angle,
                fs.pivot_world(),
                fs.corners_world(),
                fs.edges_world(),
                c2s,
                zoom,
            );
            set_8handle_hover_cursor(ctx, h, fs.angle);
        }
    }

    if primary_pressed || secondary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        if c[0] < -1.0e5 || c[1] < -1.0e5 {
            return;
        }
        if let Some(fs) = &app.floating_selection {
            let hit = if secondary_pressed {
                // Paint.NET exact: Right-mouse drag ANYWHERE rotates around the pivot!
                DragHandle::Rotate
            } else {
                hit_test_8handle_box(
                    p,
                    c,
                    fs.center,
                    fs.size,
                    fs.angle,
                    fs.pivot_world(),
                    fs.corners_world(),
                    fs.edges_world(),
                    c2s,
                    zoom,
                )
            };
            let pivot = fs.pivot_world();
            app.active_handle = Some(hit);
            app.drag_start_canvas = Some(c);
            app.drag_orig_box = Some((fs.center, fs.size, fs.angle));
            app.drag_start_angle = (c[1] - pivot[1]).atan2(c[0] - pivot[0]) - fs.angle;
        }
    } else if primary_down || secondary_down {
        if let (Some(p), Some(handle), Some(start)) = (pointer, app.active_handle, app.drag_start_canvas) {
            let c = s2c(p);
            let mut changed = false;
            if let Some(fs) = &mut app.floating_selection {
                set_8handle_hover_cursor(ctx, handle, fs.angle);
                match handle {
                    DragHandle::Pivot => {
                        fs.pivot_offset = [c[0] - fs.center[0], c[1] - fs.center[1]];
                    }
                    DragHandle::Move => {
                        fs.center[0] += c[0] - start[0];
                        fs.center[1] += c[1] - start[1];
                        app.drag_start_canvas = Some(c);
                        changed = true;
                    }
                    DragHandle::Rotate => {
                        let pivot = fs.pivot_world();
                        let raw_a = (c[1] - pivot[1]).atan2(c[0] - pivot[0]) - app.drag_start_angle;
                        let target_a = if shift { snap_angle_15deg(raw_a) } else { raw_a };
                        apply_box_rotate_around_pivot(&mut fs.center, &mut fs.pivot_offset, &mut fs.angle, target_a);
                        changed = true;
                    }
                    DragHandle::Edge(eidx) => {
                        if let Some((oc, os, oa)) = app.drag_orig_box {
                            fs.center = oc;
                            fs.size = os;
                            fs.angle = oa;
                        }
                        apply_box_edge_drag(&mut fs.center, &mut fs.size, fs.angle, eidx, c);
                        changed = true;
                    }
                    DragHandle::Corner(cidx) => {
                        if let Some((oc, os, oa)) = app.drag_orig_box {
                            fs.center = oc;
                            fs.size = os;
                            fs.angle = oa;
                        }
                        let aspect = fs.orig_aspect();
                        apply_box_corner_drag(&mut fs.center, &mut fs.size, fs.angle, cidx, c, shift, aspect);
                        changed = true;
                    }
                    _ => {}
                }
            }
            if changed {
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else {
        app.active_handle = None;
        app.drag_orig_box = None;
        app.active_snap_lines = (None, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_move_selected_pixels(
    ctx: &egui::Context,
    hovered: bool,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    secondary_down: bool,
    shift: bool,
    s2c: &impl Fn(Pos2) -> [f32; 2],
    c2s: &impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) {
    // Live OS cursor feedback over the 8 handles, pivot, inside, or outside!
    if hovered && app.active_handle.is_none() {
        if let (Some(p), Some(fp)) = (pointer, &app.floating_pixels) {
            let c = s2c(p);
            let h = hit_test_8handle_box(
                p,
                c,
                fp.center,
                fp.size,
                fp.angle,
                fp.pivot_world(),
                fp.corners_world(),
                fp.edges_world(),
                c2s,
                zoom,
            );
            set_8handle_hover_cursor(ctx, h, fp.angle);
        } else {
            ctx.set_cursor_icon(CursorIcon::Move);
        }
    }

    if primary_pressed || secondary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        if c[0] < -1.0e5 || c[1] < -1.0e5 {
            return;
        }
        if app.floating_pixels.is_none() {
            if !ensure_paintable_2d_layer(app, false) {
                return;
            }
            let sampling = app.tool_settings.transform_sampling;
            if let Some(doc) = app.active_doc_mut() {
                let (surf, bounds) = doc.extract_selected_surface(false);
                let backup = doc.active_layer_ref().surface.clone();
                let layer_idx = doc.active_layer;
                let sel = doc.selection.clone();
                let orig_sel_mask = sel.mask.clone();
                let orig_mask_dims = (sel.width, sel.height);
                // Proportional feathered lift so soft selections NEVER leave jagged punch-out edges!
                if let Some(mask) = &sel.mask {
                    let layer = doc.active_layer_mut();
                    for y in 0..layer.surface.height {
                        let row = y as usize * layer.surface.width as usize;
                        for x in 0..layer.surface.width {
                            let m = mask[row + x as usize] as u32;
                            if m == 255 {
                                layer.surface.set_pixel(x, y, [0, 0, 0, 0]);
                            } else if m > 0 {
                                let mut px = layer.surface.get_pixel(x, y);
                                px[3] = ((px[3] as u32 * (255 - m) + 127) / 255) as u8;
                                if px[3] == 0 {
                                    px = [0, 0, 0, 0];
                                }
                                layer.surface.set_pixel(x, y, px);
                            }
                        }
                    }
                } else {
                    doc.active_layer_mut().surface.clear();
                }
                let fp = FloatingPixels {
                    pixels: surf,
                    orig_bounds: bounds,
                    center: [
                        bounds.x as f32 + bounds.w as f32 * 0.5,
                        bounds.y as f32 + bounds.h as f32 * 0.5,
                    ],
                    size: [bounds.w.max(1) as f32, bounds.h.max(1) as f32],
                    angle: 0.0,
                    pivot_offset: [0.0, 0.0],
                    flip_h: false,
                    flip_v: false,
                    sampling,
                    orig_sel_mask,
                    orig_mask_dims,
                    layer_backup: backup,
                    layer_index: layer_idx,
                    is_paste: false,
                    is_new_layer_paste: false,
                };
                fp.sync_selection(&mut doc.selection);
                app.floating_pixels = Some(fp);
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }

        if let Some(fp) = &app.floating_pixels {
            let hit = if secondary_pressed {
                // Exact Paint.NET signature feature: RMB drag ANYWHERE rotates around movable pivot!
                DragHandle::Rotate
            } else {
                hit_test_8handle_box(
                    p,
                    c,
                    fp.center,
                    fp.size,
                    fp.angle,
                    fp.pivot_world(),
                    fp.corners_world(),
                    fp.edges_world(),
                    c2s,
                    zoom,
                )
            };
            let pivot = fp.pivot_world();
            app.active_handle = Some(hit);
            app.drag_start_canvas = Some(c);
            app.drag_orig_box = Some((fp.center, fp.size, fp.angle));
            app.drag_start_angle = (c[1] - pivot[1]).atan2(c[0] - pivot[0]) - fp.angle;
        }
    } else if primary_down || secondary_down {
        if let (Some(p), Some(handle), Some(start)) = (pointer, app.active_handle, app.drag_start_canvas) {
            let c = s2c(p);
            let mut changed = false;
            let snap_thresh = (8.0 / zoom).clamp(2.0, 20.0);
            let doc_snap = app.active_doc().map(|d| (d.snap_to_guides, d.width, d.height));
            if let Some(fp) = &mut app.floating_pixels {
                set_8handle_hover_cursor(ctx, handle, fp.angle);
                match handle {
                    DragHandle::Pivot => {
                        fp.pivot_offset = [c[0] - fp.center[0], c[1] - fp.center[1]];
                    }
                    DragHandle::Move => {
                        fp.center[0] += c[0] - start[0];
                        fp.center[1] += c[1] - start[1];
                        let alt_no_snap = ctx.input(|i| i.modifiers.alt);
                        if alt_no_snap {
                            app.active_snap_lines = (None, None);
                        } else if let Some((true, _, _)) = doc_snap {
                            if let Some(doc) = app.documents.get(app.active_doc_idx) {
                                let (snapped, sx, sy) = doc.snap_point(fp.center, snap_thresh);
                                fp.center = snapped;
                                app.active_snap_lines = (sx, sy);
                            }
                        }
                        app.drag_start_canvas = Some(c);
                        changed = true;
                    }
                    DragHandle::Rotate => {
                        let pivot = fp.pivot_world();
                        let raw_a = (c[1] - pivot[1]).atan2(c[0] - pivot[0]) - app.drag_start_angle;
                        let target_a = if shift { snap_angle_15deg(raw_a) } else { raw_a };
                        apply_box_rotate_around_pivot(&mut fp.center, &mut fp.pivot_offset, &mut fp.angle, target_a);
                        changed = true;
                    }
                    DragHandle::Edge(eidx) => {
                        if let Some((oc, os, oa)) = app.drag_orig_box {
                            fp.center = oc;
                            fp.size = os;
                            fp.angle = oa;
                        }
                        apply_box_edge_drag(&mut fp.center, &mut fp.size, fp.angle, eidx, c);
                        changed = true;
                    }
                    DragHandle::Corner(cidx) => {
                        if let Some((oc, os, oa)) = app.drag_orig_box {
                            fp.center = oc;
                            fp.size = os;
                            fp.angle = oa;
                        }
                        let aspect = fp.orig_aspect();
                        apply_box_corner_drag(&mut fp.center, &mut fp.size, fp.angle, cidx, c, shift, aspect);
                        changed = true;
                    }
                    _ => {}
                }
            }
            if changed {
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else {
        app.active_handle = None;
        app.drag_orig_box = None;
        app.active_snap_lines = (None, None);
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
    shift: bool,
    ctrl: bool,
    s2c: &impl Fn(Pos2) -> [f32; 2],
    c2s: &impl Fn([f32; 2]) -> Pos2,
) {
    if primary_pressed || secondary_pressed {
        let Some(p) = pointer else { return };
        if !ensure_paintable_2d_layer(app, false) {
            return;
        }
        let c = s2c(p);
        if let Some(g) = &mut app.interactive_gradient {
            let sa = c2s(g.start);
            let sb = c2s(g.end);
            if p.distance(sa) <= 13.0 {
                if secondary_pressed {
                    g.swapped = !g.swapped;
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                app.active_handle = Some(if ctrl { DragHandle::Move } else { DragHandle::Point(0) });
                app.drag_start_canvas = Some(c);
                return;
            }
            if p.distance(sb) <= 13.0 {
                if secondary_pressed {
                    g.swapped = !g.swapped;
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                app.active_handle = Some(if ctrl { DragHandle::Move } else { DragHandle::Point(1) });
                app.drag_start_canvas = Some(c);
                return;
            }
            // Dragging near the connecting line (or Ctrl+drag) moves BOTH nubs together!
            if dist_to_segment(p, sa, sb) <= 10.0 {
                if secondary_pressed {
                    g.swapped = !g.swapped;
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                app.active_handle = Some(DragHandle::Move);
                app.drag_start_canvas = Some(c);
                return;
            }
            app.commit_interactive();
        }
        app.interactive_gradient = Some(InteractiveGradient {
            start: c,
            end: [c[0] + 1.0, c[1]],
            primary: app.primary_color,
            secondary: app.secondary_color,
            kind: app.tool_settings.gradient_kind,
            mode: app.tool_settings.gradient_mode,
            repeat: app.tool_settings.gradient_repeat,
            alpha_blending: app.tool_settings.alpha_blending,
            swapped: secondary_pressed,
        });
        app.active_handle = Some(DragHandle::Point(1));
        app.drag_start_canvas = Some(c);
        actions.push(AppAction::RefreshInteractiveOverlay);
    } else if primary_down || secondary_down {
        if let (Some(p), Some(handle)) = (pointer, app.active_handle) {
            let c = s2c(p);
            if let Some(g) = &mut app.interactive_gradient {
                match handle {
                    DragHandle::Move => {
                        if let Some(prev) = app.drag_start_canvas {
                            let dx = c[0] - prev[0];
                            let dy = c[1] - prev[1];
                            g.start[0] += dx;
                            g.start[1] += dy;
                            g.end[0] += dx;
                            g.end[1] += dy;
                            app.drag_start_canvas = Some(c);
                            actions.push(AppAction::RefreshInteractiveOverlay);
                        }
                    }
                    DragHandle::Point(idx) => {
                        if ctrl {
                            if let Some(prev) = app.drag_start_canvas {
                                let dx = c[0] - prev[0];
                                let dy = c[1] - prev[1];
                                g.start[0] += dx;
                                g.start[1] += dy;
                                g.end[0] += dx;
                                g.end[1] += dy;
                                app.drag_start_canvas = Some(c);
                            }
                        } else if idx == 0 {
                            g.start = if shift { snap_line_15deg(g.end, c) } else { c };
                        } else {
                            g.end = if shift { snap_line_15deg(g.start, c) } else { c };
                        }
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                    _ => {}
                }
            }
        }
    } else {
        app.active_handle = None;
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_shapes_tool(
    ctx: &egui::Context,
    hovered: bool,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    secondary_down: bool,
    shift: bool,
    ctrl: bool,
    s2c: &impl Fn(Pos2) -> [f32; 2],
    c2s: &impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) {
    if hovered && app.active_handle.is_none() {
        if let (Some(p), Some(sh)) = (pointer, &app.interactive_shape) {
            let c = s2c(p);
            let h = hit_test_8handle_box(
                p,
                c,
                sh.center(),
                sh.size(),
                sh.angle,
                sh.pivot_world(),
                sh.corners_world(),
                sh.edges_world(),
                c2s,
                zoom,
            );
            set_8handle_hover_cursor(ctx, h, sh.angle);
        } else {
            ctx.set_cursor_icon(CursorIcon::Crosshair);
        }
    }

    if primary_pressed || secondary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        if c[0] < -1.0e5 || c[1] < -1.0e5 {
            return;
        }
        if let Some(sh) = &app.interactive_shape {
            let hit = if secondary_pressed {
                // Exact Paint.NET: RMB drag anywhere rotates the active shape around its pivot!
                DragHandle::Rotate
            } else {
                hit_test_8handle_box(
                    p,
                    c,
                    sh.center(),
                    sh.size(),
                    sh.angle,
                    sh.pivot_world(),
                    sh.corners_world(),
                    sh.edges_world(),
                    c2s,
                    zoom,
                )
            };
            // On LMB click completely outside the shape (Rotate hit), Paint.NET starts a NEW shape after committing
            // unless the user specifically right-clicks (RMB) to rotate!
            if primary_pressed && hit == DragHandle::Rotate {
                app.commit_interactive();
            } else {
                let pivot = sh.pivot_world();
                app.active_handle = Some(hit);
                app.drag_start_canvas = Some(c);
                app.drag_orig_box = Some((sh.center(), sh.size(), sh.angle));
                app.drag_start_angle = (c[1] - pivot[1]).atan2(c[0] - pivot[0]) - sh.angle;
                return;
            }
        }
        if !ensure_paintable_2d_layer(app, false) {
            return;
        }
        let (pcol, scol) = if secondary_pressed {
            (app.secondary_color, app.primary_color)
        } else {
            (app.primary_color, app.secondary_color)
        };
        let fill_color = if app.tool_settings.shape_draw_mode == ShapeDrawMode::Filled {
            pcol
        } else {
            scol
        };
        app.interactive_shape = Some(InteractiveShape {
            rect: [c[0], c[1], c[0] + 1.0, c[1] + 1.0],
            angle: 0.0,
            pivot_offset: [0.0, 0.0],
            kind: app.tool_settings.shape_kind,
            draw_mode: app.tool_settings.shape_draw_mode,
            stroke_color: pcol,
            fill_color,
            stroke_width: app.tool_settings.brush_width,
            corner_radius: app.tool_settings.corner_radius,
            dash_style: app.tool_settings.dash_style,
            antialiasing: app.tool_settings.antialiasing,
            alpha_blending: app.tool_settings.alpha_blending,
            swapped: secondary_pressed,
            editing_layer_idx: None,
        });
        // Use Point(99) to denote initial creation drag (supports Ctrl drag-from-center & Shift 1:1!)
        app.active_handle = Some(DragHandle::Point(99));
        app.drag_start_canvas = Some(c);
        app.drag_orig_box = None;
        actions.push(AppAction::RefreshInteractiveOverlay);
    } else if primary_down || secondary_down {
        if let (Some(p), Some(handle)) = (pointer, app.active_handle) {
            let c = s2c(p);
            let snap_thresh = (8.0 / zoom).clamp(2.0, 20.0);
            if let Some(sh) = &mut app.interactive_shape {
                if handle != DragHandle::Point(99) {
                    set_8handle_hover_cursor(ctx, handle, sh.angle);
                }
                match handle {
                    DragHandle::Point(99) => {
                        if let Some(origin) = app.drag_start_canvas {
                            let mut end = c;
                            if shift {
                                let dx = end[0] - origin[0];
                                let dy = end[1] - origin[1];
                                let side = dx.abs().max(dy.abs());
                                end = [origin[0] + side * dx.signum(), origin[1] + side * dy.signum()];
                            }
                            if ctrl {
                                // Paint.NET / standard Ctrl+drag creates shape centered on click point!
                                let hw = (end[0] - origin[0]).abs().max(1.0);
                                let hh = (end[1] - origin[1]).abs().max(1.0);
                                sh.rect = [origin[0] - hw, origin[1] - hh, origin[0] + hw, origin[1] + hh];
                            } else {
                                sh.rect = [
                                    origin[0].min(end[0]),
                                    origin[1].min(end[1]),
                                    origin[0].max(end[0]).max(origin[0].min(end[0]) + 1.0),
                                    origin[1].max(end[1]).max(origin[1].min(end[1]) + 1.0),
                                ];
                            }
                        }
                    }
                    DragHandle::Pivot => {
                        let center = sh.center();
                        sh.pivot_offset = [c[0] - center[0], c[1] - center[1]];
                    }
                    DragHandle::Move => {
                        if let Some(prev) = app.drag_start_canvas {
                            let dx = c[0] - prev[0];
                            let dy = c[1] - prev[1];
                            sh.rect[0] += dx;
                            sh.rect[1] += dy;
                            sh.rect[2] += dx;
                            sh.rect[3] += dy;
                            let center = sh.center();
                            let alt_no_snap = ctx.input(|i| i.modifiers.alt);
                            if alt_no_snap {
                                app.active_snap_lines = (None, None);
                            } else if let Some(doc) = app.documents.get(app.active_doc_idx) {
                                let (sn, sx, sy) = doc.snap_point(center, snap_thresh);
                                let sdx = sn[0] - center[0];
                                let sdy = sn[1] - center[1];
                                sh.rect[0] += sdx;
                                sh.rect[2] += sdx;
                                sh.rect[1] += sdy;
                                sh.rect[3] += sdy;
                                app.active_snap_lines = (sx, sy);
                            }
                            app.drag_start_canvas = Some(c);
                        }
                    }
                    DragHandle::Rotate => {
                        let pivot = sh.pivot_world();
                        let raw_a = (c[1] - pivot[1]).atan2(c[0] - pivot[0]) - app.drag_start_angle;
                        let target_a = if shift { snap_angle_15deg(raw_a) } else { raw_a };
                        let mut center = sh.center();
                        let size = sh.size();
                        apply_box_rotate_around_pivot(&mut center, &mut sh.pivot_offset, &mut sh.angle, target_a);
                        sh.set_center_size(center, size);
                    }
                    DragHandle::Edge(eidx) => {
                        let (mut center, mut size, oa) = app.drag_orig_box.unwrap_or((sh.center(), sh.size(), sh.angle));
                        sh.angle = oa;
                        apply_box_edge_drag(&mut center, &mut size, sh.angle, eidx, c);
                        sh.set_center_size(center, size);
                    }
                    DragHandle::Corner(cidx) => {
                        let (mut center, mut size, oa) = app.drag_orig_box.unwrap_or((sh.center(), sh.size(), sh.angle));
                        sh.angle = oa;
                        let orig_aspect = if shift { 1.0 } else { (size[0] / size[1].max(1.0)).max(0.01) };
                        apply_box_corner_drag(&mut center, &mut size, sh.angle, cidx, c, shift, orig_aspect);
                        sh.set_center_size(center, size);
                    }
                    _ => {}
                }
                actions.push(AppAction::RefreshInteractiveOverlay);
            }
        }
    } else {
        app.active_handle = None;
        app.drag_orig_box = None;
        app.active_snap_lines = (None, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_curve_tool(
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    secondary_down: bool,
    shift: bool,
    ctrl: bool,
    s2c: &impl Fn(Pos2) -> [f32; 2],
    c2s: &impl Fn([f32; 2]) -> Pos2,
) {
    if primary_pressed || secondary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        if let Some(cv) = &mut app.interactive_curve {
            // Generous 16px hit radius on all 4 Paint.NET curve nubs!
            for (i, pt) in cv.pts.iter().enumerate() {
                if p.distance(c2s(*pt)) <= 16.0 {
                    // Paint.NET signature: dragging middle nubs with RMB switches to Cubic Bezier, LMB switches to Spline!
                    if i == 1 || i == 2 {
                        let want_spline = primary_pressed;
                        cv.spline_mode = want_spline;
                        app.tool_settings.curve_spline_mode = want_spline;
                    }
                    app.active_handle = Some(if ctrl { DragHandle::Move } else { DragHandle::Point(i) });
                    app.drag_start_canvas = Some(c);
                    actions.push(AppAction::RefreshInteractiveOverlay);
                    return;
                }
            }
            // Clicking along the curve body (or Ctrl+drag) moves ALL 4 nubs together!
            let bez = if cv.spline_mode { spline4_to_bezier(cv.pts) } else { cv.pts };
            let mut near_body = false;
            for step in 0..20 {
                let a = c2s(eval_cubic_bezier(bez, step as f32 / 20.0));
                let b = c2s(eval_cubic_bezier(bez, (step + 1) as f32 / 20.0));
                if dist_to_segment(p, a, b) <= 9.0 {
                    near_body = true;
                    break;
                }
            }
            if near_body {
                app.active_handle = Some(DragHandle::Move);
                app.drag_start_canvas = Some(c);
                return;
            }
            app.commit_interactive();
        }
        if !ensure_paintable_2d_layer(app, false) {
            return;
        }
        let col = if secondary_pressed {
            app.secondary_color
        } else {
            app.primary_color
        };
        app.interactive_curve = Some(InteractiveCurve {
            pts: [c, c, c, c],
            color: col,
            width: app.tool_settings.brush_width,
            dash: app.tool_settings.dash_style,
            arrow_start: app.tool_settings.arrow_start,
            arrow_end: app.tool_settings.arrow_end,
            antialiasing: app.tool_settings.antialiasing,
            alpha_blending: app.tool_settings.alpha_blending,
            swapped: secondary_pressed,
            spline_mode: app.tool_settings.curve_spline_mode,
        });
        app.active_handle = Some(DragHandle::Point(99));
        app.drag_start_canvas = Some(c);
        actions.push(AppAction::RefreshInteractiveOverlay);
    } else if primary_down || secondary_down {
        if let (Some(p), Some(handle)) = (pointer, app.active_handle) {
            let c = s2c(p);
            if let Some(cv) = &mut app.interactive_curve {
                match handle {
                    DragHandle::Move => {
                        if let Some(prev) = app.drag_start_canvas {
                            let dx = c[0] - prev[0];
                            let dy = c[1] - prev[1];
                            for pt in &mut cv.pts {
                                pt[0] += dx;
                                pt[1] += dy;
                            }
                            app.drag_start_canvas = Some(c);
                        }
                    }
                    DragHandle::Point(99) => {
                        let s = cv.pts[0];
                        let end = if shift { snap_line_15deg(s, c) } else { c };
                        cv.pts[3] = end;
                        cv.pts[1] = [s[0] + (end[0] - s[0]) * 0.333, s[1] + (end[1] - s[1]) * 0.333];
                        cv.pts[2] = [s[0] + (end[0] - s[0]) * 0.667, s[1] + (end[1] - s[1]) * 0.667];
                    }
                    DragHandle::Point(idx) if idx < 4 => {
                        let pt = if shift && idx == 0 {
                            snap_line_15deg(cv.pts[3], c)
                        } else if shift && idx == 3 {
                            snap_line_15deg(cv.pts[0], c)
                        } else {
                            c
                        };
                        cv.pts[idx] = pt;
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

/// Feature #4: Interactive Multi-Node Cubic Bézier Vector Pen Tool!
#[allow(clippy::too_many_arguments)]
fn handle_vector_pen_tool(
    app: &mut PaintItApp,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
) {
    if secondary_pressed {
        if let Some(p) = pointer {
            // Right-click near a node deletes it; otherwise pops last node
            let hit = app
                .vector_path
                .nodes
                .iter()
                .enumerate()
                .find(|(_, n)| p.distance(c2s(n.pos)) <= 12.0)
                .map(|(i, _)| i);
            if let Some(i) = hit {
                app.vector_path.nodes.remove(i);
                if app.vector_path.nodes.len() < 3 {
                    app.vector_path.closed = false;
                }
            } else {
                app.vector_path.nodes.pop();
            }
        }
        return;
    }

    if primary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);

        // 1. Hit-test existing Bezier tangent handles first (encoded as 1000+i for handle_in, 2000+i for handle_out)
        for (i, n) in app.vector_path.nodes.iter().enumerate() {
            if n.handle_out[0].abs() > 1.0 || n.handle_out[1].abs() > 1.0 {
                if p.distance(c2s(n.abs_out())) <= 11.0 {
                    app.active_handle = Some(DragHandle::Point(2000 + i));
                    app.vector_path.selected_node = Some(i);
                    return;
                }
            }
            if n.handle_in[0].abs() > 1.0 || n.handle_in[1].abs() > 1.0 {
                if p.distance(c2s(n.abs_in())) <= 11.0 {
                    app.active_handle = Some(DragHandle::Point(1000 + i));
                    app.vector_path.selected_node = Some(i);
                    return;
                }
            }
        }

        // 2. Hit-test existing anchor nodes (clicking node 0 with >=3 nodes closes the path!)
        for (i, n) in app.vector_path.nodes.iter().enumerate() {
            if p.distance(c2s(n.pos)) <= 12.0 {
                if i == 0 && !app.vector_path.closed && app.vector_path.nodes.len() >= 3 {
                    app.vector_path.closed = true;
                    app.vector_path.selected_node = Some(0);
                    return;
                }
                app.active_handle = Some(DragHandle::Point(i));
                app.vector_path.selected_node = Some(i);
                return;
            }
        }

        // 3. Place new node and immediately allow dragging symmetric tangent handles (encoded as 3000+idx)
        let idx = app.vector_path.nodes.len();
        app.vector_path.nodes.push(PenNode::corner(c));
        app.vector_path.selected_node = Some(idx);
        app.active_handle = Some(DragHandle::Point(3000 + idx));
    } else if primary_down {
        if let (Some(p), Some(DragHandle::Point(code))) = (pointer, app.active_handle) {
            let c = s2c(p);
            if code >= 3000 {
                let idx = code - 3000;
                if let Some(n) = app.vector_path.nodes.get_mut(idx) {
                    let dx = c[0] - n.pos[0];
                    let dy = c[1] - n.pos[1];
                    n.handle_out = [dx, dy];
                    n.handle_in = [-dx, -dy];
                }
            } else if code >= 2000 {
                let idx = code - 2000;
                if let Some(n) = app.vector_path.nodes.get_mut(idx) {
                    n.handle_out = [c[0] - n.pos[0], c[1] - n.pos[1]];
                }
            } else if code >= 1000 {
                let idx = code - 1000;
                if let Some(n) = app.vector_path.nodes.get_mut(idx) {
                    n.handle_in = [c[0] - n.pos[0], c[1] - n.pos[1]];
                }
            } else if let Some(n) = app.vector_path.nodes.get_mut(code) {
                n.pos = c;
            }
        }
    } else {
        app.active_handle = None;
    }
}

/// Feature #9: Interactive 3x3 / 4x4 Mesh Warp lattice handle dragging!
#[allow(clippy::too_many_arguments)]
fn handle_mesh_warp_tool(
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
        if let Some(mw) = &mut app.mesh_warp {
            for (i, pt) in mw.pts.iter().enumerate() {
                if p.distance(c2s(*pt)) <= 14.0 {
                    mw.dragging_handle = Some(i);
                    return;
                }
            }
        } else {
            actions.push(AppAction::StartMeshWarp);
        }
    } else if primary_down {
        if let Some(p) = pointer {
            let c = s2c(p);
            if let Some(mw) = &mut app.mesh_warp {
                if let Some(idx) = mw.dragging_handle {
                    if let Some(pt) = mw.pts.get_mut(idx) {
                        *pt = c;
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
            }
        }
    } else if let Some(mw) = &mut app.mesh_warp {
        mw.dragging_handle = None;
    }
}

/// Interactive SVG Logo Studio Tool: Transform, Dynamic Boolean Overlap, Spline Spine Bending & Freeform Node Editing!
#[allow(clippy::too_many_arguments)]
fn handle_vector_logo_tool(
    app: &mut PaintItApp,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    double_clicked: bool,
    s2c: impl Fn(Pos2) -> [f32; 2],
    c2s: impl Fn([f32; 2]) -> Pos2,
) {
    let mode = app.tool_settings.vector_edit_mode;

    // Right-click deletes a spine point (SplineBend) or contour node (EditNodes)
    if secondary_pressed {
        if let Some(p) = pointer {
            let mut changed = false;
            if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                    if let Some(sel) = app.selected_vector_obj {
                        if let Some(obj) = vdata.objects.get_mut(sel) {
                            if mode == VectorEditMode::SplineBend && obj.bend_enabled && obj.spine.len() > 2 {
                                if let Some((i, _)) = obj
                                    .spine
                                    .iter()
                                    .enumerate()
                                    .find(|(_, sp)| p.distance(c2s(**sp)) <= 14.0)
                                {
                                    obj.spine.remove(i);
                                    changed = true;
                                }
                            } else if mode == VectorEditMode::EditNodes && obj.custom_nodes.len() > 3 {
                                if let Some((i, _)) = obj
                                    .custom_nodes
                                    .iter()
                                    .enumerate()
                                    .find(|(_, n)| p.distance(c2s(n.pos)) <= 14.0)
                                {
                                    obj.custom_nodes.remove(i);
                                    app.selected_vector_node = None;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
                if changed {
                    doc.active_layer_mut().rerender_smart();
                    doc.mark_dirty_all();
                    doc.push_history("Remove Vector Point");
                }
            }
        }
        return;
    }

    // Double-click on a contour node toggles Sharp <-> Smooth instantly!
    if double_clicked && mode == VectorEditMode::EditNodes {
        if let Some(p) = pointer {
            let mut changed = false;
            if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                    if let Some(sel) = app.selected_vector_obj {
                        if let Some(obj) = vdata.objects.get_mut(sel) {
                            if let Some((i, n)) = obj
                                .custom_nodes
                                .iter_mut()
                                .enumerate()
                                .find(|(_, n)| p.distance(c2s(n.pos)) <= 14.0)
                            {
                                n.sharpness = if n.sharpness > 0.5 { 0.1 } else { 1.0 };
                                app.selected_vector_node = Some(i);
                                changed = true;
                            }
                        }
                    }
                }
                if changed {
                    doc.active_layer_mut().rerender_smart();
                    doc.mark_dirty_all();
                    doc.push_history("Toggle Node Sharpness");
                }
            }
            if changed {
                return;
            }
        }
    }

    if primary_pressed {
        let Some(p) = pointer else { return };
        let c = s2c(p);
        app.vector_drag_dirty = false;

        // Ensure active layer is a Vector Logo layer (or check hits first)
        let is_vec = app
            .active_doc()
            .map(|d| d.active_layer_ref().is_vector())
            .unwrap_or(false);

        if is_vec {
            if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                    // 1. Spline Bend Mode: drag existing spine points or click spine curve to insert a new bend point!
                    if mode == VectorEditMode::SplineBend {
                        if let Some(sel) = app.selected_vector_obj {
                            if let Some(obj) = vdata.objects.get_mut(sel) {
                                obj.bend_enabled = true;
                                obj.ensure_spine();
                                // Hit existing spine point
                                for (i, sp) in obj.spine.iter().enumerate() {
                                    if p.distance(c2s(*sp)) <= 16.0 {
                                        app.active_handle = Some(DragHandle::Point(5000 + i));
                                        app.drag_start_canvas = Some(c);
                                        return;
                                    }
                                }
                                // Click near spine polyline -> insert a new bend point at exact segment!
                                let mut best_seg: Option<(usize, f32)> = None;
                                for i in 0..obj.spine.len().saturating_sub(1) {
                                    let a = c2s(obj.spine[i]);
                                    let b = c2s(obj.spine[i + 1]);
                                    let d = dist_to_segment(p, a, b);
                                    if d <= 16.0 {
                                        if best_seg.map(|(_, bd)| d < bd).unwrap_or(true) {
                                            best_seg = Some((i + 1, d));
                                        }
                                    }
                                }
                                if let Some((ins_idx, _)) = best_seg {
                                    obj.spine.insert(ins_idx, c);
                                    app.active_handle = Some(DragHandle::Point(5000 + ins_idx));
                                    app.vector_drag_dirty = true;
                                    doc.active_layer_mut().rerender_smart();
                                    doc.mark_dirty_all();
                                    return;
                                }
                            }
                        }
                    }

                    // 2. Edit Nodes Mode: drag existing vertex or click edge to insert new node!
                    if mode == VectorEditMode::EditNodes {
                        if let Some(sel) = app.selected_vector_obj {
                            if let Some(obj) = vdata.objects.get_mut(sel) {
                                obj.convert_to_editable_nodes();
                                for (i, n) in obj.custom_nodes.iter().enumerate() {
                                    if p.distance(c2s(n.pos)) <= 14.0 {
                                        app.selected_vector_node = Some(i);
                                        app.active_handle = Some(DragHandle::Point(6000 + i));
                                        app.drag_start_canvas = Some(c);
                                        return;
                                    }
                                }
                                // Click near an edge -> insert new node!
                                let nn = obj.custom_nodes.len();
                                let mut best_edge: Option<(usize, f32)> = None;
                                for i in 0..nn {
                                    let a = c2s(obj.custom_nodes[i].pos);
                                    let b = c2s(obj.custom_nodes[(i + 1) % nn].pos);
                                    let d = dist_to_segment(p, a, b);
                                    if d <= 13.0 {
                                        if best_edge.map(|(_, bd)| d < bd).unwrap_or(true) {
                                            best_edge = Some((i + 1, d));
                                        }
                                    }
                                }
                                if let Some((ins_idx, _)) = best_edge {
                                    obj.custom_nodes.insert(
                                        ins_idx,
                                        LogoNode {
                                            pos: c,
                                            sharpness: 0.25,
                                        },
                                    );
                                    app.selected_vector_node = Some(ins_idx);
                                    app.active_handle = Some(DragHandle::Point(6000 + ins_idx));
                                    app.vector_drag_dirty = true;
                                    doc.active_layer_mut().rerender_smart();
                                    doc.mark_dirty_all();
                                    return;
                                }
                            }
                        }
                    }

                    // 3. Transform Mode: check resize corners & rotation handle on currently selected shape
                    if let Some(sel) = app.selected_vector_obj {
                        if let Some(obj) = vdata.objects.get(sel) {
                            let b = obj.world_bounds();
                            let corners = [
                                [b[0], b[1]],
                                [b[2], b[1]],
                                [b[2], b[3]],
                                [b[0], b[3]],
                            ];
                            for (ci, cp) in corners.iter().enumerate() {
                                if p.distance(c2s(*cp)) <= 12.0 {
                                    app.active_handle = Some(DragHandle::Corner(ci));
                                    app.drag_start_canvas = Some(c);
                                    return;
                                }
                            }
                            // Top rotation lollipop
                            let rot_knob = pos2(c2s([(b[0] + b[2]) * 0.5, b[1]]).x, c2s([0.0, b[1]]).y - 24.0);
                            if p.distance(rot_knob) <= 12.0 {
                                app.active_handle = Some(DragHandle::Rotate);
                                app.drag_start_canvas = Some(c);
                                app.drag_start_angle = (c[1] - obj.center[1]).atan2(c[0] - obj.center[0])
                                    - obj.rotation_deg.to_radians();
                                return;
                            }
                        }
                    }

                    // 4. Hit-test any shape in top-down order -> select & move!
                    for idx in (0..vdata.objects.len()).rev() {
                        if vdata.objects[idx].visible && vdata.objects[idx].hit_test(c) {
                            app.selected_vector_obj = Some(idx);
                            app.active_handle = Some(DragHandle::Move);
                            app.drag_start_canvas = Some(c);
                            return;
                        }
                    }
                }
            }
        }

        // 5. Clicked empty canvas -> create a brand-new live SVG Logo Shape right where you drag!
        let fill = app.primary_color;
        let stroke = app.secondary_color;
        let kind = app.tool_settings.logo_shape_kind;
        let bool_op = app.tool_settings.logo_boolean_op;
        if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
            if !doc.active_layer_ref().is_vector() {
                let vlayer = Layer::new_vector_layer("SVG Logo", doc.width, doc.height, VectorLayerData::new());
                let ins = (doc.active_layer + 1).min(doc.layers.len());
                doc.layers.insert(ins, vlayer);
                doc.active_layer = ins;
            }
            if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                let idx = vdata.add_primitive(kind, c, [24.0, 24.0], fill, stroke);
                if let Some(obj) = vdata.objects.get_mut(idx) {
                    obj.boolean_op = bool_op;
                }
                app.selected_vector_obj = Some(idx);
                app.active_handle = Some(DragHandle::Point(7000)); // Dragging out initial size/spine
                app.drag_start_canvas = Some(c);
                app.vector_drag_dirty = true;
            }
            doc.active_layer_mut().rerender_smart();
            doc.mark_dirty_all();
        }
    } else if primary_down {
        if let (Some(p), Some(handle)) = (pointer, app.active_handle) {
            let c = s2c(p);
            let mut changed = false;
            if let Some(doc) = app.documents.get_mut(app.active_doc_idx) {
                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                    if let Some(sel) = app.selected_vector_obj {
                        if let Some(obj) = vdata.objects.get_mut(sel) {
                            match handle {
                                DragHandle::Move => {
                                    if let Some(prev) = app.drag_start_canvas {
                                        let dx = c[0] - prev[0];
                                        let dy = c[1] - prev[1];
                                        if dx.abs() > 0.05 || dy.abs() > 0.05 {
                                            obj.translate(dx, dy);
                                            app.drag_start_canvas = Some(c);
                                            changed = true;
                                        }
                                    }
                                }
                                DragHandle::Rotate => {
                                    let a = (c[1] - obj.center[1]).atan2(c[0] - obj.center[0]);
                                    obj.rotation_deg = (a - app.drag_start_angle).to_degrees();
                                    changed = true;
                                }
                                DragHandle::Corner(_) => {
                                    let nw = ((c[0] - obj.center[0]).abs() * 2.0).max(16.0);
                                    let nh = ((c[1] - obj.center[1]).abs() * 2.0).max(16.0);
                                    let sx = nw / obj.size[0].max(1.0);
                                    let sy = nh / obj.size[1].max(1.0);
                                    obj.size = [nw, nh];
                                    if obj.bend_enabled {
                                        let oc = obj.center;
                                        for pt in &mut obj.spine {
                                            pt[0] = oc[0] + (pt[0] - oc[0]) * sx;
                                            pt[1] = oc[1] + (pt[1] - oc[1]) * sy;
                                        }
                                    }
                                    changed = true;
                                }
                                DragHandle::Point(code) if code == 7000 => {
                                    if let Some(start) = app.drag_start_canvas {
                                        let cx = (start[0] + c[0]) * 0.5;
                                        let cy = (start[1] + c[1]) * 0.5;
                                        let w = (c[0] - start[0]).abs().max(24.0);
                                        let h = (c[1] - start[1]).abs().max(24.0);
                                        obj.center = [cx, cy];
                                        obj.size = [w, h];
                                        obj.spine = vec![
                                            [start[0], start[1]],
                                            [cx, cy],
                                            [c[0], c[1]],
                                        ];
                                        changed = true;
                                    }
                                }
                                DragHandle::Point(code) if code >= 6000 => {
                                    let ni = code - 6000;
                                    if let Some(node) = obj.custom_nodes.get_mut(ni) {
                                        node.pos = c;
                                        changed = true;
                                    }
                                }
                                DragHandle::Point(code) if code >= 5000 => {
                                    let si = code - 5000;
                                    if let Some(pt) = obj.spine.get_mut(si) {
                                        *pt = c;
                                        changed = true;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                if changed {
                    app.vector_drag_dirty = true;
                    doc.active_layer_mut().rerender_smart();
                    doc.mark_dirty_all();
                }
            }
        }
    } else {
        if app.vector_drag_dirty {
            app.vector_drag_dirty = false;
            if let Some(doc) = app.active_doc_mut() {
                doc.push_history("Edit SVG Logo");
            }
        }
        app.active_handle = None;
    }
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len2 = ab.length_sq().max(1e-5);
    let t = ((p - a).dot(ab) / len2).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

fn text_move_nub_screen(
    app: &PaintItApp,
    t: &InteractiveText,
    c2s: &impl Fn([f32; 2]) -> Pos2,
) -> (Pos2, [f32; 2], f32) {
    let (caret, lh, bounds) = crate::tools::text::measure_text_caret_and_bounds(
        &t.text,
        t.cursor_byte,
        t.pos,
        &app.tool_settings.font_family,
        app.tool_settings.font_size,
        app.tool_settings.font_bold,
        app.tool_settings.font_italic,
        app.tool_settings.text_align,
    );
    let br_s = c2s([bounds[2], bounds[3]]);
    (pos2(br_s.x + 12.0, br_s.y + 10.0), caret, lh)
}

#[allow(clippy::too_many_arguments)]
fn handle_text_tool(
    ctx: &egui::Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
    pointer: Option<Pos2>,
    primary_pressed: bool,
    secondary_pressed: bool,
    primary_down: bool,
    s2c: &impl Fn(Pos2) -> [f32; 2],
    c2s: &impl Fn([f32; 2]) -> Pos2,
) {
    if primary_pressed || secondary_pressed {
        if let Some(p) = pointer {
            let c = s2c(p);
            if let Some(txt) = &app.interactive_text {
                let (nub, _, _) = text_move_nub_screen(app, txt, c2s);
                let top_left_nub = c2s([txt.pos[0] - 10.0, txt.pos[1] - 10.0]);
                if primary_pressed && (p.distance(nub) <= 14.0 || p.distance(top_left_nub) <= 12.0) {
                    app.active_handle = Some(DragHandle::Move);
                    app.drag_start_canvas = Some(c);
                    return;
                }
                app.commit_interactive();
            }
            if !ensure_paintable_2d_layer(app, false) {
                return;
            }
            let col = if secondary_pressed {
                app.secondary_color
            } else {
                app.primary_color
            };
            app.interactive_text = Some(InteractiveText {
                pos: c,
                text: String::new(),
                cursor_byte: 0,
                color: col,
                strikethrough: app.tool_settings.font_strikethrough,
                antialiasing: app.tool_settings.antialiasing,
                alpha_blending: app.tool_settings.alpha_blending,
                swapped: secondary_pressed,
                editing_layer_idx: None,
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

    if app.interactive_text.is_some() && !ctx.wants_keyboard_input() {
        let mut changed = false;
        ctx.input(|i| {
            for ev in &i.events {
                let Some(t) = &mut app.interactive_text else {
                    break;
                };
                // Keep cursor_byte strictly on a valid UTF-8 char boundary
                t.cursor_byte = t.cursor_byte.min(t.text.len());
                while t.cursor_byte > 0 && !t.text.is_char_boundary(t.cursor_byte) {
                    t.cursor_byte -= 1;
                }
                match ev {
                    egui::Event::Text(s) => {
                        t.text.insert_str(t.cursor_byte, s);
                        t.cursor_byte += s.len();
                        changed = true;
                    }
                    egui::Event::Copy => {
                        if !t.text.is_empty() {
                            let _ = crate::io::copy_text_to_clipboard(&t.text);
                        }
                    }
                    egui::Event::Cut => {
                        if !t.text.is_empty() {
                            let _ = crate::io::copy_text_to_clipboard(&t.text);
                            t.text.clear();
                            t.cursor_byte = 0;
                            changed = true;
                        }
                    }
                    egui::Event::Paste(s) => {
                        let clean = s.replace("\r\n", "\n").replace('\r', "\n");
                        t.text.insert_str(t.cursor_byte, &clean);
                        t.cursor_byte += clean.len();
                        changed = true;
                    }
                    egui::Event::Key { key: Key::Backspace, pressed: true, .. } => {
                        if t.cursor_byte > 0 {
                            let mut prev = t.cursor_byte - 1;
                            while prev > 0 && !t.text.is_char_boundary(prev) {
                                prev -= 1;
                            }
                            t.text.drain(prev..t.cursor_byte);
                            t.cursor_byte = prev;
                            changed = true;
                        }
                    }
                    egui::Event::Key { key: Key::Delete, pressed: true, .. } => {
                        if t.cursor_byte < t.text.len() {
                            let mut next = t.cursor_byte + 1;
                            while next < t.text.len() && !t.text.is_char_boundary(next) {
                                next += 1;
                            }
                            t.text.drain(t.cursor_byte..next);
                            changed = true;
                        }
                    }
                    egui::Event::Key { key: Key::ArrowLeft, pressed: true, .. } => {
                        if t.cursor_byte > 0 {
                            let mut prev = t.cursor_byte - 1;
                            while prev > 0 && !t.text.is_char_boundary(prev) {
                                prev -= 1;
                            }
                            t.cursor_byte = prev;
                        }
                    }
                    egui::Event::Key { key: Key::ArrowRight, pressed: true, .. } => {
                        if t.cursor_byte < t.text.len() {
                            let mut next = t.cursor_byte + 1;
                            while next < t.text.len() && !t.text.is_char_boundary(next) {
                                next += 1;
                            }
                            t.cursor_byte = next;
                        }
                    }
                    egui::Event::Key { key: Key::Home, pressed: true, .. } => {
                        let line_start = t.text[..t.cursor_byte].rfind('\n').map(|p| p + 1).unwrap_or(0);
                        t.cursor_byte = line_start;
                    }
                    egui::Event::Key { key: Key::End, pressed: true, .. } => {
                        let line_end = t.text[t.cursor_byte..]
                            .find('\n')
                            .map(|p| t.cursor_byte + p)
                            .unwrap_or(t.text.len());
                        t.cursor_byte = line_end;
                    }
                    egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } => {
                        if modifiers.shift {
                            t.text.insert(t.cursor_byte, '\n');
                            t.cursor_byte += 1;
                            changed = true;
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

fn draw_nub(painter: &Painter, pos: Pos2, accent: Color32) {
    painter.circle_filled(pos, 5.2, Color32::WHITE);
    painter.circle_stroke(pos, 5.2, Stroke::new(1.7, Color32::BLACK));
    painter.circle_filled(pos, 2.3, accent);
}

fn draw_square_nub(painter: &Painter, pos: Pos2, accent: Color32, hovered: bool) {
    let sz = if hovered { 10.5 } else { 8.5 };
    let r = Rect::from_center_size(pos, vec2(sz, sz));
    painter.rect_filled(r, 1.5, Color32::WHITE);
    painter.rect_stroke(r, 1.5, Stroke::new(1.5, Color32::BLACK), egui::StrokeKind::Middle);
    painter.rect_filled(r.shrink(2.2), 0.5, accent);
}

fn draw_8handle_box_gizmo(
    painter: &Painter,
    corners_world: [[f32; 2]; 4],
    edges_world: [[f32; 2]; 4],
    pivot_world: [f32; 2],
    c2s: &impl Fn([f32; 2]) -> Pos2,
    accent: Color32,
    pointer_pos: Option<Pos2>,
) {
    let sc: Vec<Pos2> = corners_world.iter().map(|&c| c2s(c)).collect();
    painter.add(Shape::closed_line(sc.clone(), Stroke::new(2.2, Color32::from_black_alpha(170))));
    painter.add(Shape::closed_line(sc.clone(), Stroke::new(1.3, accent)));
    // 4 Corner nubs
    for &cp in &sc {
        let hov = pointer_pos.map(|mp| mp.distance(cp) <= 10.5).unwrap_or(false);
        draw_square_nub(painter, cp, accent, hov);
    }
    // 4 Side-edge midpoint nubs (Paint.NET exact!)
    for ew in edges_world {
        let ep = c2s(ew);
        let hov = pointer_pos.map(|mp| mp.distance(ep) <= 10.5).unwrap_or(false);
        draw_square_nub(painter, ep, Color32::from_rgb(245, 250, 255), hov);
    }
    // Movable rotation pivot crosshair (Paint.NET exact!)
    let pv = c2s(pivot_world);
    let pv_hov = pointer_pos.map(|mp| mp.distance(pv) <= 9.0).unwrap_or(false);
    let pv_r = if pv_hov { 7.5 } else { 6.0 };
    painter.circle_stroke(pv, pv_r + 1.0, Stroke::new(1.8, Color32::BLACK));
    painter.circle_stroke(pv, pv_r, Stroke::new(1.3, accent));
    painter.line_segment([pos2(pv.x - pv_r - 3.0, pv.y), pos2(pv.x + pv_r + 3.0, pv.y)], Stroke::new(1.2, Color32::BLACK));
    painter.line_segment([pos2(pv.x, pv.y - pv_r - 3.0), pos2(pv.x, pv.y + pv_r + 3.0)], Stroke::new(1.2, Color32::BLACK));
    painter.circle_filled(pv, 2.0, accent);
}

#[allow(clippy::too_many_arguments)]
fn draw_tool_overlays(
    ctx: &egui::Context,
    painter: &Painter,
    app: &PaintItApp,
    pointer_pos: Option<Pos2>,
    view_rect: Rect,
    c2s: &impl Fn([f32; 2]) -> Pos2,
    zoom: f32,
) {
    // Live brush circle cursor for all brush-based tools
    if matches!(
        app.active_tool,
        ToolId::Paintbrush
            | ToolId::Eraser
            | ToolId::CloneStamp
            | ToolId::Recolor
            | ToolId::HealingBrush
            | ToolId::ContentAwareRemove
            | ToolId::Smudge
            | ToolId::Liquify
            | ToolId::DodgeBurn
            | ToolId::BlurSharpen
    ) {
        if let Some(p) = pointer_pos {
            if view_rect.contains(p) {
                let r = (app.tool_settings.brush_width * 0.5 * zoom).max(2.0);
                let col = if app.active_tool == ToolId::ContentAwareRemove {
                    Color32::from_rgb(255, 95, 110)
                } else {
                    Color32::WHITE
                };
                painter.circle_stroke(p, r, Stroke::new(1.6, Color32::BLACK));
                painter.circle_stroke(p, (r - 1.0).max(1.0), Stroke::new(1.0, col));
            }
        }
    }

    // 1x1 pixel highlight cursor for Pencil at >= 300% zoom!
    if app.active_tool == ToolId::Pencil && zoom >= 3.0 {
        if let Some([cx, cy]) = app.cursor_canvas_pos {
            let ix = cx.floor();
            let iy = cy.floor();
            let r = Rect::from_two_pos(c2s([ix, iy]), c2s([ix + 1.0, iy + 1.0]));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, Color32::BLACK), egui::StrokeKind::Outside);
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, Color32::WHITE), egui::StrokeKind::Inside);
        }
    }

    // Color Picker live color preview ring!
    if app.active_tool == ToolId::ColorPicker {
        if let (Some(p), Some([cx, cy])) = (pointer_pos, app.cursor_canvas_pos) {
            if view_rect.contains(p) {
                if let Some(col) = sample_picker_color(app, cx.floor() as i32, cy.floor() as i32) {
                    let ring_c = pos2(p.x + 18.0, p.y - 18.0);
                    painter.circle_filled(ring_c, 10.0, col.to_egui_opaque());
                    painter.circle_stroke(ring_c, 10.0, Stroke::new(2.2, Color32::BLACK));
                    painter.circle_stroke(ring_c, 8.5, Stroke::new(1.4, Color32::WHITE));
                }
            }
        }
    }

    // Clone Stamp / Healing Brush anchor + LIVE dual-ring moving source indicator!
    if matches!(app.active_tool, ToolId::CloneStamp | ToolId::HealingBrush) {
        if let Some(anchor) = app.clone_anchor {
            let sp = c2s(anchor);
            painter.circle_stroke(sp, 7.0, Stroke::new(1.5, TPX_EMERALD));
            painter.line_segment([pos2(sp.x - 10.0, sp.y), pos2(sp.x + 10.0, sp.y)], Stroke::new(1.2, TPX_EMERALD));
            painter.line_segment([pos2(sp.x, sp.y - 10.0), pos2(sp.x, sp.y + 10.0)], Stroke::new(1.2, TPX_EMERALD));
        }
        if let (Some(offset), Some([cx, cy])) = (app.clone_offset, app.cursor_canvas_pos) {
            let src_p = c2s([cx + offset[0], cy + offset[1]]);
            let r = (app.tool_settings.brush_width * 0.5 * zoom).max(4.0);
            painter.circle_stroke(src_p, r, Stroke::new(1.6, Color32::BLACK));
            painter.circle_stroke(src_p, (r - 1.0).max(2.0), Stroke::new(1.2, TPX_MINT));
            painter.line_segment([pos2(src_p.x - 5.0, src_p.y), pos2(src_p.x + 5.0, src_p.y)], Stroke::new(1.2, TPX_MINT));
            painter.line_segment([pos2(src_p.x, src_p.y - 5.0), pos2(src_p.x, src_p.y + 5.0)], Stroke::new(1.2, TPX_MINT));
        }
    }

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
        } else if app.active_tool == ToolId::Zoom {
            let r = Rect::from_two_pos(c2s(s), c2s(e));
            if r.width().hypot(r.height()) >= 6.0 {
                painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(90, 195, 255, 32));
                painter.rect_stroke(r, 0.0, Stroke::new(1.5, Color32::from_rgb(90, 195, 255)), egui::StrokeKind::Middle);
            }
        }
    }
    if !app.lasso_points.is_empty() {
        let pts: Vec<Pos2> = app.lasso_points.iter().map(|&(x, y)| c2s([x, y])).collect();
        if pts.len() >= 3 {
            painter.add(Shape::closed_line(pts, Stroke::new(1.5, TPX_EMERALD)));
        } else {
            painter.add(Shape::line(pts, Stroke::new(1.5, TPX_EMERALD)));
        }
    }

    // 4-Corner Perspective Quad & Nubs
    if let Some(pt) = &app.perspective_transform {
        let sc: Vec<Pos2> = pt.corners.iter().map(|&c| c2s(c)).collect();
        painter.add(Shape::closed_line(sc.clone(), Stroke::new(1.6, TPX_EMERALD)));
        painter.line_segment([sc[0], sc[2]], Stroke::new(0.9, Color32::from_rgba_unmultiplied(73, 236, 193, 120)));
        painter.line_segment([sc[1], sc[3]], Stroke::new(0.9, Color32::from_rgba_unmultiplied(73, 236, 193, 120)));
        for cp in sc {
            draw_nub(painter, cp, TPX_EMERALD);
        }
    }

    // Paint.NET 8-Handle + Movable Pivot Gizmo for Move Selected Pixels (incl. Paste!)
    if let Some(fp) = &app.floating_pixels {
        draw_8handle_box_gizmo(
            painter,
            fp.corners_world(),
            fp.edges_world(),
            fp.pivot_world(),
            c2s,
            TPX_EMERALD,
            pointer_pos,
        );
    }

    // Paint.NET 8-Handle + Movable Pivot Gizmo for Move Selection!
    if let Some(fs) = &app.floating_selection {
        draw_8handle_box_gizmo(
            painter,
            fs.corners_world(),
            fs.edges_world(),
            fs.pivot_world(),
            c2s,
            Color32::from_rgb(95, 200, 255),
            pointer_pos,
        );
    }

    // Paint.NET 8-Handle + Movable Pivot Gizmo for Shapes!
    if let Some(sh) = &app.interactive_shape {
        draw_8handle_box_gizmo(
            painter,
            sh.corners_world(),
            sh.edges_world(),
            sh.pivot_world(),
            c2s,
            TPX_MINT,
            pointer_pos,
        );
    }

    if let Some(cv) = &app.interactive_curve {
        let p0 = c2s(cv.pts[0]);
        let p1 = c2s(cv.pts[1]);
        let p2 = c2s(cv.pts[2]);
        let p3 = c2s(cv.pts[3]);
        if !cv.spline_mode {
            painter.line_segment([p0, p1], Stroke::new(1.0, Color32::from_rgba_unmultiplied(73, 236, 193, 150)));
            painter.line_segment([p3, p2], Stroke::new(1.0, Color32::from_rgba_unmultiplied(73, 236, 193, 150)));
        }
        let bez_pts = if cv.spline_mode { spline4_to_bezier(cv.pts) } else { cv.pts };
        let guide: Vec<Pos2> = (0..=28).map(|i| c2s(eval_cubic_bezier(bez_pts, i as f32 / 28.0))).collect();
        painter.add(Shape::line(guide, Stroke::new(1.1, Color32::from_rgba_unmultiplied(30, 238, 118, 155))));
        for (i, sp) in [p0, p1, p2, p3].into_iter().enumerate() {
            let hovered = pointer_pos.map(|mp| mp.distance(sp) <= 15.0).unwrap_or(false);
            if hovered {
                painter.circle_stroke(sp, 9.0, Stroke::new(1.6, TPX_EMERALD));
            }
            draw_nub(painter, sp, if i == 0 || i == 3 { TPX_EMERALD } else { TPX_MINT });
        }
    }

    // Feature #4: Vector Pen Path & Bezier Tangent Handles overlay!
    if !app.vector_path.is_empty() && (app.active_tool == ToolId::VectorPen || !app.vector_path.nodes.is_empty()) {
        let poly = app.vector_path.tessellate(24);
        if poly.len() >= 2 {
            let spts: Vec<Pos2> = poly.iter().map(|&p| c2s(p)).collect();
            painter.add(Shape::line(spts.clone(), Stroke::new(2.2, Color32::BLACK)));
            painter.add(Shape::line(spts, Stroke::new(1.4, TPX_EMERALD)));
        }
        for (i, n) in app.vector_path.nodes.iter().enumerate() {
            let sp = c2s(n.pos);
            let is_sel = app.vector_path.selected_node == Some(i);
            if n.handle_in[0].abs() > 1.0 || n.handle_in[1].abs() > 1.0 {
                let hi = c2s(n.abs_in());
                painter.line_segment([sp, hi], Stroke::new(1.1, TPX_MINT));
                painter.circle_filled(hi, 3.8, TPX_MINT);
                painter.circle_stroke(hi, 3.8, Stroke::new(1.0, Color32::BLACK));
            }
            if n.handle_out[0].abs() > 1.0 || n.handle_out[1].abs() > 1.0 {
                let ho = c2s(n.abs_out());
                painter.line_segment([sp, ho], Stroke::new(1.1, TPX_MINT));
                painter.circle_filled(ho, 3.8, TPX_MINT);
                painter.circle_stroke(ho, 3.8, Stroke::new(1.0, Color32::BLACK));
            }
            draw_nub(painter, sp, if is_sel { Color32::from_rgb(255, 200, 65) } else if i == 0 { TPX_EMERALD } else { TPX_MINT });
        }
    }

    // Feature #9: Curved 3x3 / 4x4 Mesh Warp Lattice Overlay!
    if let Some(mw) = &app.mesh_warp {
        let n = mw.grid_n;
        let line_st = Stroke::new(1.2, Color32::from_rgba_unmultiplied(73, 236, 193, 185));
        for gy in 0..n {
            let v = gy as f32 / (n - 1) as f32;
            let row: Vec<Pos2> = (0..=24).map(|k| c2s(mw.eval(k as f32 / 24.0, v))).collect();
            painter.add(Shape::line(row, line_st));
        }
        for gx in 0..n {
            let u = gx as f32 / (n - 1) as f32;
            let col: Vec<Pos2> = (0..=24).map(|k| c2s(mw.eval(u, k as f32 / 24.0))).collect();
            painter.add(Shape::line(col, line_st));
        }
        for (i, pt) in mw.pts.iter().enumerate() {
            let sp = c2s(*pt);
            let is_drag = mw.dragging_handle == Some(i);
            draw_nub(painter, sp, if is_drag { Color32::from_rgb(255, 200, 65) } else { TPX_EMERALD });
        }
    }

    // SVG Logo Studio Overlays (Boolean wireframes, live overlap badges, Spline Bend spine & Node handles!)
    if app.active_tool == ToolId::VectorLogo {
        if let Some(doc) = app.active_doc() {
            if let LayerKind::Vector(vdata) = &doc.active_layer_ref().kind {
                // Draw subtle dashed outlines + Boolean badges for non-Normal shapes (so cutouts are always easy to grab!)
                for (idx, obj) in vdata.objects.iter().enumerate() {
                    if !obj.visible {
                        continue;
                    }
                    let is_sel = app.selected_vector_obj == Some(idx);
                    if is_sel || obj.boolean_op != BooleanOp::Normal {
                        let col = match obj.boolean_op {
                            BooleanOp::Subtract => Color32::from_rgb(255, 95, 115),
                            BooleanOp::Union => TPX_EMERALD,
                            BooleanOp::Intersect => Color32::from_rgb(95, 185, 255),
                            BooleanOp::Exclude => Color32::from_rgb(210, 125, 255),
                            BooleanOp::Normal => TPX_MINT,
                        };
                        let rings = obj.eval_world_polygons();
                        for ring in rings {
                            let spts: Vec<Pos2> = ring.into_iter().map(c2s).collect();
                            if spts.len() >= 3 {
                                painter.add(Shape::closed_line(
                                    spts,
                                    Stroke::new(if is_sel { 1.6 } else { 1.0 }, col),
                                ));
                            }
                        }
                        let badge = obj.boolean_op.short_badge();
                        if !badge.is_empty() {
                            let b = obj.world_bounds();
                            let bp = c2s([(b[0] + b[2]) * 0.5, b[1]]);
                            let tag_r = Rect::from_center_size(pos2(bp.x, bp.y - 11.0), vec2(44.0, 15.0));
                            painter.rect_filled(tag_r, 4.0, Color32::from_rgba_unmultiplied(16, 20, 26, 215));
                            painter.rect_stroke(tag_r, 4.0, Stroke::new(1.1, col), egui::StrokeKind::Middle);
                            painter.text(
                                tag_r.center(),
                                egui::Align2::CENTER_CENTER,
                                badge,
                                egui::FontId::proportional(9.5),
                                col,
                            );
                        }
                    }
                }

                // Active selected object interactive gizmos
                if let Some(sel) = app.selected_vector_obj {
                    if let Some(obj) = vdata.objects.get(sel) {
                        match app.tool_settings.vector_edit_mode {
                            VectorEditMode::Transform => {
                                let b = obj.world_bounds();
                                let sc = [
                                    c2s([b[0], b[1]]),
                                    c2s([b[2], b[1]]),
                                    c2s([b[2], b[3]]),
                                    c2s([b[0], b[3]]),
                                ];
                                painter.add(Shape::closed_line(sc.to_vec(), Stroke::new(1.2, TPX_EMERALD)));
                                for cp in sc {
                                    draw_nub(painter, cp, TPX_EMERALD);
                                }
                                let top_mid = pos2((sc[0].x + sc[1].x) * 0.5, sc[0].y);
                                let rot_knob = pos2(top_mid.x, top_mid.y - 24.0);
                                painter.line_segment([top_mid, rot_knob], Stroke::new(1.3, TPX_MINT));
                                draw_nub(painter, rot_knob, Color32::from_rgb(255, 200, 65));
                            }
                            VectorEditMode::SplineBend => {
                                if obj.bend_enabled && obj.spine.len() >= 2 {
                                    let curve = obj.eval_spine_polyline(24);
                                    let spts: Vec<Pos2> = curve.into_iter().map(c2s).collect();
                                    painter.add(Shape::line(spts.clone(), Stroke::new(3.2, Color32::from_black_alpha(170))));
                                    painter.add(Shape::line(spts, Stroke::new(2.0, TPX_EMERALD)));
                                    for (i, sp) in obj.spine.iter().enumerate() {
                                        let p = c2s(*sp);
                                        let hov = pointer_pos.map(|mp| mp.distance(p) <= 15.0).unwrap_or(false);
                                        if hov {
                                            painter.circle_stroke(p, 10.0, Stroke::new(1.8, TPX_EMERALD));
                                        }
                                        draw_nub(
                                            painter,
                                            p,
                                            if i == 0 || i + 1 == obj.spine.len() {
                                                TPX_EMERALD
                                            } else {
                                                Color32::from_rgb(255, 205, 65)
                                            },
                                        );
                                    }
                                }
                            }
                            VectorEditMode::EditNodes => {
                                for (i, n) in obj.custom_nodes.iter().enumerate() {
                                    let p = c2s(n.pos);
                                    let is_sel_n = app.selected_vector_node == Some(i);
                                    let col = if is_sel_n {
                                        Color32::from_rgb(255, 205, 65)
                                    } else if n.sharpness > 0.5 {
                                        TPX_EMERALD
                                    } else {
                                        TPX_MINT
                                    };
                                    if n.sharpness > 0.5 {
                                        // Crisp square marker for sharp corner nodes
                                        let r = Rect::from_center_size(p, vec2(9.5, 9.5));
                                        painter.rect_filled(r, 1.0, Color32::WHITE);
                                        painter.rect_stroke(r, 1.0, Stroke::new(1.6, Color32::BLACK), egui::StrokeKind::Middle);
                                        painter.rect_filled(r.shrink(2.2), 0.5, col);
                                    } else {
                                        // Smooth circle marker for curved spline nodes
                                        draw_nub(painter, p, col);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(g) = &app.interactive_gradient {
        let a = c2s(g.start);
        let b = c2s(g.end);
        painter.line_segment([a, b], Stroke::new(1.5, Color32::BLACK));
        painter.line_segment([a, b], Stroke::new(1.0, Color32::WHITE));
        draw_nub(painter, a, TPX_EMERALD);
        draw_nub(painter, b, TPX_MINT);
    }

    if let Some(t) = &app.interactive_text {
        let (nub, caret, lh) = text_move_nub_screen(app, t, c2s);
        // Paint.NET signature bottom-right 4-way move nub!
        painter.circle_filled(nub, 7.5, Color32::WHITE);
        painter.circle_stroke(nub, 7.5, Stroke::new(1.6, Color32::BLACK));
        painter.line_segment([pos2(nub.x - 4.0, nub.y), pos2(nub.x + 4.0, nub.y)], Stroke::new(1.5, TPX_EMERALD));
        painter.line_segment([pos2(nub.x, nub.y - 4.0), pos2(nub.x, nub.y + 4.0)], Stroke::new(1.5, TPX_EMERALD));
        let blink = (ctx.input(|i| i.time) * 2.0) as i64 % 2 == 0;
        if blink {
            let p_top = c2s(caret);
            let p_bot = c2s([caret[0], caret[1] + lh]);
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
            let cursor_canvas = app.cursor_canvas_pos;
            let hint_text = app.active_tool.status_hint();
            let live_dim_badge: Option<String> = if let Some(fp) = &app.floating_pixels {
                Some(format!(
                    "Transform: {:.0} × {:.0} px · {:.1}°",
                    fp.size[0],
                    fp.size[1],
                    fp.angle.to_degrees()
                ))
            } else if let Some(fs) = &app.floating_selection {
                Some(format!(
                    "Sel Transform: {:.0} × {:.0} px · {:.1}°",
                    fs.size[0],
                    fs.size[1],
                    fs.angle.to_degrees()
                ))
            } else if let Some(sh) = &app.interactive_shape {
                let sz = sh.size();
                Some(format!(
                    "Shape: {:.0} × {:.0} px · {:.1}°",
                    sz[0],
                    sz[1],
                    sh.angle.to_degrees()
                ))
            } else if matches!(app.active_tool, ToolId::RectSelect | ToolId::EllipseSelect) {
                if let (Some(s), Some(e)) = (app.drag_start_canvas, app.drag_cur_canvas) {
                    Some(format!(
                        "Drag Sel: {:.0} × {:.0} px",
                        (e[0] - s[0]).abs(),
                        (e[1] - s[1]).abs()
                    ))
                } else {
                    None
                }
            } else {
                None
            };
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
                        doc.viewport.target_zoom = None;
                        doc.viewport.zoom = zoom_pct / 100.0;
                    }
                    ui.label(RichText::new(format!("{:.0}%", doc.viewport.zoom * 100.0)).monospace().size(11.5));
                    ui.separator();
                    ui.label(RichText::new(format!("{} × {} px", doc.width, doc.height)).monospace().size(11.5));
                    ui.separator();

                    if let Some(ref badge) = live_dim_badge {
                        ui.label(RichText::new(badge).monospace().color(TPX_EMERALD).size(11.5));
                        ui.separator();
                    } else if let Some(b) = doc.selection.bounds {
                        ui.label(RichText::new(format!("Sel: {} × {}", b.w, b.h)).monospace().color(TPX_MINT).size(11.5));
                        ui.separator();
                    }

                    if let Some([cx, cy]) = cursor_canvas {
                        let ix = cx.floor() as i32;
                        let iy = cy.floor() as i32;
                        if let Some(px) = doc.composite.get_pixel_checked(ix, iy) {
                            let c = ColorRgba::from_array(px);
                            ui.label(RichText::new(format!("#{}", c.to_hex())).monospace().size(11.0));
                            let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                            ui.painter().rect_filled(r, 2.0, c.to_egui_opaque());
                            ui.painter().rect_stroke(r, 2.0, Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside);
                        }
                        ui.label(RichText::new(format!("{ix}, {iy}")).monospace().size(11.5));
                        ui.separator();
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(hint_text).weak().size(11.5))
                            .truncate(),
                    );
                });
            });
        });
}

pub fn build_interactive_overlay(app: &PaintItApp) -> Option<FloatingOverlay> {
    let doc = app.active_doc()?;
    let target = doc.active_layer;

    // Live Content-Aware Remove red brush mask preview
    if let Some(mask) = &app.inpaint_mask {
        let mut surf = Surface::new(doc.width, doc.height);
        for (i, &m) in mask.iter().enumerate() {
            if m > 0 {
                let p = i * 4;
                surf.data[p] = 255;
                surf.data[p + 1] = 65;
                surf.data[p + 2] = 90;
                surf.data[p + 3] = 135;
            }
        }
        return Some(FloatingOverlay {
            target_layer_index: target,
            replace_layer: false,
            surface: surf,
            split_x: None,
        });
    }

    if let Some(mw) = &app.mesh_warp {
        let mut surf = Surface::new(doc.width, doc.height);
        mw.render_into(&mut surf);
        return Some(FloatingOverlay {
            target_layer_index: mw.layer_index,
            replace_layer: false,
            surface: surf,
            split_x: None,
        });
    }

    if let Some(pt) = &app.perspective_transform {
        let mut surf = Surface::new(doc.width, doc.height);
        pt.render_into(&mut surf);
        return Some(FloatingOverlay {
            target_layer_index: pt.layer_index,
            replace_layer: false,
            surface: surf,
            split_x: None,
        });
    }

    if let Some(fp) = &app.floating_pixels {
        let mut surf = Surface::new(doc.width, doc.height);
        fp.render_into(&mut surf);
        return Some(FloatingOverlay {
            target_layer_index: fp.layer_index,
            replace_layer: false,
            surface: surf,
            split_x: None,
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
            split_x: None,
        });
    }

    if let Some(sh) = &app.interactive_shape {
        let mut surf = Surface::new(doc.width, doc.height);
        crate::tools::shapes::render_shape(&mut surf, &doc.selection, sh);
        return Some(FloatingOverlay {
            target_layer_index: sh.editing_layer_idx.unwrap_or(target),
            replace_layer: sh.editing_layer_idx.is_some(),
            surface: surf,
            split_x: None,
        });
    }

    if let Some(cv) = &app.interactive_curve {
        let mut surf = Surface::new(doc.width, doc.height);
        crate::tools::shapes::render_curve(&mut surf, &doc.selection, cv);
        return Some(FloatingOverlay {
            target_layer_index: target,
            replace_layer: false,
            surface: surf,
            split_x: None,
        });
    }

    if let Some(txt) = &app.interactive_text {
        let mut surf = Surface::new(doc.width, doc.height);
        crate::tools::text::render_text_ex(
            &mut surf,
            &doc.selection,
            &txt.text,
            txt.pos,
            txt.color,
            &app.tool_settings.font_family,
            app.tool_settings.font_size,
            app.tool_settings.font_bold,
            app.tool_settings.font_italic,
            app.tool_settings.font_underline,
            txt.strikethrough,
            app.tool_settings.text_align,
            txt.antialiasing,
            txt.alpha_blending,
        );
        return Some(FloatingOverlay {
            target_layer_index: txt.editing_layer_idx.unwrap_or(target),
            replace_layer: txt.editing_layer_idx.is_some(),
            surface: surf,
            split_x: None,
        });
    }

    None
}
