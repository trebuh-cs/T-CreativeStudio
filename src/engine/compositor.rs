use std::collections::HashMap;

use rayon::prelude::*;

use super::blend::BlendMode;
use super::layer::Layer;
use super::surface::{IntRect, Surface};

/// Optional floating overlay composited temporarily above or replacing a target layer.
/// Supports `split_x` for live Split-Screen Before/After comparison in Adjustments & Effects!
#[derive(Clone)]
pub struct FloatingOverlay {
    pub target_layer_index: usize,
    pub replace_layer: bool,
    pub surface: Surface,
    /// When `Some(sx)` (canvas X coordinate), pixels with `x < sx` show original and `x >= sx` show preview!
    pub split_x: Option<f32>,
}

struct PassDesc<'a> {
    surface: &'a Surface,
    alt_before: Option<(&'a Surface, usize)>, // (original_surface, split_x_px)
    mask: Option<&'a [u8]>,
    mode: BlendMode,
    opacity: u8,
    clipped: bool,
}

pub struct Compositor;

impl Compositor {
    /// Multi-threaded full or dirty-rect layer compositor supporting:
    /// - All 14 Blend Modes
    /// - Non-destructive Layer Masks
    /// - Clipping Masks
    /// - Layer Styles (cached)
    /// - Layer Groups (inherited visibility & opacity)
    /// - Split-Screen Before/After live overlay previews!
    pub fn composite_region(
        layers: &[Layer],
        out: &mut Surface,
        region: IntRect,
        overlay: Option<&FloatingOverlay>,
    ) {
        if layers.is_empty() {
            out.clear();
            return;
        }
        let r = region.clamp_to(out.width, out.height);
        if r.is_empty() {
            return;
        }

        let width = out.width as usize;
        let x0 = r.x as usize;
        let x1 = r.right() as usize;
        let y0 = r.y as usize;
        let y1 = r.bottom() as usize;

        // Index group visibility & opacity
        let mut group_info: HashMap<u64, (bool, u8)> = HashMap::new();
        for l in layers {
            if l.is_group() {
                group_info.insert(l.id, (l.visible, l.opacity));
            }
        }

        let mut passes: Vec<PassDesc<'_>> = Vec::with_capacity(layers.len() + 1);
        for (idx, layer) in layers.iter().enumerate() {
            if layer.is_group() || !layer.visible || layer.opacity == 0 {
                continue;
            }
            let mut eff_opacity = layer.opacity;
            if let Some(gid) = layer.group_id {
                if let Some(&(g_vis, g_op)) = group_info.get(&gid) {
                    if !g_vis || g_op == 0 {
                        continue;
                    }
                    eff_opacity = ((eff_opacity as u32 * g_op as u32 + 127) / 255) as u8;
                }
            }
            if eff_opacity == 0 {
                continue;
            }

            let mask_ref = if layer.mask_enabled {
                layer.mask.as_deref()
            } else {
                None
            };
            let base_surf = layer.render_surface();

            if let Some(ov) = overlay {
                if ov.target_layer_index == idx && ov.replace_layer {
                    let alt_before = ov.split_x.map(|sx| (base_surf, sx.round().clamp(0.0, width as f32) as usize));
                    passes.push(PassDesc {
                        surface: &ov.surface,
                        alt_before,
                        mask: mask_ref,
                        mode: layer.blend_mode,
                        opacity: eff_opacity,
                        clipped: layer.clipped,
                    });
                    continue;
                }
            }

            passes.push(PassDesc {
                surface: base_surf,
                alt_before: None,
                mask: mask_ref,
                mode: layer.blend_mode,
                opacity: eff_opacity,
                clipped: layer.clipped,
            });

            if let Some(ov) = overlay {
                if ov.target_layer_index == idx && !ov.replace_layer {
                    passes.push(PassDesc {
                        surface: &ov.surface,
                        alt_before: None,
                        mask: mask_ref,
                        mode: BlendMode::Normal,
                        opacity: 255,
                        clipped: layer.clipped,
                    });
                }
            }
        }

        let row_bytes = width * 4;
        let slice_start = y0 * row_bytes;
        let slice_end = y1 * row_bytes;

        if passes.is_empty() {
            out.data[slice_start..slice_end]
                .par_chunks_exact_mut(row_bytes)
                .for_each(|row| {
                    row[x0 * 4..x1 * 4].fill(0);
                });
            return;
        }

        let total_pixels = (x1 - x0) * (y1 - y0);
        if total_pixels >= 16_384 {
            out.data[slice_start..slice_end]
                .par_chunks_exact_mut(row_bytes)
                .enumerate()
                .for_each(|(dy, out_row)| {
                    Self::composite_row(y0 + dy, x0, x1, width, &passes, out_row);
                });
        } else {
            for (dy, out_row) in out.data[slice_start..slice_end]
                .chunks_exact_mut(row_bytes)
                .enumerate()
            {
                Self::composite_row(y0 + dy, x0, x1, width, &passes, out_row);
            }
        }
    }

