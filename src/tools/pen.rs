use crate::engine::{ColorRgba, IntRect, Layer, Selection, SelectionCombineMode, Surface};

use super::brushes::{stroke_layer_segment, StrokeContext};

/// A single anchor node on a Cubic Bézier Vector Path.
/// `handle_in` and `handle_out` are offsets relative to `pos` (`[0.0, 0.0]` for sharp corner vertices).
#[derive(Debug, Clone, Copy)]
pub struct PenNode {
    pub pos: [f32; 2],
    pub handle_in: [f32; 2],
    pub handle_out: [f32; 2],
}

impl PenNode {
    pub fn corner(pos: [f32; 2]) -> Self {
        Self {
            pos,
            handle_in: [0.0, 0.0],
            handle_out: [0.0, 0.0],
        }
    }

    pub fn abs_in(&self) -> [f32; 2] {
        [self.pos[0] + self.handle_in[0], self.pos[1] + self.handle_in[1]]
    }

    pub fn abs_out(&self) -> [f32; 2] {
        [self.pos[0] + self.handle_out[0], self.pos[1] + self.handle_out[1]]
    }
}

/// Feature #4: Interactive Multi-Node Cubic Bézier Vector Pen Path!
#[derive(Debug, Clone, Default)]
pub struct VectorPath {
    pub nodes: Vec<PenNode>,
    pub closed: bool,
    pub selected_node: Option<usize>,
}

impl VectorPath {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn clear(&mut self) {
        self.nodes.clear();
        self.closed = false;
        self.selected_node = None;
    }

    /// Tessellate the cubic Bézier path into a dense polyline suitable for display, filling, selection, or brush stroking.
    pub fn tessellate(&self, steps_per_seg: usize) -> Vec<[f32; 2]> {
        let n = self.nodes.len();
        if n == 0 {
            return Vec::new();
        }
        if n == 1 {
            return vec![self.nodes[0].pos];
        }
        let seg_count = if self.closed { n } else { n - 1 };
        let steps = steps_per_seg.clamp(4, 64);
        let mut pts = Vec::with_capacity(seg_count * steps + 1);
        pts.push(self.nodes[0].pos);

        for s in 0..seg_count {
            let a = &self.nodes[s];
            let b = &self.nodes[(s + 1) % n];
            let p0 = a.pos;
            let p1 = a.abs_out();
            let p2 = b.abs_in();
            let p3 = b.pos;

            let is_line = a.handle_out[0].abs() < 0.01
                && a.handle_out[1].abs() < 0.01
                && b.handle_in[0].abs() < 0.01
                && b.handle_in[1].abs() < 0.01;
            if is_line {
                pts.push(p3);
            } else {
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let u = 1.0 - t;
                    let x = u * u * u * p0[0]
                        + 3.0 * u * u * t * p1[0]
                        + 3.0 * u * t * t * p2[0]
                        + t * t * t * p3[0];
                    let y = u * u * u * p0[1]
                        + 3.0 * u * u * t * p1[1]
                        + 3.0 * u * t * t * p2[1]
                        + t * t * t * p3[1];
                    pts.push([x, y]);
                }
            }
        }
        pts
    }

    /// Stroke the path onto `layer` using ANY active PaintIt brush preset (ink, calligraphy, neon, airbrush, etc.)!
    pub fn stroke_with_brush(
        &self,
        layer: &mut Layer,
        selection: &Selection,
        color: ColorRgba,
        ctx: StrokeContext<'_>,
    ) -> IntRect {
        let pts = self.tessellate(28);
        if pts.len() < 2 {
            return IntRect::default();
        }
        let mut dirty = IntRect::default();
        for w in pts.windows(2) {
            let r = stroke_layer_segment(layer, selection, w[0], w[1], color, ctx);
            dirty = dirty.union(r);
        }
        dirty
    }

    /// Fill the closed (or auto-closed) path with 4x supersampled anti-aliased scanline even-odd rasterization.
    pub fn fill_into(
        &self,
        surface: &mut Surface,
        selection: &Selection,
        color: ColorRgba,
    ) -> IntRect {
        let mut pts = self.tessellate(24);
        if pts.len() < 3 {
            return IntRect::default();
        }
        if !self.closed {
            pts.push(pts[0]);
        }

        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for p in &pts {
            min_x = min_x.min(p[0]);
            min_y = min_y.min(p[1]);
            max_x = max_x.max(p[0]);
            max_y = max_y.max(p[1]);
        }

        let x0 = (min_x.floor() as i32 - 1).clamp(0, surface.width as i32);
        let y0 = (min_y.floor() as i32 - 1).clamp(0, surface.height as i32);
        let x1 = (max_x.ceil() as i32 + 1).clamp(0, surface.width as i32);
        let y1 = (max_y.ceil() as i32 + 1).clamp(0, surface.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return IntRect::default();
        }

        let mut xs = Vec::with_capacity(32);
        let sub_offsets = [0.125f32, 0.375, 0.625, 0.875];
        let span = (x1 - x0) as usize;
        let mut row_cov = vec![0u8; span];

        for y in y0..y1 {
            row_cov.fill(0);
            for &sy_off in &sub_offsets {
                let sy = y as f32 + sy_off;
                xs.clear();
                for w in pts.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if (a[1] <= sy && b[1] > sy) || (b[1] <= sy && a[1] > sy) {
                        let t = (sy - a[1]) / (b[1] - a[1]);
                        xs.push(a[0] + t * (b[0] - a[0]));
                    }
                }
                xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                for pair in xs.chunks_exact(2) {
                    let fx0 = pair[0];
                    let fx1 = pair[1];
                    let ix0 = (fx0.floor() as i32).clamp(x0, x1);
                    let ix1 = (fx1.ceil() as i32).clamp(x0, x1);
                    for x in ix0..ix1 {
                        let cx = x as f32 + 0.5;
                        if cx >= fx0 && cx <= fx1 {
                            row_cov[(x - x0) as usize] += 1;
                        }
                    }
                }
            }

            for dx in 0..span {
                let hits = row_cov[dx];
                if hits == 0 {
                    continue;
                }
                let x = (x0 as usize + dx) as u32;
                let sa = selection.alpha_at(x, y as u32);
                if sa == 0 {
                    continue;
                }
                let cov = hits as f32 * 0.25;
                let a = (color.a as f32 * cov * (sa as f32 / 255.0))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                if a > 0 {
                    surface.blend_pixel(x, y as u32, [color.r, color.g, color.b, a]);
                }
            }
        }
        IntRect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// Convert the vector path into an active marching-ants selection!
    pub fn to_selection(&self, selection: &mut Selection, mode: SelectionCombineMode) {
        let pts: Vec<(f32, f32)> = self.tessellate(24).into_iter().map(|p| (p[0], p[1])).collect();
        if pts.len() >= 3 {
            selection.select_polygon(&pts, mode);
        }
    }
}
