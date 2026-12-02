use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use super::color::ColorRgba;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct IntRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl IntRect {
    #[inline]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    #[inline]
    pub const fn from_size(w: u32, h: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            w: w as i32,
            h: h as i32,
        }
    }

    #[inline]
    pub fn from_min_max(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        let min_x = x0.min(x1);
        let min_y = y0.min(y1);
        let max_x = x0.max(x1);
        let max_y = y0.max(y1);
        Self {
            x: min_x,
            y: min_y,
            w: (max_x - min_x).max(0),
            h: (max_y - min_y).max(0),
        }
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    #[inline]
    pub fn right(self) -> i32 {
        self.x + self.w
    }

    #[inline]
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }

    #[inline]
    pub fn clamp_to(self, width: u32, height: u32) -> Self {
        let x0 = self.x.clamp(0, width as i32);
        let y0 = self.y.clamp(0, height as i32);
        let x1 = self.right().clamp(0, width as i32);
        let y1 = self.bottom().clamp(0, height as i32);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0),
            h: (y1 - y0).max(0),
        }
    }

    #[inline]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResampleMethod {
    Nearest,
    Bilinear,
    Bicubic,
    Lanczos3,
}

impl ResampleMethod {
    pub const ALL: [Self; 4] = [Self::Nearest, Self::Bilinear, Self::Bicubic, Self::Lanczos3];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Nearest => "Nearest Neighbor (Pixel Art)",
            Self::Bilinear => "Bilinear (Fast)",
            Self::Bicubic => "Bicubic (Smooth)",
            Self::Lanczos3 => "Fant / Lanczos3 (Best Quality)",
        }
    }

    pub fn to_image_filter(self) -> image::imageops::FilterType {
        match self {
            Self::Nearest => image::imageops::FilterType::Nearest,
            Self::Bilinear => image::imageops::FilterType::Triangle,
            Self::Bicubic => image::imageops::FilterType::CatmullRom,
            Self::Lanczos3 => image::imageops::FilterType::Lanczos3,
        }
    }
}

/// High-performance flat RGBA8 raster surface.
#[derive(Clone)]
pub struct Surface {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Surface {
    pub fn new(width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self {
            width: w,
            height: h,
            data: vec![0u8; (w as usize) * (h as usize) * 4],
        }
    }

    pub fn filled(width: u32, height: u32, color: ColorRgba) -> Self {
        let mut s = Self::new(width, height);
        s.fill(color);
        s
    }

    pub fn from_rgba_vec(width: u32, height: u32, data: Vec<u8>) -> Self {
        assert_eq!(data.len(), (width as usize) * (height as usize) * 4);
        Self {
            width,
            height,
            data,
        }
    }

    pub fn from_rgba_image(img: image::RgbaImage) -> Self {
        let (w, h) = img.dimensions();
        Self {
            width: w,
            height: h,
            data: img.into_raw(),
        }
    }

    pub fn to_rgba_image(&self) -> image::RgbaImage {
        image::RgbaImage::from_raw(self.width, self.height, self.data.clone())
            .expect("surface buffer matches dimensions")
    }

    #[inline]
    #[allow(dead_code)]
    pub fn bounds(&self) -> IntRect {
        IntRect::from_size(self.width, self.height)
    }

    #[inline]
    pub fn idx(&self, x: u32, y: u32) -> usize {
        ((y as usize) * (self.width as usize) + (x as usize)) * 4
    }

    #[inline]
    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = self.idx(x, y);
        [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ]
    }

