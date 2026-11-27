use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use super::color::ColorRgba;
use super::surface::Surface;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DropShadowStyle {
    pub enabled: bool,
    pub color: ColorRgba,
    pub offset_x: i32,
    pub offset_y: i32,
    pub blur_radius: f32,
    pub opacity: u8,
}

impl Default for DropShadowStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            color: ColorRgba::new(0, 0, 0, 255),
            offset_x: 6,
            offset_y: 8,
            blur_radius: 10.0,
            opacity: 160,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OuterGlowStyle {
    pub enabled: bool,
    pub color: ColorRgba,
    pub blur_radius: f32,
    pub spread: f32,
    pub opacity: u8,
}

impl Default for OuterGlowStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            color: ColorRgba::TPX_EMERALD,
            blur_radius: 12.0,
            spread: 0.35,
            opacity: 200,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StrokeStyle {
    pub enabled: bool,
    pub color: ColorRgba,
    pub size: u32,
    pub opacity: u8,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            color: ColorRgba::WHITE,
            size: 4,
            opacity: 255,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BevelStyle {
    pub enabled: bool,
    pub depth: u32,
    pub angle: f32,
    pub highlight_opacity: u8,
    pub shadow_opacity: u8,
}

impl Default for BevelStyle {
    fn default() -> Self {
        Self {
            enabled: false,
            depth: 4,
            angle: 135.0,
            highlight_opacity: 150,
            shadow_opacity: 140,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LayerStyle {
    pub drop_shadow: DropShadowStyle,
    pub outer_glow: OuterGlowStyle,
    pub stroke: StrokeStyle,
    pub bevel: BevelStyle,
}

impl LayerStyle {
    pub fn is_active(&self) -> bool {
        self.drop_shadow.enabled
            || self.outer_glow.enabled
            || self.stroke.enabled
            || self.bevel.enabled
    }

    /// Render non-destructive layer styles (Drop Shadow, Outer Glow, Stroke, Bevel) around `src`.
    pub fn render(&self, src: &Surface) -> Surface {
        if !self.is_active() {
            return src.clone();
        }
        let w = src.width as usize;
        let h = src.height as usize;

        // Extract source alpha channel once
        let alpha: Vec<u8> = src.data.chunks_exact(4).map(|p| p[3]).collect();
        let mut out = Surface::new(src.width, src.height);

        // 1. Drop Shadow (behind layer)
        if self.drop_shadow.enabled && self.drop_shadow.opacity > 0 {
            let mut shifted = vec![0u8; w * h];
            let ox = self.drop_shadow.offset_x;
            let oy = self.drop_shadow.offset_y;
            for y in 0..h {
                let sy = y as i32 - oy;
                if sy < 0 || sy >= h as i32 {
                    continue;
                }
                let src_row = sy as usize * w;
                let dst_row = y * w;
                for x in 0..w {
                    let sx = x as i32 - ox;
                    if sx >= 0 && sx < w as i32 {
                        shifted[dst_row + x] = alpha[src_row + sx as usize];
                    }
                }
            }
            let blurred = blur_alpha_channel(&shifted, w, h, self.drop_shadow.blur_radius);
            let col = self.drop_shadow.color;
            let op = self.drop_shadow.opacity as u32;
            out.data
                .par_chunks_exact_mut(4)
                .enumerate()
                .for_each(|(idx, dst)| {
                    let a = ((blurred[idx] as u32 * op + 127) / 255) as u8;
                    if a > 0 {
                        let px = [col.r, col.g, col.b, a];
                        let cur = [dst[0], dst[1], dst[2], dst[3]];
                        dst.copy_from_slice(&ColorRgba::over(px, cur));
                    }
                });
        }

        // 2. Outer Glow (behind layer)
        if self.outer_glow.enabled && self.outer_glow.opacity > 0 {
            let blurred = blur_alpha_channel(&alpha, w, h, self.outer_glow.blur_radius.max(1.0));
            let col = self.outer_glow.color;
            let op = self.outer_glow.opacity as f32 / 255.0;
            let boost = 1.0 + self.outer_glow.spread.clamp(0.0, 1.0) * 3.0;
            out.data
                .par_chunks_exact_mut(4)
                .enumerate()
                .for_each(|(idx, dst)| {
                    let ga = ((blurred[idx] as f32 / 255.0) * boost).clamp(0.0, 1.0) * op;
                    let a = (ga * 255.0).round() as u8;
                    if a > 0 {
                        let px = [col.r, col.g, col.b, a];
                        let cur = [dst[0], dst[1], dst[2], dst[3]];
                        dst.copy_from_slice(&ColorRgba::over(px, cur));
                    }
                });
        }

        // 3. Outer Stroke (behind layer)
        if self.stroke.enabled && self.stroke.size > 0 && self.stroke.opacity > 0 {
            let dilated = dilate_alpha(&alpha, w, h, self.stroke.size.min(40));
            let col = self.stroke.color;
            let op = self.stroke.opacity as u32;
            out.data
                .par_chunks_exact_mut(4)
                .enumerate()
                .for_each(|(idx, dst)| {
                    let a = ((dilated[idx] as u32 * op + 127) / 255) as u8;
                    if a > 0 {
                        let px = [col.r, col.g, col.b, a];
                        let cur = [dst[0], dst[1], dst[2], dst[3]];
                        dst.copy_from_slice(&ColorRgba::over(px, cur));
                    }
                });
        }

        // 4. Composite original layer pixels over outer effects (with optional Bevel!)
        if self.bevel.enabled && self.bevel.depth > 0 {
            let smooth_a = blur_alpha_channel(&alpha, w, h, self.bevel.depth as f32);
            let rad = self.bevel.angle.to_radians();
            let lx = rad.cos();
            let ly = -rad.sin();
            let hi_op = self.bevel.highlight_opacity as f32 / 255.0;
            let sh_op = self.bevel.shadow_opacity as f32 / 255.0;

            out.data
                .par_chunks_exact_mut(w * 4)
                .enumerate()
                .for_each(|(y, out_row)| {
                    let src_row = &src.data[y * w * 4..(y + 1) * w * 4];
                    let ym = y.saturating_sub(1);
                    let yp = (y + 1).min(h - 1);
                    for x in 0..w {
                        let i = x * 4;
                        let sa = src_row[i + 3];
                        if sa == 0 {
                            continue;
                        }
                        let xm = x.saturating_sub(1);
                        let xp = (x + 1).min(w - 1);
                        let gx = (smooth_a[y * w + xp] as f32 - smooth_a[y * w + xm] as f32) / 255.0;
                        let gy = (smooth_a[yp * w + x] as f32 - smooth_a[ym * w + x] as f32) / 255.0;
                        let dot = (gx * lx + gy * ly) * 2.5;

                        let mut r = src_row[i] as f32;
                        let mut g = src_row[i + 1] as f32;
                        let mut b = src_row[i + 2] as f32;
                        if dot > 0.0 {
                            let s = (dot * hi_op).clamp(0.0, 1.0);
                            r += (255.0 - r) * s;
                            g += (255.0 - g) * s;
                            b += (255.0 - b) * s;
                        } else if dot < 0.0 {
                            let s = (-dot * sh_op).clamp(0.0, 1.0);
                            r *= 1.0 - s;
                            g *= 1.0 - s;
                            b *= 1.0 - s;
                        }
                        let px = [
                            r.round().clamp(0.0, 255.0) as u8,
                            g.round().clamp(0.0, 255.0) as u8,
                            b.round().clamp(0.0, 255.0) as u8,
                            sa,
                        ];
                        let cur = [out_row[i], out_row[i + 1], out_row[i + 2], out_row[i + 3]];
                        out_row[i..i + 4].copy_from_slice(&ColorRgba::over(px, cur));
                    }
                });
        } else {
            out.data
                .par_chunks_exact_mut(4)
                .zip(src.data.par_chunks_exact(4))
                .for_each(|(dst, sp)| {
                    if sp[3] > 0 {
                        let cur = [dst[0], dst[1], dst[2], dst[3]];
                        let s = [sp[0], sp[1], sp[2], sp[3]];
                        dst.copy_from_slice(&ColorRgba::over(s, cur));
                    }
                });
        }

        out
    }
}

/// Fast separable 2-pass Gaussian blur for a single 8-bit alpha/mask channel (shared by Styles & Selection Feather!).
pub fn blur_alpha_channel(alpha: &[u8], w: usize, h: usize, radius: f32) -> Vec<u8> {
    if radius < 0.3 || w == 0 || h == 0 {
        return alpha.to_vec();
    }
    let sigma = (radius / 2.2).max(0.35);
    let r = (sigma * 3.0).ceil().min(96.0) as i32;
    let mut kernel = Vec::with_capacity((2 * r + 1) as usize);
    let mut sum = 0.0f32;
    for k in -r..=r {
        let kw = (-(k * k) as f32 / (2.0 * sigma * sigma)).exp();
        kernel.push(kw);
        sum += kw;
    }
    for kw in &mut kernel {
        *kw /= sum;
    }

    let mut tmp = vec![0.0f32; w * h];
    tmp.par_chunks_exact_mut(w).enumerate().for_each(|(y, out_row)| {
        let src_row = &alpha[y * w..(y + 1) * w];
        for x in 0..w {
            let mut acc = 0.0f32;
            for (ki, &kw) in kernel.iter().enumerate() {
                let sx = (x as i32 + ki as i32 - r).clamp(0, w as i32 - 1) as usize;
                acc += src_row[sx] as f32 * kw;
            }
            out_row[x] = acc;
        }
    });

    let mut out = vec![0u8; w * h];
    out.par_chunks_exact_mut(w).enumerate().for_each(|(y, out_row)| {
        for x in 0..w {
            let mut acc = 0.0f32;
            for (ki, &kw) in kernel.iter().enumerate() {
                let sy = (y as i32 + ki as i32 - r).clamp(0, h as i32 - 1) as usize;
                acc += tmp[sy * w + x] * kw;
            }
            out_row[x] = acc.round().clamp(0.0, 255.0) as u8;
        }
    });
    out
}

/// Fast circular dilation of an 8-bit alpha mask (used by Outer Stroke and Selection Expand).
pub fn dilate_alpha(alpha: &[u8], w: usize, h: usize, radius: u32) -> Vec<u8> {
    let r = radius.min(64) as i32;
    if r <= 0 || w == 0 || h == 0 {
        return alpha.to_vec();
    }
    let r2 = r * r;
    // Precompute circular offset spans per dy
    let spans: Vec<(i32, i32)> = (-r..=r)
        .map(|dy| {
            let dx = ((r2 - dy * dy) as f32).sqrt().floor() as i32;
            (dy, dx)
        })
        .collect();

    let mut out = vec![0u8; w * h];
    out.par_chunks_exact_mut(w).enumerate().for_each(|(y, out_row)| {
        for x in 0..w {
            let mut best = 0u8;
            for &(dy, max_dx) in &spans {
                let sy = y as i32 + dy;
                if sy < 0 || sy >= h as i32 {
                    continue;
                }
                let row = sy as usize * w;
                let x0 = (x as i32 - max_dx).max(0) as usize;
                let x1 = (x as i32 + max_dx).min(w as i32 - 1) as usize;
                for sx in x0..=x1 {
                    let v = alpha[row + sx];
                    if v > best {
                        best = v;
                        if best == 255 {
                            break;
                        }
                    }
                }
                if best == 255 {
                    break;
                }
            }
            out_row[x] = best;
        }
    });
    out
}

/// Fast circular erosion of an 8-bit alpha mask (used by Selection Contract).
pub fn erode_alpha(alpha: &[u8], w: usize, h: usize, radius: u32) -> Vec<u8> {
    let r = radius.min(64) as i32;
    if r <= 0 || w == 0 || h == 0 {
        return alpha.to_vec();
    }
    let r2 = r * r;
    let spans: Vec<(i32, i32)> = (-r..=r)
        .map(|dy| {
            let dx = ((r2 - dy * dy) as f32).sqrt().floor() as i32;
            (dy, dx)
        })
        .collect();

    let mut out = vec![0u8; w * h];
    out.par_chunks_exact_mut(w).enumerate().for_each(|(y, out_row)| {
        for x in 0..w {
            let mut worst = 255u8;
            for &(dy, max_dx) in &spans {
                let sy = y as i32 + dy;
                if sy < 0 || sy >= h as i32 {
                    worst = 0;
                    break;
                }
                let row = sy as usize * w;
                let x0 = x as i32 - max_dx;
                let x1 = x as i32 + max_dx;
                if x0 < 0 || x1 >= w as i32 {
                    worst = 0;
                    break;
                }
                for sx in x0 as usize..=x1 as usize {
                    let v = alpha[row + sx];
                    if v < worst {
                        worst = v;
                        if worst == 0 {
                            break;
                        }
                    }
                }
                if worst == 0 {
                    break;
                }
            }
            out_row[x] = worst;
        }
    });
    out
}
