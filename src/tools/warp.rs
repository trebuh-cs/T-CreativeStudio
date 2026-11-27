use rayon::prelude::*;

use crate::engine::{IntRect, Surface};

/// Feature #9: Interactive 3x3 or 4x4 Smooth Mesh Warp!
/// Draggable control-point lattice that smoothly warps any layer or selection via Catmull-Rom surface patches.
#[derive(Clone)]
pub struct MeshWarp {
    pub orig_bounds: IntRect,
    pub pixels: Surface,
    pub layer_backup: Surface,
    pub layer_index: usize,
    /// Grid dimension (`3` = 3x3 handles, `4` = 4x4 handles)
    pub grid_n: usize,
    /// `grid_n * grid_n` control points in canvas pixel coordinates (row-major).
    pub pts: Vec<[f32; 2]>,
    pub dragging_handle: Option<usize>,
}

impl MeshWarp {
    pub fn new(
        pixels: Surface,
        orig_bounds: IntRect,
        layer_backup: Surface,
        layer_index: usize,
        grid_n: usize,
    ) -> Self {
        let n = grid_n.clamp(3, 5);
        let mut pts = Vec::with_capacity(n * n);
        let x0 = orig_bounds.x as f32;
        let y0 = orig_bounds.y as f32;
        let w = orig_bounds.w.max(1) as f32;
        let h = orig_bounds.h.max(1) as f32;
        for gy in 0..n {
            let v = gy as f32 / (n - 1) as f32;
            for gx in 0..n {
                let u = gx as f32 / (n - 1) as f32;
                pts.push([x0 + u * w, y0 + v * h]);
            }
        }
        Self {
            orig_bounds,
            pixels,
            layer_backup,
            layer_index,
            grid_n: n,
            pts,
            dragging_handle: None,
        }
    }

    pub fn reset_grid(&mut self, new_grid_n: usize) {
        let n = new_grid_n.clamp(3, 5);
        self.grid_n = n;
        self.pts.clear();
        let x0 = self.orig_bounds.x as f32;
        let y0 = self.orig_bounds.y as f32;
        let w = self.orig_bounds.w.max(1) as f32;
        let h = self.orig_bounds.h.max(1) as f32;
        for gy in 0..n {
            let v = gy as f32 / (n - 1) as f32;
            for gx in 0..n {
                let u = gx as f32 / (n - 1) as f32;
                self.pts.push([x0 + u * w, y0 + v * h]);
            }
        }
        self.dragging_handle = None;
    }

    /// Evaluate the smooth warped surface position at normalized `(u, v)` in `[0, 1]^2`
    /// using tensor-product Catmull-Rom interpolation across the `grid_n x grid_n` control lattice.
    pub fn eval(&self, u: f32, v: f32) -> [f32; 2] {
        let n = self.grid_n;
        let su = u.clamp(0.0, 1.0) * (n - 1) as f32;
        let sv = v.clamp(0.0, 1.0) * (n - 1) as f32;
        let ix = (su.floor() as usize).min(n - 2);
        let iy = (sv.floor() as usize).min(n - 2);
        let tu = su - ix as f32;
        let tv = sv - iy as f32;

        let mut col_pts = [[0.0f32; 2]; 4];
        for (ky, dy) in [-1isize, 0, 1, 2].iter().enumerate() {
            let row = (iy as isize + dy).clamp(0, n as isize - 1) as usize;
            let p0 = self.pts[row * n + (ix as isize - 1).clamp(0, n as isize - 1) as usize];
            let p1 = self.pts[row * n + ix];
            let p2 = self.pts[row * n + (ix + 1).min(n - 1)];
            let p3 = self.pts[row * n + (ix + 2).min(n - 1)];
            col_pts[ky] = catmull_rom_2d(p0, p1, p2, p3, tu);
        }
        catmull_rom_2d(col_pts[0], col_pts[1], col_pts[2], col_pts[3], tv)
    }

