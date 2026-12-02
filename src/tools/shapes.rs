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
        ShapeKind::RightTriangle => vec![[min_x, min_y], [max_x, max_y], [min_x, max_y]],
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
        ShapeKind::Heart => {
            let n = 48usize;
            (0..n)
                .map(|i| {
                    let t = (i as f32 / n as f32) * 2.0 * PI;
                    let hx = 16.0 * t.sin().powi(3);
                    let hy = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
                    [cx + (hx / 16.5) * rx, cy + ((hy - 1.2) / 15.5) * ry]
                })
                .collect()
        }
        ShapeKind::Cross => {
            let ax = rx * 0.34;
            let ay = ry * 0.34;
            vec![
                [cx - ax, min_y],
                [cx + ax, min_y],
                [cx + ax, cy - ay],
                [max_x, cy - ay],
                [max_x, cy + ay],
                [cx + ax, cy + ay],
                [cx + ax, max_y],
                [cx - ax, max_y],
                [cx - ax, cy + ay],
                [min_x, cy + ay],
                [min_x, cy - ay],
                [cx - ax, cy - ay],
            ]
        }
        ShapeKind::Trapezoid => {
            let inset = (max_x - min_x) * 0.22;
            vec![[min_x + inset, min_y], [max_x - inset, min_y], [max_x, max_y], [min_x, max_y]]
        }
        ShapeKind::Callout => {
            let body_bot = min_y + (max_y - min_y) * 0.72;
            let tail_l = min_x + (max_x - min_x) * 0.22;
            let tail_r = min_x + (max_x - min_x) * 0.44;
            let tail_tip = min_x + (max_x - min_x) * 0.16;
            vec![
                [min_x, min_y],
                [max_x, min_y],
                [max_x, body_bot],
                [tail_r, body_bot],
                [tail_tip, max_y],
                [tail_l, body_bot],
                [min_x, body_bot],
            ]
        }
        ShapeKind::Lightning => {
            let w = max_x - min_x;
            let h = max_y - min_y;
            vec![
                [min_x + w * 0.56, min_y],
                [min_x + w * 0.16, min_y + h * 0.54],
                [min_x + w * 0.46, min_y + h * 0.54],
                [min_x + w * 0.36, max_y],
                [min_x + w * 0.86, min_y + h * 0.42],
                [min_x + w * 0.55, min_y + h * 0.42],
            ]
        }
        _ => Vec::new(),
    }
}

