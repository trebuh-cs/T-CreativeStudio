use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::engine::{ColorRgba, Surface};

/// Procedural Texture Generator usable in 2D Layers, 3D Object Materials, and Video Backgrounds!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProceduralTexKind {
    PerlinClouds,
    VoronoiCrystals,
    BrushedMetal,
    WoodGrain,
    PaperCanvas,
    HexGrid,
    Starfield,
    MarbleVeins,
}

impl ProceduralTexKind {
    pub const ALL: [Self; 8] = [
        Self::PerlinClouds,
        Self::VoronoiCrystals,
        Self::BrushedMetal,
        Self::WoodGrain,
        Self::PaperCanvas,
        Self::HexGrid,
        Self::Starfield,
        Self::MarbleVeins,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::PerlinClouds => "Perlin Clouds / Nebula",
            Self::VoronoiCrystals => "Voronoi Crystals",
            Self::BrushedMetal => "Brushed Metal",
            Self::WoodGrain => "Natural Wood Grain",
            Self::PaperCanvas => "Artist Paper / Canvas",
            Self::HexGrid => "Sci-Fi Hex Grid",
            Self::Starfield => "Deep Space Starfield",
            Self::MarbleVeins => "Polished Marble",
        }
    }
}

#[inline]
fn hash2(ix: i32, iy: i32, seed: u32) -> f32 {
    let mut n = (ix.wrapping_mul(374_761_393))
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add((seed as i32).wrapping_mul(1_442_695_041));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) as u32 as f32) / (u32::MAX as f32)
}

#[inline]
fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy, seed);
    let b = hash2(ix + 1, iy, seed);
    let c = hash2(ix, iy + 1, seed);
    let d = hash2(ix + 1, iy + 1, seed);
    (a + (b - a) * ux) + ((c + (d - c) * ux) - (a + (b - a) * ux)) * uy
}

#[inline]
fn fbm(mut x: f32, mut y: f32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut norm = 0.0f32;
    for o in 0..octaves {
        sum += value_noise(x, y, seed.wrapping_add(o * 97)) * amp;
        norm += amp;
        x *= 2.03;
        y *= 2.03;
        amp *= 0.5;
    }
    sum / norm.max(1e-5)
}

/// Generate a crisp parallel procedural RGBA texture (`width x height`) between `color_a` and `color_b`!
pub fn generate_procedural_texture(
    kind: ProceduralTexKind,
    width: u32,
    height: u32,
    scale: f32,
    seed: u32,
    color_a: ColorRgba,
    color_b: ColorRgba,
) -> Surface {
    let w = width.max(16);
    let h = height.max(16);
    let mut surf = Surface::new(w, h);
    let sc = scale.clamp(1.0, 64.0);
    let ca = [color_a.r as f32, color_a.g as f32, color_a.b as f32];
    let cb = [color_b.r as f32, color_b.g as f32, color_b.b as f32];

    surf.data
        .par_chunks_exact_mut(w as usize * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let v = y as f32 / h as f32;
            for x in 0..w as usize {
                let u = x as f32 / w as f32;
                let t = match kind {
                    ProceduralTexKind::PerlinClouds => fbm(u * sc, v * sc, 5, seed),
                    ProceduralTexKind::VoronoiCrystals => {
                        let gx = u * sc;
                        let gy = v * sc;
                        let ix = gx.floor() as i32;
                        let iy = gy.floor() as i32;
                        let mut d1 = 99.0f32;
                        let mut d2 = 99.0f32;
                        for oy in -1..=1 {
                            for ox in -1..=1 {
                                let cx = ix + ox;
                                let cy = iy + oy;
                                let px = cx as f32 + hash2(cx, cy, seed);
                                let py = cy as f32 + hash2(cx, cy, seed.wrapping_add(313));
                                let d = ((px - gx).powi(2) + (py - gy).powi(2)).sqrt();
                                if d < d1 {
                                    d2 = d1;
                                    d1 = d;
                                } else if d < d2 {
                                    d2 = d;
                                }
                            }
                        }
                        ((d2 - d1) * 1.65).clamp(0.0, 1.0)
                    }
                    ProceduralTexKind::BrushedMetal => {
                        let streak = fbm(u * sc * 0.5, v * sc * 18.0, 4, seed);
                        let sheen = (u * std::f32::consts::PI).sin() * 0.25;
                        (streak * 0.78 + sheen).clamp(0.0, 1.0)
                    }
                    ProceduralTexKind::WoodGrain => {
                        let n = fbm(u * sc * 0.6, v * sc * 0.6, 4, seed) * 2.5;
                        let rings = ((u * sc * 3.0 + n) * std::f32::consts::PI).sin() * 0.5 + 0.5;
                        rings.powf(0.65)
                    }
                    ProceduralTexKind::PaperCanvas => {
                        let weave_x = (u * w as f32 * 0.45).sin() * 0.5 + 0.5;
                        let weave_y = (v * h as f32 * 0.45).sin() * 0.5 + 0.5;
                        let grain = value_noise(u * sc * 16.0, v * sc * 16.0, seed);
                        (0.55 + (grain - 0.5) * 0.35 + (weave_x * weave_y - 0.25) * 0.18).clamp(0.0, 1.0)
                    }
                    ProceduralTexKind::HexGrid => {
                        let s = sc * 1.4;
                        let mut hx = u * s;
                        let hy = v * s * 1.1547;
                        let row_i = hy.floor() as i32;
                        if row_i & 1 != 0 {
                            hx += 0.5;
                        }
                        let fx = (hx.fract() - 0.5).abs();
                        let fy = (hy.fract() - 0.5).abs();
                        let edge = (fx * 1.732 + fy).max(fx * 2.0);
                        if edge > 0.88 { 1.0 } else { 0.12 + 0.12 * hash2(hx.floor() as i32, row_i, seed) }
                    }
                    ProceduralTexKind::Starfield => {
                        let neb = fbm(u * sc * 0.5, v * sc * 0.5, 4, seed) * 0.32;
                        let h_val = hash2(x as i32, y as i32, seed);
                        let star = if h_val > 0.9965 {
                            ((h_val - 0.9965) / 0.0035).powf(0.4)
                        } else {
                            0.0
                        };
                        (neb + star).clamp(0.0, 1.0)
                    }
                    ProceduralTexKind::MarbleVeins => {
                        let turb = fbm(u * sc, v * sc, 5, seed) * 3.8;
                        let vein = ((u * sc + v * sc * 0.5 + turb) * std::f32::consts::PI).sin().abs();
                        vein.powf(0.45)
                    }
                };
                let p = &mut row[x * 4..x * 4 + 4];
                p[0] = (ca[0] + (cb[0] - ca[0]) * t).clamp(0.0, 255.0) as u8;
                p[1] = (ca[1] + (cb[1] - ca[1]) * t).clamp(0.0, 255.0) as u8;
                p[2] = (ca[2] + (cb[2] - ca[2]) * t).clamp(0.0, 255.0) as u8;
                p[3] = 255;
            }
        });

    surf
}
