use super::styles::{blur_alpha_channel, dilate_alpha, erode_alpha};
use super::surface::IntRect;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionCombineMode {
    #[default]
    Replace,
    Add,
    Subtract,
    Intersect,
    Invert,
}

impl SelectionCombineMode {
    pub const ALL: [Self; 5] = [
        Self::Replace,
        Self::Add,
        Self::Subtract,
        Self::Intersect,
        Self::Invert,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Replace => "Replace",
            Self::Add => "Add (Union)",
            Self::Subtract => "Subtract (Exclude)",
            Self::Intersect => "Intersect",
            Self::Invert => "Invert (XOR)",
        }
    }
}

/// Arbitrary-shape soft 8-bit pixel selection mask (0..=255) supporting Feather, Expand, Contract, Smooth, and Border!
#[derive(Clone)]
pub struct Selection {
    pub width: u32,
    pub height: u32,
    /// `None` means no active selection (entire canvas is editable at alpha 255).
    /// `Some(mask)` has length `width * height`, where 0..=255 is selection opacity/feather weight.
    pub mask: Option<Vec<u8>>,
    /// Tight bounding box of selected pixels (`mask > 0`).
    pub bounds: Option<IntRect>,
    /// Precomputed horizontal/vertical boundary edge segments in canvas pixel coords `((x0,y0),(x1,y1))`.
    pub outline_segments: Vec<((f32, f32), (f32, f32))>,
}

