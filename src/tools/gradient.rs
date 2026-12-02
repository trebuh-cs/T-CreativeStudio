use std::f32::consts::PI;

use rayon::prelude::*;

use crate::engine::{ColorRgba, Selection, Surface};

use super::{GradientKind, GradientMode, GradientRepeat, InteractiveGradient};

#[inline]
fn apply_repeat(raw_t: f32, repeat: GradientRepeat) -> f32 {
    match repeat {
        GradientRepeat::NoRepeat => raw_t.clamp(0.0, 1.0),
        GradientRepeat::Wrap => raw_t.rem_euclid(1.0),
        GradientRepeat::Mirror => {
            let m = raw_t.abs().rem_euclid(2.0);
            if m <= 1.0 { m } else { 2.0 - m }
        }
    }
}

/// Render a Paint.NET-style gradient into `dst` (multi-threaded with `rayon`).
/// Supports all 5 Paint.NET kinds, Repeat modes (`NoRepeat`/`Mirror`/`Wrap`), Blend Mode (`Normal`/`Overwrite`),
/// and both `Color` and `Transparency` modes!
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
    let alpha_blend = g.alpha_blending;
    let repeat = g.repeat;

    dst.data
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(y, out_row)| {
            let base_row = &base.data[y * row_bytes..(y + 1) * row_bytes];
            let fy = y as f32 + 0.5;
            for x in 0..w {
                let i = x * 4;
                let sel_a = if let Some(m) = sel_mask {
                    let v = m[y * w + x];
                    if v == 0 {
                        out_row[i..i + 4].copy_from_slice(&base_row[i..i + 4]);
                        continue;
                    }
                    v as f32 / 255.0
                } else {
                    1.0
                };
                let fx = x as f32 + 0.5;
                let vx = fx - g.start[0];
                let vy = fy - g.start[1];

                let raw_t = match g.kind {
                    GradientKind::Linear => (vx * dx + vy * dy) / len_sq,
                    GradientKind::LinearReflected => ((vx * dx + vy * dy) / len_sq).abs(),
                    GradientKind::Radial => (vx * vx + vy * vy).sqrt() / len,
                    GradientKind::Diamond => {
                        let ux = dx / len;
                        let uy = dy / len;
                        let rx = (vx * ux + vy * uy).abs();
                        let ry = (-vx * uy + vy * ux).abs();
                        (rx + ry) / len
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
                        diff.abs() / PI
                    }
                };
                let t = apply_repeat(raw_t, repeat);

                let base_px = [base_row[i], base_row[i + 1], base_row[i + 2], base_row[i + 3]];

                match g.mode {
                    GradientMode::Color => {
                        let inv = 1.0 - t;
                        let r = (c0.r as f32 * inv + c1.r as f32 * t).round() as u8;
                        let gr = (c0.g as f32 * inv + c1.g as f32 * t).round() as u8;
                        let b = (c0.b as f32 * inv + c1.b as f32 * t).round() as u8;
                        let a = (c0.a as f32 * inv + c1.a as f32 * t).round() as u8;
                        let grad_px = [r, gr, b, a];
                        let blended = if alpha_blend {
                            ColorRgba::over(grad_px, base_px)
                        } else {
                            grad_px
                        };
                        if sel_a >= 0.995 {
                            out_row[i..i + 4].copy_from_slice(&blended);
                        } else {
                            let is = 1.0 - sel_a;
                            out_row[i] = (blended[0] as f32 * sel_a + base_px[0] as f32 * is).round() as u8;
                            out_row[i + 1] = (blended[1] as f32 * sel_a + base_px[1] as f32 * is).round() as u8;
                            out_row[i + 2] = (blended[2] as f32 * sel_a + base_px[2] as f32 * is).round() as u8;
                            out_row[i + 3] = (blended[3] as f32 * sel_a + base_px[3] as f32 * is).round() as u8;
                        }
                    }
                    GradientMode::Transparency => {
                        // Paint.NET Transparency Mode: smoothly fades base alpha from opaque at start to transparent at end
                        // (modulated by primary/secondary alpha when semi-transparent!)
                        let a_start = c0.a as f32 / 255.0;
                        let a_end = if c1.a < 255 { c1.a as f32 / 255.0 } else { 0.0 };
                        let factor = a_start * (1.0 - t) + a_end * t;
                        let target_a = (base_px[3] as f32 * factor).round().clamp(0.0, 255.0);
                        let na = (target_a * sel_a + base_px[3] as f32 * (1.0 - sel_a)).round().clamp(0.0, 255.0) as u8;
                        out_row[i] = base_px[0];
                        out_row[i + 1] = base_px[1];
                        out_row[i + 2] = base_px[2];
                        out_row[i + 3] = na;
                    }
                }
            }
        });
}
