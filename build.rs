use std::fs::{self, File};
use std::io::BufWriter;
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=TPX Logo/NoBGSVG.png");
    println!("cargo:rerun-if-changed=assets/tpx_logo.png");
    println!("cargo:rerun-if-changed=build.rs");

    let assets_dir = Path::new("assets");
    let _ = fs::create_dir_all(assets_dir);

    let src_logo = Path::new("TPX Logo/NoBGSVG.png");
    let dest_png = assets_dir.join("tpx_logo.png");
    let dest_ico = assets_dir.join("tpx_logo.ico");

    if src_logo.exists() {
        // Load source TPX logo, crop tight around non-transparent content with clean padding,
        // and save crisp 256x256 PNG + multi-size ICO for Windows exe & taskbar!
        if let Ok(img) = image::open(src_logo) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let mut min_x = w;
            let mut min_y = h;
            let mut max_x = 0u32;
            let mut max_y = 0u32;
            for y in 0..h {
                for x in 0..w {
                    if rgba.get_pixel(x, y)[3] > 8 {
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                }
            }

            let cropped = if min_x < max_x && min_y < max_y {
                let bw = max_x - min_x + 1;
                let bh = max_y - min_y + 1;
                let side = bw.max(bh);
                let pad = (side as f32 * 0.12) as u32;
                let canvas_side = side + pad * 2;
                let mut square = image::RgbaImage::new(canvas_side, canvas_side);
                let ox = (canvas_side - bw) / 2;
                let oy = (canvas_side - bh) / 2;
                image::imageops::overlay(
                    &mut square,
                    &image::imageops::crop_imm(&rgba, min_x, min_y, bw, bh).to_image(),
                    ox as i64,
                    oy as i64,
                );
                image::DynamicImage::ImageRgba8(square)
            } else {
                img
            };

            // Save 256x256 transparent logo for UI / window icon
            let logo_256 = cropped.resize_exact(256, 256, image::imageops::FilterType::Lanczos3);
            let _ = logo_256.save(&dest_png);

            // Create Windows .ico with dark rounded badge background for maximum visibility on both light & dark taskbars,
            // keeping the iconic neon-green TPX phoenix super crisp!
            let mut badge = image::RgbaImage::new(256, 256);
            let r = 48.0f32;
            for y in 0..256u32 {
                for x in 0..256u32 {
                    let fx = x as f32 + 0.5;
                    let fy = y as f32 + 0.5;
                    let dx = (fx - 128.0).abs() - (128.0 - r);
                    let dy = (fy - 128.0).abs() - (128.0 - r);
                    let dist = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
                        + dx.max(dy).min(0.0)
                        - r;
                    if dist <= 0.5 {
                        let cov = (0.5 - dist).clamp(0.0, 1.0);
                        // Subtle deep obsidian radial gradient (#0a0f0c -> #161d19) with subtle emerald rim
                        let edge = (-dist).clamp(0.0, 6.0) / 6.0;
                        let bg_r = (14.0 * edge + 18.0 * (1.0 - edge)) as u8;
                        let bg_g = (18.0 * edge + 55.0 * (1.0 - edge)) as u8;
                        let bg_b = (16.0 * edge + 36.0 * (1.0 - edge)) as u8;
                        badge.put_pixel(x, y, image::Rgba([bg_r, bg_g, bg_b, (cov * 255.0) as u8]));
                    }
                }
            }
            let inner = cropped
                .resize_exact(216, 216, image::imageops::FilterType::Lanczos3)
                .to_rgba8();
            image::imageops::overlay(&mut badge, &inner, 20, 20);

            if let Ok(file) = File::create(&dest_ico) {
                let writer = BufWriter::new(file);
                let encoder = image::codecs::ico::IcoEncoder::new(writer);
                let sizes = [256u32, 128, 64, 48, 32, 16];
                let frames: Vec<image::codecs::ico::IcoFrame<'_>> = sizes
                    .iter()
                    .filter_map(|&s| {
                        let resized = image::imageops::resize(
                            &badge,
                            s,
                            s,
                            image::imageops::FilterType::Lanczos3,
                        );
                        image::codecs::ico::IcoFrame::as_png(
                            resized.as_raw(),
                            s,
                            s,
                            image::ExtendedColorType::Rgba8,
                        )
                        .ok()
                    })
                    .collect();
                let _ = encoder.encode_images(&frames);
            }
        }
    }

    #[cfg(windows)]
    {
        if dest_ico.exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon(dest_ico.to_str().unwrap());
            res.set("ProductName", "T-CreativeStudio");
            res.set("FileDescription", "T-CreativeStudio — Fast Image, SVG Logo & Animation Studio (TPX)");
            res.set("CompanyName", "TPX");
            if let Err(e) = res.compile() {
                println!("cargo:warning=Failed to embed Windows icon resource: {e}");
            }
        }
    }
}
