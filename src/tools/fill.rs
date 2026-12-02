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
#[allow(dead_code)]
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

/// Smart Paint Bucket fill (Clip Studio / Procreate style):
/// Samples from `sample_surface` (e.g. composite / reference line-art layer) while filling `target_surface`,
/// with optional `close_gap_px` (stops leaks through tiny line gaps!) and `expand_px` (kills white AA halos!).
#[allow(clippy::too_many_arguments)]
pub fn paint_bucket_fill_smart(
    target_surface: &mut Surface,
    sample_surface: &Surface,
    selection: &Selection,
    seed_x: u32,
    seed_y: u32,
    fill_color: ColorRgba,
    tolerance: f32,
    mode: FloodMode,
    alpha_blending: bool,
    close_gap_px: u32,
    expand_px: u32,
) -> IntRect {
    let w = sample_surface.width as usize;
    let h = sample_surface.height as usize;
    if seed_x >= sample_surface.width || seed_y >= sample_surface.height {
        return IntRect::default();
    }

    let mut mask = if close_gap_px > 0 && mode == FloodMode::Contiguous {
        // Mark all non-matching barrier pixels, dilate barriers by `close_gap_px` to seal tiny line openings,
        // flood the sealed interior, then expand back by `close_gap_px` so edges kiss the real ink lines!
        let seed_px = sample_surface.get_pixel(seed_x, seed_y);
        let mut barrier = vec![0u8; w * h];
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                if ColorRgba::paintnet_distance(sample_surface.get_pixel(x as u32, y as u32), seed_px) > tolerance {
                    barrier[row + x] = 255;
                }
            }
        }
        let r = close_gap_px.min(6) as i32;
        let mut dilated = barrier.clone();
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if barrier[y as usize * w + x as usize] != 0 {
                    for dy in -r..=r {
                        let ny = y + dy;
                        if ny < 0 || ny >= h as i32 { continue; }
                        let nrow = ny as usize * w;
                        for dx in -r..=r {
                            let nx = x + dx;
                            if nx >= 0 && nx < w as i32 && dx * dx + dy * dy <= r * r {
                                dilated[nrow + nx as usize] = 255;
                            }
                        }
                    }
                }
            }
        }
        // Flood non-barrier region starting from seed (clear seed pixel itself if dilated covered it)
        let mut flooded = vec![0u8; w * h];
        if dilated[seed_y as usize * w + seed_x as usize] == 0 {
            let mut stack = vec![(seed_x as usize, seed_y as usize)];
            while let Some((sx, sy)) = stack.pop() {
                let idx = sy * w + sx;
                if flooded[idx] != 0 || dilated[idx] != 0 { continue; }
                if !selection.contains(sx as u32, sy as u32) { continue; }
                flooded[idx] = 255;
                if sx > 0 { stack.push((sx - 1, sy)); }
                if sx + 1 < w { stack.push((sx + 1, sy)); }
                if sy > 0 { stack.push((sx, sy - 1)); }
                if sy + 1 < h { stack.push((sx, sy + 1)); }
            }
            // Recover boundary band inside real non-barrier pixels
            dilate_mask(&mut flooded, w, h, close_gap_px.min(6));
            for i in 0..flooded.len() {
                if barrier[i] != 0 {
                    flooded[i] = 0;
                }
            }
            flooded
        } else {
            compute_flood_mask(sample_surface, seed_x, seed_y, tolerance, mode, Some(selection))
        }
    } else {
        compute_flood_mask(sample_surface, seed_x, seed_y, tolerance, mode, Some(selection))
    };

    if expand_px > 0 {
        dilate_mask(&mut mask, w, h, expand_px.min(4));
    }

    paint_mask_with_pattern(target_surface, selection, &mask, fill_color, fill_color, super::FillPattern::Solid, alpha_blending)
}

/// Smart Paint Bucket with Paint.NET Fill Patterns (Solid, Hatch, Crosshatch, Checkerboard, Polka Dots)!
#[allow(clippy::too_many_arguments)]
pub fn paint_bucket_fill_patterned(
    target_surface: &mut Surface,
    sample_surface: &Surface,
    selection: &Selection,
    seed_x: u32,
    seed_y: u32,
    primary_color: ColorRgba,
    secondary_color: ColorRgba,
    pattern: super::FillPattern,
    tolerance: f32,
    flood_mode: FloodMode,
    alpha_blending: bool,
    close_gap_px: u32,
    expand_px: u32,
) -> IntRect {
    if pattern == super::FillPattern::Solid {
        return paint_bucket_fill_smart(
            target_surface,
            sample_surface,
            selection,
            seed_x,
            seed_y,
            primary_color,
            tolerance,
            flood_mode,
            alpha_blending,
            close_gap_px,
            expand_px,
        );
    }
    let w = sample_surface.width as usize;
    let h = sample_surface.height as usize;
    if seed_x >= sample_surface.width || seed_y >= sample_surface.height {
        return IntRect::default();
    }
    if !selection.contains(seed_x, seed_y) {
        return IntRect::default();
    }
    let mut mask = compute_flood_mask(
        sample_surface,
        seed_x,
        seed_y,
        tolerance,
        flood_mode,
        Some(selection),
    );
    if expand_px > 0 {
        dilate_mask(&mut mask, w, h, expand_px.min(4));
    }
    paint_mask_with_pattern(
        target_surface,
        selection,
        &mask,
        primary_color,
        secondary_color,
        pattern,
        alpha_blending,
    )
}

fn paint_mask_with_pattern(
    target_surface: &mut Surface,
    selection: &Selection,
    mask: &[u8],
    primary: ColorRgba,
    secondary: ColorRgba,
    pattern: super::FillPattern,
    alpha_blending: bool,
) -> IntRect {
    let w = target_surface.width as usize;
    let mut min_x = target_surface.width;
    let mut min_y = target_surface.height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut changed = false;

    for y in 0..target_surface.height {
        let row = y as usize * w;
        for x in 0..target_surface.width {
            if mask[row + x as usize] > 0 && selection.contains(x, y) {
                changed = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                let px = pattern.pick_color(x, y, primary, secondary).to_array();
                if alpha_blending {
                    target_surface.blend_pixel(x, y, px);
                } else {
                    target_surface.set_pixel(x, y, px);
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

fn dilate_mask(mask: &mut [u8], w: usize, h: usize, radius: u32) {
    let r = radius as i32;
    if r <= 0 {
        return;
    }
    let src = mask.to_vec();
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            if src[y as usize * w + x as usize] != 0 {
                for dy in -r..=r {
                    let ny = y + dy;
                    if ny < 0 || ny >= h as i32 { continue; }
                    let nrow = ny as usize * w;
                    for dx in -r..=r {
                        let nx = x + dx;
                        if nx >= 0 && nx < w as i32 && dx * dx + dy * dy <= r * r {
                            mask[nrow + nx as usize] = 255;
                        }
                    }
                }
            }
        }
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
