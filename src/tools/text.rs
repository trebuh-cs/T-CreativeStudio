use std::collections::BTreeSet;
use std::sync::OnceLock;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};

use crate::engine::{ColorRgba, Selection, Surface};

use super::TextAlign;

pub struct SystemFonts {
    db: fontdb::Database,
    pub families: Vec<String>,
}

static SYSTEM_FONTS: OnceLock<SystemFonts> = OnceLock::new();

pub fn system_fonts() -> &'static SystemFonts {
    SYSTEM_FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let mut set = BTreeSet::new();
        for face in db.faces() {
            for (name, _) in &face.families {
                if !name.is_empty() && !name.starts_with('@') {
                    set.insert(name.clone());
                }
            }
        }
        let families: Vec<String> = set.into_iter().collect();
        SystemFonts { db, families }
    })
}

fn load_font_vec(family: &str, bold: bool, italic: bool) -> Option<FontVec> {
    let sf = system_fonts();
    let query = fontdb::Query {
        families: &[
            fontdb::Family::Name(family),
            fontdb::Family::Name("Segoe UI"),
            fontdb::Family::Name("Arial"),
            fontdb::Family::SansSerif,
        ],
        weight: if bold {
            fontdb::Weight::BOLD
        } else {
            fontdb::Weight::NORMAL
        },
        style: if italic {
            fontdb::Style::Italic
        } else {
            fontdb::Style::Normal
        },
        stretch: fontdb::Stretch::Normal,
    };

    let id = sf.db.query(&query)?;
    let mut loaded: Option<FontVec> = None;
    sf.db.with_face_data(id, |data, face_index| {
        if let Ok(fv) = FontVec::try_from_vec_and_index(data.to_vec(), face_index) {
            loaded = Some(fv);
        }
    });
    loaded
}

#[allow(clippy::too_many_arguments)]
pub fn render_text(
    dst: &mut Surface,
    selection: &Selection,
    text: &str,
    origin: [f32; 2],
    color: ColorRgba,
    family: &str,
    font_size: f32,
    bold: bool,
    italic: bool,
    underline: bool,
    align: TextAlign,
    antialiasing: bool,
) {
    render_text_ex(
        dst,
        selection,
        text,
        origin,
        color,
        family,
        font_size,
        bold,
        italic,
        underline,
        false,
        align,
        antialiasing,
        true,
    );
}

/// Measure exact blinking caret `(x, y)` + `line_height` + full text bounding rect `[x0, y0, x1, y1]`
/// for Paint.NET-style live multi-line cursor tracking and bottom-right move nub placement!
#[allow(clippy::too_many_arguments)]
pub fn measure_text_caret_and_bounds(
    text: &str,
    cursor_byte: usize,
    origin: [f32; 2],
    family: &str,
    font_size: f32,
    bold: bool,
    italic: bool,
    align: TextAlign,
) -> ([f32; 2], f32, [f32; 4]) {
    let clamped_cursor = cursor_byte.min(text.len());
    let Some(font) = load_font_vec(family, bold, italic) else {
        let lh = font_size.max(12.0) * 1.15;
        return (origin, lh, [origin[0], origin[1], origin[0] + 24.0, origin[1] + lh]);
    };
    let scale = PxScale::from(font_size.clamp(6.0, 500.0));
    let scaled = font.as_scaled(scale);
    let line_height = (scaled.height() + scaled.line_gap()).max(font_size * 1.15);

    let lines: Vec<&str> = text.split('\n').collect();
    let measure_line = |s: &str| -> f32 {
        let mut w = 0.0f32;
        let mut prev = None;
        for ch in s.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev {
                w += scaled.kern(p, gid);
            }
            w += scaled.h_advance(gid);
            prev = Some(gid);
        }
        w
    };

    let mut min_x = origin[0];
    let mut max_x = origin[0] + 16.0;
    let mut caret = origin;
    let mut byte_off = 0usize;

    for (line_idx, line) in lines.iter().enumerate() {
        let lw = measure_line(line);
        let start_x = match align {
            TextAlign::Left => origin[0],
            TextAlign::Center => origin[0] - lw * 0.5,
            TextAlign::Right => origin[0] - lw,
        };
        min_x = min_x.min(start_x);
        max_x = max_x.max(start_x + lw);

        let line_end = byte_off + line.len();
        if clamped_cursor >= byte_off && clamped_cursor <= line_end {
            let local_b = clamped_cursor - byte_off;
            // Ensure UTF-8 char boundary
            let mut safe_b = local_b.min(line.len());
            while safe_b > 0 && !line.is_char_boundary(safe_b) {
                safe_b -= 1;
            }
            let prefix_w = measure_line(&line[..safe_b]);
            caret = [start_x + prefix_w, origin[1] + line_idx as f32 * line_height];
        }
        byte_off = line_end + 1; // +1 for '\n'
    }

    let total_h = (lines.len().max(1) as f32) * line_height;
    (caret, line_height, [min_x, origin[1], max_x, origin[1] + total_h])
}

