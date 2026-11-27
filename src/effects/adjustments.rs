use rayon::prelude::*;

use crate::engine::{ColorRgba, Selection, Surface};

use super::CurveChannel;

fn map_pixels<F>(src: &Surface, selection: &Selection, f: F) -> Surface
where
    F: Fn([u8; 4]) -> [u8; 4] + Sync,
{
    let mut out = src.clone();
    let w = src.width as usize;
    let sel = selection.mask.as_deref();

    out.data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..w {
                let s = sel.map(|m| m[y * w + x]).unwrap_or(255);
                if s == 0 {
                    continue;
                }
                let i = x * 4;
                let px = [row[i], row[i + 1], row[i + 2], row[i + 3]];
                let res = f(px);
                if s == 255 {
                    row[i..i + 4].copy_from_slice(&res);
                } else {
                    let t = s as f32 / 255.0;
                    let inv = 1.0 - t;
                    for c in 0..4 {
                        row[i + c] = (px[c] as f32 * inv + res[c] as f32 * t).round() as u8;
                    }
                }
            }
        });
    out
}

pub fn invert_colors(src: &Surface, selection: &Selection) -> Surface {
    map_pixels(src, selection, |px| [255 - px[0], 255 - px[1], 255 - px[2], px[3]])
}

pub fn black_and_white(src: &Surface, selection: &Selection) -> Surface {
    map_pixels(src, selection, |px| {
        let g = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32)
            .round()
            .clamp(0.0, 255.0) as u8;
        [g, g, g, px[3]]
    })
}

pub fn sepia(src: &Surface, selection: &Selection) -> Surface {
    map_pixels(src, selection, |px| {
        let r = px[0] as f32;
        let g = px[1] as f32;
        let b = px[2] as f32;
        let nr = (0.393 * r + 0.769 * g + 0.189 * b).round().clamp(0.0, 255.0) as u8;
        let ng = (0.349 * r + 0.686 * g + 0.168 * b).round().clamp(0.0, 255.0) as u8;
        let nb = (0.272 * r + 0.534 * g + 0.131 * b).round().clamp(0.0, 255.0) as u8;
        [nr, ng, nb, px[3]]
    })
}

pub fn brightness_contrast(
    src: &Surface,
    selection: &Selection,
    brightness: f32,
    contrast: f32,
) -> Surface {
    let b_shift = brightness * 2.55;
    let c_norm = contrast.clamp(-100.0, 100.0);
    let factor = if c_norm >= 0.0 {
        let f = 1.0 - c_norm / 100.0;
        1.0 / (f * f).max(0.01)
    } else {
        1.0 + c_norm / 100.0
    };

    // Precompute 256-entry LUT for ultra-fast execution!
    let mut lut = [0u8; 256];
    for v in 0..256 {
        let x = v as f32 + b_shift;
        let y = (x - 128.0) * factor + 128.0;
        lut[v] = y.round().clamp(0.0, 255.0) as u8;
    }

    map_pixels(src, selection, |px| [lut[px[0] as usize], lut[px[1] as usize], lut[px[2] as usize], px[3]])
}

pub fn hue_saturation(
    src: &Surface,
    selection: &Selection,
    hue_shift: f32,
    sat_percent: f32,
    lightness_shift: f32,
) -> Surface {
    let sat_mult = (sat_percent / 100.0).clamp(0.0, 3.0);
    let l_delta = lightness_shift / 100.0;

    map_pixels(src, selection, |px| {
        if px[3] == 0 {
            return px;
        }
        let (h, s, l) = ColorRgba::from_array(px).to_hsl();
        let nh = (h + hue_shift).rem_euclid(360.0);
        let ns = (s * sat_mult).clamp(0.0, 1.0);
        let nl = if l_delta >= 0.0 {
            l + (1.0 - l) * l_delta
        } else {
            l * (1.0 + l_delta)
        }
        .clamp(0.0, 1.0);
        ColorRgba::from_hsl(nh, ns, nl, px[3]).to_array()
    })
}

