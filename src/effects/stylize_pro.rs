use std::f32::consts::PI;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::engine::{ColorRgba, Selection, Surface};

use super::filters::gaussian_blur;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DitherMode {
    Bayer4x4,
    FloydSteinberg,
}

#[allow(dead_code)]
impl DitherMode {
    pub const ALL: [Self; 2] = [Self::Bayer4x4, Self::FloydSteinberg];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bayer4x4 => "Bayer 4×4 (Retro Ordered)",
            Self::FloydSteinberg => "Floyd-Steinberg (Diffusion)",
        }
    }
}

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}

#[inline]
fn hash_f32(x: u32, y: u32, seed: u32) -> f32 {
    let h = hash_u32(x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ seed.wrapping_mul(1442695041));
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn blend_sel(orig: &Surface, filtered: Surface, selection: &Selection) -> Surface {
    let Some(mask) = &selection.mask else {
        return filtered;
    };
    let mut out = orig.clone();
    let w = orig.width as usize;
    out.data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let f_row = &filtered.data[y * w * 4..(y + 1) * w * 4];
            let m_row = &mask[y * w..(y + 1) * w];
            for x in 0..w {
                let s = m_row[x];
                if s == 255 {
                    let i = x * 4;
                    row[i..i + 4].copy_from_slice(&f_row[i..i + 4]);
                } else if s > 0 {
                    let i = x * 4;
                    let t = s as f32 / 255.0;
                    let inv = 1.0 - t;
                    for c in 0..4 {
                        row[i + c] = (row[i + c] as f32 * inv + f_row[i + c] as f32 * t).round() as u8;
                    }
                }
            }
        });
    out
}

/// 1. Chromatic Aberration (lens RGB fringe — horizontal & radial modes!)
pub fn chromatic_aberration(
    src: &Surface,
    selection: &Selection,
    strength: f32,
    radial: bool,
) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let max_d = cx.hypot(cy).max(1.0);
    let mut filtered = Surface::new(src.width, src.height);

    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let (ox, oy) = if radial {
                    let dist = dx.hypot(dy) / max_d;
                    let s = strength * dist * dist;
                    let ux = if dist > 1e-4 { dx / (dist * max_d) } else { 0.0 };
                    let uy = if dist > 1e-4 { dy / (dist * max_d) } else { 0.0 };
                    (ux * s, uy * s)
                } else {
                    (strength, 0.0)
                };
                let pr = src.sample_bilinear(x as f32 + ox, y as f32 + oy);
                let pg = src.get_pixel(x as u32, y as u32);
                let pb = src.sample_bilinear(x as f32 - ox, y as f32 - oy);
                let i = x * 4;
                out_row[i] = pr[0];
                out_row[i + 1] = pg[1];
                out_row[i + 2] = pb[2];
                out_row[i + 3] = pg[3];
            }
        });
    blend_sel(src, filtered, selection)
}

/// 2. Glitch / VHS RGB Split (horizontal slice tears + channel split + scanline static!)
pub fn glitch_vhs(
    src: &Surface,
    selection: &Selection,
    intensity: f32,
    slice_count: u32,
    rgb_shift: f32,
    seed: u32,
) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let slices = slice_count.clamp(2, 60) as usize;
    let slice_h = (h / slices).max(2);

    // Precompute random horizontal tear offset per slice
    let mut offsets = vec![0i32; slices + 2];
    for (i, off) in offsets.iter_mut().enumerate() {
        let r = hash_f32(i as u32, 13, seed);
        if r > 0.45 {
            let dir = if hash_f32(i as u32, 99, seed) > 0.5 { 1.0 } else { -1.0 };
            *off = (dir * (r - 0.45) * 2.0 * intensity * (w as f32 * 0.004)).round() as i32;
        }
    }

    let shift = rgb_shift.round() as i32;
    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let slice_idx = (y / slice_h).min(offsets.len() - 1);
            let tear = offsets[slice_idx];
            let jitter = if y % 3 == 0 {
                ((hash_f32(y as u32, 7, seed) - 0.5) * intensity * 0.15).round() as i32
            } else {
                0
            };
            let scan_dim = if y % 4 == 0 { 0.88 } else { 1.0 };
            for x in 0..w {
                let bx = (x as i32 + tear + jitter).rem_euclid(w as i32) as u32;
                let rx = (bx as i32 + shift).clamp(0, w as i32 - 1) as u32;
                let gx = bx;
                let blx = (bx as i32 - shift).clamp(0, w as i32 - 1) as u32;
                let pr = src.get_pixel(rx, y as u32);
                let pg = src.get_pixel(gx, y as u32);
                let pb = src.get_pixel(blx, y as u32);
                let i = x * 4;
                out_row[i] = (pr[0] as f32 * scan_dim) as u8;
                out_row[i + 1] = (pg[1] as f32 * scan_dim) as u8;
                out_row[i + 2] = (pb[2] as f32 * scan_dim) as u8;
                out_row[i + 3] = pg[3];
            }
        });
    blend_sel(src, filtered, selection)
}