    /// High-speed parallel Mesh Warp renderer: subdivides the smooth surface into a fine triangle mesh
    /// (`14x14` quads = 392 triangles) and rasterizes every pixel with exact barycentric UV interpolation!
    pub fn render_into(&self, dst: &mut Surface) {
        let sub = 14usize;
        let verts_per_row = sub + 1;
        let mut grid = Vec::with_capacity(verts_per_row * verts_per_row);
        for j in 0..=sub {
            let v = j as f32 / sub as f32;
            for i in 0..=sub {
                let u = i as f32 / sub as f32;
                let p = self.eval(u, v);
                grid.push((p[0], p[1], u, v));
            }
        }

        // Precompute triangles with bounding boxes
        struct Tri {
            ax: f32, ay: f32, au: f32, av: f32,
            bx: f32, by: f32, bu: f32, bv: f32,
            cx: f32, cy: f32, cu: f32, cv: f32,
            inv_denom: f32,
            min_x: i32, max_x: i32,
            min_y: i32, max_y: i32,
        }

        let make_tri = |a: (f32, f32, f32, f32), b: (f32, f32, f32, f32), c: (f32, f32, f32, f32)| -> Option<Tri> {
            let denom = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
            if denom.abs() < 1e-4 {
                return None;
            }
            Some(Tri {
                ax: a.0, ay: a.1, au: a.2, av: a.3,
                bx: b.0, by: b.1, bu: b.2, bv: b.3,
                cx: c.0, cy: c.1, cu: c.2, cv: c.3,
                inv_denom: 1.0 / denom,
                min_x: a.0.min(b.0).min(c.0).floor() as i32,
                max_x: a.0.max(b.0).max(c.0).ceil() as i32,
                min_y: a.1.min(b.1).min(c.1).floor() as i32,
                max_y: a.1.max(b.1).max(c.1).ceil() as i32,
            })
        };

        let mut tris = Vec::with_capacity(sub * sub * 2);
        for j in 0..sub {
            for i in 0..sub {
                let v00 = grid[j * verts_per_row + i];
                let v10 = grid[j * verts_per_row + i + 1];
                let v01 = grid[(j + 1) * verts_per_row + i];
                let v11 = grid[(j + 1) * verts_per_row + i + 1];
                if let Some(t) = make_tri(v00, v10, v11) {
                    tris.push(t);
                }
                if let Some(t) = make_tri(v00, v11, v01) {
                    tris.push(t);
                }
            }
        }

        let dw = dst.width as usize;
        let dh = dst.height as usize;
        let sw_m1 = (self.pixels.width.saturating_sub(1)) as f32;
        let sh_m1 = (self.pixels.height.saturating_sub(1)) as f32;
        let src_pixels = &self.pixels;

        dst.data
            .par_chunks_exact_mut(dw * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let yi = y as i32;
                let py = y as f32 + 0.5;
                for t in &tris {
                    if yi < t.min_y || yi > t.max_y {
                        continue;
                    }
                    let x0 = t.min_x.clamp(0, dw as i32 - 1);
                    let x1 = t.max_x.clamp(0, dw as i32 - 1);
                    for x in x0..=x1 {
                        let px = x as f32 + 0.5;
                        let w0 = ((t.by - t.cy) * (px - t.cx) + (t.cx - t.bx) * (py - t.cy)) * t.inv_denom;
                        if w0 < -0.002 {
                            continue;
                        }
                        let w1 = ((t.cy - t.ay) * (px - t.cx) + (t.ax - t.cx) * (py - t.cy)) * t.inv_denom;
                        if w1 < -0.002 {
                            continue;
                        }
                        let w2 = 1.0 - w0 - w1;
                        if w2 < -0.002 {
                            continue;
                        }
                        let u = (w0 * t.au + w1 * t.bu + w2 * t.cu).clamp(0.0, 1.0);
                        let v = (w0 * t.av + w1 * t.bv + w2 * t.cv).clamp(0.0, 1.0);
                        let sample = src_pixels.sample_bilinear(u * sw_m1, v * sh_m1);
                        if sample[3] > 0 {
                            let idx = x as usize * 4;
                            let cur = [row[idx], row[idx + 1], row[idx + 2], row[idx + 3]];
                            let out = crate::engine::ColorRgba::over(sample, cur);
                            row[idx..idx + 4].copy_from_slice(&out);
                        }
                    }
                }
            });
        let _ = dh;
    }
}

#[inline]
fn catmull_rom_2d(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let t2 = t * t;
    let t3 = t2 * t;
    let eval_axis = |v0: f32, v1: f32, v2: f32, v3: f32| -> f32 {
        0.5 * ((2.0 * v1)
            + (-v0 + v2) * t
            + (2.0 * v0 - 5.0 * v1 + 4.0 * v2 - v3) * t2
            + (-v0 + 3.0 * v1 - 3.0 * v2 + v3) * t3)
    };
    [
        eval_axis(p0[0], p1[0], p2[0], p3[0]),
        eval_axis(p0[1], p1[1], p2[1], p3[1]),
    ]
}