pub fn levels(
    src: &Surface,
    selection: &Selection,
    in_black: u8,
    in_white: u8,
    gamma: f32,
    out_black: u8,
    out_white: u8,
) -> Surface {
    let ib = in_black as f32;
    let iw = (in_white as f32).max(ib + 1.0);
    let ob = out_black as f32;
    let ow = out_white as f32;
    let inv_gamma = 1.0 / gamma.clamp(0.1, 5.0);

    let mut lut = [0u8; 256];
    for v in 0..256 {
        let t = ((v as f32 - ib) / (iw - ib)).clamp(0.0, 1.0);
        let g = t.powf(inv_gamma);
        let o = ob + g * (ow - ob);
        lut[v] = o.round().clamp(0.0, 255.0) as u8;
    }

    map_pixels(src, selection, |px| [lut[px[0] as usize], lut[px[1] as usize], lut[px[2] as usize], px[3]])
}

pub fn auto_level(src: &Surface, selection: &Selection) -> Surface {
    let mut hr = [0u32; 256];
    let mut hg = [0u32; 256];
    let mut hb = [0u32; 256];
    let mut total = 0u64;
    let w = src.width as usize;

    for y in 0..src.height as usize {
        for x in 0..w {
            if !selection.contains(x as u32, y as u32) {
                continue;
            }
            let px = src.get_pixel(x as u32, y as u32);
            if px[3] > 0 {
                hr[px[0] as usize] += 1;
                hg[px[1] as usize] += 1;
                hb[px[2] as usize] += 1;
                total += 1;
            }
        }
    }
    if total == 0 {
        return src.clone();
    }

    let find_bounds = |hist: &[u32; 256]| -> (f32, f32) {
        let clip = (total as f64 * 0.005) as u64;
        let mut acc = 0u64;
        let mut lo = 0usize;
        for (i, &c) in hist.iter().enumerate() {
            acc += c as u64;
            if acc > clip {
                lo = i;
                break;
            }
        }
        let mut acc = 0u64;
        let mut hi = 255usize;
        for (i, &c) in hist.iter().enumerate().rev() {
            acc += c as u64;
            if acc > clip {
                hi = i;
                break;
            }
        }
        (lo as f32, (hi as f32).max(lo as f32 + 1.0))
    };

    let (r0, r1) = find_bounds(&hr);
    let (g0, g1) = find_bounds(&hg);
    let (b0, b1) = find_bounds(&hb);

    let build_lut = |lo: f32, hi: f32| -> [u8; 256] {
        let mut lut = [0u8; 256];
        for v in 0..256 {
            lut[v] = (((v as f32 - lo) / (hi - lo)) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
        lut
    };

    let lr = build_lut(r0, r1);
    let lg = build_lut(g0, g1);
    let lb = build_lut(b0, b1);

    map_pixels(src, selection, |px| {
        [lr[px[0] as usize], lg[px[1] as usize], lb[px[2] as usize], px[3]]
    })
}

pub fn build_curve_lut(points: &[[f32; 2]]) -> [u8; 256] {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
    if pts.is_empty() {
        pts = vec![[0.0, 0.0], [1.0, 1.0]];
    }
    let mut lut = [0u8; 256];
    for v in 0..256 {
        let x = v as f32 / 255.0;
        let y = if x <= pts[0][0] {
            pts[0][1]
        } else if x >= pts[pts.len() - 1][0] {
            pts[pts.len() - 1][1]
        } else {
            // Smooth Catmull-Rom interpolation across control points
            let mut seg = 0;
            for i in 0..pts.len() - 1 {
                if x >= pts[i][0] && x <= pts[i + 1][0] {
                    seg = i;
                    break;
                }
            }
            let p0 = pts[seg.saturating_sub(1)];
            let p1 = pts[seg];
            let p2 = pts[(seg + 1).min(pts.len() - 1)];
            let p3 = pts[(seg + 2).min(pts.len() - 1)];
            let span = (p2[0] - p1[0]).max(1e-5);
            let t = ((x - p1[0]) / span).clamp(0.0, 1.0);
            let t2 = t * t;
            let t3 = t2 * t;
            0.5 * ((2.0 * p1[1])
                + (-p0[1] + p2[1]) * t
                + (2.0 * p0[1] - 5.0 * p1[1] + 4.0 * p2[1] - p3[1]) * t2
                + (-p0[1] + 3.0 * p1[1] - 3.0 * p2[1] + p3[1]) * t3)
        };
        lut[v] = (y * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    lut
}

pub fn curves(
    src: &Surface,
    selection: &Selection,
    points: &[[f32; 2]],
    channel: CurveChannel,
) -> Surface {
    let lut = build_curve_lut(points);
    map_pixels(src, selection, |px| match channel {
        CurveChannel::Rgb => [
            lut[px[0] as usize],
            lut[px[1] as usize],
            lut[px[2] as usize],
            px[3],
        ],
        CurveChannel::Red => [lut[px[0] as usize], px[1], px[2], px[3]],
        CurveChannel::Green => [px[0], lut[px[1] as usize], px[2], px[3]],
        CurveChannel::Blue => [px[0], px[1], lut[px[2] as usize], px[3]],
    })
}

pub fn posterize(src: &Surface, selection: &Selection, levels: u32) -> Surface {
    let lv = levels.clamp(2, 64) as f32;
    let mut lut = [0u8; 256];
    for v in 0..256 {
        let q = ((v as f32 / 255.0) * (lv - 1.0)).round() / (lv - 1.0);
        lut[v] = (q * 255.0).round().clamp(0.0, 255.0) as u8;
    }
    map_pixels(src, selection, |px| {
        [lut[px[0] as usize], lut[px[1] as usize], lut[px[2] as usize], px[3]]
    })
}

pub fn temperature_tint(
    src: &Surface,
    selection: &Selection,
    temperature: f32,
    tint: f32,
) -> Surface {
    let t = temperature * 0.8;
    let g_shift = tint * 0.6;
    map_pixels(src, selection, |px| {
        let r = (px[0] as f32 + t).round().clamp(0.0, 255.0) as u8;
        let g = (px[1] as f32 + g_shift).round().clamp(0.0, 255.0) as u8;
        let b = (px[2] as f32 - t).round().clamp(0.0, 255.0) as u8;
        [r, g, b, px[3]]
    })
}

/// Compute 256-bin luminance histogram (normalized 0..1) for the Levels/Curves dialog.
pub fn compute_luminance_histogram(src: &Surface) -> [f32; 256] {
    let mut bins = [0u32; 256];
    for chunk in src.data.chunks_exact(4) {
        if chunk[3] > 0 {
            let l = (0.299 * chunk[0] as f32 + 0.587 * chunk[1] as f32 + 0.114 * chunk[2] as f32)
                .round()
                .clamp(0.0, 255.0) as usize;
            bins[l] += 1;
        }
    }
    let max_bin = bins.iter().copied().max().unwrap_or(1).max(1) as f32;
    let mut out = [0.0f32; 256];
    for i in 0..256 {
        out[i] = bins[i] as f32 / max_bin;
    }
    out
}

/// Feature #5: Gradient Map — remaps pixel luminance through a 3-stop gradient (dark -> mid -> light)!
pub fn gradient_map(
    src: &Surface,
    selection: &Selection,
    dark: ColorRgba,
    mid: ColorRgba,
    light: ColorRgba,
) -> Surface {
    let mut lut = [[0u8; 3]; 256];
    for v in 0..256 {
        let t = v as f32 / 255.0;
        let (a, b, u) = if t < 0.5 {
            (dark, mid, t * 2.0)
        } else {
            (mid, light, (t - 0.5) * 2.0)
        };
        let inv = 1.0 - u;
        lut[v] = [
            (a.r as f32 * inv + b.r as f32 * u).round() as u8,
            (a.g as f32 * inv + b.g as f32 * u).round() as u8,
            (a.b as f32 * inv + b.b as f32 * u).round() as u8,
        ];
    }
    map_pixels(src, selection, |px| {
        let l = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32)
            .round()
            .clamp(0.0, 255.0) as usize;
        let c = lut[l];
        [c[0], c[1], c[2], px[3]]
    })
}

/// Feature #7: Pro Color Balance (independent RGB shifts for Shadows, Midtones, and Highlights)!
#[allow(clippy::too_many_arguments)]
pub fn color_balance(
    src: &Surface,
    selection: &Selection,
    shadows_rgb: [f32; 3],
    midtones_rgb: [f32; 3],
    highlights_rgb: [f32; 3],
) -> Surface {
    map_pixels(src, selection, |px| {
        if px[3] == 0 {
            return px;
        }
        let lum = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
        let w_sh = (1.0 - (lum * 2.0)).clamp(0.0, 1.0);
        let w_hi = ((lum - 0.5) * 2.0).clamp(0.0, 1.0);
        let w_mid = (1.0 - (lum - 0.5).abs() * 2.0).clamp(0.0, 1.0);

        let dr = (shadows_rgb[0] * w_sh + midtones_rgb[0] * w_mid + highlights_rgb[0] * w_hi) * 1.25;
        let dg = (shadows_rgb[1] * w_sh + midtones_rgb[1] * w_mid + highlights_rgb[1] * w_hi) * 1.25;
        let db = (shadows_rgb[2] * w_sh + midtones_rgb[2] * w_mid + highlights_rgb[2] * w_hi) * 1.25;

        [
            (px[0] as f32 + dr).round().clamp(0.0, 255.0) as u8,
            (px[1] as f32 + dg).round().clamp(0.0, 255.0) as u8,
            (px[2] as f32 + db).round().clamp(0.0, 255.0) as u8,
            px[3],
        ]
    })
}

/// Feature #7: Shadows / Highlights tonal recovery!
pub fn shadows_highlights(
    src: &Surface,
    selection: &Selection,
    shadows_lift: f32,       // -100..100
    highlights_recover: f32, // -100..100
) -> Surface {
    let sh = shadows_lift / 100.0;
    let hi = highlights_recover / 100.0;
    map_pixels(src, selection, |px| {
        if px[3] == 0 {
            return px;
        }
        let lum = (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0;
        let w_sh = (1.0 - lum).powi(2);
        let w_hi = lum.powi(2);
        let delta = (sh * w_sh - hi * w_hi) * 95.0;
        [
            (px[0] as f32 + delta).round().clamp(0.0, 255.0) as u8,
            (px[1] as f32 + delta).round().clamp(0.0, 255.0) as u8,
            (px[2] as f32 + delta).round().clamp(0.0, 255.0) as u8,
            px[3],
        ]
    })
}

/// Feature #7: Selective Color (shift Hue/Sat/Light ONLY for pixels matching a target hue band!)
pub fn selective_color(
    src: &Surface,
    selection: &Selection,
    target_hue_deg: f32, // 0=Red, 60=Yellow, 120=Green, 180=Cyan, 240=Blue, 300=Magenta
    hue_shift: f32,
    sat_shift: f32,
    light_shift: f32,
) -> Surface {
    let s_delta = sat_shift / 100.0;
    let l_delta = light_shift / 100.0;
    map_pixels(src, selection, |px| {
        if px[3] == 0 {
            return px;
        }
        let (h, s, l) = ColorRgba::from_array(px).to_hsl();
        if s < 0.08 {
            return px;
        }
        let mut dh = (h - target_hue_deg).abs();
        if dh > 180.0 {
            dh = 360.0 - dh;
        }
        if dh >= 48.0 {
            return px;
        }
        let w = (1.0 - dh / 48.0).clamp(0.0, 1.0);
        let nh = (h + hue_shift * w).rem_euclid(360.0);
        let ns = (s + s_delta * w).clamp(0.0, 1.0);
        let nl = (l + l_delta * 0.5 * w).clamp(0.0, 1.0);
        ColorRgba::from_hsl(nh, ns, nl, px[3]).to_array()
    })
}

/// Feature #5: Extract top N dominant signature colors from any Surface using fast quantized clustering!
pub fn extract_dominant_palette(src: &Surface, count: usize) -> Vec<ColorRgba> {
    let mut clusters: Vec<([f32; 3], u32)> = Vec::new();
    let step = ((src.width * src.height) / 16_000).max(1) as usize;

    for (idx, px) in src.data.chunks_exact(4).enumerate() {
        if idx % step != 0 || px[3] < 40 {
            continue;
        }
        let r = px[0] as f32;
        let g = px[1] as f32;
        let b = px[2] as f32;
        let mut best_i = None;
        let mut best_d = 38.0f32;
        for (ci, (c, _)) in clusters.iter().enumerate() {
            let d = ((c[0] - r).powi(2) + (c[1] - g).powi(2) + (c[2] - b).powi(2)).sqrt();
            if d < best_d {
                best_d = d;
                best_i = Some(ci);
            }
        }
        if let Some(ci) = best_i {
            let (c, n) = &mut clusters[ci];
            let nf = *n as f32;
            c[0] = (c[0] * nf + r) / (nf + 1.0);
            c[1] = (c[1] * nf + g) / (nf + 1.0);
            c[2] = (c[2] * nf + b) / (nf + 1.0);
            *n += 1;
        } else if clusters.len() < 48 {
            clusters.push(([r, g, b], 1));
        }
    }

    clusters.sort_by(|a, b| b.1.cmp(&a.1));
    clusters
        .into_iter()
        .take(count)
        .map(|(c, _)| ColorRgba::from_rgb(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8))
        .collect()
}
