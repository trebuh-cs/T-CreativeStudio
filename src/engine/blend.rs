use serde::{Deserialize, Serialize};

/// All 14 classic Paint.NET layer blend modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum BlendMode {
    #[default]
    Normal,
    Multiply,
    Additive,
    ColorBurn,
    ColorDodge,
    Reflect,
    Glow,
    Overlay,
    Difference,
    Negation,
    Lighten,
    Darken,
    Screen,
    Xor,
}

impl BlendMode {
    pub const ALL: [BlendMode; 14] = [
        BlendMode::Normal,
        BlendMode::Multiply,
        BlendMode::Additive,
        BlendMode::ColorBurn,
        BlendMode::ColorDodge,
        BlendMode::Reflect,
        BlendMode::Glow,
        BlendMode::Overlay,
        BlendMode::Difference,
        BlendMode::Negation,
        BlendMode::Lighten,
        BlendMode::Darken,
        BlendMode::Screen,
        BlendMode::Xor,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Multiply => "Multiply",
            Self::Additive => "Additive",
            Self::ColorBurn => "Color Burn",
            Self::ColorDodge => "Color Dodge",
            Self::Reflect => "Reflect",
            Self::Glow => "Glow",
            Self::Overlay => "Overlay",
            Self::Difference => "Difference",
            Self::Negation => "Negation",
            Self::Lighten => "Lighten",
            Self::Darken => "Darken",
            Self::Screen => "Screen",
            Self::Xor => "XOR",
        }
    }

    #[inline(always)]
    fn blend_channel(self, dst: u8, src: u8) -> u8 {
        let a = dst as u32;
        let b = src as u32;
        match self {
            Self::Normal => src,
            Self::Multiply => ((a * b + 127) / 255) as u8,
            Self::Additive => (a + b).min(255) as u8,
            Self::ColorBurn => {
                if b == 0 {
                    0
                } else {
                    255u32.saturating_sub(((255 - a) * 255) / b) as u8
                }
            }
            Self::ColorDodge => {
                if b == 255 {
                    255
                } else {
                    ((a * 255) / (255 - b)).min(255) as u8
                }
            }
            Self::Reflect => {
                if b == 255 {
                    255
                } else {
                    ((a * a) / (255 - b)).min(255) as u8
                }
            }
            Self::Glow => {
                if a == 255 {
                    255
                } else {
                    ((b * b) / (255 - a)).min(255) as u8
                }
            }
            Self::Overlay => {
                if a < 128 {
                    ((2 * a * b + 127) / 255) as u8
                } else {
                    (255 - (2 * (255 - a) * (255 - b) + 127) / 255) as u8
                }
            }
            Self::Difference => a.abs_diff(b) as u8,
            Self::Negation => (255 - (255i32 - a as i32 - b as i32).unsigned_abs()) as u8,
            Self::Lighten => a.max(b) as u8,
            Self::Darken => a.min(b) as u8,
            Self::Screen => (255 - ((255 - a) * (255 - b) + 127) / 255) as u8,
            Self::Xor => dst ^ src,
        }
    }

    /// Composite a source pixel with layer opacity over a destination pixel (straight RGBA8).
    #[inline(always)]
    pub fn composite(self, dst: [u8; 4], src: [u8; 4], opacity: u8) -> [u8; 4] {
        let effective_sa = ((src[3] as u32 * opacity as u32) + 127) / 255;
        if effective_sa == 0 {
            return dst;
        }
        let da = dst[3] as u32;
        if da == 0 {
            return [src[0], src[1], src[2], effective_sa as u8];
        }

        // Fast path for opaque Normal blend
        if self == Self::Normal && effective_sa == 255 {
            return [src[0], src[1], src[2], 255];
        }

        let br = self.blend_channel(dst[0], src[0]) as u32;
        let bg = self.blend_channel(dst[1], src[1]) as u32;
        let bb = self.blend_channel(dst[2], src[2]) as u32;

        // Porter-Duff blending equation:
        // out_rgb * out_a = sa * (1 - da) * src_rgb + (1 - sa) * da * dst_rgb + sa * da * blend(dst, src)
        let inv_sa = 255 - effective_sa;
        let inv_da = 255 - da;
        let out_a_255 = effective_sa * 255 + da * inv_sa; // scaled by 255^2
        if out_a_255 == 0 {
            return [0, 0, 0, 0];
        }

        let w_src = effective_sa * inv_da;
        let w_dst = inv_sa * da;
        let w_bld = effective_sa * da;

        let r = (w_src * src[0] as u32 + w_dst * dst[0] as u32 + w_bld * br + out_a_255 / 2)
            / out_a_255;
        let g = (w_src * src[1] as u32 + w_dst * dst[1] as u32 + w_bld * bg + out_a_255 / 2)
            / out_a_255;
        let b = (w_src * src[2] as u32 + w_dst * dst[2] as u32 + w_bld * bb + out_a_255 / 2)
            / out_a_255;
        let out_a = (out_a_255 + 127) / 255;

        [
            r.min(255) as u8,
            g.min(255) as u8,
            b.min(255) as u8,
            out_a.min(255) as u8,
        ]
    }
}
