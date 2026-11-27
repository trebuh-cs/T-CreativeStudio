use rayon::prelude::*;

use super::blend::BlendMode;
use super::layer::Layer;
use super::surface::{IntRect, Surface};

/// Optional floating overlay composited temporarily above a target layer (used for live previews,
/// interactive shapes, text, curves, gradients, Move Selected Pixels, and Adjustment/Effect previews).
#[derive(Clone)]
pub struct FloatingOverlay {
    /// Layer index that this overlay either replaces or composites directly above.
    pub target_layer_index: usize,
    /// If true, replaces the target layer's surface during compositing (ideal for Adjustments/Effects preview).
    pub replace_layer: bool,
    pub surface: Surface,
}

pub struct Compositor;

impl Compositor {
    /// Multi-threaded full or dirty-rect layer compositor using `rayon`.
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

        // Collect visible layer references + optional overlay into a tight slice for inner loop speed
        let mut passes: Vec<PassRef<'_>> = Vec::with_capacity(layers.len() + 1);
        for (idx, layer) in layers.iter().enumerate() {
            if !layer.visible || layer.opacity == 0 {
                continue;
            }
            if let Some(ov) = overlay {
                if ov.target_layer_index == idx && ov.replace_layer {
                    passes.push((&ov.surface, layer.blend_mode, layer.opacity));
                    continue;
                }
            }
            passes.push((&layer.surface, layer.blend_mode, layer.opacity));
            if let Some(ov) = overlay {
                if ov.target_layer_index == idx && !ov.replace_layer {
                    passes.push((&ov.surface, BlendMode::Normal, 255));
                }
            }
        }

        if passes.is_empty() {
            let row_bytes = width * 4;
            let slice_start = y0 * row_bytes;
            let slice_end = y1 * row_bytes;
            out.data[slice_start..slice_end]
                .par_chunks_exact_mut(row_bytes)
                .for_each(|row| {
                    row[x0 * 4..x1 * 4].fill(0);
                });
            return;
        }

        let row_bytes = width * 4;
        let slice_start = y0 * row_bytes;
        let slice_end = y1 * row_bytes;
        let total_pixels = (x1 - x0) * (y1 - y0);

        // Use parallel rayon rows for larger regions, single-threaded for tiny brush dirty rects to avoid thread-pool overhead
        if total_pixels >= 16_384 {
            out.data[slice_start..slice_end]
                .par_chunks_exact_mut(row_bytes)
                .enumerate()
                .for_each(|(dy, out_row)| {
                    let y = y0 + dy;
                    Self::composite_row(y, x0, x1, width, &passes, out_row);
                });
        } else {
            for (dy, out_row) in out.data[slice_start..slice_end]
                .chunks_exact_mut(row_bytes)
                .enumerate()
            {
                let y = y0 + dy;
                Self::composite_row(y, x0, x1, width, &passes, out_row);
            }
        }
    }

    #[inline]
    fn composite_row(
        y: usize,
        x0: usize,
        x1: usize,
        width: usize,
        passes: &[PassRef<'_>],
        out_row: &mut [u8],
    ) {
        let row_offset = y * width * 4;

        // First pass initializes output directly
        let (first_surf, _, first_opacity) = passes[0];
        if first_opacity == 255 {
            out_row[x0 * 4..x1 * 4]
                .copy_from_slice(&first_surf.data[row_offset + x0 * 4..row_offset + x1 * 4]);
        } else {
            let op = first_opacity as u32;
            for x in x0..x1 {
                let i = x * 4;
                let si = row_offset + i;
                out_row[i] = first_surf.data[si];
                out_row[i + 1] = first_surf.data[si + 1];
                out_row[i + 2] = first_surf.data[si + 2];
                out_row[i + 3] = ((first_surf.data[si + 3] as u32 * op + 127) / 255) as u8;
            }
        }

        // Subsequent passes blend over output
        for &(surf, mode, opacity) in &passes[1..] {
            let src_row = &surf.data[row_offset..row_offset + width * 4];
            for x in x0..x1 {
                let i = x * 4;
                let sa = src_row[i + 3];
                if sa == 0 {
                    continue;
                }
                let src = [src_row[i], src_row[i + 1], src_row[i + 2], sa];
                let dst = [out_row[i], out_row[i + 1], out_row[i + 2], out_row[i + 3]];
                let res = mode.composite(dst, src, opacity);
                out_row[i] = res[0];
                out_row[i + 1] = res[1];
                out_row[i + 2] = res[2];
                out_row[i + 3] = res[3];
            }
        }
    }

    /// Flatten all visible layers into a fresh Surface.
    pub fn flatten(layers: &[Layer], width: u32, height: u32) -> Surface {
        let mut out = Surface::new(width, height);
        Self::composite_region(layers, &mut out, IntRect::from_size(width, height), None);
        out
    }
}

type PassRef<'a> = (&'a Surface, BlendMode, u8);