    #[inline]
    fn sample_pass_pixel(pass: &PassDesc<'_>, y: usize, x: usize, width: usize) -> [u8; 4] {
        let row_off = y * width * 4;
        let i = row_off + x * 4;
        let surf = if let Some((before, split_px)) = pass.alt_before {
            if x < split_px {
                before
            } else {
                pass.surface
            }
        } else {
            pass.surface
        };
        let mut px = [surf.data[i], surf.data[i + 1], surf.data[i + 2], surf.data[i + 3]];
        if let Some(m) = pass.mask {
            let mv = m[y * width + x] as u32;
            px[3] = ((px[3] as u32 * mv + 127) / 255) as u8;
        }
        px
    }

    #[inline]
    fn composite_row(
        y: usize,
        x0: usize,
        x1: usize,
        width: usize,
        passes: &[PassDesc<'_>],
        out_row: &mut [u8],
    ) {
        let span = x1 - x0;
        let any_clipped = passes.iter().any(|p| p.clipped);
        let mut clip_base_alpha: Vec<u8> = if any_clipped {
            vec![255u8; span]
        } else {
            Vec::new()
        };

        // Fast path when first pass has no mask, no split, no clipping, full opacity
        let first = &passes[0];
        if !any_clipped && first.mask.is_none() && first.alt_before.is_none() && first.opacity == 255 {
            let row_off = y * width * 4;
            out_row[x0 * 4..x1 * 4]
                .copy_from_slice(&first.surface.data[row_off + x0 * 4..row_off + x1 * 4]);
        } else {
            let op = first.opacity as u32;
            for x in x0..x1 {
                let px = Self::sample_pass_pixel(first, y, x, width);
                let a = ((px[3] as u32 * op + 127) / 255) as u8;
                let i = x * 4;
                out_row[i] = px[0];
                out_row[i + 1] = px[1];
                out_row[i + 2] = px[2];
                out_row[i + 3] = a;
                if any_clipped {
                    clip_base_alpha[x - x0] = a;
                }
            }
        }

        // Subsequent passes
        for pass in &passes[1..] {
            let op = pass.opacity;
            let update_clip = any_clipped && !pass.clipped;
            for x in x0..x1 {
                let mut src = Self::sample_pass_pixel(pass, y, x, width);
                if update_clip {
                    clip_base_alpha[x - x0] = ((src[3] as u32 * op as u32 + 127) / 255) as u8;
                }
                if pass.clipped && any_clipped {
                    let ca = clip_base_alpha[x - x0] as u32;
                    if ca == 0 {
                        continue;
                    }
                    src[3] = ((src[3] as u32 * ca + 127) / 255) as u8;
                }
                if src[3] == 0 {
                    continue;
                }
                let i = x * 4;
                let dst = [out_row[i], out_row[i + 1], out_row[i + 2], out_row[i + 3]];
                let res = pass.mode.composite(dst, src, op);
                out_row[i] = res[0];
                out_row[i + 1] = res[1];
                out_row[i + 2] = res[2];
                out_row[i + 3] = res[3];
            }
        }
    }

    /// Flatten all visible layers into a fresh Surface (computing any uncached styles on cloned layers if needed).
    pub fn flatten(layers: &[Layer], width: u32, height: u32) -> Surface {
        let mut out = Surface::new(width, height);
        let needs_style = layers
            .iter()
            .any(|l| l.visible && l.style.is_active() && l.styled_cache.is_none());
        if needs_style {
            let mut cloned = layers.to_vec();
            for l in &mut cloned {
                l.ensure_styled_surface();
            }
            Self::composite_region(&cloned, &mut out, IntRect::from_size(width, height), None);
        } else {
            Self::composite_region(layers, &mut out, IntRect::from_size(width, height), None);
        }
        out
    }
}
