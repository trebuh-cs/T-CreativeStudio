use crate::engine::{ColorRgba, IntRect, Selection, Surface};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiquifyMode {
    Push,
    Bloat,
    Pinch,
    TwirlCW,
    TwirlCCW,
}

impl LiquifyMode {
    pub const ALL: [Self; 5] = [
        Self::Push,
        Self::Bloat,
        Self::Pinch,
        Self::TwirlCW,
        Self::TwirlCCW,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Push => "Push / Warp",
            Self::Bloat => "Bloat (Expand)",
            Self::Pinch => "Pinch (Shrink)",
            Self::TwirlCW => "Twirl CW",
            Self::TwirlCCW => "Twirl CCW",
        }
    }
}

/// Feature #7: Smudge brush — drags and blends paint organically from `p0` to `p1`.
pub fn smudge_segment(
    surface: &mut Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    radius: f32,
    strength: f32,
) -> IntRect {
    let r = radius.max(2.0);
    let str_w = strength.clamp(0.05, 0.96);
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = dx.hypot(dy);
    if dist < 0.2 {
        return IntRect::default();
    }
    let steps = (dist / (r * 0.22).clamp(1.0, 5.0)).ceil().max(1.0) as usize;
    let mut dirty = IntRect::default();

    for i in 0..steps {
        let t0 = i as f32 / steps as f32;
        let t1 = (i + 1) as f32 / steps as f32;
        let ax = p0[0] + dx * t0;
        let ay = p0[1] + dy * t0;
        let bx = p0[0] + dx * t1;
        let by = p0[1] + dy * t1;
        let step_dx = bx - ax;
        let step_dy = by - ay;

        let pad = r.ceil() as i32 + 2;
        let x0 = (bx.floor() as i32 - pad).clamp(0, surface.width as i32);
        let y0 = (by.floor() as i32 - pad).clamp(0, surface.height as i32);
        let x1 = (bx.ceil() as i32 + pad).clamp(0, surface.width as i32);
        let y1 = (by.ceil() as i32 + pad).clamp(0, surface.height as i32);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }

        let region = IntRect::new(x0, y0, x1 - x0, y1 - y0);
        let snap = surface.copy_rect(IntRect::new(x0 - pad, y0 - pad, (x1 - x0) + pad * 2, (y1 - y0) + pad * 2));
        let snap_ox = (x0 - pad).clamp(0, surface.width as i32);
        let snap_oy = (y0 - pad).clamp(0, surface.height as i32);

        for y in y0..y1 {
            let ldy = y as f32 + 0.5 - by;
            for x in x0..x1 {
                let sa = selection.alpha_at(x as u32, y as u32);
                if sa == 0 {
                    continue;
                }
                let ldx = x as f32 + 0.5 - bx;
                let d = ldx.hypot(ldy);
                if d >= r {
                    continue;
                }
                let w = ((1.0 - d / r).powf(1.5)) * str_w * (sa as f32 / 255.0);
                let sx = (x as f32 - step_dx) - snap_ox as f32;
                let sy = (y as f32 - step_dy) - snap_oy as f32;
                let src = snap.sample_bilinear(sx, sy);
                let cur = surface.get_pixel(x as u32, y as u32);
                let inv = 1.0 - w;
                let out = [
                    (cur[0] as f32 * inv + src[0] as f32 * w).round() as u8,
                    (cur[1] as f32 * inv + src[1] as f32 * w).round() as u8,
                    (cur[2] as f32 * inv + src[2] as f32 * w).round() as u8,
                    (cur[3] as f32 * inv + src[3] as f32 * w).round() as u8,
                ];
                surface.set_pixel(x as u32, y as u32, out);
            }
        }
        dirty = dirty.union(region);
    }
    dirty
}