#[allow(clippy::too_many_arguments)]
pub fn render_text_ex(
    dst: &mut Surface,
    selection: &Selection,
    text: &str,
    origin: [f32; 2],
    color: ColorRgba,
    family: &str,
    font_size: f32,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    align: TextAlign,
    antialiasing: bool,
    alpha_blending: bool,
) {
    if text.is_empty() {
        return;
    }
    let Some(font) = load_font_vec(family, bold, italic) else {
        return;
    };

    let scale = PxScale::from(font_size.clamp(6.0, 500.0));
    let scaled = font.as_scaled(scale);
    let ascent = scaled.ascent();
    let line_height = (scaled.height() + scaled.line_gap()).max(font_size * 1.15);

    let lines: Vec<&str> = text.split('\n').collect();

    let line_widths: Vec<f32> = lines
        .iter()
        .map(|line| {
            let mut w = 0.0f32;
            let mut prev = None;
            for ch in line.chars() {
                let gid = scaled.glyph_id(ch);
                if let Some(p) = prev {
                    w += scaled.kern(p, gid);
                }
                w += scaled.h_advance(gid);
                prev = Some(gid);
            }
            w
        })
        .collect();

    for (line_idx, (line, &lw)) in lines.iter().zip(line_widths.iter()).enumerate() {
        let start_x = match align {
            TextAlign::Left => origin[0],
            TextAlign::Center => origin[0] - lw * 0.5,
            TextAlign::Right => origin[0] - lw,
        };
        let baseline_y = origin[1] + ascent + (line_idx as f32) * line_height;
        let mut cursor_x = start_x;
        let mut prev_gid = None;

        for ch in line.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev_gid {
                cursor_x += scaled.kern(p, gid);
            }
            let glyph = gid.with_scale_and_position(scale, ab_glyph::point(cursor_x, baseline_y));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bb = outlined.px_bounds();
                let ox = bb.min.x.floor() as i32;
                let oy = bb.min.y.floor() as i32;
                outlined.draw(|gx, gy, cov| {
                    let px = ox + gx as i32;
                    let py = oy + gy as i32;
                    if px < 0 || py < 0 || px >= dst.width as i32 || py >= dst.height as i32 {
                        return;
                    }
                    if !selection.contains(px as u32, py as u32) {
                        return;
                    }
                    let c = if antialiasing {
                        cov.clamp(0.0, 1.0)
                    } else if cov >= 0.45 {
                        1.0
                    } else {
                        0.0
                    };
                    let a = (color.a as f32 * c).round() as u8;
                    if a > 0 {
                        if alpha_blending {
                            dst.blend_pixel(px as u32, py as u32, [color.r, color.g, color.b, a]);
                        } else if c >= 0.45 {
                            dst.set_pixel(px as u32, py as u32, color.to_array());
                        }
                    }
                });
            }
            cursor_x += scaled.h_advance(gid);
            prev_gid = Some(gid);
        }

        let thick = (font_size * 0.06).round().max(1.0) as i32;
        let ux0 = (start_x.floor() as i32).clamp(0, dst.width as i32);
        let ux1 = ((start_x + lw).ceil() as i32).clamp(0, dst.width as i32);

        if underline && lw > 0.5 {
            let uy = (baseline_y + (font_size * 0.1).max(1.0)).round() as i32;
            for dy in 0..thick {
                let py = uy + dy;
                if py < 0 || py >= dst.height as i32 {
                    continue;
                }
                for px in ux0..ux1 {
                    if selection.contains(px as u32, py as u32) {
                        if alpha_blending {
                            dst.blend_pixel(px as u32, py as u32, color.to_array());
                        } else {
                            dst.set_pixel(px as u32, py as u32, color.to_array());
                        }
                    }
                }
            }
        }
        if strikethrough && lw > 0.5 {
            let sy = (baseline_y - ascent * 0.36).round() as i32;
            for dy in 0..thick {
                let py = sy + dy;
                if py < 0 || py >= dst.height as i32 {
                    continue;
                }
                for px in ux0..ux1 {
                    if selection.contains(px as u32, py as u32) {
                        if alpha_blending {
                            dst.blend_pixel(px as u32, py as u32, color.to_array());
                        } else {
                            dst.set_pixel(px as u32, py as u32, color.to_array());
                        }
                    }
                }
            }
        }
    }
}
