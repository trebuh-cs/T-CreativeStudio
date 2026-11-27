use rayon::prelude::*;

use crate::engine::{ColorRgba, Selection, Surface};

use super::adjustments::brightness_contrast;

fn blend_with_selection(orig: &Surface, filtered: Surface, selection: &Selection) -> Surface {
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

/// Fast deterministic hash for noise/frosted-glass/clouds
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

/// Separable 2-pass Gaussian Blur (multi-threaded via rayon, premultiplied alpha so edges never darken!).
pub fn gaussian_blur(src: &Surface, selection: &Selection, radius: f32) -> Surface {
    if radius < 0.25 {
        return src.clone();
    }
    let sigma = (radius / 2.2).max(0.35);
    let r = (sigma * 3.0).ceil().min(120.0) as i32;
    let mut kernel = Vec::with_capacity((2 * r + 1) as usize);
    let mut sum = 0.0f32;
    for k in -r..=r {
        let w = (-(k * k) as f32 / (2.0 * sigma * sigma)).exp();
        kernel.push(w);
        sum += w;
    }
    for w in &mut kernel {
        *w /= sum;
    }

    let w = src.width as usize;
    let h = src.height as usize;

    // Horizontal pass (stores premultiplied floats)
    let mut temp = vec![0.0f32; w * h * 4];
    temp.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let src_row = &src.data[y * w * 4..(y + 1) * w * 4];
            for x in 0..w {
                let mut ar = 0.0f32;
                let mut ag = 0.0f32;
                let mut ab = 0.0f32;
                let mut aa = 0.0f32;
                for (ki, &kw) in kernel.iter().enumerate() {
                    let sx = (x as i32 + ki as i32 - r).clamp(0, w as i32 - 1) as usize;
                    let si = sx * 4;
                    let a = src_row[si + 3] as f32 / 255.0;
                    ar += src_row[si] as f32 * a * kw;
                    ag += src_row[si + 1] as f32 * a * kw;
                    ab += src_row[si + 2] as f32 * a * kw;
                    aa += a * kw;
                }
                let oi = x * 4;
                out_row[oi] = ar;
                out_row[oi + 1] = ag;
                out_row[oi + 2] = ab;
                out_row[oi + 3] = aa;
            }
        });

    // Vertical pass
    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let mut ar = 0.0f32;
                let mut ag = 0.0f32;
                let mut ab = 0.0f32;
                let mut aa = 0.0f32;
                for (ki, &kw) in kernel.iter().enumerate() {
                    let sy = (y as i32 + ki as i32 - r).clamp(0, h as i32 - 1) as usize;
                    let si = (sy * w + x) * 4;
                    ar += temp[si] * kw;
                    ag += temp[si + 1] * kw;
                    ab += temp[si + 2] * kw;
                    aa += temp[si + 3] * kw;
                }
                let oi = x * 4;
                if aa > 1e-4 {
                    out_row[oi] = (ar / aa).round().clamp(0.0, 255.0) as u8;
                    out_row[oi + 1] = (ag / aa).round().clamp(0.0, 255.0) as u8;
                    out_row[oi + 2] = (ab / aa).round().clamp(0.0, 255.0) as u8;
                    out_row[oi + 3] = (aa * 255.0).round().clamp(0.0, 255.0) as u8;
                } else {
                    out_row[oi..oi + 4].fill(0);
                }
            }
        });

    blend_with_selection(src, filtered, selection)
}

/// Fast separable sliding-window Box Blur.
pub fn box_blur(src: &Surface, selection: &Selection, radius: u32) -> Surface {
    let r = radius.clamp(1, 80) as i32;
    let w = src.width as usize;
    let h = src.height as usize;
    let denom = (2 * r + 1) as f32;

    let mut temp = vec![0.0f32; w * h * 4];
    temp.par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let src_row = &src.data[y * w * 4..(y + 1) * w * 4];
            for x in 0..w {
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                let mut sa = 0.0f32;
                for k in -r..=r {
                    let sx = (x as i32 + k).clamp(0, w as i32 - 1) as usize;
                    let si = sx * 4;
                    sr += src_row[si] as f32;
                    sg += src_row[si + 1] as f32;
                    sb += src_row[si + 2] as f32;
                    sa += src_row[si + 3] as f32;
                }
                let oi = x * 4;
                out_row[oi] = sr / denom;
                out_row[oi + 1] = sg / denom;
                out_row[oi + 2] = sb / denom;
                out_row[oi + 3] = sa / denom;
            }
        });

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                let mut sa = 0.0f32;
                for k in -r..=r {
                    let sy = (y as i32 + k).clamp(0, h as i32 - 1) as usize;
                    let si = (sy * w + x) * 4;
                    sr += temp[si];
                    sg += temp[si + 1];
                    sb += temp[si + 2];
                    sa += temp[si + 3];
                }
                let oi = x * 4;
                out_row[oi] = (sr / denom).round().clamp(0.0, 255.0) as u8;
                out_row[oi + 1] = (sg / denom).round().clamp(0.0, 255.0) as u8;
                out_row[oi + 2] = (sb / denom).round().clamp(0.0, 255.0) as u8;
                out_row[oi + 3] = (sa / denom).round().clamp(0.0, 255.0) as u8;
            }
        });

    blend_with_selection(src, filtered, selection)
}