/// 3. Comic Halftone Dots Screen (angled dot grid — monochrome or color!)
pub fn comic_halftone(
    src: &Surface,
    selection: &Selection,
    dot_size: f32,
    angle_deg: f32,
    color_mode: bool,
) -> Surface {
    let w = src.width as usize;
    let period = dot_size.clamp(3.0, 40.0);
    let (sin_a, cos_a) = angle_deg.to_radians().sin_cos();
    let mut filtered = Surface::new(src.width, src.height);

    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let fy = y as f32;
            for x in 0..w {
                let fx = x as f32;
                let px = src.get_pixel(x as u32, y as u32);
                let rx = fx * cos_a + fy * sin_a;
                let ry = -fx * sin_a + fy * cos_a;
                let cx = ((rx / period).floor() + 0.5) * period;
                let cy = ((ry / period).floor() + 0.5) * period;
                let d = ((rx - cx).hypot(ry - cy) / (period * 0.68)).clamp(0.0, 1.5);
                let i = x * 4;
                if color_mode {
                    let lr = 1.0 - px[0] as f32 / 255.0;
                    let lg = 1.0 - px[1] as f32 / 255.0;
                    let lb = 1.0 - px[2] as f32 / 255.0;
                    out_row[i] = if d > lr.sqrt() { 255 } else { 20 };
                    out_row[i + 1] = if d > lg.sqrt() { 255 } else { 20 };
                    out_row[i + 2] = if d > lb.sqrt() { 255 } else { 20 };
                    out_row[i + 3] = px[3];
                } else {
                    let dark = 1.0 - ColorRgba::from_array(px).luminance() / 255.0;
                    let v = if d < dark.sqrt() { 20 } else { 246 };
                    out_row[i] = v;
                    out_row[i + 1] = v;
                    out_row[i + 2] = v;
                    out_row[i + 3] = px[3];
                }
            }
        });
    blend_sel(src, filtered, selection)
}