impl Selection {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            mask: None,
            bounds: None,
            outline_segments: Vec::new(),
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.mask.is_some()
    }

    /// Soft 8-bit selection weight (255 when no selection is active).
    #[inline]
    pub fn alpha_at(&self, x: u32, y: u32) -> u8 {
        match &self.mask {
            None => 255,
            Some(m) => {
                if x >= self.width || y >= self.height {
                    return 0;
                }
                m[(y as usize) * (self.width as usize) + (x as usize)]
            }
        }
    }

    #[inline]
    pub fn contains(&self, x: u32, y: u32) -> bool {
        self.alpha_at(x, y) > 0
    }

    pub fn clear(&mut self) {
        self.mask = None;
        self.bounds = None;
        self.outline_segments.clear();
    }

    pub fn resize_empty(&mut self, width: u32, height: u32) {
        self.width = width;
        self.height = height;
        self.clear();
    }

    pub fn select_all(&mut self) {
        let len = (self.width as usize) * (self.height as usize);
        self.mask = Some(vec![255u8; len]);
        self.recompute_cache();
    }

    pub fn invert(&mut self) {
        let len = (self.width as usize) * (self.height as usize);
        match &mut self.mask {
            None => {
                self.mask = Some(vec![255u8; len]);
            }
            Some(m) => {
                for v in m.iter_mut() {
                    *v = 255 - *v;
                }
            }
        }
        self.recompute_cache();
    }

    /// Feature #5: Feather selection edges smoothly with Gaussian blur.
    pub fn feather(&mut self, radius: f32) {
        if let Some(m) = &self.mask {
            let next = blur_alpha_channel(m, self.width as usize, self.height as usize, radius);
            self.mask = Some(next);
            self.recompute_cache();
        }
    }

    /// Feature #5: Expand (delta > 0) or Contract (delta < 0) the selection by `delta` pixels.
    pub fn expand_or_contract(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        if let Some(m) = &self.mask {
            let next = if delta > 0 {
                dilate_alpha(m, self.width as usize, self.height as usize, delta as u32)
            } else {
                erode_alpha(m, self.width as usize, self.height as usize, (-delta) as u32)
            };
            self.mask = Some(next);
            self.recompute_cache();
        }
    }

    /// Feature #5: Smooth jagged selection contours.
    pub fn smooth(&mut self, radius: u32) {
        if radius == 0 {
            return;
        }
        if let Some(m) = &self.mask {
            let blurred = blur_alpha_channel(m, self.width as usize, self.height as usize, radius as f32 * 1.5);
            let next: Vec<u8> = blurred
                .into_iter()
                .map(|v| {
                    // S-curve contrast around 128 keeps crisp anti-aliased edge while smoothing corners
                    let f = ((v as f32 - 128.0) * 3.0 + 128.0).clamp(0.0, 255.0);
                    f.round() as u8
                })
                .collect();
            self.mask = Some(next);
            self.recompute_cache();
        }
    }

    /// Feature #5: Convert selection into a border ring of `width` pixels around its edge.
    pub fn border(&mut self, width: u32) {
        if width == 0 {
            return;
        }
        if let Some(m) = &self.mask {
            let half_out = width.div_ceil(2);
            let half_in = width / 2;
            let outer = dilate_alpha(m, self.width as usize, self.height as usize, half_out);
            let inner = if half_in > 0 {
                erode_alpha(m, self.width as usize, self.height as usize, half_in)
            } else {
                m.clone()
            };
            let next: Vec<u8> = outer
                .iter()
                .zip(inner.iter())
                .map(|(&o, &i)| o.saturating_sub(i))
                .collect();
            self.mask = Some(next);
            self.recompute_cache();
        }
    }

    pub fn apply_mask(&mut self, new_mask: Vec<u8>, mode: SelectionCombineMode) {
        assert_eq!(new_mask.len(), (self.width as usize) * (self.height as usize));
        match mode {
            SelectionCombineMode::Replace => {
                self.mask = Some(new_mask);
            }
            SelectionCombineMode::Add => {
                if let Some(cur) = &mut self.mask {
                    for (c, n) in cur.iter_mut().zip(new_mask.iter()) {
                        *c = (*c).max(*n);
                    }
                } else {
                    self.mask = Some(new_mask);
                }
            }
            SelectionCombineMode::Subtract => {
                if let Some(cur) = &mut self.mask {
                    for (c, n) in cur.iter_mut().zip(new_mask.iter()) {
                        *c = c.saturating_sub(*n);
                    }
                }
            }
            SelectionCombineMode::Intersect => {
                if let Some(cur) = &mut self.mask {
                    for (c, n) in cur.iter_mut().zip(new_mask.iter()) {
                        *c = (*c).min(*n);
                    }
                } else {
                    self.mask = Some(new_mask);
                }
            }
            SelectionCombineMode::Invert => {
                if let Some(cur) = &mut self.mask {
                    for (c, n) in cur.iter_mut().zip(new_mask.iter()) {
                        let ca = *c > 127;
                        let na = *n > 127;
                        *c = if ca ^ na { 255 } else { 0 };
                    }
                } else {
                    self.mask = Some(new_mask);
                }
            }
        }
        self.recompute_cache();
    }

    pub fn select_rect(&mut self, rect: IntRect, mode: SelectionCombineMode) {
        let r = rect.clamp_to(self.width, self.height);
        let mut mask = vec![0u8; (self.width as usize) * (self.height as usize)];
        if !r.is_empty() {
            let w = self.width as usize;
            for y in r.y as usize..r.bottom() as usize {
                let row = y * w;
                mask[row + r.x as usize..row + r.right() as usize].fill(255);
            }
        }
        self.apply_mask(mask, mode);
    }

    pub fn select_ellipse(&mut self, rect: IntRect, mode: SelectionCombineMode) {
        let mut mask = vec![0u8; (self.width as usize) * (self.height as usize)];
        if !rect.is_empty() {
            let cx = rect.x as f32 + rect.w as f32 * 0.5;
            let cy = rect.y as f32 + rect.h as f32 * 0.5;
            let rx = (rect.w as f32 * 0.5).max(0.5);
            let ry = (rect.h as f32 * 0.5).max(0.5);
            let clamped = rect.clamp_to(self.width, self.height);
            let w = self.width as usize;
            for y in clamped.y..clamped.bottom() {
                let dy = (y as f32 + 0.5 - cy) / ry;
                let dy2 = dy * dy;
                if dy2 > 1.0 {
                    continue;
                }
                for x in clamped.x..clamped.right() {
                    let dx = (x as f32 + 0.5 - cx) / rx;
                    if dx * dx + dy2 <= 1.0 {
                        mask[y as usize * w + x as usize] = 255;
                    }
                }
            }
        }
        self.apply_mask(mask, mode);
    }

    pub fn select_polygon(&mut self, points: &[(f32, f32)], mode: SelectionCombineMode) {
        let mut mask = vec![0u8; (self.width as usize) * (self.height as usize)];
        if points.len() >= 3 {
            let mut min_y = self.height as f32;
            let mut max_y = 0.0f32;
            for &(_, py) in points {
                min_y = min_y.min(py);
                max_y = max_y.max(py);
            }
            let y_start = (min_y.floor() as i32).clamp(0, self.height as i32 - 1);
            let y_end = (max_y.ceil() as i32).clamp(0, self.height as i32 - 1);
            let mut intersections = Vec::with_capacity(32);
            let w = self.width as usize;

            for y in y_start..=y_end {
                let fy = y as f32 + 0.5;
                intersections.clear();
                let n = points.len();
                for i in 0..n {
                    let (x0, y0) = points[i];
                    let (x1, y1) = points[(i + 1) % n];
                    if (y0 <= fy && y1 > fy) || (y1 <= fy && y0 > fy) {
                        let t = (fy - y0) / (y1 - y0);
                        intersections.push(x0 + t * (x1 - x0));
                    }
                }
                intersections.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let mut idx = 0;
                while idx + 1 < intersections.len() {
                    let x0 = (intersections[idx].ceil() as i32).clamp(0, self.width as i32);
                    let x1 = (intersections[idx + 1].floor() as i32 + 1).clamp(0, self.width as i32);
                    if x1 > x0 {
                        let row = y as usize * w;
                        mask[row + x0 as usize..row + x1 as usize].fill(255);
                    }
                    idx += 2;
                }
            }
        }
        self.apply_mask(mask, mode);
    }

    /// Feature #10: Select pixels matching a target color with soft fuzziness ramp (Photoshop Color Range!).
    pub fn select_color_range(
        &mut self,
        src: &super::surface::Surface,
        target_rgb: [u8; 3],
        fuzziness: f32,
        invert: bool,
        mode: SelectionCombineMode,
    ) {
        let fuzz = fuzziness.clamp(1.0, 200.0);
        let soft_band = (fuzz * 0.45).max(4.0);
        let tr = target_rgb[0] as f32;
        let tg = target_rgb[1] as f32;
        let tb = target_rgb[2] as f32;
        let len = (self.width as usize) * (self.height as usize);
        let mut mask = vec![0u8; len];

        for (i, px) in src.data.chunks_exact(4).enumerate() {
            if i >= len {
                break;
            }
            if px[3] == 0 {
                mask[i] = if invert { 255 } else { 0 };
                continue;
            }
            let dr = px[0] as f32 - tr;
            let dg = px[1] as f32 - tg;
            let db = px[2] as f32 - tb;
            // Perceptually weighted Euclidean RGB distance
            let dist = (0.30 * dr * dr + 0.59 * dg * dg + 0.11 * db * db).sqrt() * 1.732;
            let w = if dist <= fuzz * 0.65 {
                1.0
            } else if dist >= fuzz + soft_band {
                0.0
            } else {
                let u = (dist - fuzz * 0.65) / (fuzz * 0.35 + soft_band);
                let s = 1.0 - u.clamp(0.0, 1.0);
                s * s * (3.0 - 2.0 * s)
            };
            let v = (w * 255.0).round().clamp(0.0, 255.0) as u8;
            mask[i] = if invert { 255 - v } else { v };
        }
        self.apply_mask(mask, mode);
    }

    pub fn translate(&mut self, dx: i32, dy: i32) {
        if dx == 0 && dy == 0 {
            return;
        }
        if let Some(old) = &self.mask {
            let w = self.width as i32;
            let h = self.height as i32;
            let mut next = vec![0u8; old.len()];
            for y in 0..h {
                let ny = y + dy;
                if ny < 0 || ny >= h {
                    continue;
                }
                for x in 0..w {
                    let nx = x + dx;
                    if nx < 0 || nx >= w {
                        continue;
                    }
                    let v = old[(y as usize) * (self.width as usize) + (x as usize)];
                    if v > 0 {
                        next[(ny as usize) * (self.width as usize) + (nx as usize)] = v;
                    }
                }
            }
            self.mask = Some(next);
            self.recompute_cache();
        }
    }

    /// Non-destructively set this selection mask by affine-transforming an original selection mask
    /// (powers live 8-handle scaling, rotation & flipping of BOTH `MoveSelection` and `FloatingPixels` marching ants!).
    #[allow(clippy::too_many_arguments)]
    pub fn set_transformed_from_mask(
        &mut self,
        orig_mask: &[u8],
        orig_w: u32,
        orig_h: u32,
        orig_bounds: IntRect,
        center: [f32; 2],
        size: [f32; 2],
        angle: f32,
        flip_h: bool,
        flip_v: bool,
    ) {
        use rayon::prelude::*;
        let w = self.width as usize;
        let h = self.height as usize;
        if w == 0 || h == 0 || orig_bounds.w <= 0 || orig_bounds.h <= 0 {
            self.clear();
            return;
        }
        let half_w = size[0].abs() * 0.5;
        let half_h = size[1].abs() * 0.5;
        if half_w < 0.5 || half_h < 0.5 {
            self.clear();
            return;
        }
        let cos_a = angle.cos();
        let sin_a = angle.sin();
        let inv_sx = orig_bounds.w as f32 / size[0].abs();
        let inv_sy = orig_bounds.h as f32 / size[1].abs();
        let bw = orig_bounds.w as f32;
        let bh = orig_bounds.h as f32;
        let bx = orig_bounds.x as f32;
        let by = orig_bounds.y as f32;
        let ow = orig_w as i32;
        let oh = orig_h as i32;

        let mut next = vec![0u8; w * h];
        next.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            let dy = y as f32 + 0.5 - center[1];
            for (x, dst) in row.iter_mut().enumerate() {
                let dx = x as f32 + 0.5 - center[0];
                let mut lx = dx * cos_a + dy * sin_a;
                let mut ly = -dx * sin_a + dy * cos_a;
                if lx.abs() > half_w || ly.abs() > half_h {
                    continue;
                }
                if flip_h {
                    lx = -lx;
                }
                if flip_v {
                    ly = -ly;
                }
                let sx = (bx + ((lx + half_w) * inv_sx).clamp(0.0, bw - 0.001)).floor() as i32;
                let sy = (by + ((ly + half_h) * inv_sy).clamp(0.0, bh - 0.001)).floor() as i32;
                if sx >= 0 && sy >= 0 && sx < ow && sy < oh {
                    *dst = orig_mask[(sy as usize) * (orig_w as usize) + (sx as usize)];
                }
            }
        });
        self.mask = Some(next);
        self.recompute_cache();
    }

    /// Set this selection mask to an arbitrary rotated/scaled rectangle (powers live marching ants around pasted images!).
    pub fn set_transformed_rect(&mut self, center: [f32; 2], size: [f32; 2], angle: f32) {
        use rayon::prelude::*;
        let w = self.width as usize;
        let h = self.height as usize;
        let half_w = size[0].abs() * 0.5;
        let half_h = size[1].abs() * 0.5;
        if w == 0 || h == 0 || half_w < 0.5 || half_h < 0.5 {
            self.clear();
            return;
        }
        let cos_a = angle.cos();
        let sin_a = angle.sin();
        let mut next = vec![0u8; w * h];
        next.par_chunks_exact_mut(w).enumerate().for_each(|(y, row)| {
            let dy = y as f32 + 0.5 - center[1];
            for (x, dst) in row.iter_mut().enumerate() {
                let dx = x as f32 + 0.5 - center[0];
                let lx = dx * cos_a + dy * sin_a;
                let ly = -dx * sin_a + dy * cos_a;
                if lx.abs() <= half_w && ly.abs() <= half_h {
                    *dst = 255;
                }
            }
        });
        self.mask = Some(next);
        self.recompute_cache();
    }

    pub fn recompute_cache(&mut self) {
        let Some(mask) = &self.mask else {
            self.bounds = None;
            self.outline_segments.clear();
            return;
        };

        let w = self.width as usize;
        let h = self.height as usize;
        let mut min_x = w;
        let mut min_y = h;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        let mut any = false;

        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                if mask[row + x] > 0 {
                    any = true;
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }

        if !any {
            self.mask = None;
            self.bounds = None;
            self.outline_segments.clear();
            return;
        }

        self.bounds = Some(IntRect::new(
            min_x as i32,
            min_y as i32,
            (max_x - min_x + 1) as i32,
            (max_y - min_y + 1) as i32,
        ));

        // Trace crisp marching ants contour at alpha >= 64 threshold (works cleanly for both hard & feathered selections!)
        let thresh = 64u8;
        let is_in = |x: usize, y: usize| mask[y * w + x] >= thresh;
        let mut segments = Vec::with_capacity(256);

        for y in min_y..=max_y {
            let mut x = min_x;
            while x <= max_x {
                let is_top = is_in(x, y) && (y == 0 || !is_in(x, y - 1));
                if is_top {
                    let start = x;
                    while x <= max_x && is_in(x, y) && (y == 0 || !is_in(x, y - 1)) {
                        x += 1;
                    }
                    segments.push(((start as f32, y as f32), (x as f32, y as f32)));
                } else {
                    x += 1;
                }
            }
            let mut x = min_x;
            while x <= max_x {
                let is_bot = is_in(x, y) && (y + 1 == h || !is_in(x, y + 1));
                if is_bot {
                    let start = x;
                    while x <= max_x && is_in(x, y) && (y + 1 == h || !is_in(x, y + 1)) {
                        x += 1;
                    }
                    segments.push(((start as f32, (y + 1) as f32), (x as f32, (y + 1) as f32)));
                } else {
                    x += 1;
                }
            }
        }

        for x in min_x..=max_x {
            let mut y = min_y;
            while y <= max_y {
                let is_left = is_in(x, y) && (x == 0 || !is_in(x - 1, y));
                if is_left {
                    let start = y;
                    while y <= max_y && is_in(x, y) && (x == 0 || !is_in(x - 1, y)) {
                        y += 1;
                    }
                    segments.push(((x as f32, start as f32), (x as f32, y as f32)));
                } else {
                    y += 1;
                }
            }
            let mut y = min_y;
            while y <= max_y {
                let is_right = is_in(x, y) && (x + 1 == w || !is_in(x + 1, y));
                if is_right {
                    let start = y;
                    while y <= max_y && is_in(x, y) && (x + 1 == w || !is_in(x + 1, y)) {
                        y += 1;
                    }
                    segments.push((((x + 1) as f32, start as f32), ((x + 1) as f32, y as f32)));
                } else {
                    y += 1;
                }
            }
        }

        self.outline_segments = segments;
    }
}
