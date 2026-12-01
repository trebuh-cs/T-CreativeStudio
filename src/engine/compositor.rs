use std::collections::HashMap;

use rayon::prelude::*;

use super::blend::BlendMode;
use super::layer::{Layer, LayerKind};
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
    /// - Non-destructive Adjustment Layers (`LayerKind::Adjustment`)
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

        // Index group visibility & opacity
        let mut group_info: HashMap<u64, (bool, u8)> = HashMap::new();
        for l in layers {
            if l.is_group() {
                group_info.insert(l.id, (l.visible, l.opacity));
            }
        }

        // Check if any visible Adjustment Layer is active
        let has_adjustment = layers.iter().any(|l| {
            if !l.is_adjustment() || !l.visible || l.opacity == 0 {
                return false;
            }
            if let Some(gid) = l.group_id {
                if let Some(&(g_vis, g_op)) = group_info.get(&gid) {
                    return g_vis && g_op > 0;
                }
            }
            true
        });

        if !has_adjustment {
            let passes = Self::build_passes(layers, 0..layers.len(), &group_info, overlay, out.width as usize);
            Self::run_passes(&passes, out, r, true);
            return;
        }

        // Segmented path when one or more Non-Destructive Adjustment Layers are present:
        // Composite normal layers in spans, evaluate each Adjustment Layer live over accumulated pixels below!
        let mut seg_start = 0usize;
        let mut is_first_segment = true;

        for (idx, layer) in layers.iter().enumerate() {
            if !layer.is_adjustment() {
                continue;
            }

            // Flush preceding regular layers
            if seg_start < idx {
                let passes = Self::build_passes(layers, seg_start..idx, &group_info, overlay, out.width as usize);
                if !passes.is_empty() || is_first_segment {
                    Self::run_passes(&passes, out, r, is_first_segment);
                    is_first_segment = false;
                }
            } else if is_first_segment {
                Self::clear_region(out, r);
                is_first_segment = false;
            }

            // Evaluate Adjustment Layer if visible
            if let Some(eff_opacity) = Self::effective_opacity(layer, &group_info) {
                if let LayerKind::Adjustment(cfg) = &layer.kind {
                    let mask_ref = if layer.mask_enabled {
                        layer.mask.as_deref()
                    } else {
                        None
                    };
                    let split_px = overlay.and_then(|ov| {
                        if ov.target_layer_index == idx && ov.replace_layer {
                            ov.split_x.map(|sx| sx.round().clamp(0.0, out.width as f32) as usize)
                        } else {
                            None
                        }
                    });
                    // Apply adjustment to the dirty region sub-surface (fast!) or full canvas if full dirty
                    let adjusted_sub = if let Some(ov) = overlay.filter(|o| o.target_layer_index == idx && o.replace_layer) {
                        ov.surface.copy_rect(r)
                    } else if r.x == 0 && r.y == 0 && r.w == out.width as i32 && r.h == out.height as i32 {
                        let empty_sel = super::selection::Selection::new(out.width, out.height);
                        cfg.apply(out, &empty_sel, super::color::ColorRgba::BLACK, super::color::ColorRgba::WHITE)
                    } else {
                        let sub = out.copy_rect(r);
                        let empty_sel = super::selection::Selection::new(sub.width, sub.height);
                        cfg.apply(&sub, &empty_sel, super::color::ColorRgba::BLACK, super::color::ColorRgba::WHITE)
                    };

                    // Optional clipping base layer right below this adjustment
                    let clip_base = if layer.clipped {
                        layers[..idx].iter().rev().find(|l| !l.is_group() && !l.is_adjustment() && l.visible)
                    } else {
                        None
                    };

                    Self::blend_adjustment_region(
                        out,
                        &adjusted_sub,
                        r,
                        layer.blend_mode,
                        eff_opacity,
                        mask_ref,
                        clip_base,
                        split_px,
                    );
                }
            }

            seg_start = idx + 1;
        }

        // Flush remaining regular layers above the last Adjustment Layer
        if seg_start < layers.len() {
            let passes = Self::build_passes(layers, seg_start..layers.len(), &group_info, overlay, out.width as usize);
            if !passes.is_empty() || is_first_segment {
                Self::run_passes(&passes, out, r, is_first_segment);
            }
        }
    }

    fn effective_opacity(layer: &Layer, group_info: &HashMap<u64, (bool, u8)>) -> Option<u8> {
        if !layer.visible || layer.opacity == 0 {
            return None;
        }
        let mut eff = layer.opacity;
        if let Some(gid) = layer.group_id {
            if let Some(&(g_vis, g_op)) = group_info.get(&gid) {
                if !g_vis || g_op == 0 {
                    return None;
                }
                eff = ((eff as u32 * g_op as u32 + 127) / 255) as u8;
            }
        }
        if eff == 0 { None } else { Some(eff) }
    }

    fn build_passes<'a>(
        layers: &'a [Layer],
        range: std::ops::Range<usize>,
        group_info: &HashMap<u64, (bool, u8)>,
        overlay: Option<&'a FloatingOverlay>,
        width: usize,
    ) -> Vec<PassDesc<'a>> {
        let mut passes: Vec<PassDesc<'a>> = Vec::with_capacity(range.len() + 1);
        for idx in range {
            let layer = &layers[idx];
            if layer.is_group() || layer.is_adjustment() {
                continue;
            }
            let Some(eff_opacity) = Self::effective_opacity(layer, group_info) else {
                continue;
            };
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
        passes
    }

    fn clear_region(out: &mut Surface, r: IntRect) {
        let width = out.width as usize;
        let row_bytes = width * 4;
        let x0 = r.x as usize;
        let x1 = r.right() as usize;
        let y0 = r.y as usize;
        let y1 = r.bottom() as usize;
        out.data[y0 * row_bytes..y1 * row_bytes]
            .par_chunks_exact_mut(row_bytes)
            .for_each(|row| {
                row[x0 * 4..x1 * 4].fill(0);
            });
    }

    fn run_passes(passes: &[PassDesc<'_>], out: &mut Surface, r: IntRect, overwrite_base: bool) {
        let width = out.width as usize;
        let x0 = r.x as usize;
        let x1 = r.right() as usize;
        let y0 = r.y as usize;
        let y1 = r.bottom() as usize;
        let row_bytes = width * 4;
        let slice_start = y0 * row_bytes;
        let slice_end = y1 * row_bytes;

        if passes.is_empty() {
            if overwrite_base {
                Self::clear_region(out, r);
            }
            return;
        }

        let total_pixels = (x1 - x0) * (y1 - y0);
        if total_pixels >= 16_384 {
            out.data[slice_start..slice_end]
                .par_chunks_exact_mut(row_bytes)
                .enumerate()
                .for_each(|(dy, out_row)| {
                    Self::composite_row(y0 + dy, x0, x1, width, passes, out_row, overwrite_base);
                });
        } else {
            for (dy, out_row) in out.data[slice_start..slice_end]
                .chunks_exact_mut(row_bytes)
                .enumerate()
            {
                Self::composite_row(y0 + dy, x0, x1, width, passes, out_row, overwrite_base);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn blend_adjustment_region(
        out: &mut Surface,
        adjusted_sub: &Surface,
        r: IntRect,
        mode: BlendMode,
        opacity: u8,
        mask: Option<&[u8]>,
        clip_base: Option<&Layer>,
        split_px: Option<usize>,
    ) {
        let width = out.width as usize;
        let row_bytes = width * 4;
        let x0 = r.x as usize;
        let x1 = r.right() as usize;
        let y0 = r.y as usize;
        let y1 = r.bottom() as usize;
        let sub_w = adjusted_sub.width as usize;
        let clip_surf = clip_base.map(|l| l.render_surface());

        out.data[y0 * row_bytes..y1 * row_bytes]
            .par_chunks_exact_mut(row_bytes)
            .enumerate()
            .for_each(|(dy, out_row)| {
                let y = y0 + dy;
                let sub_row = dy * sub_w * 4;
                for x in x0..x1 {
                    if let Some(sx) = split_px {
                        if x < sx {
                            continue;
                        }
                    }
                    let mut eff_op = opacity as u32;
                    if let Some(m) = mask {
                        eff_op = (eff_op * m[y * width + x] as u32 + 127) / 255;
                    }
                    if let Some(cs) = clip_surf {
                        let ca = cs.data[(y * width + x) * 4 + 3] as u32;
                        eff_op = (eff_op * ca + 127) / 255;
                    }
                    if eff_op == 0 {
                        continue;
                    }
                    let si = sub_row + (x - x0) * 4;
                    let oi = x * 4;
                    let dst = [out_row[oi], out_row[oi + 1], out_row[oi + 2], out_row[oi + 3]];
                    if dst[3] == 0 {
                        continue;
                    }
                    let adj = [
                        adjusted_sub.data[si],
                        adjusted_sub.data[si + 1],
                        adjusted_sub.data[si + 2],
                        dst[3],
                    ];
                    let res = if mode == BlendMode::Normal {
                        let inv = 255 - eff_op;
                        [
                            ((adj[0] as u32 * eff_op + dst[0] as u32 * inv + 127) / 255) as u8,
                            ((adj[1] as u32 * eff_op + dst[1] as u32 * inv + 127) / 255) as u8,
                            ((adj[2] as u32 * eff_op + dst[2] as u32 * inv + 127) / 255) as u8,
                            dst[3],
                        ]
                    } else {
                        mode.composite(dst, adj, eff_op as u8)
                    };
                    out_row[oi..oi + 4].copy_from_slice(&res);
                }
            });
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
        overwrite_base: bool,
    ) {
        let span = x1 - x0;
        let any_clipped = passes.iter().any(|p| p.clipped);
        let mut clip_base_alpha: Vec<u8> = if any_clipped {
            vec![255u8; span]
        } else {
            Vec::new()
        };

        let start_idx = if overwrite_base {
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
            1
        } else {
            0
        };

        for pass in &passes[start_idx..] {
            let op = pass.opacity;
            let update_clip = any_clipped && !pass.clipped;
            // Ultra-fast Normal unmasked/unclipped row fast path (direct copy for opaque pixels, zero inner branches!)
            if !any_clipped
                && pass.mask.is_none()
                && pass.alt_before.is_none()
                && pass.mode == BlendMode::Normal
            {
                let src_row = &pass.surface.data[y * width * 4..];
                if op == 255 {
                    for x in x0..x1 {
                        let i = x * 4;
                        let sa = src_row[i + 3];
                        if sa == 0 {
                            continue;
                        }
                        if sa == 255 {
                            out_row[i..i + 4].copy_from_slice(&src_row[i..i + 4]);
                        } else {
                            let dst = [out_row[i], out_row[i + 1], out_row[i + 2], out_row[i + 3]];
                            let src = [src_row[i], src_row[i + 1], src_row[i + 2], sa];
                            let res = BlendMode::Normal.composite(dst, src, 255);
                            out_row[i..i + 4].copy_from_slice(&res);
                        }
                    }
                } else {
                    for x in x0..x1 {
                        let i = x * 4;
                        let sa = src_row[i + 3];
                        if sa == 0 {
                            continue;
                        }
                        let dst = [out_row[i], out_row[i + 1], out_row[i + 2], out_row[i + 3]];
                        let src = [src_row[i], src_row[i + 1], src_row[i + 2], sa];
                        let res = BlendMode::Normal.composite(dst, src, op);
                        out_row[i..i + 4].copy_from_slice(&res);
                    }
                }
                continue;
            }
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