/// 4. CRT / Retro Scanlines & Phosphor Curvature
pub fn crt_scanlines(
    src: &Surface,
    selection: &Selection,
    line_spacing: u32,
    darkness: f32,
    curvature: f32,
) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let sp = line_spacing.clamp(2, 12) as usize;
    let dark = darkness.clamp(0.0, 0.95);
    let curv = curvature.clamp(0.0, 0.5);
    let mut filtered = Surface::new(src.width, src.height);

    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let ny = (y as f32 / h as f32) * 2.0 - 1.0;
            let scan_mult = if y % sp == 0 { 1.0 - dark } else { 1.0 };
            for x in 0..w {
                let nx = (x as f32 / w as f32) * 2.0 - 1.0;
                // Barrel CRT screen curvature
                let r2 = nx * nx + ny * ny;
                let wx = nx * (1.0 + curv * r2);
                let wy = ny * (1.0 + curv * r2);
                let i = x * 4;
                if wx.abs() > 1.0 || wy.abs() > 1.0 {
                    out_row[i..i + 4].copy_from_slice(&[8, 10, 12, 255]);
                    continue;
                }
                let sx = (wx * 0.5 + 0.5) * (w - 1) as f32;
                let sy = (wy * 0.5 + 0.5) * (h - 1) as f32;
                let px = src.sample_bilinear(sx, sy);
                // Subtle RGB phosphor mask + CRT edge vignette
                let vig = (1.0 - r2 * 0.22).clamp(0.35, 1.0) * scan_mult;
                let sub = match x % 3 {
                    0 => [1.06f32, 0.96, 0.96],
                    1 => [0.96, 1.06, 0.96],
                    _ => [0.96, 0.96, 1.06],
                };
                out_row[i] = (px[0] as f32 * vig * sub[0]).round().clamp(0.0, 255.0) as u8;
                out_row[i + 1] = (px[1] as f32 * vig * sub[1]).round().clamp(0.0, 255.0) as u8;
                out_row[i + 2] = (px[2] as f32 * vig * sub[2]).round().clamp(0.0, 255.0) as u8;
                out_row[i + 3] = px[3];
            }
        });
    blend_sel(src, filtered, selection)
}

/// 5. Retro Dithering (Ordered Bayer 4x4 & Floyd-Steinberg Error Diffusion!)
pub fn retro_dither(
    src: &Surface,
    selection: &Selection,
    levels: u32,
    mode: DitherMode,
) -> Surface {
    let lv = levels.clamp(2, 16) as f32;
    let step = 255.0 / (lv - 1.0);
    let w = src.width as usize;
    let h = src.height as usize;

    let filtered = match mode {
        DitherMode::Bayer4x4 => {
            const BAYER: [[f32; 4]; 4] = [
                [0.0 / 16.0, 8.0 / 16.0, 2.0 / 16.0, 10.0 / 16.0],
                [12.0 / 16.0, 4.0 / 16.0, 14.0 / 16.0, 6.0 / 16.0],
                [3.0 / 16.0, 11.0 / 16.0, 1.0 / 16.0, 9.0 / 16.0],
                [15.0 / 16.0, 7.0 / 16.0, 13.0 / 16.0, 5.0 / 16.0],
            ];
            let mut out = src.clone();
            out.data
                .par_chunks_exact_mut(w * 4)
                .enumerate()
                .for_each(|(y, row)| {
                    for x in 0..w {
                        let b = (BAYER[y & 3][x & 3] - 0.5) * step;
                        let i = x * 4;
                        for c in 0..3 {
                            let v = ((row[i + c] as f32 + b) / step).round() * step;
                            row[i + c] = v.clamp(0.0, 255.0) as u8;
                        }
                    }
                });
            out
        }
        DitherMode::FloydSteinberg => {
            let mut buf: Vec<[f32; 3]> = src
                .data
                .chunks_exact(4)
                .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
                .collect();
            let mut out = src.clone();
            for y in 0..h {
                for x in 0..w {
                    let idx = y * w + x;
                    let old = buf[idx];
                    let mut new_c = [0.0f32; 3];
                    let mut err = [0.0f32; 3];
                    for c in 0..3 {
                        new_c[c] = ((old[c] / step).round() * step).clamp(0.0, 255.0);
                        err[c] = old[c] - new_c[c];
                        out.data[idx * 4 + c] = new_c[c] as u8;
                    }
                    let spread = [(1i32, 0i32, 7.0 / 16.0), (-1, 1, 3.0 / 16.0), (0, 1, 5.0 / 16.0), (1, 1, 1.0 / 16.0)];
                    for (dx, dy, wt) in spread {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx >= 0 && ny >= 0 && nx < w as i32 && ny < h as i32 {
                            let ni = ny as usize * w + nx as usize;
                            for c in 0..3 {
                                buf[ni][c] += err[c] * wt;
                            }
                        }
                    }
                }
            }
            out
        }
    };
    blend_sel(src, filtered, selection)
}

