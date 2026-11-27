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

/// Arbitrary-shape pixel selection mask with precomputed outline edges for fast marching-ants rendering.
#[derive(Clone)]
pub struct Selection {
    pub width: u32,
    pub height: u32,
    /// `None` means no active selection (entire canvas is editable).
    /// `Some(mask)` has length `width * height`, where >0 means selected.
    pub mask: Option<Vec<u8>>,
    /// Tight bounding box of selected pixels.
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

    #[inline]
    pub fn contains(&self, x: u32, y: u32) -> bool {
        match &self.mask {
            None => true,
            Some(m) => {
                if x >= self.width || y >= self.height {
                    return false;
                }
                m[(y as usize) * (self.width as usize) + (x as usize)] > 0
            }
        }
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
                // Inverting "nothing" selects all (Paint.NET behavior)
                self.mask = Some(vec![255u8; len]);
            }
            Some(m) => {
                for v in m.iter_mut() {
                    *v = if *v > 0 { 0 } else { 255 };
                }
            }
        }
        self.recompute_cache();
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
                        if *n > 0 {
                            *c = 0;
                        }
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
                        let ca = *c > 0;
                        let na = *n > 0;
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

    /// Translate the selection mask by (dx, dy) integer pixels (used by Move Selection tool).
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

        // Build merged horizontal & vertical outline segments for super fast marching ants!
        let mut segments = Vec::with_capacity(256);

        // Horizontal top/bottom edges (merged along runs)
        for y in min_y..=max_y {
            let row = y * w;
            // Top edges
            let mut x = min_x;
            while x <= max_x {
                let is_top = mask[row + x] > 0 && (y == 0 || mask[(y - 1) * w + x] == 0);
                if is_top {
                    let start = x;
                    while x <= max_x && mask[row + x] > 0 && (y == 0 || mask[(y - 1) * w + x] == 0)
                    {
                        x += 1;
                    }
                    segments.push(((start as f32, y as f32), (x as f32, y as f32)));
                } else {
                    x += 1;
                }
            }
            // Bottom edges
            let mut x = min_x;
            while x <= max_x {
                let is_bot = mask[row + x] > 0 && (y + 1 == h || mask[(y + 1) * w + x] == 0);
                if is_bot {
                    let start = x;
                    while x <= max_x
                        && mask[row + x] > 0
                        && (y + 1 == h || mask[(y + 1) * w + x] == 0)
                    {
                        x += 1;
                    }
                    segments.push(((start as f32, (y + 1) as f32), (x as f32, (y + 1) as f32)));
                } else {
                    x += 1;
                }
            }
        }

        // Vertical left/right edges (merged along runs)
        for x in min_x..=max_x {
            // Left edges
            let mut y = min_y;
            while y <= max_y {
                let is_left = mask[y * w + x] > 0 && (x == 0 || mask[y * w + (x - 1)] == 0);
                if is_left {
                    let start = y;
                    while y <= max_y && mask[y * w + x] > 0 && (x == 0 || mask[y * w + (x - 1)] == 0)
                    {
                        y += 1;
                    }
                    segments.push(((x as f32, start as f32), (x as f32, y as f32)));
                } else {
                    y += 1;
                }
            }
            // Right edges
            let mut y = min_y;
            while y <= max_y {
                let is_right = mask[y * w + x] > 0 && (x + 1 == w || mask[y * w + (x + 1)] == 0);
                if is_right {
                    let start = y;
                    while y <= max_y
                        && mask[y * w + x] > 0
                        && (x + 1 == w || mask[y * w + (x + 1)] == 0)
                    {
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