    #[inline]
    pub fn get_pixel_checked(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            None
        } else {
            Some(self.get_pixel(x as u32, y as u32))
        }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: u32, y: u32, px: [u8; 4]) {
        let i = self.idx(x, y);
        self.data[i] = px[0];
        self.data[i + 1] = px[1];
        self.data[i + 2] = px[2];
        self.data[i + 3] = px[3];
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: u32, y: u32, px: [u8; 4]) {
        let i = self.idx(x, y);
        let dst = [
            self.data[i],
            self.data[i + 1],
            self.data[i + 2],
            self.data[i + 3],
        ];
        let out = ColorRgba::over(px, dst);
        self.data[i] = out[0];
        self.data[i + 1] = out[1];
        self.data[i + 2] = out[2];
        self.data[i + 3] = out[3];
    }

    pub fn fill(&mut self, color: ColorRgba) {
        let px = color.to_array();
        self.data.par_chunks_exact_mut(4).for_each(|c| {
            c.copy_from_slice(&px);
        });
    }

    pub fn clear(&mut self) {
        self.data.fill(0);
    }

    pub fn copy_rect(&self, rect: IntRect) -> Surface {
        let r = rect.clamp_to(self.width, self.height);
        if r.is_empty() {
            return Surface::new(1, 1);
        }
        let mut out = Surface::new(r.w as u32, r.h as u32);
        let row_bytes = (r.w as usize) * 4;
        for dy in 0..r.h as u32 {
            let src_start = self.idx(r.x as u32, r.y as u32 + dy);
            let dst_start = out.idx(0, dy);
            out.data[dst_start..dst_start + row_bytes]
                .copy_from_slice(&self.data[src_start..src_start + row_bytes]);
        }
        out
    }

    pub fn blit_overwrite(&mut self, src: &Surface, ox: i32, oy: i32) {
        for sy in 0..src.height as i32 {
            let dy = oy + sy;
            if dy < 0 || dy >= self.height as i32 {
                continue;
            }
            for sx in 0..src.width as i32 {
                let dx = ox + sx;
                if dx < 0 || dx >= self.width as i32 {
                    continue;
                }
                let px = src.get_pixel(sx as u32, sy as u32);
                self.set_pixel(dx as u32, dy as u32, px);
            }
        }
    }

    #[allow(dead_code)]
    pub fn blit_alpha(&mut self, src: &Surface, ox: i32, oy: i32) {
        for sy in 0..src.height as i32 {
            let dy = oy + sy;
            if dy < 0 || dy >= self.height as i32 {
                continue;
            }
            for sx in 0..src.width as i32 {
                let dx = ox + sx;
                if dx < 0 || dx >= self.width as i32 {
                    continue;
                }
                let px = src.get_pixel(sx as u32, sy as u32);
                if px[3] > 0 {
                    self.blend_pixel(dx as u32, dy as u32, px);
                }
            }
        }
    }

    pub fn resize(&self, new_w: u32, new_h: u32, method: ResampleMethod) -> Surface {
        let w = new_w.max(1);
        let h = new_h.max(1);
        let img = self.to_rgba_image();
        let resized = image::imageops::resize(&img, w, h, method.to_image_filter());
        Surface::from_rgba_image(resized)
    }

    pub fn resize_canvas(&self, new_w: u32, new_h: u32, offset_x: i32, offset_y: i32, fill: ColorRgba) -> Surface {
        let mut out = Surface::filled(new_w.max(1), new_h.max(1), fill);
        out.blit_overwrite(self, offset_x, offset_y);
        out
    }

    pub fn flip_horizontal(&mut self) {
        let w = self.width as usize;
        let row_bytes = w * 4;
        self.data.par_chunks_exact_mut(row_bytes).for_each(|row| {
            for x in 0..(w / 2) {
                let l = x * 4;
                let r = (w - 1 - x) * 4;
                for c in 0..4 {
                    row.swap(l + c, r + c);
                }
            }
        });
    }

    pub fn flip_vertical(&mut self) {
        let row_bytes = (self.width as usize) * 4;
        let h = self.height as usize;
        for y in 0..(h / 2) {
            let top = y * row_bytes;
            let bot = (h - 1 - y) * row_bytes;
            let (first, second) = self.data.split_at_mut(bot);
            first[top..top + row_bytes].swap_with_slice(&mut second[..row_bytes]);
        }
    }

    pub fn rotate_90_cw(&self) -> Surface {
        let mut out = Surface::new(self.height, self.width);
        let w = self.width;
        let h = self.height;
        for y in 0..h {
            for x in 0..w {
                out.set_pixel(h - 1 - y, x, self.get_pixel(x, y));
            }
        }
        out
    }

    pub fn rotate_90_ccw(&self) -> Surface {
        let mut out = Surface::new(self.height, self.width);
        let w = self.width;
        let h = self.height;
        for y in 0..h {
            for x in 0..w {
                out.set_pixel(y, w - 1 - x, self.get_pixel(x, y));
            }
        }
        out
    }

    pub fn rotate_180(&self) -> Surface {
        let mut out = self.clone();
        out.flip_horizontal();
        out.flip_vertical();
        out
    }

    /// Generate a fast thumbnail for layer/document UI strips (max_dim x max_dim maintaining aspect ratio).
    pub fn make_thumbnail(&self, max_dim: u32) -> Surface {
        let max_dim = max_dim.max(1);
        let scale = (max_dim as f32 / self.width.max(self.height) as f32).min(1.0);
        let tw = ((self.width as f32 * scale).round() as u32).max(1);
        let th = ((self.height as f32 * scale).round() as u32).max(1);
        let mut out = Surface::new(tw, th);
        for y in 0..th {
            let sy = ((y as u64 * self.height as u64) / th as u64) as u32;
            for x in 0..tw {
                let sx = ((x as u64 * self.width as u64) / tw as u64) as u32;
                out.set_pixel(x, y, self.get_pixel(sx, sy));
            }
        }
        out
    }

    /// Nearest-neighbor (pixelated) sample at floating-point canvas coordinate (returns transparent outside bounds).
    #[inline]
    pub fn sample_nearest(&self, fx: f32, fy: f32) -> [u8; 4] {
        let x = fx.round() as i32;
        let y = fy.round() as i32;
        self.get_pixel_checked(x, y).unwrap_or([0, 0, 0, 0])
    }

    /// Bilinear sample at floating-point canvas coordinate (returns transparent outside bounds).
    #[inline]
    pub fn sample_bilinear(&self, fx: f32, fy: f32) -> [u8; 4] {
        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;

        let p00 = self.get_pixel_checked(x0, y0).unwrap_or([0, 0, 0, 0]);
        let p10 = self.get_pixel_checked(x0 + 1, y0).unwrap_or([0, 0, 0, 0]);
        let p01 = self.get_pixel_checked(x0, y0 + 1).unwrap_or([0, 0, 0, 0]);
        let p11 = self.get_pixel_checked(x0 + 1, y0 + 1).unwrap_or([0, 0, 0, 0]);

        let w00 = (1.0 - tx) * (1.0 - ty);
        let w10 = tx * (1.0 - ty);
        let w01 = (1.0 - tx) * ty;
        let w11 = tx * ty;

        let a = p00[3] as f32 * w00 + p10[3] as f32 * w10 + p01[3] as f32 * w01 + p11[3] as f32 * w11;
        if a < 0.5 {
            return [0, 0, 0, 0];
        }
        // Premultiplied interpolation avoids dark fringes on transparent edges
        let pa00 = p00[3] as f32 * w00;
        let pa10 = p10[3] as f32 * w10;
        let pa01 = p01[3] as f32 * w01;
        let pa11 = p11[3] as f32 * w11;
        let r = (p00[0] as f32 * pa00 + p10[0] as f32 * pa10 + p01[0] as f32 * pa01 + p11[0] as f32 * pa11) / a;
        let g = (p00[1] as f32 * pa00 + p10[1] as f32 * pa10 + p01[1] as f32 * pa01 + p11[1] as f32 * pa11) / a;
        let b = (p00[2] as f32 * pa00 + p10[2] as f32 * pa10 + p01[2] as f32 * pa01 + p11[2] as f32 * pa11) / a;
        [
            r.round().clamp(0.0, 255.0) as u8,
            g.round().clamp(0.0, 255.0) as u8,
            b.round().clamp(0.0, 255.0) as u8,
            a.round().clamp(0.0, 255.0) as u8,
        ]
    }
}