/// 6. Duotone / Tritone Colorizer (maps dark->mid->light through 3 vibrant tones!)
pub fn duotone(
    src: &Surface,
    selection: &Selection,
    shadow: ColorRgba,
    highlight: ColorRgba,
    contrast: f32,
) -> Surface {
    let mut filtered = src.clone();
    let k = (1.0 + contrast / 100.0).clamp(0.2, 3.0);
    filtered.data.par_chunks_exact_mut(4).for_each(|px| {
        let l = (ColorRgba::from_array([px[0], px[1], px[2], 255]).luminance() / 255.0 - 0.5) * k + 0.5;
        let t = l.clamp(0.0, 1.0);
        let inv = 1.0 - t;
        px[0] = (shadow.r as f32 * inv + highlight.r as f32 * t).round() as u8;
        px[1] = (shadow.g as f32 * inv + highlight.g as f32 * t).round() as u8;
        px[2] = (shadow.b as f32 * inv + highlight.b as f32 * t).round() as u8;
    });
    blend_sel(src, filtered, selection)
}

/// 7. Pixel Sort Glitch (sorts contiguous luminance-thresholded pixel spans across rows or columns!)
pub fn pixel_sort(
    src: &Surface,
    selection: &Selection,
    low_thresh: f32,
    high_thresh: f32,
    vertical: bool,
) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let lo = low_thresh.clamp(0.0, 250.0);
    let hi = high_thresh.clamp(lo + 5.0, 255.0);
    let mut filtered = src.clone();

    if !vertical {
        filtered
            .data
            .par_chunks_exact_mut(w * 4)
            .for_each(|row| {
                let mut x = 0usize;
                while x < w {
                    let l = ColorRgba::from_array([row[x * 4], row[x * 4 + 1], row[x * 4 + 2], 255]).luminance();
                    if l >= lo && l <= hi {
                        let start = x;
                        let mut span: Vec<([u8; 4], u32)> = Vec::new();
                        while x < w {
                            let px = [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]];
                            let lum = ColorRgba::from_array(px).luminance();
                            if lum < lo || lum > hi {
                                break;
                            }
                            span.push((px, (lum * 100.0) as u32));
                            x += 1;
                        }
                        span.sort_unstable_by_key(|&(_, k)| k);
                        for (i, (px, _)) in span.into_iter().enumerate() {
                            row[(start + i) * 4..(start + i) * 4 + 4].copy_from_slice(&px);
                        }
                    } else {
                        x += 1;
                    }
                }
            });
    } else {
        for x in 0..w {
            let mut y = 0usize;
            while y < h {
                let l = ColorRgba::from_array(filtered.get_pixel(x as u32, y as u32)).luminance();
                if l >= lo && l <= hi {
                    let start = y;
                    let mut span: Vec<([u8; 4], u32)> = Vec::new();
                    while y < h {
                        let px = filtered.get_pixel(x as u32, y as u32);
                        let lum = ColorRgba::from_array(px).luminance();
                        if lum < lo || lum > hi {
                            break;
                        }
                        span.push((px, (lum * 100.0) as u32));
                        y += 1;
                    }
                    span.sort_unstable_by_key(|&(_, k)| k);
                    for (i, (px, _)) in span.into_iter().enumerate() {
                        filtered.set_pixel(x as u32, (start + i) as u32, px);
                    }
                } else {
                    y += 1;
                }
            }
        }
    }
    blend_sel(src, filtered, selection)
}

