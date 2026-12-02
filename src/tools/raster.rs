use crate::engine::{ColorRgba, IntRect, Selection, Surface};

#[derive(Debug, Clone, Copy)]
pub struct BrushParams {
    pub radius: f32,
    pub hardness: f32, // 0.0 .. 1.0
    #[allow(dead_code)]
    pub antialiasing: bool,
    pub alpha_blending: bool,
}

/// Stamp a single circular brush dab into `surface` honoring `selection`, returning the dirty rect.
#[allow(dead_code)]
pub fn stamp_brush_dab(
    surface: &mut Surface,
    selection: &Selection,
    cx: f32,
    cy: f32,
    color: ColorRgba,
    params: BrushParams,
    erase: bool,
) -> IntRect {
    let r = params.radius.max(0.5);
    let pad = r.ceil() as i32 + 2;
    let x0 = (cx.floor() as i32 - pad).clamp(0, surface.width as i32);
    let y0 = (cy.floor() as i32 - pad).clamp(0, surface.height as i32);
    let x1 = (cx.ceil() as i32 + pad).clamp(0, surface.width as i32);
    let y1 = (cy.ceil() as i32 + pad).clamp(0, surface.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return IntRect::default();
    }

    let hardness = params.hardness.clamp(0.0, 1.0);
    let inner_r = r * hardness;
    let feather = (r - inner_r).max(if params.antialiasing { 1.0 } else { 0.001 });
    let src_alpha = color.a as f32 / 255.0;

    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        let dy2 = dy * dy;
        for x in x0..x1 {
            if !selection.contains(x as u32, y as u32) {
                continue;
            }
            let dx = x as f32 + 0.5 - cx;
            let dist = (dx * dx + dy2).sqrt();
            if dist > r + 0.5 {
                continue;
            }
            let cov = if !params.antialiasing && hardness > 0.98 {
                if dist <= r { 1.0 } else { 0.0 }
            } else if dist <= inner_r {
                1.0
            } else {
                let t = ((r + 0.5 - dist) / (feather + 0.5)).clamp(0.0, 1.0);
                // Smoothstep falloff for silky soft brushes
                t * t * (3.0 - 2.0 * t)
            };
            if cov <= 0.001 {
                continue;
            }

            let idx = surface.idx(x as u32, y as u32);
            if erase {
                let cur_a = surface.data[idx + 3] as f32;
                let erase_strength = cov * src_alpha;
                let next_a = (cur_a * (1.0 - erase_strength)).round().clamp(0.0, 255.0) as u8;
                surface.data[idx + 3] = next_a;
                if next_a == 0 {
                    surface.data[idx] = 0;
                    surface.data[idx + 1] = 0;
                    surface.data[idx + 2] = 0;
                }
            } else {
                let eff_a = (cov * color.a as f32).round().clamp(0.0, 255.0) as u8;
                if eff_a == 0 {
                    continue;
                }
                let src = [color.r, color.g, color.b, eff_a];
                if params.alpha_blending {
                    let dst = [
                        surface.data[idx],
                        surface.data[idx + 1],
                        surface.data[idx + 2],
                        surface.data[idx + 3],
                    ];
                    let out = ColorRgba::over(src, dst);
                    surface.data[idx..idx + 4].copy_from_slice(&out);
                } else {
                    surface.data[idx..idx + 4].copy_from_slice(&src);
                }
            }
        }
    }

    IntRect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Interpolated continuous brush/eraser stroke from `p0` to `p1` (prevents gaps during fast drags).
#[allow(dead_code)]
pub fn stroke_brush_segment(
    surface: &mut Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    color: ColorRgba,
    params: BrushParams,
    erase: bool,
) -> IntRect {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = (dx * dx + dy * dy).sqrt();
    let spacing = (params.radius * 0.22).clamp(0.75, 8.0);
    let steps = (dist / spacing).ceil().max(1.0) as usize;

    let mut dirty = IntRect::default();
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let x = p0[0] + dx * t;
        let y = p0[1] + dy * t;
        let r = stamp_brush_dab(surface, selection, x, y, color, params, erase);
        dirty = dirty.union(r);
    }
    dirty
}

