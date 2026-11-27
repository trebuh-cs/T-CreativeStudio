use rayon::prelude::*;

use crate::engine::{ColorRgba, IntRect, Surface};

/// Feature #8: Interactive 4-Corner Perspective / Free-Distort Homography Transform!
#[derive(Clone)]
pub struct PerspectiveTransform {
    pub pixels: Surface,
    /// Destination 4 corners in canvas space: [TL, TR, BR, BL]
    pub corners: [[f32; 2]; 4],
    pub layer_backup: Surface,
    pub layer_index: usize,
}

impl PerspectiveTransform {
    pub fn from_rect(pixels: Surface, bounds: IntRect, layer_backup: Surface, layer_index: usize) -> Self {
        let x0 = bounds.x as f32;
        let y0 = bounds.y as f32;
        let x1 = (bounds.x + bounds.w) as f32;
        let y1 = (bounds.y + bounds.h) as f32;
        Self {
            pixels,
            corners: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
            layer_backup,
            layer_index,
        }
    }

    /// Render the perspective-warped pixels into `dst` using exact inverse projective homography.
    pub fn render_into(&self, dst: &mut Surface) {
        let src_quad = [
            [0.0, 0.0],
            [self.pixels.width as f32, 0.0],
            [self.pixels.width as f32, self.pixels.height as f32],
            [0.0, self.pixels.height as f32],
        ];
        let Some(inv_h) = compute_homography(self.corners, src_quad) else {
            return;
        };

        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for c in &self.corners {
            min_x = min_x.min(c[0]);
            min_y = min_y.min(c[1]);
            max_x = max_x.max(c[0]);
            max_y = max_y.max(c[1]);
        }

        let x0 = (min_x.floor() as i32).clamp(0, dst.width as i32) as usize;
        let y0 = (min_y.floor() as i32).clamp(0, dst.height as i32) as usize;
        let x1 = (max_x.ceil() as i32).clamp(0, dst.width as i32) as usize;
        let y1 = (max_y.ceil() as i32).clamp(0, dst.height as i32) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let w = dst.width as usize;
        let sw = self.pixels.width as f32;
        let sh = self.pixels.height as f32;
        let row_bytes = w * 4;

        dst.data[y0 * row_bytes..y1 * row_bytes]
            .par_chunks_exact_mut(row_bytes)
            .enumerate()
            .for_each(|(dy, out_row)| {
                let py = (y0 + dy) as f32 + 0.5;
                for x in x0..x1 {
                    let px = x as f32 + 0.5;
                    let denom = inv_h[6] * px + inv_h[7] * py + inv_h[8];
                    if denom.abs() < 1e-6 {
                        continue;
                    }
                    let sx = (inv_h[0] * px + inv_h[1] * py + inv_h[2]) / denom;
                    let sy = (inv_h[3] * px + inv_h[4] * py + inv_h[5]) / denom;
                    if sx < -0.5 || sy < -0.5 || sx > sw - 0.5 || sy > sh - 0.5 {
                        continue;
                    }
                    let sampled = self.pixels.sample_bilinear(sx - 0.5, sy - 0.5);
                    if sampled[3] > 0 {
                        let i = x * 4;
                        let cur = [out_row[i], out_row[i + 1], out_row[i + 2], out_row[i + 3]];
                        out_row[i..i + 4].copy_from_slice(&ColorRgba::over(sampled, cur));
                    }
                }
            });
    }
}

/// Compute 3x3 projective homography matrix H mapping 4 source points `src` -> 4 destination points `dst`.
pub fn compute_homography(src: [[f32; 2]; 4], dst: [[f32; 2]; 4]) -> Option<[f32; 9]> {
    // Solve 8x8 linear system A * h = b where h8 = 1.0
    let mut a = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let sx = src[i][0] as f64;
        let sy = src[i][1] as f64;
        let dx = dst[i][0] as f64;
        let dy = dst[i][1] as f64;

        a[2 * i] = [sx, sy, 1.0, 0.0, 0.0, 0.0, -dx * sx, -dx * sy, dx];
        a[2 * i + 1] = [0.0, 0.0, 0.0, sx, sy, 1.0, -dy * sx, -dy * sy, dy];
    }

    // Gaussian elimination with partial pivoting
    for col in 0..8 {
        let mut pivot = col;
        for row in (col + 1)..8 {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if a[pivot][col].abs() < 1e-10 {
            return None;
        }
        a.swap(col, pivot);
        let div = a[col][col];
        for j in col..9 {
            a[col][j] /= div;
        }
        for row in 0..8 {
            if row == col {
                continue;
            }
            let factor = a[row][col];
            for j in col..9 {
                a[row][j] -= factor * a[col][j];
            }
        }
    }

    Some([
        a[0][8] as f32,
        a[1][8] as f32,
        a[2][8] as f32,
        a[3][8] as f32,
        a[4][8] as f32,
        a[5][8] as f32,
        a[6][8] as f32,
        a[7][8] as f32,
        1.0,
    ])
}