/// 8. Kuwahara Painterly Filter (edge-preserving anime / oil painting smoothing!)
pub fn kuwahara(src: &Surface, selection: &Selection, radius: u32) -> Surface {
    let r = radius.clamp(1, 6) as i32;
    let w = src.width as usize;
    let h = src.height as usize;
    let mut filtered = Surface::new(src.width, src.height);

    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let quads = [(-r, 0, -r, 0), (0, r, -r, 0), (-r, 0, 0, r), (0, r, 0, r)];
            for x in 0..w {
                let mut best_var = f32::MAX;
                let mut best_rgb = [0u8; 3];
                for &(x0, x1, y0, y1) in &quads {
                    let mut sr = 0.0f32;
                    let mut sg = 0.0f32;
                    let mut sb = 0.0f32;
                    let mut sl = 0.0f32;
                    let mut sl2 = 0.0f32;
                    let mut cnt = 0.0f32;
                    for dy in y0..=y1 {
                        let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                        for dx in x0..=x1 {
                            let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                            let p = src.get_pixel(sx, sy);
                            sr += p[0] as f32;
                            sg += p[1] as f32;
                            sb += p[2] as f32;
                            let l = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
                            sl += l;
                            sl2 += l * l;
                            cnt += 1.0;
                        }
                    }
                    let mean_l = sl / cnt;
                    let var = sl2 / cnt - mean_l * mean_l;
                    if var < best_var {
                        best_var = var;
                        best_rgb = [(sr / cnt) as u8, (sg / cnt) as u8, (sb / cnt) as u8];
                    }
                }
                let orig = src.get_pixel(x as u32, y as u32);
                let i = x * 4;
                out_row[i] = best_rgb[0];
                out_row[i + 1] = best_rgb[1];
                out_row[i + 2] = best_rgb[2];
                out_row[i + 3] = orig[3];
            }
        });
    blend_sel(src, filtered, selection)
}

/// 9. Voronoi / Stained Glass Mosaic (fast jittered-grid Worley cellular polygons!)
pub fn stained_glass(
    src: &Surface,
    selection: &Selection,
    cell_size: u32,
    border_width: f32,
    seed: u32,
) -> Surface {
    let cs = cell_size.clamp(8, 120) as f32;
    let w = src.width as usize;
    let h = src.height as usize;
    let gw = (w as f32 / cs).ceil() as i32 + 2;
    let gh = (h as f32 / cs).ceil() as i32 + 2;

    // Precompute cell centers & sampled colors
    let mut centers = Vec::with_capacity((gw * gh) as usize);
    for gy in 0..gh {
        for gx in 0..gw {
            let jx = hash_f32(gx as u32, gy as u32, seed);
            let jy = hash_f32(gx as u32, gy as u32, seed ^ 0x5A3C);
            let px = (gx as f32 + 0.15 + jx * 0.7) * cs;
            let py = (gy as f32 + 0.15 + jy * 0.7) * cs;
            let sx = (px.round() as i32).clamp(0, w as i32 - 1) as u32;
            let sy = (py.round() as i32).clamp(0, h as i32 - 1) as u32;
            centers.push((px, py, src.get_pixel(sx, sy)));
        }
    }

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let fy = y as f32 + 0.5;
            let gy0 = (fy / cs).floor() as i32;
            for x in 0..w {
                let fx = x as f32 + 0.5;
                let gx0 = (fx / cs).floor() as i32;
                let mut d1 = f32::MAX;
                let mut d2 = f32::MAX;
                let mut best_col = [0u8; 4];
                for dy in -1..=1 {
                    let gy = gy0 + dy;
                    if gy < 0 || gy >= gh {
                        continue;
                    }
                    for dx in -1..=1 {
                        let gx = gx0 + dx;
                        if gx < 0 || gx >= gw {
                            continue;
                        }
                        let (cx, cy, col) = centers[(gy * gw + gx) as usize];
                        let d = (fx - cx).hypot(fy - cy);
                        if d < d1 {
                            d2 = d1;
                            d1 = d;
                            best_col = col;
                        } else if d < d2 {
                            d2 = d;
                        }
                    }
                }
                let i = x * 4;
                if border_width > 0.1 && (d2 - d1) < border_width {
                    out_row[i..i + 4].copy_from_slice(&[18, 20, 24, best_col[3]]);
                } else {
                    out_row[i..i + 4].copy_from_slice(&best_col);
                }
            }
        });
    blend_sel(src, filtered, selection)
}

