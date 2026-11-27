use std::f32::consts::PI;

use crate::engine::{ColorRgba, Selection, Surface};

use super::{DashStyle, InteractiveCurve, InteractiveShape, ShapeDrawMode, ShapeKind};

#[inline]
fn dist_point_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let abx = bx - ax;
    let aby = by - ay;
    let apx = px - ax;
    let apy = py - ay;
    let len_sq = abx * abx + aby * aby;
    let t = if len_sq < 1e-6 {
        0.0
    } else {
        ((apx * abx + apy * aby) / len_sq).clamp(0.0, 1.0)
    };
    let cx = ax + abx * t;
    let cy = ay + aby * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Signed distance to a closed polygon (negative inside, positive outside).
fn sd_polygon(px: f32, py: f32, verts: &[[f32; 2]]) -> f32 {
    let n = verts.len();
    let mut min_dist = f32::MAX;
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let a = verts[i];
        let b = verts[j];
        let d = dist_point_to_segment(px, py, a[0], a[1], b[0], b[1]);
        min_dist = min_dist.min(d);
        if ((a[1] > py) != (b[1] > py))
            && (px < (b[0] - a[0]) * (py - a[1]) / (b[1] - a[1] + 1e-7) + a[0])
        {
            inside = !inside;
        }
        j = i;
    }
    if inside { -min_dist } else { min_dist }
}

fn shape_polygon_vertices(kind: ShapeKind, x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<[f32; 2]> {
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let rx = ((x1 - x0) * 0.5).abs().max(0.5);
    let ry = ((y1 - y0) * 0.5).abs().max(0.5);
    let min_x = x0.min(x1);
    let max_x = x0.max(x1);
    let min_y = y0.min(y1);
    let max_y = y0.max(y1);

    match kind {
        ShapeKind::Triangle => vec![[cx, min_y], [max_x, max_y], [min_x, max_y]],
        ShapeKind::Diamond => vec![[cx, min_y], [max_x, cy], [cx, max_y], [min_x, cy]],
        ShapeKind::Pentagon => (0..5)
            .map(|i| {
                let a = -PI * 0.5 + (i as f32) * 2.0 * PI / 5.0;
                [cx + a.cos() * rx, cy + a.sin() * ry]
            })
            .collect(),
        ShapeKind::Hexagon => (0..6)
            .map(|i| {
                let a = -PI * 0.5 + (i as f32) * 2.0 * PI / 6.0;
                [cx + a.cos() * rx, cy + a.sin() * ry]
            })
            .collect(),
        ShapeKind::Star5 => (0..10)
            .map(|i| {
                let a = -PI * 0.5 + (i as f32) * PI / 5.0;
                let s = if i % 2 == 0 { 1.0 } else { 0.42 };
                [cx + a.cos() * rx * s, cy + a.sin() * ry * s]
            })
            .collect(),
        ShapeKind::Arrow => {
            let shaft_top = cy - ry * 0.35;
            let shaft_bot = cy + ry * 0.35;
            let head_x = min_x + (max_x - min_x) * 0.58;
            vec![
                [min_x, shaft_top],
                [head_x, shaft_top],
                [head_x, min_y],
                [max_x, cy],
                [head_x, max_y],
                [head_x, shaft_bot],
                [min_x, shaft_bot],
            ]
        }
        _ => Vec::new(),
    }
}

/// Render an interactive Shape cleanly onto `dst` (starting from transparent overlay surface).
pub fn render_shape(dst: &mut Surface, selection: &Selection, shape: &InteractiveShape) {
    let x0 = shape.rect[0].min(shape.rect[2]);
    let y0 = shape.rect[1].min(shape.rect[3]);
    let x1 = shape.rect[0].max(shape.rect[2]);
    let y1 = shape.rect[1].max(shape.rect[3]);
    if (x1 - x0) < 0.5 || (y1 - y0) < 0.5 {
        return;
    }

    let sw = shape.stroke_width.max(1.0);
    let half_sw = sw * 0.5;
    let pad = sw.ceil() as i32 + 3;
    let bx0 = (x0.floor() as i32 - pad).clamp(0, dst.width as i32);
    let by0 = (y0.floor() as i32 - pad).clamp(0, dst.height as i32);
    let bx1 = (x1.ceil() as i32 + pad).clamp(0, dst.width as i32);
    let by1 = (y1.ceil() as i32 + pad).clamp(0, dst.height as i32);

    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0) * 0.5).max(0.5);
    let hy = ((y1 - y0) * 0.5).max(0.5);
    let r = shape.corner_radius.min(hx).min(hy).max(0.0);

    let poly = shape_polygon_vertices(shape.kind, x0, y0, x1, y1);
    let do_fill = matches!(
        shape.draw_mode,
        ShapeDrawMode::Filled | ShapeDrawMode::FilledWithOutline
    );
    let do_stroke = matches!(
        shape.draw_mode,
        ShapeDrawMode::Outline | ShapeDrawMode::FilledWithOutline
    );

    let aa = if shape.antialiasing { 0.85 } else { 0.01 };

    for y in by0..by1 {
        let py = y as f32 + 0.5;
        for x in bx0..bx1 {
            if !selection.contains(x as u32, y as u32) {
                continue;
            }
            let px = x as f32 + 0.5;
            let sd = match shape.kind {
                ShapeKind::Rectangle => {
                    let qx = (px - cx).abs() - hx;
                    let qy = (py - cy).abs() - hy;
                    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0)
                }
                ShapeKind::RoundedRectangle => {
                    let qx = (px - cx).abs() - (hx - r);
                    let qy = (py - cy).abs() - (hy - r);
                    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
                }
                ShapeKind::Ellipse => {
                    // Accurate approximate SDF for arbitrary axis-aligned ellipse
                    let nx = (px - cx) / hx;
                    let ny = (py - cy) / hy;
                    let k0 = (nx * nx + ny * ny).sqrt();
                    if k0 < 1e-6 {
                        -hx.min(hy)
                    } else {
                        let gx = nx / hx;
                        let gy = ny / hy;
                        let k1 = (gx * gx + gy * gy).sqrt();
                        k0 * (k0 - 1.0) / k1
                    }
                }
                _ => sd_polygon(px, py, &poly),
            };

            if do_fill {
                let fill_cov = ((0.5 - sd) / aa).clamp(0.0, 1.0);
                if fill_cov > 0.002 {
                    let a = (shape.fill_color.a as f32 * fill_cov).round() as u8;
                    dst.blend_pixel(
                        x as u32,
                        y as u32,
                        [shape.fill_color.r, shape.fill_color.g, shape.fill_color.b, a],
                    );
                }
            }
            if do_stroke {
                let stroke_sd = sd.abs() - half_sw;
                let stroke_cov = ((0.5 - stroke_sd) / aa).clamp(0.0, 1.0);
                if stroke_cov > 0.002 {
                    let a = (shape.stroke_color.a as f32 * stroke_cov).round() as u8;
                    dst.blend_pixel(
                        x as u32,
                        y as u32,
                        [
                            shape.stroke_color.r,
                            shape.stroke_color.g,
                            shape.stroke_color.b,
                            a,
                        ],
                    );
                }
            }
        }
    }
}

