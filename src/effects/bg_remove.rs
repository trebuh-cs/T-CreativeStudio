use crate::engine::{styles::blur_alpha_channel, ColorRgba, Surface};

/// Feature #11: Fast One-Click Smart Background Removal!
/// Uses border-connected multi-cluster background modeling + soft anti-aliased alpha matting
/// so logos, portraits, products, and screenshots get clean cutouts in milliseconds (100% offline!).
pub fn remove_background(src: &Surface, tolerance: f32, edge_softness: f32) -> Surface {
    let w = src.width as usize;
    let h = src.height as usize;
    if w < 3 || h < 3 {
        return src.clone();
    }

    // 1. Sample representative border colors from all 4 image edges (simple online clustering)
    let mut clusters: Vec<[f32; 4]> = Vec::new();
    let sample_step = ((w + h) / 200).max(1);
    let mut border_samples = Vec::new();
    for x in (0..w).step_by(sample_step) {
        border_samples.push(src.get_pixel(x as u32, 0));
        border_samples.push(src.get_pixel(x as u32, (h - 1) as u32));
    }
    for y in (0..h).step_by(sample_step) {
        border_samples.push(src.get_pixel(0, y as u32));
        border_samples.push(src.get_pixel((w - 1) as u32, y as u32));
    }

    for px in border_samples {
        if px[3] < 10 {
            continue;
        }
        let mut matched = false;
        for c in &mut clusters {
            let d = ColorRgba::paintnet_distance(
                px,
                [c[0] as u8, c[1] as u8, c[2] as u8, 255],
            );
            if d < 8.0 {
                let n = c[3] + 1.0;
                c[0] = (c[0] * c[3] + px[0] as f32) / n;
                c[1] = (c[1] * c[3] + px[1] as f32) / n;
                c[2] = (c[2] * c[3] + px[2] as f32) / n;
                c[3] = n;
                matched = true;
                break;
            }
        }
        if !matched && clusters.len() < 12 {
            clusters.push([px[0] as f32, px[1] as f32, px[2] as f32, 1.0]);
        }
    }

    if clusters.is_empty() {
        return src.clone();
    }
    // Keep top dominant border clusters
    clusters.sort_by(|a, b| b[3].partial_cmp(&a[3]).unwrap_or(std::cmp::Ordering::Equal));
    clusters.truncate(5);

    let tol = tolerance.clamp(2.0, 75.0);
    let soft_band = (tol * 0.35).max(4.0);

    let min_bg_dist = |px: [u8; 4]| -> f32 {
        if px[3] < 8 {
            return 0.0;
        }
        let mut best = 100.0f32;
        for c in &clusters {
            let d = ColorRgba::paintnet_distance(
                [px[0], px[1], px[2], 255],
                [c[0] as u8, c[1] as u8, c[2] as u8, 255],
            );
            best = best.min(d);
        }
        best
    };

    // 2. Flood-fill from ALL 4 edges through pixels matching the background model (protects interior subject pixels!)
    let mut visited = vec![0u8; w * h]; // 0 = foreground, 1 = definite bg, 2 = soft edge
    let mut stack: Vec<(usize, usize)> = Vec::with_capacity((w + h) * 2);

    for x in 0..w {
        stack.push((x, 0));
        stack.push((x, h - 1));
    }
    for y in 0..h {
        stack.push((0, y));
        stack.push((w - 1, y));
    }

    while let Some((x, y)) = stack.pop() {
        let idx = y * w + x;
        if visited[idx] != 0 {
            continue;
        }
        let px = src.get_pixel(x as u32, y as u32);
        let d = min_bg_dist(px);
        if d <= tol {
            visited[idx] = 1;
            if x > 0 && visited[idx - 1] == 0 {
                stack.push((x - 1, y));
            }
            if x + 1 < w && visited[idx + 1] == 0 {
                stack.push((x + 1, y));
            }
            if y > 0 && visited[idx - w] == 0 {
                stack.push((x, y - 1));
            }
            if y + 1 < h && visited[idx + w] == 0 {
                stack.push((x, y + 1));
            }
        } else if d <= tol + soft_band {
            visited[idx] = 2;
        }
    }

    // 3. Build soft foreground alpha mask
    let mut fg_alpha = vec![255u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let px = src.get_pixel(x as u32, y as u32);
            fg_alpha[idx] = match visited[idx] {
                1 => 0,
                2 => {
                    let d = min_bg_dist(px);
                    let t = ((d - tol) / soft_band).clamp(0.0, 1.0);
                    (t * px[3] as f32).round() as u8
                }
                _ => px[3],
            };
        }
    }

    // 4. Optional subtle edge feathering for crisp anti-aliased cutout edges
    let final_alpha = if edge_softness > 0.2 {
        let blurred = blur_alpha_channel(&fg_alpha, w, h, edge_softness);
        // Only apply feather near boundary so solid interior stays 100% sharp!
        fg_alpha
            .iter()
            .zip(blurred.iter())
            .enumerate()
            .map(|(i, (&orig, &bl))| {
                if visited[i] == 0 && orig == 255 && bl > 220 {
                    255
                } else if visited[i] == 1 && bl < 30 {
                    0
                } else {
                    bl.min(orig)
                }
            })
            .collect()
    } else {
        fg_alpha
    };

    let mut out = src.clone();
    for (idx, px) in out.data.chunks_exact_mut(4).enumerate() {
        px[3] = final_alpha[idx];
        if px[3] == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        }
    }
    out
}