/// 10. Kaleidoscope Mirror Symmetry Warp
pub fn kaleidoscope(
    src: &Surface,
    selection: &Selection,
    segments: u32,
    rotation_deg: f32,
) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let seg = segments.clamp(3, 24) as f32;
    let sector = 2.0 * PI / seg;
    let rot = rotation_deg.to_radians();
    let mut filtered = Surface::new(src.width, src.height);

    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let r = dx.hypot(dy);
                let mut a = (dy.atan2(dx) - rot).rem_euclid(sector);
                if a > sector * 0.5 {
                    a = sector - a;
                }
                let sx = cx + (a + rot).cos() * r;
                let sy = cy + (a + rot).sin() * r;
                let px = src.sample_bilinear(sx, sy);
                out_row[x * 4..x * 4 + 4].copy_from_slice(&px);
            }
        });
    blend_sel(src, filtered, selection)
}

/// 11. Ripple / Water Wave Distortion
pub fn wave_ripple(
    src: &Surface,
    selection: &Selection,
    amplitude: f32,
    wavelength: f32,
    phase: f32,
) -> Surface {
    let w = src.width as usize;
    let freq = (2.0 * PI) / wavelength.clamp(4.0, 240.0);
    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let fy = y as f32;
            let shift_x = (fy * freq + phase).sin() * amplitude;
            for x in 0..w {
                let fx = x as f32;
                let shift_y = (fx * freq + phase * 1.3).cos() * amplitude * 0.6;
                let px = src.sample_bilinear(fx + shift_x, fy + shift_y);
                out_row[x * 4..x * 4 + 4].copy_from_slice(&px);
            }
        });
    blend_sel(src, filtered, selection)
}

/// 12. ASCII / Matrix Block Shading Art (stylized terminal phosphor block rendering!)
pub fn ascii_matrix(
    src: &Surface,
    selection: &Selection,
    cell_size: u32,
    green_matrix: bool,
) -> Surface {
    let cs = cell_size.clamp(5, 24) as usize;
    let w = src.width as usize;
    let h = src.height as usize;
    let mut filtered = Surface::filled(src.width, src.height, ColorRgba::new(10, 14, 12, 255));

    // 5x5 glyph density patterns (from dark dot to dense block)
    const PATTERNS: [[u8; 25]; 6] = [
        [0,0,0,0,0, 0,0,0,0,0, 0,0,1,0,0, 0,0,0,0,0, 0,0,0,0,0],
        [0,0,0,0,0, 0,0,1,0,0, 0,1,1,1,0, 0,0,1,0,0, 0,0,0,0,0],
        [0,0,1,0,0, 0,1,0,1,0, 1,0,0,0,1, 0,1,0,1,0, 0,0,1,0,0],
        [0,1,0,1,0, 1,1,1,1,1, 0,1,0,1,0, 1,1,1,1,1, 0,1,0,1,0],
        [1,1,0,1,1, 1,0,1,0,1, 0,1,1,1,0, 1,0,1,0,1, 1,1,0,1,1],
        [1,1,1,1,1, 1,1,0,1,1, 1,0,1,0,1, 1,1,0,1,1, 1,1,1,1,1],
    ];

    let mut cy = 0;
    while cy < h {
        let mut cx = 0;
        while cx < w {
            let sx = (cx + cs / 2).min(w - 1) as u32;
            let sy = (cy + cs / 2).min(h - 1) as u32;
            let px = src.get_pixel(sx, sy);
            let lum = ColorRgba::from_array(px).luminance() / 255.0;
            let level = ((lum * 5.99) as usize).min(5);
            let col = if green_matrix {
                let g = (lum * 255.0).round() as u8;
                [(g / 5), g.max(40), (g / 3), px[3]]
            } else {
                px
            };
            if lum > 0.08 {
                for dy in 0..cs.min(h - cy) {
                    let py = (dy * 5) / cs;
                    for dx in 0..cs.min(w - cx) {
                        let px_i = (dx * 5) / cs;
                        if PATTERNS[level][py * 5 + px_i] == 1 {
                            filtered.set_pixel((cx + dx) as u32, (cy + dy) as u32, col);
                        }
                    }
                }
            }
            cx += cs;
        }
        cy += cs;
    }
    blend_sel(src, filtered, selection)
}

