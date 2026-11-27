use egui::{pos2, vec2, Color32, ComboBox, Rect, RichText, Sense, Stroke, Ui};

use crate::engine::keyframes::CurveEasing;

use super::{TPX_EMERALD, TPX_MINT};

/// Interactive Visual Cubic-Bezier Motion Easing Editor (After Effects / CapCut Graph style)!
/// Drag the two glowing emerald/mint Bezier handles directly to sculpt acceleration, deceleration & bounce!
/// Returns `true` whenever the curve changed.
pub fn render_curve_editor(ui: &mut Ui, id_salt: &str, easing: &mut CurveEasing) -> bool {
    let mut changed = false;

    ui.horizontal(|ui| {
        ui.label(RichText::new("Motion Curve:").strong().size(11.0).color(TPX_MINT));
        ComboBox::from_id_salt((id_salt, "preset"))
            .width(155.0)
            .selected_text(easing.name())
            .show_ui(ui, |ui| {
                for p in CurveEasing::PRESETS {
                    if ui.selectable_label(*easing == p, p.name()).clicked() {
                        *easing = p;
                        changed = true;
                    }
                }
                if ui
                    .selectable_label(matches!(easing, CurveEasing::CubicBezier(_)), "Custom Bezier Curve")
                    .clicked()
                {
                    *easing = CurveEasing::CubicBezier(easing.to_bezier_handles());
                    changed = true;
                }
            });
    });

    // Interactive curve canvas (allows overshoot above 1.0 and below 0.0!)
    let size = vec2(ui.available_width().clamp(150.0, 260.0), 108.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let p = ui.painter_at(rect);

    p.rect_filled(rect, 4.0, Color32::from_rgb(13, 17, 20));

    // Inner [0..1] x [0..1] box leaving vertical headroom for bounce/overshoot!
    let pad_x = 12.0;
    let pad_y = 22.0;
    let inner = Rect::from_min_max(
        pos2(rect.min.x + pad_x, rect.min.y + pad_y),
        pos2(rect.max.x - pad_x, rect.max.y - pad_y),
    );
    let to_screen = |u: f32, v: f32| {
        pos2(
            inner.min.x + u * inner.width(),
            inner.max.y - v * inner.height(),
        )
    };
    let from_screen = |pt: egui::Pos2| {
        (
            ((pt.x - inner.min.x) / inner.width().max(1.0)).clamp(0.0, 1.0),
            ((inner.max.y - pt.y) / inner.height().max(1.0)).clamp(-0.55, 1.55),
        )
    };

    // Subtle grid lines & diagonal linear reference
    p.rect_stroke(
        inner,
        1.0,
        Stroke::new(1.0, Color32::from_rgb(36, 46, 48)),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [to_screen(0.0, 0.5), to_screen(1.0, 0.5)],
        Stroke::new(0.8, Color32::from_rgb(28, 36, 38)),
    );
    p.line_segment(
        [to_screen(0.5, 0.0), to_screen(0.5, 1.0)],
        Stroke::new(0.8, Color32::from_rgb(28, 36, 38)),
    );
    p.line_segment(
        [to_screen(0.0, 0.0), to_screen(1.0, 1.0)],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(120, 135, 130, 60)),
    );

    // Sample & draw exact easing curve!
    let mut pts = Vec::with_capacity(49);
    for i in 0..=48 {
        let u = i as f32 / 48.0;
        let v = easing.eval(u);
        pts.push(to_screen(u, v));
    }
    p.add(egui::Shape::line(pts, Stroke::new(2.2, TPX_EMERALD)));

    // Endpoints
    let p0 = to_screen(0.0, 0.0);
    let p3 = to_screen(1.0, 1.0);
    p.circle_filled(p0, 3.5, Color32::WHITE);
    p.circle_filled(p3, 3.5, Color32::WHITE);

    // Interactive Bezier Control Handles (dragging ANY handle automatically switches to Custom CubicBezier!)
    let mut handles = easing.to_bezier_handles();
    let h1 = to_screen(handles[0], handles[1]);
    let h2 = to_screen(handles[2], handles[3]);

    p.line_segment([p0, h1], Stroke::new(1.2, TPX_MINT));
    p.line_segment([p3, h2], Stroke::new(1.2, Color32::from_rgb(255, 195, 70)));
    p.circle_filled(h1, 5.5, TPX_MINT);
    p.circle_stroke(h1, 5.5, Stroke::new(1.2, Color32::BLACK));
    p.circle_filled(h2, 5.5, Color32::from_rgb(255, 195, 70));
    p.circle_stroke(h2, 5.5, Stroke::new(1.2, Color32::BLACK));

    // Handle drag interaction (stored cleanly in egui temp memory per id_salt)
    let drag_id = ui.id().with((id_salt, "drag_handle"));
    let mut active_handle: Option<u8> = ui.ctx().data(|d| d.get_temp(drag_id));

    if resp.drag_started() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let d1 = pos.distance(h1);
            let d2 = pos.distance(h2);
            if d1 <= d2 && d1 < 22.0 {
                active_handle = Some(1);
            } else if d2 < 22.0 {
                active_handle = Some(2);
            } else {
                active_handle = if d1 <= d2 { Some(1) } else { Some(2) };
            }
            ui.ctx().data_mut(|d| d.insert_temp(drag_id, active_handle));
        }
    } else if resp.dragged() {
        if let (Some(which), Some(pos)) = (active_handle, resp.interact_pointer_pos()) {
            let (nx, ny) = from_screen(pos);
            if which == 1 {
                handles[0] = nx;
                handles[1] = ny;
            } else {
                handles[2] = nx;
                handles[3] = ny;
            }
            *easing = CurveEasing::CubicBezier(handles);
            changed = true;
        }
    } else if resp.drag_stopped() {
        ui.ctx().data_mut(|d| d.remove::<Option<u8>>(drag_id));
    }

    p.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, Color32::from_rgb(45, 58, 56)),
        egui::StrokeKind::Inside,
    );

    if let CurveEasing::CubicBezier([x1, y1, x2, y2]) = *easing {
        ui.label(
            RichText::new(format!("cubic-bezier({x1:.2}, {y1:.2}, {x2:.2}, {y2:.2})"))
                .monospace()
                .weak()
                .size(9.5),
        );
    }

    changed
}