/// Evaluate cubic Bézier curve at parameter `t` in [0, 1].
#[inline]
pub fn eval_cubic_bezier(pts: [[f32; 2]; 4], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let uu = u * u;
    let uuu = uu * u;
    let tt = t * t;
    let ttt = tt * t;
    [
        uuu * pts[0][0] + 3.0 * uu * t * pts[1][0] + 3.0 * u * tt * pts[2][0] + ttt * pts[3][0],
        uuu * pts[0][1] + 3.0 * uu * t * pts[1][1] + 3.0 * u * tt * pts[2][1] + ttt * pts[3][1],
    ]
}

fn draw_filled_triangle(
    dst: &mut Surface,
    selection: &Selection,
    verts: [[f32; 2]; 3],
    color: ColorRgba,
    aa: bool,
) {
    let min_x = verts[0][0].min(verts[1][0]).min(verts[2][0]);
    let max_x = verts[0][0].max(verts[1][0]).max(verts[2][0]);
    let min_y = verts[0][1].min(verts[1][1]).min(verts[2][1]);
    let max_y = verts[0][1].max(verts[1][1]).max(verts[2][1]);
    let x0 = (min_x.floor() as i32 - 2).clamp(0, dst.width as i32);
    let y0 = (min_y.floor() as i32 - 2).clamp(0, dst.height as i32);
    let x1 = (max_x.ceil() as i32 + 2).clamp(0, dst.width as i32);
    let y1 = (max_y.ceil() as i32 + 2).clamp(0, dst.height as i32);
    let aa_w = if aa { 0.85 } else { 0.01 };

    for y in y0..y1 {
        let py = y as f32 + 0.5;
        for x in x0..x1 {
            if !selection.contains(x as u32, y as u32) {
                continue;
            }
            let px = x as f32 + 0.5;
            let sd = sd_polygon(px, py, &verts);
            let cov = ((0.5 - sd) / aa_w).clamp(0.0, 1.0);
            if cov > 0.002 {
                let a = (color.a as f32 * cov).round() as u8;
                dst.blend_pixel(x as u32, y as u32, [color.r, color.g, color.b, a]);
            }
        }
    }
}