/// Feature #7: Real-time Liquify warp brush (Push, Bloat, Pinch, Twirl).
pub fn liquify_dab(
    surface: &mut Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    radius: f32,
    strength: f32,
    mode: LiquifyMode,
) -> IntRect {
    let r = radius.max(4.0);
    let str_w = strength.clamp(0.05, 1.0);
    let cx = p1[0];
    let cy = p1[1];
    let pad = r.ceil() as i32 + 2;
    let x0 = (cx.floor() as i32 - pad).clamp(0, surface.width as i32);
    let y0 = (cy.floor() as i32 - pad).clamp(0, surface.height as i32);
    let x1 = (cx.ceil() as i32 + pad).clamp(0, surface.width as i32);
    let y1 = (cy.ceil() as i32 + pad).clamp(0, surface.height as i32);
    if x0 >= x1 || y0 >= y1 {
        return IntRect::default();
    }

    let copy_rect = IntRect::new(x0 - pad, y0 - pad, (x1 - x0) + pad * 2, (y1 - y0) + pad * 2)
        .clamp_to(surface.width, surface.height);
    let snap = surface.copy_rect(copy_rect);
    let move_dx = (p1[0] - p0[0]).clamp(-r * 0.7, r * 0.7);
    let move_dy = (p1[1] - p0[1]).clamp(-r * 0.7, r * 0.7);

    for y in y0..y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in x0..x1 {
            if !selection.contains(x as u32, y as u32) {
                continue;
            }
            let dx = x as f32 + 0.5 - cx;
            let d = dx.hypot(dy);
            if d >= r {
                continue;
            }
            let norm = d / r;
            let falloff = (1.0 - norm * norm).powi(2);

            let (sx_c, sy_c) = match mode {
                LiquifyMode::Push => (
                    x as f32 - move_dx * falloff * str_w,
                    y as f32 - move_dy * falloff * str_w,
                ),
                LiquifyMode::Bloat => {
                    let s = 1.0 - 0.18 * str_w * falloff;
                    (cx + dx * s, cy + dy * s)
                }
                LiquifyMode::Pinch => {
                    let s = 1.0 + 0.18 * str_w * falloff;
                    (cx + dx * s, cy + dy * s)
                }
                LiquifyMode::TwirlCW | LiquifyMode::TwirlCCW => {
                    let dir = if mode == LiquifyMode::TwirlCW { -1.0 } else { 1.0 };
                    let ang = dir * 0.35 * str_w * falloff;
                    let (s, c) = ang.sin_cos();
                    (cx + dx * c - dy * s, cy + dx * s + dy * c)
                }
            };

            let px = snap.sample_bilinear(sx_c - copy_rect.x as f32, sy_c - copy_rect.y as f32);
            surface.set_pixel(x as u32, y as u32, px);
        }
    }
    IntRect::new(x0, y0, x1 - x0, y1 - y0)
}

/// Feature #7: Local Dodge (lighten) / Burn (darken) brush.
pub fn dodge_burn_segment(
    surface: &mut Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    radius: f32,
    strength: f32,
    burn: bool,
) -> IntRect {
    let r = radius.max(2.0);
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = dx.hypot(dy);
    let steps = (dist / (r * 0.3).clamp(1.0, 8.0)).ceil().max(1.0) as usize;
    let exposure = strength.clamp(0.02, 1.0) * 0.14;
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
                let sa = selection.alpha_at(x as u32, y as u32);
                if sa == 0 {
                    continue;
                }
                let ldx = x as f32 + 0.5 - cx;
                let d = ldx.hypot(ldy);
                if d >= r {
                    continue;
                }
                let w = ((1.0 - d / r).powi(2)) * exposure * (sa as f32 / 255.0);
                let mut px = surface.get_pixel(x as u32, y as u32);
                if px[3] == 0 {
                    continue;
                }
                for c in 0..3 {
                    let v = px[c] as f32 / 255.0;
                    let nv = if burn {
                        (v * (1.0 - w)).clamp(0.0, 1.0)
                    } else {
                        (v + (1.0 - v) * w).clamp(0.0, 1.0)
                    };
                    px[c] = (nv * 255.0).round() as u8;
                }
                surface.set_pixel(x as u32, y as u32, px);
            }
        }
        dirty = dirty.union(IntRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0)));
    }
    dirty
}