/// 13. Cinematic Bloom & Anamorphic Sci-Fi Lens Streaks!
pub fn cinematic_bloom(
    src: &Surface,
    selection: &Selection,
    threshold: f32,
    intensity: f32,
    anamorphic_streak: f32,
) -> Surface {
    let w = src.width as usize;
    let _h = src.height as usize;
    let th = threshold.clamp(50.0, 250.0);
    let mut bright = Surface::new(src.width, src.height);
    bright
        .data
        .par_chunks_exact_mut(4)
        .zip(src.data.par_chunks_exact(4))
        .for_each(|(dst, s)| {
            let lum = 0.299 * s[0] as f32 + 0.587 * s[1] as f32 + 0.114 * s[2] as f32;
            if lum > th {
                let f = ((lum - th) / (255.0 - th).max(1.0)).clamp(0.0, 1.0);
                dst[0] = (s[0] as f32 * f) as u8;
                dst[1] = (s[1] as f32 * f) as u8;
                dst[2] = (s[2] as f32 * f) as u8;
                dst[3] = 255;
            }
        });

    let no_sel = Selection::new(src.width, src.height);
    let bloom = gaussian_blur(&bright, &no_sel, 10.0);
    let streak_r = (anamorphic_streak.clamp(0.0, 60.0)) as i32;
    let gain = (intensity / 50.0).clamp(0.0, 3.0);

    let mut filtered = src.clone();
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let bi = (y * w + x) * 4;
                let mut ar = bloom.data[bi] as f32 * gain;
                let mut ag = bloom.data[bi + 1] as f32 * gain;
                let mut ab = bloom.data[bi + 2] as f32 * gain;
                if streak_r > 1 {
                    let mut sr = 0.0f32;
                    let mut sg = 0.0f32;
                    let mut sb = 0.0f32;
                    let step = (streak_r / 8).max(1);
                    let mut cnt = 0.0f32;
                    let mut k = -streak_r;
                    while k <= streak_r {
                        let sx = (x as i32 + k).clamp(0, w as i32 - 1) as usize;
                        let si = (y * w + sx) * 4;
                        sr += bright.data[si] as f32;
                        sg += bright.data[si + 1] as f32;
                        sb += bright.data[si + 2] as f32;
                        cnt += 1.0;
                        k += step;
                    }
                    ar += (sr / cnt) * 0.45 * gain;
                    ag += (sg / cnt) * 0.75 * gain;
                    ab += (sb / cnt) * 1.15 * gain;
                }
                let i = x * 4;
                out_row[i] = (out_row[i] as f32 + ar).round().clamp(0.0, 255.0) as u8;
                out_row[i + 1] = (out_row[i + 1] as f32 + ag).round().clamp(0.0, 255.0) as u8;
                out_row[i + 2] = (out_row[i + 2] as f32 + ab).round().clamp(0.0, 255.0) as u8;
            }
        });
    blend_sel(src, filtered, selection)
}

/// 14. 35mm Vintage Film Grain & Matte Fade
pub fn vintage_film(
    src: &Surface,
    selection: &Selection,
    grain: f32,
    fade: f32,
    warmth: f32,
    seed: u32,
) -> Surface {
    let w = src.width as usize;
    let fade_lift = (fade / 100.0).clamp(0.0, 0.4) * 55.0;
    let warm = warmth * 0.5;
    let mut filtered = src.clone();

    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..w {
                let n = (hash_f32(x as u32, y as u32, seed) * 2.0 - 1.0) * grain * 0.85;
                let i = x * 4;
                let r = row[i] as f32 * 0.96 + fade_lift + warm + n;
                let g = row[i + 1] as f32 * 0.96 + fade_lift + warm * 0.25 + n;
                let b = row[i + 2] as f32 * 0.94 + fade_lift * 1.15 - warm * 0.6 + n;
                row[i] = r.round().clamp(0.0, 255.0) as u8;
                row[i + 1] = g.round().clamp(0.0, 255.0) as u8;
                row[i + 2] = b.round().clamp(0.0, 255.0) as u8;
            }
        });
    blend_sel(src, filtered, selection)
}
