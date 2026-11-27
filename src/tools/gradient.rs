use std::f32::consts::PI;

use rayon::prelude::*;

use crate::engine::{ColorRgba, Selection, Surface};

use super::{GradientKind, GradientMode, InteractiveGradient};

/// Render a Paint.NET-style gradient into `dst` (multi-threaded with `rayon`).
/// In `Color` mode, renders into `dst` starting from `base`.
/// In `Transparency` mode, modulates the alpha channel of `base` from opaque (start) to transparent (end).
pub fn render_gradient(
    base: &Surface,
    dst: &mut Surface,
    selection: &Selection,
    g: &InteractiveGradient,
) {
    let w = base.width as usize;
    let dx = g.end[0] - g.start[0];
    let dy = g.end[1] - g.start[1];
    let len_sq = (dx * dx + dy * dy).max(1e-4);
    let len = len_sq.sqrt();

    let (c0, c1) = if g.swapped {
        (g.secondary, g.primary)
    } else {
        (g.primary, g.secondary)
    };

    let sel_mask = selection.mask.as_deref();
    let row_bytes = w * 4;

    dst.data
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, out_row)| {
            let base_row = &base.data[y * row_bytes..(y + 1) * row_bytes];
            let fy = y as f32 + 0.5;
            for x in 0..w {
                let i = x * 4;
                if let Some(m) = sel_mask {
                    if m[y * w + x] == 0 {
                        out_row[i..i + 4].copy_from_slice(&base_row[i..i + 4]);
                        continue;
                    }
                }
                let fx = x as f32 + 0.5;
                let vx = fx - g.start[0];
                let vy = fy - g.start[1];

                let t = match g.kind {
                    GradientKind::Linear => ((vx * dx + vy * dy) / len_sq).clamp(0.0, 1.0),
                    GradientKind::LinearReflected => {
                        (((vx * dx + vy * dy) / len_sq).abs()).clamp(0.0, 1.0)
                    }
                    GradientKind::Radial => ((vx * vx + vy * vy).sqrt() / len).clamp(0.0, 1.0),
                    GradientKind::Diamond => {
                        // Rotate into gradient frame
                        let ux = dx / len;
                        let uy = dy / len;
                        let rx = (vx * ux + vy * uy).abs();
                        let ry = (-vx * uy + vy * ux).abs();
                        ((rx + ry) / len).clamp(0.0, 1.0)
                    }
                    GradientKind::Conical => {
                        let base_angle = dy.atan2(dx);
                        let cur_angle = vy.atan2(vx);
                        let mut diff = cur_angle - base_angle;
                        while diff < -PI {
                            diff += 2.0 * PI;
                        }
                        while diff > PI {
                            diff -= 2.0 * PI;
                        }
                        (diff.abs() / PI).clamp(0.0, 1.0)
                    }
                };

                let base_px = [base_row[i], base_row[i + 1], base_row[i + 2], base_row[i + 3]];

                match g.mode {
                    GradientMode::Color => {
                        let inv = 1.0 - t;
                        let r = (c0.r as f32 * inv + c1.r as f32 * t).round() as u8;
                        let gr = (c0.g as f32 * inv + c1.g as f32 * t).round() as u8;
                        let b = (c0.b as f32 * inv + c1.b as f32 * t).round() as u8;
                        let a = (c0.a as f32 * inv + c1.a as f32 * t).round() as u8;
                        let out = ColorRgba::over([r, gr, b, a], base_px);
                        out_row[i..i + 4].copy_from_slice(&out);
                    }
                    GradientMode::Transparency => {
                        let alpha_mult = if g.swapped { t } else { 1.0 - t };
                        let na = (base_px[3] as f32 * alpha_mult).round().clamp(0.0, 255.0) as u8;
                        out_row[i] = base_px[0];
                        out_row[i + 1] = base_px[1];
                        out_row[i + 2] = base_px[2];
                        out_row[i + 3] = na;
                    }
                }
            }
        });
}