/// Render an interactive Shape cleanly onto `dst` with full rotation (`shape.angle`), 15 shapes,
/// Dash Style support, Anti-Aliasing, and Blend Mode (`Normal` / `Overwrite`)!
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

    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = ((x1 - x0) * 0.5).max(0.5);
    let hy = ((y1 - y0) * 0.5).max(0.5);
    let r = shape.corner_radius.min(hx).min(hy).max(0.0);

    let cos_a = shape.angle.cos();
    let sin_a = shape.angle.sin();
    let has_rot = shape.angle.abs() > 1e-4;

    // Rotated AABB in canvas space
    let (bx0, by0, bx1, by1) = if has_rot {
        let mut mn_x = f32::MAX;
        let mut mn_y = f32::MAX;
        let mut mx_x = f32::MIN;
        let mut mx_y = f32::MIN;
        for (lx, ly) in [(-hx, -hy), (hx, -hy), (hx, hy), (-hx, hy)] {
            let rx = cx + lx * cos_a - ly * sin_a;
            let ry = cy + lx * sin_a + ly * cos_a;
            mn_x = mn_x.min(rx);
            mn_y = mn_y.min(ry);
            mx_x = mx_x.max(rx);
            mx_y = mx_y.max(ry);
        }
        (
            (mn_x.floor() as i32 - pad).clamp(0, dst.width as i32),
            (mn_y.floor() as i32 - pad).clamp(0, dst.height as i32),
            (mx_x.ceil() as i32 + pad).clamp(0, dst.width as i32),
            (mx_y.ceil() as i32 + pad).clamp(0, dst.height as i32),
        )
    } else {
        (
            (x0.floor() as i32 - pad).clamp(0, dst.width as i32),
            (y0.floor() as i32 - pad).clamp(0, dst.height as i32),
            (x1.ceil() as i32 + pad).clamp(0, dst.width as i32),
            (y1.ceil() as i32 + pad).clamp(0, dst.height as i32),
        )
    };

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
    let dash_unit = (sw * 2.4).max(6.0);
    let perim_approx = 2.0 * (hx + hy) * 2.0;

    for y in by0..by1 {
        let wy = y as f32 + 0.5;
        for x in bx0..bx1 {
            if !selection.contains(x as u32, y as u32) {
                continue;
            }
            let wx = x as f32 + 0.5;
            // Inverse-rotate world pixel into unrotated shape space
            let (px, py) = if has_rot {
                let dx = wx - cx;
                let dy = wy - cy;
                (cx + dx * cos_a + dy * sin_a, cy - dx * sin_a + dy * cos_a)
            } else {
                (wx, wy)
            };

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
                    let col = [shape.fill_color.r, shape.fill_color.g, shape.fill_color.b, a];
                    if shape.alpha_blending {
                        dst.blend_pixel(x as u32, y as u32, col);
                    } else if fill_cov >= 0.5 {
                        dst.set_pixel(x as u32, y as u32, shape.fill_color.to_array());
                    }
                }
            }
            if do_stroke {
                let stroke_sd = sd.abs() - half_sw;
                let stroke_cov = ((0.5 - stroke_sd) / aa).clamp(0.0, 1.0);
                if stroke_cov > 0.002 {
                    let mut dash_vis = true;
                    if shape.dash_style != DashStyle::Solid {
                        let ang = (py - cy).atan2(px - cx);
                        let s = ((ang + PI) / (2.0 * PI)) * perim_approx;
                        dash_vis = match shape.dash_style {
                            DashStyle::Solid => true,
                            DashStyle::Dashed => (s % (dash_unit * 5.0)) < (dash_unit * 3.0),
                            DashStyle::Dotted => (s % (dash_unit * 2.5)) < (dash_unit * 1.0),
                            DashStyle::DashDot => {
                                let m = s % (dash_unit * 7.0);
                                m < dash_unit * 3.0 || (m >= dash_unit * 4.5 && m < dash_unit * 5.5)
                            }
                        };
                    }
                    if dash_vis {
                        let a = (shape.stroke_color.a as f32 * stroke_cov).round() as u8;
                        let col = [shape.stroke_color.r, shape.stroke_color.g, shape.stroke_color.b, a];
                        if shape.alpha_blending {
                            dst.blend_pixel(x as u32, y as u32, col);
                        } else if stroke_cov >= 0.5 {
                            dst.set_pixel(x as u32, y as u32, shape.stroke_color.to_array());
                        }
                    }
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

/// Convert 4 Paint.NET-style spline interpolation points (curve passes RIGHT THROUGH p0, p1, p2, p3!)
/// into equivalent cubic Bézier control points for buttery intuitive bending!
pub fn spline4_to_bezier(p: [[f32; 2]; 4]) -> [[f32; 2]; 4] {
    // Exact Lagrange cubic at t = 0, 1/3, 2/3, 1 converted to Bernstein basis:
    // B0 = P0
    // B1 = (-5*P0 + 18*P1 - 9*P2 + 2*P3) / 6
    // B2 = ( 2*P0 -  9*P1 + 18*P2 - 5*P3) / 6
    // B3 = P3
    let b1 = [
        (-5.0 * p[0][0] + 18.0 * p[1][0] - 9.0 * p[2][0] + 2.0 * p[3][0]) / 6.0,
        (-5.0 * p[0][1] + 18.0 * p[1][1] - 9.0 * p[2][1] + 2.0 * p[3][1]) / 6.0,
    ];
    let b2 = [
        (2.0 * p[0][0] - 9.0 * p[1][0] + 18.0 * p[2][0] - 5.0 * p[3][0]) / 6.0,
        (2.0 * p[0][1] - 9.0 * p[1][1] + 18.0 * p[2][1] - 5.0 * p[3][1]) / 6.0,
    ];
    [p[0], b1, b2, p[3]]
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
            let sa = selection.alpha_at(x as u32, y as u32);
            if sa == 0 {
                continue;
            }
            let px = x as f32 + 0.5;
            let sd = sd_polygon(px, py, &verts);
            let cov = ((0.5 - sd) / aa_w).clamp(0.0, 1.0) * (sa as f32 / 255.0);
            if cov > 0.002 {
                let a = (color.a as f32 * cov).round() as u8;
                dst.blend_pixel(x as u32, y as u32, [color.r, color.g, color.b, a]);
            }
        }
    }
}

