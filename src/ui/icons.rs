use std::f32::consts::PI;

use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

use crate::tools::ToolId;

use super::{TPX_EMERALD, TPX_MINT};

/// Paint a crisp, resolution-independent vector icon for any Paint.NET tool.
pub fn paint_tool_icon(painter: &Painter, rect: Rect, tool: ToolId, active: bool, dark_mode: bool) {
    let fg = if active {
        if dark_mode { TPX_EMERALD } else { Color32::from_rgb(10, 140, 65) }
    } else if dark_mode {
        Color32::from_rgb(222, 228, 236)
    } else {
        Color32::from_rgb(38, 44, 52)
    };
    let accent = if active {
        TPX_MINT
    } else if dark_mode {
        Color32::from_rgb(120, 195, 255)
    } else {
        Color32::from_rgb(25, 118, 210)
    };

    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.36;
    let st = Stroke::new(1.6, fg);
    let st_thin = Stroke::new(1.2, fg);
    let st_acc = Stroke::new(1.6, accent);

    match tool {
        ToolId::RectSelect => {
            let r = Rect::from_center_size(c, vec2(s * 1.9, s * 1.45));
            draw_dashed_rect(painter, r, st);
        }
        ToolId::MoveSelectedPixels => {
            // Classic 4-way move / pointer arrow
            let tip = pos2(c.x - s * 0.45, c.y - s * 0.75);
            let pts = vec![
                tip,
                pos2(c.x - s * 0.45, c.y + s * 0.7),
                pos2(c.x - s * 0.05, c.y + s * 0.35),
                pos2(c.x + s * 0.55, c.y + s * 0.4),
            ];
            painter.add(Shape::convex_polygon(pts, fg, Stroke::NONE));
        }
        ToolId::LassoSelect => {
            let pts: Vec<Pos2> = (0..12)
                .map(|i| {
                    let a = i as f32 * 2.0 * PI / 12.0;
                    let rx = s * (0.85 + 0.15 * (a * 2.0).sin());
                    let ry = s * 0.6;
                    pos2(c.x + a.cos() * rx, c.y - s * 0.15 + a.sin() * ry)
                })
                .collect();
            painter.add(Shape::closed_line(pts, st));
            painter.circle_stroke(pos2(c.x - s * 0.2, c.y + s * 0.55), s * 0.25, st_acc);
        }
        ToolId::MoveSelection => {
            let r = Rect::from_center_size(pos2(c.x - s * 0.15, c.y - s * 0.1), vec2(s * 1.3, s * 1.1));
            draw_dashed_rect(painter, r, st_thin);
            let tip = pos2(c.x + s * 0.05, c.y - s * 0.15);
            let pts = vec![
                tip,
                pos2(c.x + s * 0.05, c.y + s * 0.8),
                pos2(c.x + s * 0.32, c.y + s * 0.55),
                pos2(c.x + s * 0.75, c.y + s * 0.55),
            ];
            painter.add(Shape::convex_polygon(pts, accent, Stroke::NONE));
        }
        ToolId::EllipseSelect => {
            let pts: Vec<Pos2> = (0..16)
                .map(|i| {
                    let a = i as f32 * 2.0 * PI / 16.0;
                    pos2(c.x + a.cos() * s * 0.95, c.y + a.sin() * s * 0.7)
                })
                .collect();
            for i in (0..16).step_by(2) {
                painter.line_segment([pts[i], pts[(i + 1) % 16]], st);
            }
        }
        ToolId::Zoom => {
            let center = pos2(c.x - s * 0.18, c.y - s * 0.18);
            painter.circle_stroke(center, s * 0.58, st);
            painter.line_segment(
                [pos2(center.x + s * 0.42, center.y + s * 0.42), pos2(c.x + s * 0.82, c.y + s * 0.82)],
                Stroke::new(2.2, fg),
            );
            painter.line_segment([pos2(center.x - s * 0.25, center.y), pos2(center.x + s * 0.25, center.y)], st_acc);
            painter.line_segment([pos2(center.x, center.y - s * 0.25), pos2(center.x, center.y + s * 0.25)], st_acc);
        }
        ToolId::MagicWand => {
            painter.line_segment([pos2(c.x - s * 0.75, c.y + s * 0.75), pos2(c.x + s * 0.3, c.y - s * 0.3)], Stroke::new(2.0, fg));
            let star_c = pos2(c.x + s * 0.4, c.y - s * 0.4);
            for i in 0..4 {
                let a = i as f32 * PI / 4.0;
                let l = if i % 2 == 0 { s * 0.48 } else { s * 0.32 };
                painter.line_segment(
                    [pos2(star_c.x - a.cos() * l, star_c.y - a.sin() * l), pos2(star_c.x + a.cos() * l, star_c.y + a.sin() * l)],
                    st_acc,
                );
            }
        }
        ToolId::Pan => {
            // Clean 4-way pan arrows
            let l = s * 0.8;
            painter.line_segment([pos2(c.x - l, c.y), pos2(c.x + l, c.y)], st);
            painter.line_segment([pos2(c.x, c.y - l), pos2(c.x, c.y + l)], st);
            let a = s * 0.28;
            painter.line_segment([pos2(c.x - l, c.y), pos2(c.x - l + a, c.y - a)], st);
            painter.line_segment([pos2(c.x - l, c.y), pos2(c.x - l + a, c.y + a)], st);
            painter.line_segment([pos2(c.x + l, c.y), pos2(c.x + l - a, c.y - a)], st);
            painter.line_segment([pos2(c.x + l, c.y), pos2(c.x + l - a, c.y + a)], st);
            painter.line_segment([pos2(c.x, c.y - l), pos2(c.x - a, c.y - l + a)], st);
            painter.line_segment([pos2(c.x, c.y - l), pos2(c.x + a, c.y - l + a)], st);
            painter.line_segment([pos2(c.x, c.y + l), pos2(c.x - a, c.y + l - a)], st);
            painter.line_segment([pos2(c.x, c.y + l), pos2(c.x + a, c.y + l - a)], st);
        }
        ToolId::PaintBucket => {
            let pts = vec![
                pos2(c.x - s * 0.1, c.y - s * 0.65),
                pos2(c.x + s * 0.65, c.y + s * 0.05),
                pos2(c.x + s * 0.05, c.y + s * 0.65),
                pos2(c.x - s * 0.65, c.y - s * 0.05),
            ];
            painter.add(Shape::closed_line(pts, st));
            // Paint drop spilling right
            painter.circle_filled(pos2(c.x + s * 0.68, c.y + s * 0.55), s * 0.24, accent);
        }
        ToolId::Gradient => {
            let r = Rect::from_center_size(c, vec2(s * 1.8, s * 1.35));
            let steps = 8;
            for i in 0..steps {
                let t = i as f32 / (steps - 1) as f32;
                let col = Color32::from_rgb(
                    (fg.r() as f32 * (1.0 - t) + accent.r() as f32 * t) as u8,
                    (fg.g() as f32 * (1.0 - t) + accent.g() as f32 * t) as u8,
                    (fg.b() as f32 * (1.0 - t) + accent.b() as f32 * t) as u8,
                );
                let x0 = r.min.x + r.width() * (i as f32 / steps as f32);
                let x1 = r.min.x + r.width() * ((i + 1) as f32 / steps as f32);
                painter.rect_filled(Rect::from_min_max(pos2(x0, r.min.y), pos2(x1, r.max.y)), 0.0, col);
            }
            painter.rect_stroke(r, 1.0, st_thin, egui::StrokeKind::Middle);
        }
        ToolId::Paintbrush => {
            painter.line_segment([pos2(c.x + s * 0.75, c.y - s * 0.75), pos2(c.x - s * 0.1, c.y + s * 0.1)], Stroke::new(2.4, fg));
            painter.circle_filled(pos2(c.x - s * 0.42, c.y + s * 0.42), s * 0.34, accent);
            painter.circle_filled(pos2(c.x - s * 0.68, c.y + s * 0.65), s * 0.16, accent);
        }
        ToolId::Eraser => {
            let pts = vec![
                pos2(c.x - s * 0.15, c.y - s * 0.65),
                pos2(c.x + s * 0.75, c.y - s * 0.15),
                pos2(c.x + s * 0.2, c.y + s * 0.65),
                pos2(c.x - s * 0.7, c.y + s * 0.15),
            ];
            painter.add(Shape::closed_line(pts, st));
            painter.line_segment([pos2(c.x - s * 0.42, c.y - s * 0.25), pos2(c.x + s * 0.48, c.y + s * 0.25)], st_acc);
            painter.line_segment([pos2(c.x - s * 0.7, c.y + s * 0.7), pos2(c.x + s * 0.75, c.y + s * 0.7)], st_thin);
        }
        ToolId::Pencil => {
            painter.line_segment([pos2(c.x - s * 0.55, c.y + s * 0.55), pos2(c.x + s * 0.6, c.y - s * 0.6)], Stroke::new(3.0, fg));
            let tip = vec![
                pos2(c.x - s * 0.8, c.y + s * 0.8),
                pos2(c.x - s * 0.68, c.y + s * 0.42),
                pos2(c.x - s * 0.42, c.y + s * 0.68),
            ];
            painter.add(Shape::convex_polygon(tip, accent, Stroke::NONE));
        }
        ToolId::ColorPicker => {
            painter.line_segment([pos2(c.x - s * 0.65, c.y + s * 0.65), pos2(c.x + s * 0.35, c.y - s * 0.35)], Stroke::new(2.2, fg));
            painter.circle_filled(pos2(c.x + s * 0.5, c.y - s * 0.5), s * 0.3, accent);
            painter.line_segment([pos2(c.x + s * 0.05, c.y - s * 0.45), pos2(c.x + s * 0.45, c.y - s * 0.05)], st);
        }
        ToolId::CloneStamp => {
            painter.circle_stroke(pos2(c.x, c.y - s * 0.45), s * 0.28, st);
            painter.line_segment([pos2(c.x, c.y - s * 0.17), pos2(c.x, c.y + s * 0.3)], Stroke::new(2.4, fg));
            let base = Rect::from_center_size(pos2(c.x, c.y + s * 0.5), vec2(s * 1.45, s * 0.42));
            painter.rect_stroke(base, 2.0, st_acc, egui::StrokeKind::Middle);
        }
        ToolId::Recolor => {
            painter.circle_filled(pos2(c.x - s * 0.35, c.y - s * 0.25), s * 0.38, fg);
            painter.circle_filled(pos2(c.x + s * 0.35, c.y + s * 0.25), s * 0.38, accent);
            painter.line_segment([pos2(c.x - s * 0.1, c.y + s * 0.45), pos2(c.x + s * 0.1, c.y - s * 0.45)], st_thin);
        }
        ToolId::Text => {
            painter.line_segment([pos2(c.x - s * 0.68, c.y - s * 0.65), pos2(c.x + s * 0.68, c.y - s * 0.65)], Stroke::new(2.2, fg));
            painter.line_segment([pos2(c.x, c.y - s * 0.65), pos2(c.x, c.y + s * 0.72)], Stroke::new(2.2, fg));
            painter.line_segment([pos2(c.x - s * 0.32, c.y + s * 0.72), pos2(c.x + s * 0.32, c.y + s * 0.72)], Stroke::new(1.8, accent));
        }
        ToolId::LineCurve => {
            let p0 = pos2(c.x - s * 0.75, c.y + s * 0.55);
            let p1 = pos2(c.x - s * 0.2, c.y - s * 0.85);
            let p2 = pos2(c.x + s * 0.2, c.y + s * 0.85);
            let p3 = pos2(c.x + s * 0.75, c.y - s * 0.55);
            let mut pts = Vec::with_capacity(13);
            for i in 0..=12 {
                let t = i as f32 / 12.0;
                let u = 1.0 - t;
                let x = u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x;
                let y = u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y;
                pts.push(pos2(x, y));
            }
            painter.add(Shape::line(pts, st));
            painter.circle_filled(p0, 2.2, accent);
            painter.circle_filled(p3, 2.2, accent);
        }
        ToolId::Shapes => {
            let sq = Rect::from_min_size(pos2(c.x - s * 0.75, c.y - s * 0.75), vec2(s * 1.05, s * 1.05));
            painter.rect_stroke(sq, 1.5, st, egui::StrokeKind::Middle);
            painter.circle_stroke(pos2(c.x + s * 0.28, c.y + s * 0.28), s * 0.52, st_acc);
        }
        ToolId::HealingBrush => {
            // Band-aid cross
            let r1 = Rect::from_center_size(c, vec2(s * 1.8, s * 0.72));
            painter.rect_stroke(r1, 3.0, st, egui::StrokeKind::Middle);
            let inner = Rect::from_center_size(c, vec2(s * 0.65, s * 0.55));
            painter.rect_filled(inner, 1.0, accent);
        }
        ToolId::ContentAwareRemove => {
            // Sparkle vanish wand/circle
            painter.circle_stroke(pos2(c.x - s * 0.15, c.y + s * 0.15), s * 0.58, st);
            let sp = pos2(c.x + s * 0.48, c.y - s * 0.45);
            painter.line_segment([pos2(sp.x - s * 0.35, sp.y), pos2(sp.x + s * 0.35, sp.y)], st_acc);
            painter.line_segment([pos2(sp.x, sp.y - s * 0.35), pos2(sp.x, sp.y + s * 0.35)], st_acc);
        }
        ToolId::Smudge => {
            // Wavy smear strokes
            for off in [-0.38f32, 0.0, 0.38] {
                let y = c.y + off * s;
                let pts = vec![
                    pos2(c.x - s * 0.75, y + s * 0.18),
                    pos2(c.x - s * 0.2, y - s * 0.22),
                    pos2(c.x + s * 0.25, y + s * 0.2),
                    pos2(c.x + s * 0.75, y - s * 0.14),
                ];
                painter.add(Shape::line(pts, if off == 0.0 { st_acc } else { st_thin }));
            }
        }
        ToolId::Liquify => {
            // Spiral warp icon
            let pts: Vec<Pos2> = (0..18)
                .map(|i| {
                    let t = i as f32 / 17.0;
                    let a = t * 3.4 * PI;
                    let rr = t * s * 0.85;
                    pos2(c.x + a.cos() * rr, c.y + a.sin() * rr)
                })
                .collect();
            painter.add(Shape::line(pts, st_acc));
        }
        ToolId::DodgeBurn => {
            // Half-lit contrast sun/moon
            painter.circle_stroke(c, s * 0.62, st);
            painter.circle_filled(pos2(c.x - s * 0.18, c.y), s * 0.32, accent);
        }
        ToolId::BlurSharpen => {
            // Teardrop water/blur droplet
            let pts = vec![
                pos2(c.x, c.y - s * 0.8),
                pos2(c.x + s * 0.55, c.y + s * 0.15),
                pos2(c.x, c.y + s * 0.78),
                pos2(c.x - s * 0.55, c.y + s * 0.15),
            ];
            painter.add(Shape::closed_line(pts, st_acc));
        }
        ToolId::PerspectiveWarp => {
            // 4-corner perspective trapezoid with corner dots
            let pts = vec![
                pos2(c.x - s * 0.5, c.y - s * 0.65),
                pos2(c.x + s * 0.72, c.y - s * 0.4),
                pos2(c.x + s * 0.82, c.y + s * 0.68),
                pos2(c.x - s * 0.82, c.y + s * 0.5),
            ];
            painter.add(Shape::closed_line(pts.clone(), st));
            for p in pts {
                painter.circle_filled(p, 2.2, accent);
            }
        }
        ToolId::VectorPen => {
            // Fountain pen nib + Bezier anchor & tangent handle
            let nib = vec![
                pos2(c.x, c.y - s * 0.82),
                pos2(c.x + s * 0.48, c.y + s * 0.15),
                pos2(c.x + s * 0.28, c.y + s * 0.75),
                pos2(c.x - s * 0.28, c.y + s * 0.75),
                pos2(c.x - s * 0.48, c.y + s * 0.15),
            ];
            painter.add(Shape::closed_line(nib, st));
            painter.line_segment([pos2(c.x, c.y - s * 0.82), pos2(c.x, c.y - s * 0.05)], st_acc);
            painter.circle_filled(pos2(c.x, c.y + s * 0.05), 2.1, accent);
        }
        ToolId::MeshWarp => {
            // Warped curved 3x3 mesh grid
            for i in 0..3 {
                let t = i as f32 - 1.0;
                let y_off = t * s * 0.65;
                let pts = vec![
                    pos2(c.x - s * 0.78, c.y + y_off + s * 0.12),
                    pos2(c.x, c.y + y_off - s * 0.16),
                    pos2(c.x + s * 0.78, c.y + y_off + s * 0.12),
                ];
                painter.add(Shape::line(pts, st_thin));
                let x_off = t * s * 0.68;
                let vpts = vec![
                    pos2(c.x + x_off - s * 0.12, c.y - s * 0.72),
                    pos2(c.x + x_off + s * 0.14, c.y),
                    pos2(c.x + x_off - s * 0.12, c.y + s * 0.72),
                ];
                painter.add(Shape::line(vpts, st_thin));
            }
            painter.circle_filled(pos2(c.x, c.y - s * 0.16), 2.4, accent);
            painter.circle_filled(pos2(c.x + s * 0.78, c.y + s * 0.77), 2.1, accent);
            painter.circle_filled(pos2(c.x - s * 0.78, c.y - s * 0.53), 2.1, accent);
        }
        ToolId::VectorLogo => {
            // Overlapping Boolean shapes (Circle + Diamond cutout + SVG sparkle)
            painter.circle_stroke(pos2(c.x - s * 0.25, c.y - s * 0.2), s * 0.55, st);
            let dia = vec![
                pos2(c.x + s * 0.28, c.y - s * 0.35),
                pos2(c.x + s * 0.82, c.y + s * 0.2),
                pos2(c.x + s * 0.28, c.y + s * 0.75),
                pos2(c.x - s * 0.26, c.y + s * 0.2),
            ];
            painter.add(Shape::closed_line(dia, st_acc));
            painter.circle_filled(pos2(c.x + s * 0.28, c.y + s * 0.2), 2.0, accent);
        }
    }
}

fn draw_dashed_rect(painter: &Painter, r: Rect, stroke: Stroke) {
    let segs = 3;
    let dx = r.width() / (segs * 2 - 1) as f32;
    let dy = r.height() / (segs * 2 - 1) as f32;
    for i in 0..segs {
        let x0 = r.min.x + (i * 2) as f32 * dx;
        let x1 = (x0 + dx).min(r.max.x);
        painter.line_segment([pos2(x0, r.min.y), pos2(x1, r.min.y)], stroke);
        painter.line_segment([pos2(x0, r.max.y), pos2(x1, r.max.y)], stroke);

        let y0 = r.min.y + (i * 2) as f32 * dy;
        let y1 = (y0 + dy).min(r.max.y);
        painter.line_segment([pos2(r.min.x, y0), pos2(r.min.x, y1)], stroke);
        painter.line_segment([pos2(r.max.x, y0), pos2(r.max.x, y1)], stroke);
    }
}
