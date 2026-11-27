use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);
    pub const BLACK: Self = Self::new(0, 0, 0, 255);
    pub const WHITE: Self = Self::new(255, 255, 255, 255);
    pub const TPX_GREEN: Self = Self::new(10, 249, 42, 255);
    pub const TPX_EMERALD: Self = Self::new(30, 238, 118, 255);
    pub const TPX_MINT: Self = Self::new(73, 236, 193, 255);

    #[inline]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    #[inline]
    pub const fn to_array(self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a]
    }

    #[inline]
    pub const fn from_array(px: [u8; 4]) -> Self {
        Self {
            r: px[0],
            g: px[1],
            b: px[2],
            a: px[3],
        }
    }

    #[inline]
    pub fn to_egui(self) -> egui::Color32 {
        egui::Color32::from_rgba_unmultiplied(self.r, self.g, self.b, self.a)
    }

    #[inline]
    pub fn to_egui_opaque(self) -> egui::Color32 {
        egui::Color32::from_rgb(self.r, self.g, self.b)
    }

    #[inline]
    pub fn luminance(self) -> f32 {
        0.299 * self.r as f32 + 0.587 * self.g as f32 + 0.114 * self.b as f32
    }

    /// Returns (h: 0..360, s: 0..1, v: 0..1)
    pub fn to_hsv(self) -> (f32, f32, f32) {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let delta = max - min;

        let h = if delta < 1e-6 {
            0.0
        } else if (max - r).abs() < 1e-6 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max - g).abs() < 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };

        let s = if max < 1e-6 { 0.0 } else { delta / max };
        (h, s, max)
    }

    pub fn from_hsv(h: f32, s: f32, v: f32, a: u8) -> Self {
        let h = h.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);

        let c = v * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = v - c;

        let (r1, g1, b1) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };

        Self {
            r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            a,
        }
    }

    /// Returns (h: 0..360, s: 0..1, l: 0..1)
    pub fn to_hsl(self) -> (f32, f32, f32) {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = 0.5 * (max + min);
        let delta = max - min;

        if delta < 1e-6 {
            return (0.0, 0.0, l);
        }

        let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-6);
        let h = if (max - r).abs() < 1e-6 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (max - g).abs() < 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        (h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0))
    }

    pub fn from_hsl(h: f32, s: f32, l: f32, a: u8) -> Self {
        let h = h.rem_euclid(360.0);
        let s = s.clamp(0.0, 1.0);
        let l = l.clamp(0.0, 1.0);

        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
        let m = l - c * 0.5;

        let (r1, g1, b1) = if h < 60.0 {
            (c, x, 0.0)
        } else if h < 120.0 {
            (x, c, 0.0)
        } else if h < 180.0 {
            (0.0, c, x)
        } else if h < 240.0 {
            (0.0, x, c)
        } else if h < 300.0 {
            (x, 0.0, c)
        } else {
            (c, 0.0, x)
        };

        Self {
            r: ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            g: ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            b: ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
            a,
        }
    }

    pub fn to_hex(self) -> String {
        if self.a == 255 {
            format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
        } else {
            format!("{:02X}{:02X}{:02X}{:02X}", self.r, self.g, self.b, self.a)
        }
    }

    pub fn from_hex(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::new(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::new(r, g, b, a))
            }
            _ => None,
        }
    }

    /// Standard Porter-Duff Source-Over compositing (straight alpha)
    #[inline]
    pub fn over(src: [u8; 4], dst: [u8; 4]) -> [u8; 4] {
        let sa = src[3] as u32;
        if sa == 0 {
            return dst;
        }
        if sa == 255 {
            return src;
        }
        let da = dst[3] as u32;
        if da == 0 {
            return src;
        }
        let inv_sa = 255 - sa;
        let out_a = sa + (da * inv_sa + 127) / 255;
        if out_a == 0 {
            return [0, 0, 0, 0];
        }
        let da_scaled = (da * inv_sa + 127) / 255;
        let r = (src[0] as u32 * sa + dst[0] as u32 * da_scaled + out_a / 2) / out_a;
        let g = (src[1] as u32 * sa + dst[1] as u32 * da_scaled + out_a / 2) / out_a;
        let b = (src[2] as u32 * sa + dst[2] as u32 * da_scaled + out_a / 2) / out_a;
        [r.min(255) as u8, g.min(255) as u8, b.min(255) as u8, out_a.min(255) as u8]
    }

    /// Color distance normalized to 0..100 for Magic Wand / Paint Bucket tolerance matching (Paint.NET style)
    #[inline]
    pub fn paintnet_distance(a: [u8; 4], b: [u8; 4]) -> f32 {
        let dr = a[0] as f32 - b[0] as f32;
        let dg = a[1] as f32 - b[1] as f32;
        let db = a[2] as f32 - b[2] as f32;
        let da = a[3] as f32 - b[3] as f32;
        let sum = dr * dr + dg * dg + db * db + da * da;
        // Max possible distance is sqrt(4 * 255^2) = 510.0
        (sum.sqrt() / 510.0) * 100.0
    }
}

/// Paint.NET default 32-color palette (plus TPX accent colors in the bottom row!)
pub fn default_palette() -> Vec<ColorRgba> {
    vec![
        // Row 1: Classic rich colors
        ColorRgba::from_rgb(0, 0, 0),
        ColorRgba::from_rgb(64, 64, 64),
        ColorRgba::from_rgb(255, 0, 0),
        ColorRgba::from_rgb(255, 106, 0),
        ColorRgba::from_rgb(255, 216, 0),
        ColorRgba::from_rgb(182, 255, 0),
        ColorRgba::from_rgb(76, 255, 0),
        ColorRgba::from_rgb(0, 255, 33),
        ColorRgba::from_rgb(0, 255, 144),
        ColorRgba::from_rgb(0, 255, 255),
        ColorRgba::from_rgb(0, 148, 255),
        ColorRgba::from_rgb(0, 38, 255),
        ColorRgba::from_rgb(72, 0, 255),
        ColorRgba::from_rgb(178, 0, 255),
        ColorRgba::from_rgb(255, 0, 220),
        ColorRgba::from_rgb(255, 0, 110),
        // Row 2: White, grays, pastels, dark tones & TPX signature colors
        ColorRgba::from_rgb(255, 255, 255),
        ColorRgba::from_rgb(128, 128, 128),
        ColorRgba::from_rgb(127, 0, 0),
        ColorRgba::from_rgb(127, 51, 0),
        ColorRgba::from_rgb(127, 106, 0),
        ColorRgba::from_rgb(91, 127, 0),
        ColorRgba::from_rgb(38, 127, 0),
        ColorRgba::from_rgb(0, 127, 14),
        ColorRgba::from_rgb(0, 127, 70),
        ColorRgba::from_rgb(0, 127, 127),
        ColorRgba::from_rgb(0, 74, 127),
        ColorRgba::from_rgb(0, 19, 127),
        ColorRgba::from_rgb(33, 0, 127),
        ColorRgba::TPX_GREEN,
        ColorRgba::TPX_EMERALD,
        ColorRgba::TPX_MINT,
    ]
}