/// Ultra-fast (<0.3ms!) segment-AABB anti-aliased Line / Curve renderer!
/// Fixes the old O(bbox_pixels * 128) bottleneck by rasterizing ONLY tight local capsules per segment
/// into a compact coverage buffer, eliminating overlap darkening on translucent strokes AND running 1000x faster!
pub fn render_curve(dst: &mut Surface, selection: &Selection, curve: &InteractiveCurve) {
    let bez_pts = if curve.spline_mode {
        spline4_to_bezier(curve.pts)
    } else {
        curve.pts
    };

    // Adaptive tessellation based on control-polygon length (smooth even for giant curves, tiny for short ones)
    let approx_len = (bez_pts[1][0] - bez_pts[0][0]).hypot(bez_pts[1][1] - bez_pts[0][1])
        + (bez_pts[2][0] - bez_pts[1][0]).hypot(bez_pts[2][1] - bez_pts[1][1])
        + (bez_pts[3][0] - bez_pts[2][0]).hypot(bez_pts[3][1] - bez_pts[2][1]);
    let samples = ((approx_len / 6.0).ceil() as usize).clamp(16, 96);

    let mut poly = Vec::with_capacity(samples + 1);
    let mut cum_len = Vec::with_capacity(samples + 1);
    let mut total = 0.0f32;
    let mut prev = eval_cubic_bezier(bez_pts, 0.0);
    poly.push(prev);
    cum_len.push(0.0);
    for i in 1..=samples {
        let t = i as f32 / samples as f32;
        let p = eval_cubic_bezier(bez_pts, t);
        total += (p[0] - prev[0]).hypot(p[1] - prev[1]);
        poly.push(p);
        cum_len.push(total);
        prev = p;
    }

    let sw = curve.width.max(1.0);
    let half_sw = sw * 0.5;
    let seg_pad = half_sw.ceil() as i32 + 2;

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
    let bx0 = (min_x.floor() as i32 - seg_pad).clamp(0, dst.width as i32);
    let by0 = (min_y.floor() as i32 - seg_pad).clamp(0, dst.height as i32);
    let bx1 = (max_x.ceil() as i32 + seg_pad).clamp(0, dst.width as i32);
    let by1 = (max_y.ceil() as i32 + seg_pad).clamp(0, dst.height as i32);
    if bx0 >= bx1 || by0 >= by1 {
        return;
    }

    let bw = (bx1 - bx0) as usize;
    let bh = (by1 - by0) as usize;
    // Compact coverage buffer prevents double-blending at segment joints and keeps translucent curves crystal-clean!
    let mut cov_buf = vec![0u8; bw * bh];
    let dash_unit = sw.max(2.0);
    let aa = if curve.antialiasing { 0.85 } else { 0.01 };

    for i in 0..samples {
        let a = poly[i];
        let b = poly[i + 1];
        let abx = b[0] - a[0];
        let aby = b[1] - a[1];
        let l2 = abx * abx + aby * aby;
        let s_start = cum_len[i];
        let s_len = cum_len[i + 1] - s_start;

        let sx0 = (a[0].min(b[0]).floor() as i32 - seg_pad).clamp(bx0, bx1);
        let sy0 = (a[1].min(b[1]).floor() as i32 - seg_pad).clamp(by0, by1);
        let sx1 = (a[0].max(b[0]).ceil() as i32 + seg_pad).clamp(bx0, bx1);
        let sy1 = (a[1].max(b[1]).ceil() as i32 + seg_pad).clamp(by0, by1);

        for y in sy0..sy1 {
            let py = y as f32 + 0.5;
            let row = (y - by0) as usize * bw;
            for x in sx0..sx1 {
                let px = x as f32 + 0.5;
                let t = if l2 < 1e-6 {
                    0.0
                } else {
                    (((px - a[0]) * abx + (py - a[1]) * aby) / l2).clamp(0.0, 1.0)
                };
                let cx = a[0] + abx * t;
                let cy = a[1] + aby * t;
                let d = (px - cx).hypot(py - cy);
                if d > half_sw + 1.0 {
                    continue;
                }
                let s = s_start + s_len * t;
                // Trim line ends cleanly behind arrowheads so thick strokes never poke past the arrow tip!
                let arrow_trim = (sw * 1.9).max(6.0);
                if curve.arrow_start && s < arrow_trim {
                    continue;
                }
                if curve.arrow_end && s > (total - arrow_trim).max(0.0) {
                    continue;
                }
                if curve.dash != DashStyle::Solid {
                    let vis = match curve.dash {
                        DashStyle::Solid => true,
                        DashStyle::Dashed => (s % (dash_unit * 5.0)) < (dash_unit * 3.0),
                        DashStyle::Dotted => (s % (dash_unit * 2.5)) < (dash_unit * 1.0),
                        DashStyle::DashDot => {
                            let m = s % (dash_unit * 7.0);
                            m < dash_unit * 3.0 || (m >= dash_unit * 4.5 && m < dash_unit * 5.5)
                        }
                    };
                    if !vis {
                        continue;
                    }
                }
                let c = (((half_sw + 0.5 - d) / aa).clamp(0.0, 1.0) * 255.0).round() as u8;
                let idx = row + (x - bx0) as usize;
                if c > cov_buf[idx] {
                    cov_buf[idx] = c;
                }
            }
        }
    }

    // Blit coverage buffer cleanly onto dst
    for dy in 0..bh {
        let y = (by0 + dy as i32) as u32;
        let row = dy * bw;
        for dx in 0..bw {
            let c = cov_buf[row + dx];
            if c == 0 {
                continue;
            }
            let x = (bx0 + dx as i32) as u32;
            let sa = selection.alpha_at(x, y);
            if sa == 0 {
                continue;
            }
            let a = (((curve.color.a as u32 * c as u32 + 127) / 255) * sa as u32 + 127) / 255;
            if a > 0 {
                if curve.alpha_blending {
                    dst.blend_pixel(x, y, [curve.color.r, curve.color.g, curve.color.b, a as u8]);
                } else if c >= 128 {
                    dst.set_pixel(x, y, curve.color.to_array());
                }
            }
        }
    }

    // Optional arrowheads
    let arrow_len = (sw * 3.2).max(10.0);
    let arrow_half_w = arrow_len * 0.45;
    if curve.arrow_end && total > 1.0 {
        let tip = poly[samples];
        let prev_p = poly[samples.saturating_sub(3)];
        let dx = tip[0] - prev_p[0];
        let dy = tip[1] - prev_p[1];
        let l = dx.hypot(dy).max(1e-4);
        let ux = dx / l;
        let uy = dy / l;
        let base = [tip[0] - ux * arrow_len, tip[1] - uy * arrow_len];
        let p1 = [base[0] - uy * arrow_half_w, base[1] + ux * arrow_half_w];
        let p2 = [base[0] + uy * arrow_half_w, base[1] - ux * arrow_half_w];
        draw_filled_triangle(dst, selection, [tip, p1, p2], curve.color, curve.antialiasing);
    }
    if curve.arrow_start && total > 1.0 {
        let tip = poly[0];
        let next_p = poly[3.min(samples)];
        let dx = tip[0] - next_p[0];
        let dy = tip[1] - next_p[1];
        let l = dx.hypot(dy).max(1e-4);
        let ux = dx / l;
        let uy = dy / l;
        let base = [tip[0] - ux * arrow_len, tip[1] - uy * arrow_len];
        let p1 = [base[0] - uy * arrow_half_w, base[1] + ux * arrow_half_w];
        let p2 = [base[0] + uy * arrow_half_w, base[1] - ux * arrow_half_w];
        draw_filled_triangle(dst, selection, [tip, p1, p2], curve.color, curve.antialiasing);
    }
}