pub fn motion_blur(src: &Surface, selection: &Selection, angle_deg: f32, distance: u32) -> Surface {
    let dist = distance.clamp(1, 100) as i32;
    let rad = angle_deg.to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let w = src.width as usize;
    let h = src.height as usize;
    let count = (2 * dist + 1) as f32;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                let mut sa = 0.0f32;
                for k in -dist..=dist {
                    let sx = (x as f32 + dx * k as f32).round().clamp(0.0, (w - 1) as f32) as u32;
                    let sy = (y as f32 + dy * k as f32).round().clamp(0.0, (h - 1) as f32) as u32;
                    let px = src.get_pixel(sx, sy);
                    sr += px[0] as f32;
                    sg += px[1] as f32;
                    sb += px[2] as f32;
                    sa += px[3] as f32;
                }
                let oi = x * 4;
                out_row[oi] = (sr / count).round().clamp(0.0, 255.0) as u8;
                out_row[oi + 1] = (sg / count).round().clamp(0.0, 255.0) as u8;
                out_row[oi + 2] = (sb / count).round().clamp(0.0, 255.0) as u8;
                out_row[oi + 3] = (sa / count).round().clamp(0.0, 255.0) as u8;
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn radial_blur(src: &Surface, selection: &Selection, angle_deg: f32) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let max_rad = angle_deg.clamp(0.5, 60.0).to_radians();
    let samples = 16i32;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                let mut sa = 0.0f32;
                let mut n = 0.0f32;
                for k in -samples..=samples {
                    let a = (k as f32 / samples as f32) * max_rad;
                    let (s, c) = a.sin_cos();
                    let sx = (cx + dx * c - dy * s).round().clamp(0.0, (w - 1) as f32) as u32;
                    let sy = (cy + dx * s + dy * c).round().clamp(0.0, (h - 1) as f32) as u32;
                    let px = src.get_pixel(sx, sy);
                    sr += px[0] as f32;
                    sg += px[1] as f32;
                    sb += px[2] as f32;
                    sa += px[3] as f32;
                    n += 1.0;
                }
                let oi = x * 4;
                out_row[oi] = (sr / n).round() as u8;
                out_row[oi + 1] = (sg / n).round() as u8;
                out_row[oi + 2] = (sb / n).round() as u8;
                out_row[oi + 3] = (sa / n).round() as u8;
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn zoom_blur(src: &Surface, selection: &Selection, amount: f32) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let strength = (amount / 100.0).clamp(0.01, 1.0) * 0.25;
    let steps = 20usize;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let mut sr = 0.0f32;
                let mut sg = 0.0f32;
                let mut sb = 0.0f32;
                let mut sa = 0.0f32;
                for i in 0..steps {
                    let scale = 1.0 - strength * (i as f32 / steps as f32);
                    let sx = (cx + dx * scale).round().clamp(0.0, (w - 1) as f32) as u32;
                    let sy = (cy + dy * scale).round().clamp(0.0, (h - 1) as f32) as u32;
                    let px = src.get_pixel(sx, sy);
                    sr += px[0] as f32;
                    sg += px[1] as f32;
                    sb += px[2] as f32;
                    sa += px[3] as f32;
                }
                let n = steps as f32;
                let oi = x * 4;
                out_row[oi] = (sr / n).round() as u8;
                out_row[oi + 1] = (sg / n).round() as u8;
                out_row[oi + 2] = (sb / n).round() as u8;
                out_row[oi + 3] = (sa / n).round() as u8;
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn add_noise(
    src: &Surface,
    selection: &Selection,
    intensity: f32,
    saturation: f32,
    coverage: f32,
    seed: u32,
) -> Surface {
    let w = src.width as usize;
    let amp = intensity * 1.28;
    let sat = (saturation / 100.0).clamp(0.0, 4.0);
    let cov = (coverage / 100.0).clamp(0.0, 1.0);

    let mut filtered = src.clone();
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            for x in 0..w {
                if hash_f32(x as u32, y as u32, seed ^ 0xA5A5) > cov {
                    continue;
                }
                let nr = (hash_f32(x as u32, y as u32, seed) * 2.0 - 1.0) * amp;
                let ng = (hash_f32(x as u32, y as u32, seed.wrapping_add(17)) * 2.0 - 1.0) * amp;
                let nb = (hash_f32(x as u32, y as u32, seed.wrapping_add(53)) * 2.0 - 1.0) * amp;
                let avg = (nr + ng + nb) / 3.0;
                let dr = avg + (nr - avg) * sat;
                let dg = avg + (ng - avg) * sat;
                let db = avg + (nb - avg) * sat;
                let i = x * 4;
                row[i] = (row[i] as f32 + dr).round().clamp(0.0, 255.0) as u8;
                row[i + 1] = (row[i + 1] as f32 + dg).round().clamp(0.0, 255.0) as u8;
                row[i + 2] = (row[i + 2] as f32 + db).round().clamp(0.0, 255.0) as u8;
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn median(src: &Surface, selection: &Selection, radius: u32, percentile: f32) -> Surface {
    let r = radius.clamp(1, 10) as i32;
    let pct = (percentile / 100.0).clamp(0.0, 1.0);
    let w = src.width as usize;
    let h = src.height as usize;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let mut rs = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
            let mut gs = Vec::with_capacity(rs.capacity());
            let mut bs = Vec::with_capacity(rs.capacity());
            for x in 0..w {
                rs.clear();
                gs.clear();
                bs.clear();
                for dy in -r..=r {
                    let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                    for dx in -r..=r {
                        let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                        let px = src.get_pixel(sx, sy);
                        rs.push(px[0]);
                        gs.push(px[1]);
                        bs.push(px[2]);
                    }
                }
                rs.sort_unstable();
                gs.sort_unstable();
                bs.sort_unstable();
                let idx = ((rs.len() - 1) as f32 * pct).round() as usize;
                let oi = x * 4;
                let orig = src.get_pixel(x as u32, y as u32);
                out_row[oi] = rs[idx];
                out_row[oi + 1] = gs[idx];
                out_row[oi + 2] = bs[idx];
                out_row[oi + 3] = orig[3];
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn sharpen(src: &Surface, selection: &Selection, amount: f32) -> Surface {
    if amount <= 0.05 {
        return src.clone();
    }
    let no_sel = Selection::new(src.width, src.height);
    let blurred = gaussian_blur(src, &no_sel, 2.0);
    let k = amount * 0.25;
    let mut filtered = src.clone();
    filtered
        .data
        .par_chunks_exact_mut(4)
        .zip(blurred.data.par_chunks_exact(4))
        .for_each(|(dst, b)| {
            for c in 0..3 {
                let v = dst[c] as f32 + (dst[c] as f32 - b[c] as f32) * k;
                dst[c] = v.round().clamp(0.0, 255.0) as u8;
            }
        });
    blend_with_selection(src, filtered, selection)
}

/// Classic Paint.NET Glow effect: Gaussian blur + brightness/contrast boost + Screen blend over original!
pub fn glow(
    src: &Surface,
    selection: &Selection,
    radius: f32,
    brightness: f32,
    contrast: f32,
) -> Surface {
    let no_sel = Selection::new(src.width, src.height);
    let blurred = gaussian_blur(src, &no_sel, radius.max(1.0));
    let adjusted = brightness_contrast(&blurred, &no_sel, brightness, contrast);

    let mut filtered = src.clone();
    filtered
        .data
        .par_chunks_exact_mut(4)
        .zip(adjusted.data.par_chunks_exact(4))
        .for_each(|(dst, g)| {
            for c in 0..3 {
                let a = dst[c] as u32;
                let b = g[c] as u32;
                dst[c] = (255 - ((255 - a) * (255 - b) + 127) / 255) as u8;
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn vignette(src: &Surface, selection: &Selection, radius: f32, density: f32) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let max_d = (cx * cx + cy * cy).sqrt().max(1.0) * radius.clamp(0.1, 2.0);
    let dens = density.clamp(0.0, 1.0);

    let mut filtered = src.clone();
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let d = (dx * dx + dy * dy).sqrt() / max_d;
                let falloff = (1.0 - (d * d * dens)).clamp(0.0, 1.0);
                let i = x * 4;
                row[i] = (row[i] as f32 * falloff).round() as u8;
                row[i + 1] = (row[i + 1] as f32 * falloff).round() as u8;
                row[i + 2] = (row[i + 2] as f32 * falloff).round() as u8;
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn edge_detect(src: &Surface, selection: &Selection, angle_deg: f32) -> Surface {
    let rad = angle_deg.to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let w = src.width as usize;
    let h = src.height as usize;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let x0 = (x as f32 - dx).round().clamp(0.0, (w - 1) as f32) as u32;
                let y0 = (y as f32 - dy).round().clamp(0.0, (h - 1) as f32) as u32;
                let x1 = (x as f32 + dx).round().clamp(0.0, (w - 1) as f32) as u32;
                let y1 = (y as f32 + dy).round().clamp(0.0, (h - 1) as f32) as u32;
                let p0 = src.get_pixel(x0, y0);
                let p1 = src.get_pixel(x1, y1);
                let orig = src.get_pixel(x as u32, y as u32);
                let oi = x * 4;
                out_row[oi] = (p0[0].abs_diff(p1[0]) as u32 * 2).min(255) as u8;
                out_row[oi + 1] = (p0[1].abs_diff(p1[1]) as u32 * 2).min(255) as u8;
                out_row[oi + 2] = (p0[2].abs_diff(p1[2]) as u32 * 2).min(255) as u8;
                out_row[oi + 3] = orig[3];
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn emboss(src: &Surface, selection: &Selection, angle_deg: f32) -> Surface {
    let rad = angle_deg.to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let w = src.width as usize;
    let h = src.height as usize;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let x0 = (x as f32 - dx).round().clamp(0.0, (w - 1) as f32) as u32;
                let y0 = (y as f32 - dy).round().clamp(0.0, (h - 1) as f32) as u32;
                let x1 = (x as f32 + dx).round().clamp(0.0, (w - 1) as f32) as u32;
                let y1 = (y as f32 + dy).round().clamp(0.0, (h - 1) as f32) as u32;
                let p0 = ColorRgba::from_array(src.get_pixel(x0, y0)).luminance();
                let p1 = ColorRgba::from_array(src.get_pixel(x1, y1)).luminance();
                let v = (128.0 + (p1 - p0)).round().clamp(0.0, 255.0) as u8;
                let orig = src.get_pixel(x as u32, y as u32);
                let oi = x * 4;
                out_row[oi] = v;
                out_row[oi + 1] = v;
                out_row[oi + 2] = v;
                out_row[oi + 3] = orig[3];
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn outline(src: &Surface, selection: &Selection, thickness: u32, intensity: f32) -> Surface {
    let r = thickness.clamp(1, 10) as i32;
    let thresh = (100.0 - intensity.clamp(0.0, 100.0)) * 2.55;
    let w = src.width as usize;
    let h = src.height as usize;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let mut min_l = 255.0f32;
                let mut max_l = 0.0f32;
                for dy in -r..=r {
                    let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                    for dx in -r..=r {
                        let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                        let l = ColorRgba::from_array(src.get_pixel(sx, sy)).luminance();
                        min_l = min_l.min(l);
                        max_l = max_l.max(l);
                    }
                }
                let diff = max_l - min_l;
                let v = if diff > thresh {
                    (255.0 - (diff - thresh) * 2.0).clamp(0.0, 255.0) as u8
                } else {
                    255
                };
                let orig = src.get_pixel(x as u32, y as u32);
                let oi = x * 4;
                out_row[oi] = v;
                out_row[oi + 1] = v;
                out_row[oi + 2] = v;
                out_row[oi + 3] = orig[3];
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn pixelate(src: &Surface, selection: &Selection, cell_size: u32) -> Surface {
    let cs = cell_size.clamp(2, 128) as usize;
    let w = src.width as usize;
    let h = src.height as usize;
    let mut filtered = Surface::new(src.width, src.height);

    let mut cy = 0usize;
    while cy < h {
        let cy_end = (cy + cs).min(h);
        let mut cx = 0usize;
        while cx < w {
            let cx_end = (cx + cs).min(w);
            let mut sr = 0u64;
            let mut sg = 0u64;
            let mut sb = 0u64;
            let mut sa = 0u64;
            let mut cnt = 0u64;
            for y in cy..cy_end {
                for x in cx..cx_end {
                    let px = src.get_pixel(x as u32, y as u32);
                    sr += px[0] as u64;
                    sg += px[1] as u64;
                    sb += px[2] as u64;
                    sa += px[3] as u64;
                    cnt += 1;
                }
            }
            let avg = [
                (sr / cnt) as u8,
                (sg / cnt) as u8,
                (sb / cnt) as u8,
                (sa / cnt) as u8,
            ];
            for y in cy..cy_end {
                for x in cx..cx_end {
                    filtered.set_pixel(x as u32, y as u32, avg);
                }
            }
            cx += cs;
        }
        cy += cs;
    }
    blend_with_selection(src, filtered, selection)
}

pub fn bulge(src: &Surface, selection: &Selection, amount: f32) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let max_r = cx.min(cy).max(1.0);
    let k = (amount / 100.0).clamp(-1.0, 1.0);

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let r = (dx * dx + dy * dy).sqrt();
                let px = if r < max_r && r > 1e-4 {
                    let rn = r / max_r;
                    let r_new = if k >= 0.0 {
                        rn.powf(1.0 + k * 1.5) * max_r
                    } else {
                        rn.powf(1.0 / (1.0 - k * 1.5)) * max_r
                    };
                    let s = r_new / r;
                    src.sample_bilinear(cx + dx * s, cy + dy * s)
                } else {
                    src.get_pixel(x as u32, y as u32)
                };
                out_row[x * 4..x * 4 + 4].copy_from_slice(&px);
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn twist(src: &Surface, selection: &Selection, amount_deg: f32, size: f32) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let max_r = cx.min(cy).max(1.0) * size.clamp(0.1, 2.0);
    let twist_rad = amount_deg.to_radians();

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let dy = y as f32 - cy;
            for x in 0..w {
                let dx = x as f32 - cx;
                let r = (dx * dx + dy * dy).sqrt();
                let px = if r < max_r {
                    let factor = 1.0 - (r / max_r);
                    let angle = factor * factor * twist_rad;
                    let (s, c) = angle.sin_cos();
                    let sx = cx + dx * c - dy * s;
                    let sy = cy + dx * s + dy * c;
                    src.sample_bilinear(sx, sy)
                } else {
                    src.get_pixel(x as u32, y as u32)
                };
                out_row[x * 4..x * 4 + 4].copy_from_slice(&px);
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn frosted_glass(src: &Surface, selection: &Selection, scatter: u32, seed: u32) -> Surface {
    let sc = scatter.clamp(1, 30) as f32;
    let w = src.width as usize;
    let h = src.height as usize;
    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let rx = (hash_f32(x as u32, y as u32, seed) * 2.0 - 1.0) * sc;
                let ry = (hash_f32(x as u32, y as u32, seed ^ 0x55AA) * 2.0 - 1.0) * sc;
                let sx = (x as f32 + rx).round().clamp(0.0, (w - 1) as f32) as u32;
                let sy = (y as f32 + ry).round().clamp(0.0, (h - 1) as f32) as u32;
                let px = src.get_pixel(sx, sy);
                out_row[x * 4..x * 4 + 4].copy_from_slice(&px);
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn oil_painting(src: &Surface, selection: &Selection, brush_size: u32, coarseness: u32) -> Surface {
    let r = brush_size.clamp(1, 8) as i32;
    let bins = coarseness.clamp(3, 64) as usize;
    let w = src.width as usize;
    let h = src.height as usize;

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            let mut count = vec![0u32; bins];
            let mut sum_r = vec![0u32; bins];
            let mut sum_g = vec![0u32; bins];
            let mut sum_b = vec![0u32; bins];
            for x in 0..w {
                count.fill(0);
                sum_r.fill(0);
                sum_g.fill(0);
                sum_b.fill(0);
                for dy in -r..=r {
                    let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                    for dx in -r..=r {
                        let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                        let px = src.get_pixel(sx, sy);
                        let lum = ColorRgba::from_array(px).luminance();
                        let b = ((lum / 255.0) * (bins - 1) as f32).round() as usize;
                        count[b] += 1;
                        sum_r[b] += px[0] as u32;
                        sum_g[b] += px[1] as u32;
                        sum_b[b] += px[2] as u32;
                    }
                }
                let mut best = 0usize;
                for i in 1..bins {
                    if count[i] > count[best] {
                        best = i;
                    }
                }
                let c = count[best].max(1);
                let orig = src.get_pixel(x as u32, y as u32);
                let oi = x * 4;
                out_row[oi] = (sum_r[best] / c) as u8;
                out_row[oi + 1] = (sum_g[best] / c) as u8;
                out_row[oi + 2] = (sum_b[best] / c) as u8;
                out_row[oi + 3] = orig[3];
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn pencil_sketch(src: &Surface, selection: &Selection, tip_size: u32, range: f32) -> Surface {
    let no_sel = Selection::new(src.width, src.height);
    let bw = super::adjustments::black_and_white(src, &no_sel);
    let inv = super::adjustments::invert_colors(&bw, &no_sel);
    let blurred = gaussian_blur(&inv, &no_sel, tip_size.clamp(1, 20) as f32 * 1.5);

    let mut filtered = Surface::new(src.width, src.height);
    let shift = range * 3.0;
    filtered
        .data
        .par_chunks_exact_mut(4)
        .zip(bw.data.par_chunks_exact(4))
        .zip(blurred.data.par_chunks_exact(4))
        .for_each(|((out, base), b)| {
            // Color dodge blend produces classic crisp pencil sketch lines!
            let base_v = base[0] as f32;
            let blur_v = b[0] as f32;
            let dodged = if blur_v >= 254.5 {
                255.0
            } else {
                (base_v * 255.0 / (255.0 - blur_v)).min(255.0)
            };
            let v = (dodged + shift).round().clamp(0.0, 255.0) as u8;
            out[0] = v;
            out[1] = v;
            out[2] = v;
            out[3] = base[3];
        });
    blend_with_selection(src, filtered, selection)
}

#[inline]
fn value_noise_2d(fx: f32, fy: f32, seed: u32) -> f32 {
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let sx = tx * tx * (3.0 - 2.0 * tx);
    let sy = ty * ty * (3.0 - 2.0 * ty);

    let n00 = hash_f32(x0 as u32, y0 as u32, seed);
    let n10 = hash_f32((x0 + 1) as u32, y0 as u32, seed);
    let n01 = hash_f32(x0 as u32, (y0 + 1) as u32, seed);
    let n11 = hash_f32((x0 + 1) as u32, (y0 + 1) as u32, seed);

    let nx0 = n00 + (n10 - n00) * sx;
    let nx1 = n01 + (n11 - n01) * sx;
    nx0 + (nx1 - nx0) * sy
}

pub fn clouds(
    src: &Surface,
    selection: &Selection,
    primary: ColorRgba,
    secondary: ColorRgba,
    scale: f32,
    roughness: f32,
    seed: u32,
) -> Surface {
    let w = src.width as usize;
    let inv_scale = 1.0 / scale.clamp(8.0, 512.0);
    let rough = roughness.clamp(0.1, 0.95);

    let mut filtered = Surface::new(src.width, src.height);
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, out_row)| {
            for x in 0..w {
                let mut amp = 1.0f32;
                let mut freq = inv_scale;
                let mut total = 0.0f32;
                let mut norm = 0.0f32;
                for oct in 0..6u32 {
                    total += value_noise_2d(x as f32 * freq, y as f32 * freq, seed.wrapping_add(oct * 97)) * amp;
                    norm += amp;
                    amp *= rough;
                    freq *= 2.0;
                }
                let t = (total / norm).clamp(0.0, 1.0);
                let inv = 1.0 - t;
                let oi = x * 4;
                out_row[oi] = (primary.r as f32 * t + secondary.r as f32 * inv).round() as u8;
                out_row[oi + 1] = (primary.g as f32 * t + secondary.g as f32 * inv).round() as u8;
                out_row[oi + 2] = (primary.b as f32 * t + secondary.b as f32 * inv).round() as u8;
                out_row[oi + 3] = 255;
            }
        });
    blend_with_selection(src, filtered, selection)
}

pub fn grid_lines(
    src: &Surface,
    selection: &Selection,
    color: ColorRgba,
    cell_size: u32,
    line_width: u32,
) -> Surface {
    let cs = cell_size.clamp(4, 256) as usize;
    let lw = line_width.clamp(1, 16) as usize;
    let w = src.width as usize;
    let px = color.to_array();

    let mut filtered = src.clone();
    filtered
        .data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let on_y = (y % cs) < lw;
            for x in 0..w {
                if on_y || (x % cs) < lw {
                    let i = x * 4;
                    let dst = [row[i], row[i + 1], row[i + 2], row[i + 3]];
                    let res = ColorRgba::over(px, dst);
                    row[i..i + 4].copy_from_slice(&res);
                }
            }
        });
    blend_with_selection(src, filtered, selection)
}
