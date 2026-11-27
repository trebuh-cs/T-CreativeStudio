use crate::engine::{ColorRgba, IntRect, Selection, SelectionCombineMode, Surface};

use super::FloodMode;

/// Fast iterative scanline flood mask generator used by both Paint Bucket and Magic Wand.
pub fn compute_flood_mask(
    surface: &Surface,
    seed_x: u32,
    seed_y: u32,
    tolerance: f32,
    mode: FloodMode,
    clip_selection: Option<&Selection>,
) -> Vec<u8> {
    let w = surface.width as usize;
    let h = surface.height as usize;
    let mut mask = vec![0u8; w * h];
    if seed_x >= surface.width || seed_y >= surface.height {
        return mask;
    }
    if let Some(sel) = clip_selection {
        if !sel.contains(seed_x, seed_y) {
            return mask;
        }
    }

    let seed_px = surface.get_pixel(seed_x, seed_y);

    if mode == FloodMode::Global {
        for y in 0..surface.height {
            let row = y as usize * w;
            for x in 0..surface.width {
                if let Some(sel) = clip_selection {
                    if !sel.contains(x, y) {
                        continue;
                    }
                }
                if ColorRgba::paintnet_distance(surface.get_pixel(x, y), seed_px) <= tolerance {
                    mask[row + x as usize] = 255;
                }
            }
        }
        return mask;
    }

    // Contiguous scanline flood fill (no recursion, blazingly fast!)
    let mut stack: Vec<(usize, usize)> = Vec::with_capacity(1024);
    stack.push((seed_x as usize, seed_y as usize));

    let matches = |x: usize, y: usize, mask: &[u8]| -> bool {
        let idx = y * w + x;
        if mask[idx] != 0 {
            return false;
        }
        if let Some(sel) = clip_selection {
            if !sel.contains(x as u32, y as u32) {
                return false;
            }
        }
        let px = surface.get_pixel(x as u32, y as u32);
        ColorRgba::paintnet_distance(px, seed_px) <= tolerance
    };

    while let Some((sx, sy)) = stack.pop() {
        if !matches(sx, sy, &mask) {
            continue;
        }
        let mut xl = sx;
        while xl > 0 && matches(xl - 1, sy, &mask) {
            xl -= 1;
        }
        let mut xr = sx;
        while xr + 1 < w && matches(xr + 1, sy, &mask) {
            xr += 1;
        }

        let row = sy * w;
        mask[row + xl..=row + xr].fill(255);

        // Scan row above & below
        for &ny in [sy.wrapping_sub(1), sy + 1].iter() {
            if ny >= h {
                continue;
            }
            let mut in_span = false;
            for x in xl..=xr {
                if matches(x, ny, &mask) {
                    if !in_span {
                        stack.push((x, ny));
                        in_span = true;
                    }
                } else {
                    in_span = false;
                }
            }
        }
    }

    mask
}

/// Paint Bucket fill operation on `surface` honoring `selection`.
pub fn paint_bucket_fill(
    surface: &mut Surface,
    selection: &Selection,
    seed_x: u32,
    seed_y: u32,
    fill_color: ColorRgba,
    tolerance: f32,
    mode: FloodMode,
    alpha_blending: bool,
) -> IntRect {
    let mask = compute_flood_mask(surface, seed_x, seed_y, tolerance, mode, Some(selection));
    let px = fill_color.to_array();
    let w = surface.width as usize;
    let mut min_x = surface.width;
    let mut min_y = surface.height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut changed = false;

    for y in 0..surface.height {
        let row = y as usize * w;
        for x in 0..surface.width {
            if mask[row + x as usize] > 0 {
                changed = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                if alpha_blending {
                    surface.blend_pixel(x, y, px);
                } else {
                    surface.set_pixel(x, y, px);
                }
            }
        }
    }

    if changed {
        IntRect::new(
            min_x as i32,
            min_y as i32,
            (max_x - min_x + 1) as i32,
            (max_y - min_y + 1) as i32,
        )
    } else {
        IntRect::default()
    }
}

/// Magic Wand selection operation.
pub fn magic_wand_select(
    surface: &Surface,
    selection: &mut Selection,
    seed_x: u32,
    seed_y: u32,
    tolerance: f32,
    flood_mode: FloodMode,
    combine_mode: SelectionCombineMode,
) {
    let mask = compute_flood_mask(surface, seed_x, seed_y, tolerance, flood_mode, None);
    selection.apply_mask(mask, combine_mode);
}