/// Render an interactive Line / Cubic Bézier Curve with optional dashes and arrowheads.
pub fn render_curve(dst: &mut Surface, selection: &Selection, curve: &InteractiveCurve) {
    // Adaptive polyline tessellation
    let samples = 128usize;
    let mut poly = Vec::with_capacity(samples + 1);
    let mut cum_len = Vec::with_capacity(samples + 1);
    let mut total = 0.0f32;
    let mut prev = eval_cubic_bezier(curve.pts, 0.0);
    poly.push(prev);
    cum_len.push(0.0);
    for i in 1..=samples {
        let t = i as f32 / samples as f32;
        let p = eval_cubic_bezier(curve.pts, t);
        let seg_len = ((p[0] - prev[0]).powi(2) + (p[1] - prev[1]).powi(2)).sqrt();
        total += seg_len;
        poly.push(p);
        cum_len.push(total);
        prev = p;
    }

    let sw = curve.width.max(1.0);
    let half_sw = sw * 0.5;
    let pad = (sw * 3.0).ceil() as i32 + 4;

    let mut min_x = f32::MAX;
    let mut min_y = f32::MAX;
    let mut max_x = f32::MIN;
    let mut max_y = f32::MIN;
    for p in &poly {
        min_x = min_x.min(p[0]);
        min_y = min_y.min(p[1]);
        max_x = max_x.max(p[0]);
        max_y = max_y.max(p[1]);
    }
    let bx0 = (min_x.floor() as i32 - pad).clamp(0, dst.width as i32);
    let by0 = (min_y.floor() as i32 - pad).clamp(0, dst.height as i32);
    let bx1 = (max_x.ceil() as i32 + pad).clamp(0, dst.width as i32);
    let by1 = (max_y.ceil() as i32 + pad).clamp(0, dst.height as i32);

    let dash_unit = sw.max(2.0);
    let aa = if curve.antialiasing { 0.85 } else { 0.01 };

    for y in by0..by1 {
        let py = y as f32 + 0.5;
        for x in bx0..bx1 {
            if !selection.contains(x as u32, y as u32) {
                continue;
            }
            let px = x as f32 + 0.5;
            let mut best_d = f32::MAX;
            let mut best_s = 0.0f32;
            for i in 0..samples {
                let a = poly[i];
                let b = poly[i + 1];
                let abx = b[0] - a[0];
                let aby = b[1] - a[1];
                let l2 = abx * abx + aby * aby;
                let t = if l2 < 1e-6 {
                    0.0
                } else {
                    (((px - a[0]) * abx + (py - a[1]) * aby) / l2).clamp(0.0, 1.0)
                };
                let cx = a[0] + abx * t;
                let cy = a[1] + aby * t;
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                if d < best_d {
                    best_d = d;
                    best_s = cum_len[i] + (cum_len[i + 1] - cum_len[i]) * t;
                }
            }

            if best_d > half_sw + 1.5 {
                continue;
            }

            // Dash pattern check
            let visible_dash = match curve.dash {
                DashStyle::Solid => true,
                DashStyle::Dashed => (best_s % (dash_unit * 5.0)) < (dash_unit * 3.0),
                DashStyle::Dotted => (best_s % (dash_unit * 2.5)) < (dash_unit * 1.0),
                DashStyle::DashDot => {
                    let m = best_s % (dash_unit * 7.0);
                    m < dash_unit * 3.0 || (m >= dash_unit * 4.5 && m < dash_unit * 5.5)
                }
            };
            if !visible_dash {
                continue;
            }

            let cov = ((half_sw + 0.5 - best_d) / aa).clamp(0.0, 1.0);
            if cov > 0.002 {
                let a = (curve.color.a as f32 * cov).round() as u8;
                dst.blend_pixel(
                    x as u32,
                    y as u32,
                    [curve.color.r, curve.color.g, curve.color.b, a],
                );
            }
        }
    }

    // Optional arrowheads
    let arrow_len = (sw * 3.2).max(10.0);
    let arrow_half_w = arrow_len * 0.45;
    if curve.arrow_end && total > 1.0 {
        let tip = poly[samples];
        let prev_p = poly[samples.saturating_sub(4)];
        let dx = tip[0] - prev_p[0];
        let dy = tip[1] - prev_p[1];
        let l = (dx * dx + dy * dy).sqrt().max(1e-4);
        let ux = dx / l;
        let uy = dy / l;
        let base = [tip[0] - ux * arrow_len, tip[1] - uy * arrow_len];
        let p1 = [base[0] - uy * arrow_half_w, base[1] + ux * arrow_half_w];
        let p2 = [base[0] + uy * arrow_half_w, base[1] - ux * arrow_half_w];
        draw_filled_triangle(dst, selection, [tip, p1, p2], curve.color, curve.antialiasing);
    }
    if curve.arrow_start && total > 1.0 {
        let tip = poly[0];
        let next_p = poly[4.min(samples)];
        let dx = tip[0] - next_p[0];
        let dy = tip[1] - next_p[1];
        let l = (dx * dx + dy * dy).sqrt().max(1e-4);
        let ux = dx / l;
        let uy = dy / l;
        let base = [tip[0] - ux * arrow_len, tip[1] - uy * arrow_len];
        let p1 = [base[0] - uy * arrow_half_w, base[1] + ux * arrow_half_w];
        let p2 = [base[0] + uy * arrow_half_w, base[1] - ux * arrow_half_w];
        draw_filled_triangle(dst, selection, [tip, p1, p2], curve.color, curve.antialiasing);
    }
}