/// Crisp 1px Bresenham pencil line segment.
pub fn stroke_pencil_segment(
    surface: &mut Surface,
    selection: &Selection,
    p0: [i32; 2],
    p1: [i32; 2],
    color: ColorRgba,
    alpha_blending: bool,
) -> IntRect {
    stroke_pencil_segment_ex(surface, selection, p0, p1, color, alpha_blending, false)
}

/// Crisp 1px Bresenham pencil line segment with `skip_first` to prevent translucent endpoint double-blending during drags!
pub fn stroke_pencil_segment_ex(
    surface: &mut Surface,
    selection: &Selection,
    p0: [i32; 2],
    p1: [i32; 2],
    color: ColorRgba,
    alpha_blending: bool,
    skip_first: bool,
) -> IntRect {
    let mut x0 = p0[0];
    let mut y0 = p0[1];
    let x1 = p1[0];
    let y1 = p1[1];

    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;

    let px = color.to_array();
    let mut min_x = x0.min(x1);
    let mut min_y = y0.min(y1);
    let mut max_x = x0.max(x1);
    let mut max_y = y0.max(y1);
    let mut is_first = true;

    loop {
        if !(skip_first && is_first)
            && x0 >= 0
            && y0 >= 0
            && x0 < surface.width as i32
            && y0 < surface.height as i32
        {
            if selection.contains(x0 as u32, y0 as u32) {
                if alpha_blending {
                    surface.blend_pixel(x0 as u32, y0 as u32, px);
                } else {
                    surface.set_pixel(x0 as u32, y0 as u32, px);
                }
            }
        }
        is_first = false;
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }

    min_x = min_x.clamp(0, surface.width as i32);
    min_y = min_y.clamp(0, surface.height as i32);
    max_x = (max_x + 1).clamp(0, surface.width as i32);
    max_y = (max_y + 1).clamp(0, surface.height as i32);
    IntRect::new(min_x, min_y, (max_x - min_x).max(0), (max_y - min_y).max(0))
}

/// Clone Stamp brush segment sampling from `source_snapshot` shifted by `offset = (src_anchor - dst_start)`.
pub fn stroke_clone_stamp_segment(
    surface: &mut Surface,
    source_snapshot: &Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    offset: [f32; 2],
    params: BrushParams,
) -> IntRect {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = (dx * dx + dy * dy).sqrt();
    let spacing = (params.radius * 0.25).clamp(1.0, 8.0);
    let steps = (dist / spacing).ceil().max(1.0) as usize;

    let r = params.radius.max(1.0);
    let inner_r = r * params.hardness.clamp(0.0, 1.0);
    let feather = (r - inner_r).max(if params.antialiasing { 1.0 } else { 0.01 });
    let mut dirty = IntRect::default();

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = p0[0] + dx * t;
        let cy = p0[1] + dy * t;
        let pad = r.ceil() as i32 + 1;
        let x0 = (cx.floor() as i32 - pad).clamp(0, surface.width as i32);
        let y0 = (cy.floor() as i32 - pad).clamp(0, surface.height as i32);
        let x1 = (cx.ceil() as i32 + pad).clamp(0, surface.width as i32);
        let y1 = (cy.ceil() as i32 + pad).clamp(0, surface.height as i32);

        for y in y0..y1 {
            let ldy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                if !selection.contains(x as u32, y as u32) {
                    continue;
                }
                let ldx = x as f32 + 0.5 - cx;
                let d = (ldx * ldx + ldy * ldy).sqrt();
                if d > r + 0.5 {
                    continue;
                }
                let sx = (x as f32 + offset[0]).round() as i32;
                let sy = (y as f32 + offset[1]).round() as i32;
                let Some(src_px) = source_snapshot.get_pixel_checked(sx, sy) else {
                    continue;
                };
                let cov = if !params.antialiasing {
                    if d <= r { 1.0 } else { 0.0 }
                } else if d <= inner_r {
                    1.0
                } else {
                    let u = ((r + 0.5 - d) / (feather + 0.5)).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                };
                if cov <= 0.002 {
                    continue;
                }
                if params.alpha_blending {
                    let eff_a = (src_px[3] as f32 * cov).round().clamp(0.0, 255.0) as u8;
                    if eff_a > 0 {
                        surface.blend_pixel(x as u32, y as u32, [src_px[0], src_px[1], src_px[2], eff_a]);
                    }
                } else if cov >= 0.5 {
                    surface.set_pixel(x as u32, y as u32, src_px);
                }
            }
        }
        dirty = dirty.union(IntRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0)));
    }
    dirty
}