/// Feature #7: Local Blur (LMB) / Sharpen (RMB) brush.
pub fn blur_sharpen_segment(
    surface: &mut Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    radius: f32,
    strength: f32,
    sharpen: bool,
) -> IntRect {
    let r = radius.max(2.0);
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = dx.hypot(dy);
    let steps = (dist / (r * 0.35).clamp(1.5, 10.0)).ceil().max(1.0) as usize;
    let str_w = strength.clamp(0.05, 1.0) * 0.45;
    let mut dirty = IntRect::default();

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = p0[0] + dx * t;
        let cy = p0[1] + dy * t;
        let pad = r.ceil() as i32 + 2;
        let x0 = (cx.floor() as i32 - pad).clamp(0, surface.width as i32);
        let y0 = (cy.floor() as i32 - pad).clamp(0, surface.height as i32);
        let x1 = (cx.ceil() as i32 + pad).clamp(0, surface.width as i32);
        let y1 = (cy.ceil() as i32 + pad).clamp(0, surface.height as i32);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        let region = IntRect::new(x0, y0, x1 - x0, y1 - y0);
        let snap = surface.copy_rect(IntRect::new(x0 - 2, y0 - 2, (x1 - x0) + 4, (y1 - y0) + 4));
        let ox = (x0 - 2).clamp(0, surface.width as i32);
        let oy = (y0 - 2).clamp(0, surface.height as i32);

        for y in y0..y1 {
            let ldy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let sa = selection.alpha_at(x as u32, y as u32);
                if sa == 0 {
                    continue;
                }
                let ldx = x as f32 + 0.5 - cx;
                let d = ldx.hypot(ldy);
                if d >= r {
                    continue;
                }
                let w = ((1.0 - d / r).powi(2)) * str_w * (sa as f32 / 255.0);
                // 3x3 box average around (x, y)
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                let mut sa_sum = 0.0f32;
                let mut cnt = 0.0f32;
                for ky in -1..=1 {
                    for kx in -1..=1 {
                        if let Some(p) = snap.get_pixel_checked(x + kx - ox, y + ky - oy) {
                            sr += p[0] as f32;
                            sg += p[1] as f32;
                            sb += p[2] as f32;
                            sa_sum += p[3] as f32;
                            cnt += 1.0;
                        }
                    }
                }
                if cnt < 1.0 {
                    continue;
                }
                let avg = [sr / cnt, sg / cnt, sb / cnt, sa_sum / cnt];
                let cur = surface.get_pixel(x as u32, y as u32);
                let mut out = cur;
                for c in 0..3 {
                    let cv = cur[c] as f32;
                    let nv = if sharpen {
                        cv + (cv - avg[c]) * w * 1.5
                    } else {
                        cv + (avg[c] - cv) * w
                    };
                    out[c] = nv.round().clamp(0.0, 255.0) as u8;
                }
                surface.set_pixel(x as u32, y as u32, out);
            }
        }
        dirty = dirty.union(region);
    }
    dirty
}

/// Feature #6: Healing Brush — transfers high-frequency texture from `source_snapshot` shifted by `offset`
/// while seamlessly matching the destination's local ambient color & luminance!
pub fn healing_brush_segment(
    surface: &mut Surface,
    source_snapshot: &Surface,
    selection: &Selection,
    p0: [f32; 2],
    p1: [f32; 2],
    offset: [f32; 2],
    radius: f32,
) -> IntRect {
    let r = radius.max(3.0);
    let dx = p1[0] - p0[0];
    let dy = p1[1] - p0[1];
    let dist = dx.hypot(dy);
    let steps = (dist / (r * 0.3).clamp(1.5, 8.0)).ceil().max(1.0) as usize;
    let mut dirty = IntRect::default();

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let cx = p0[0] + dx * t;
        let cy = p0[1] + dy * t;
        let pad = r.ceil() as i32 + 2;
        let x0 = (cx.floor() as i32 - pad).clamp(0, surface.width as i32);
        let y0 = (cy.floor() as i32 - pad).clamp(0, surface.height as i32);
        let x1 = (cx.ceil() as i32 + pad).clamp(0, surface.width as i32);
        let y1 = (cy.ceil() as i32 + pad).clamp(0, surface.height as i32);
        if x0 >= x1 || y0 >= y1 {
            continue;
        }

        // Compute mean RGB along outer ring of destination vs source to match tone/lighting seamlessly!
        let mut dst_ring = [0.0f32; 3];
        let mut src_ring = [0.0f32; 3];
        let mut ring_cnt = 0.0f32;
        for ang_i in 0..24 {
            let a = ang_i as f32 * std::f32::consts::TAU / 24.0;
            let rx = (cx + a.cos() * (r + 1.5)).round() as i32;
            let ry = (cy + a.sin() * (r + 1.5)).round() as i32;
            let sx = (rx as f32 + offset[0]).round() as i32;
            let sy = (ry as f32 + offset[1]).round() as i32;
            if let (Some(dp), Some(sp)) = (
                surface.get_pixel_checked(rx, ry),
                source_snapshot.get_pixel_checked(sx, sy),
            ) {
                for c in 0..3 {
                    dst_ring[c] += dp[c] as f32;
                    src_ring[c] += sp[c] as f32;
                }
                ring_cnt += 1.0;
            }
        }
        let tone_shift = if ring_cnt > 0.0 {
            [
                (dst_ring[0] - src_ring[0]) / ring_cnt,
                (dst_ring[1] - src_ring[1]) / ring_cnt,
                (dst_ring[2] - src_ring[2]) / ring_cnt,
            ]
        } else {
            [0.0; 3]
        };

        for y in y0..y1 {
            let ldy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let sa = selection.alpha_at(x as u32, y as u32);
                if sa == 0 {
                    continue;
                }
                let ldx = x as f32 + 0.5 - cx;
                let d = ldx.hypot(ldy);
                if d > r {
                    continue;
                }
                let sx = (x as f32 + offset[0]).round() as i32;
                let sy = (y as f32 + offset[1]).round() as i32;
                let Some(sp) = source_snapshot.get_pixel_checked(sx, sy) else {
                    continue;
                };
                // Smooth feathered blend mask
                let u = ((r - d) / (r * 0.45).max(1.0)).clamp(0.0, 1.0);
                let w = u * u * (3.0 - 2.0 * u) * (sa as f32 / 255.0);
                let dp = surface.get_pixel(x as u32, y as u32);
                let healed = [
                    (sp[0] as f32 + tone_shift[0]).clamp(0.0, 255.0),
                    (sp[1] as f32 + tone_shift[1]).clamp(0.0, 255.0),
                    (sp[2] as f32 + tone_shift[2]).clamp(0.0, 255.0),
                ];
                let out = [
                    (dp[0] as f32 * (1.0 - w) + healed[0] * w).round() as u8,
                    (dp[1] as f32 * (1.0 - w) + healed[1] * w).round() as u8,
                    (dp[2] as f32 * (1.0 - w) + healed[2] * w).round() as u8,
                    dp[3].max(sp[3]),
                ];
                surface.set_pixel(x as u32, y as u32, out);
            }
        }
        dirty = dirty.union(IntRect::new(x0, y0, x1 - x0, y1 - y0));
    }
    dirty
}

/// Feature #6: Fast Content-Aware Inpainting / Object Removal!
/// Fills every pixel where `inpaint_mask[y*w + x] > 0` by marching inward from the known boundary
/// (onion-peel FMM-style propagation + subtle organic texture synthesis from the surrounding ring)
/// followed by harmonic smoothing so removed objects/watermarks vanish cleanly!
pub fn content_aware_inpaint(surface: &mut Surface, inpaint_mask: &[u8]) -> IntRect {
    let w = surface.width as usize;
    let h = surface.height as usize;
    if inpaint_mask.len() != w * h {
        return IntRect::default();
    }

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut hole_count = 0usize;

    let mut state = vec![0u8; w * h]; // 0 = known, 1 = unknown
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if inpaint_mask[idx] > 0 {
                state[idx] = 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                hole_count += 1;
            }
        }
    }
    if hole_count == 0 {
        return IntRect::default();
    }

    // Collect boundary ring samples for organic texture grain preservation
    let pad = 6usize;
    let rx0 = min_x.saturating_sub(pad);
    let ry0 = min_y.saturating_sub(pad);
    let rx1 = (max_x + pad).min(w - 1);
    let ry1 = (max_y + pad).min(h - 1);

    let mut ring_pixels: Vec<[u8; 4]> = Vec::new();
    for y in ry0..=ry1 {
        for x in rx0..=rx1 {
            if state[y * w + x] == 0 {
                let adj_hole = (x > 0 && state[y * w + x - 1] == 1)
                    || (x + 1 < w && state[y * w + x + 1] == 1)
                    || (y > 0 && state[(y - 1) * w + x] == 1)
                    || (y + 1 < h && state[(y + 1) * w + x] == 1);
                if adj_hole {
                    ring_pixels.push(surface.get_pixel(x as u32, y as u32));
                }
            }
        }
    }
    // Estimate local texture variance in boundary ring
    let mut variance = 0.0f32;
    if ring_pixels.len() >= 4 {
        let mut mean = 0.0f32;
        for p in &ring_pixels {
            mean += ColorRgba::from_array(*p).luminance();
        }
        mean /= ring_pixels.len() as f32;
        for p in &ring_pixels {
            let d = ColorRgba::from_array(*p).luminance() - mean;
            variance += d * d;
        }
        variance = (variance / ring_pixels.len() as f32).sqrt().min(18.0);
    }

    // Phase 1: Onion-peel inward fill from known boundary
    let mut frontier: Vec<usize> = Vec::with_capacity(hole_count.min(4096));
    let mut remaining = hole_count;
    let mut safety = 0;

    while remaining > 0 && safety < 512 {
        safety += 1;
        frontier.clear();
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let idx = y * w + x;
                if state[idx] != 1 {
                    continue;
                }
                let has_known = (x > 0 && state[idx - 1] == 0)
                    || (x + 1 < w && state[idx + 1] == 0)
                    || (y > 0 && state[idx - w] == 0)
                    || (y + 1 < h && state[idx + w] == 0);
                if has_known {
                    frontier.push(idx);
                }
            }
        }
        if frontier.is_empty() {
            break;
        }
        for &idx in &frontier {
            let x = idx % w;
            let y = idx / w;
            let mut sr = 0.0f32;
            let mut sg = 0.0f32;
            let mut sb = 0.0f32;
            let mut sa = 0.0f32;
            let mut tw = 0.0f32;
            for dy in -2i32..=2 {
                let ny = y as i32 + dy;
                if ny < 0 || ny >= h as i32 {
                    continue;
                }
                for dx in -2i32..=2 {
                    let nx = x as i32 + dx;
                    if nx < 0 || nx >= w as i32 {
                        continue;
                    }
                    if state[ny as usize * w + nx as usize] == 0 {
                        let weight = 1.0 / ((dx * dx + dy * dy) as f32).max(1.0);
                        let p = surface.get_pixel(nx as u32, ny as u32);
                        sr += p[0] as f32 * weight;
                        sg += p[1] as f32 * weight;
                        sb += p[2] as f32 * weight;
                        sa += p[3] as f32 * weight;
                        tw += weight;
                    }
                }
            }
            if tw > 0.0 {
                surface.set_pixel(
                    x as u32,
                    y as u32,
                    [
                        (sr / tw).round() as u8,
                        (sg / tw).round() as u8,
                        (sb / tw).round() as u8,
                        (sa / tw).round() as u8,
                    ],
                );
            }
        }
        for &idx in &frontier {
            state[idx] = 0;
            remaining -= 1;
        }
    }

    // Phase 2: Iterative harmonic relaxation inside the mask for silky gradient continuity
    let mut temp = surface.copy_rect(IntRect::new(
        rx0 as i32,
        ry0 as i32,
        (rx1 - rx0 + 1) as i32,
        (ry1 - ry0 + 1) as i32,
    ));
    let tw = temp.width as usize;
    for _iter in 0..16 {
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if inpaint_mask[y * w + x] == 0 {
                    continue;
                }
                let lx = x - rx0;
                let ly = y - ry0;
                if lx == 0 || ly == 0 || lx + 1 >= tw || ly + 1 >= temp.height as usize {
                    continue;
                }
                let p_l = temp.get_pixel((lx - 1) as u32, ly as u32);
                let p_r = temp.get_pixel((lx + 1) as u32, ly as u32);
                let p_u = temp.get_pixel(lx as u32, (ly - 1) as u32);
                let p_d = temp.get_pixel(lx as u32, (ly + 1) as u32);
                let avg = [
                    ((p_l[0] as u32 + p_r[0] as u32 + p_u[0] as u32 + p_d[0] as u32 + 2) / 4) as u8,
                    ((p_l[1] as u32 + p_r[1] as u32 + p_u[1] as u32 + p_d[1] as u32 + 2) / 4) as u8,
                    ((p_l[2] as u32 + p_r[2] as u32 + p_u[2] as u32 + p_d[2] as u32 + 2) / 4) as u8,
                    ((p_l[3] as u32 + p_r[3] as u32 + p_u[3] as u32 + p_d[3] as u32 + 2) / 4) as u8,
                ];
                temp.set_pixel(lx as u32, ly as u32, avg);
            }
        }
    }

    // Write relaxed pixels back with subtle matching grain so the fill doesn't look plastic
    for y in min_y..=max_y {
        for x in min_x..=max_x {
            if inpaint_mask[y * w + x] > 0 {
                let mut px = temp.get_pixel((x - rx0) as u32, (y - ry0) as u32);
                if variance > 1.0 {
                    let h = ((x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263))
                        .wrapping_mul(1274126177);
                    let jitter = (((h & 0xFFFF) as f32 / 65535.0) - 0.5) * variance * 0.7;
                    for c in 0..3 {
                        px[c] = (px[c] as f32 + jitter).round().clamp(0.0, 255.0) as u8;
                    }
                }
                surface.set_pixel(x as u32, y as u32, px);
            }
        }
    }

    IntRect::new(
        min_x as i32,
        min_y as i32,
        (max_x - min_x + 1) as i32,
        (max_y - min_y + 1) as i32,
    )
}