/// Classic Paint.NET Recolor brush with soft Hardness + Anti-Aliasing + Alpha Blending!
/// Replaces pixels within `tolerance` of `target_color` with `replacement_color` while preserving luminance shading!
pub fn stroke_recolor_segment(
    surface: &mut Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    replacement: ColorRgba,
    target: ColorRgba,
    tolerance: f32,
    params: BrushParams,
) -> IntRect {
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = (dx * dx + dy * dy).sqrt();
    let spacing = (params.radius * 0.3).clamp(1.0, 8.0);
    let steps = (dist / spacing).ceil().max(1.0) as usize;
    let r = params.radius.max(1.0);
    let inner_r = r * params.hardness.clamp(0.0, 1.0);
    let feather = (r - inner_r).max(if params.antialiasing { 1.0 } else { 0.01 });
    let target_arr = target.to_array();
    let target_lum = target.luminance().max(1.0);
    let rep_a_frac = replacement.a as f32 / 255.0;
    let mut dirty = IntRect::default();

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = p0[0] + dx * t;
        let cy = p0[1] + dy * t;
        let pad = r.ceil() as i32 + 1;
        let x0 = (cx.floor() as i32 - pad).clamp(0, surface.width as i32);
        let y0 = (cy.floor() as i32 - pad).clamp(0, surface.height as i32);
        let x1 = (cx.ceil() as i32 + pad).clamp(0, surface.width as i32);
        let y1 = (cy.ceil() as i32 + pad).clamp(0, surface.height as i32);

        for y in y0..y1 {
            let ldy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                if !selection.contains(x as u32, y as u32) {
                    continue;
                }
                let ldx = x as f32 + 0.5 - cx;
                let d = (ldx * ldx + ldy * ldy).sqrt();
                if d > r + 0.5 {
                    continue;
                }
                let cov = if !params.antialiasing {
                    if d <= r { 1.0 } else { 0.0 }
                } else if d <= inner_r {
                    1.0
                } else {
                    let u = ((r + 0.5 - d) / (feather + 0.5)).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                };
                if cov <= 0.002 {
                    continue;
                }
                let cur = surface.get_pixel(x as u32, y as u32);
                let cdist = ColorRgba::paintnet_distance(cur, target_arr);
                if cdist <= tolerance {
                    let cur_lum = ColorRgba::from_array(cur).luminance();
                    let delta = cur_lum - target_lum;
                    let tr = (replacement.r as f32 + delta).clamp(0.0, 255.0);
                    let tg = (replacement.g as f32 + delta).clamp(0.0, 255.0);
                    let tb = (replacement.b as f32 + delta).clamp(0.0, 255.0);
                    let w = if params.alpha_blending {
                        (cov * rep_a_frac).clamp(0.0, 1.0)
                    } else if cov >= 0.5 {
                        1.0
                    } else {
                        0.0
                    };
                    if w > 0.002 {
                        let iw = 1.0 - w;
                        let nr = (tr * w + cur[0] as f32 * iw).round().clamp(0.0, 255.0) as u8;
                        let ng = (tg * w + cur[1] as f32 * iw).round().clamp(0.0, 255.0) as u8;
                        let nb = (tb * w + cur[2] as f32 * iw).round().clamp(0.0, 255.0) as u8;
                        surface.set_pixel(x as u32, y as u32, [nr, ng, nb, cur[3]]);
                    }
                }
            }
        }
        dirty = dirty.union(IntRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0)));
    }
    dirty
}
