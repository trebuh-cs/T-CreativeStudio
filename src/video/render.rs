use rayon::prelude::*;

use crate::effects::EffectConfig;
use crate::engine::{BlendMode, ColorRgba, Compositor, Document, IntRect, Selection, Surface};
use crate::tools::text::render_text;
use crate::tools::TextAlign;

use super::{
    ClipAnimKind, ClipMaskShape, TextAnimKind, VideoAdjustments, VideoClip, VideoClipSource,
    VideoEffectKind, VideoFilterKind, VideoProject, VideoTextData,
};

/// Context supplying live cross-studio frames (2D Canvas, 2D Animation Studio, 3D Studio) to the Video Compositor!
pub struct VideoRenderContext<'a> {
    pub documents: &'a [Document],
    pub render_3d_frame: Option<&'a dyn Fn(u32, u32, f64) -> Surface>,
    /// When `true` (used during final MP4/AVI/GIF export), streaming videos decode exact frames synchronously!
    pub exact_streaming: bool,
}

/// Render a single timeline clip at `time_secs` onto a transparent `(out_w x out_h)` layer surface!
/// Used to composite `LayerKind::Video { clip_id }` LIVE directly between 2D & 3D layers on the main canvas!
pub fn render_single_clip_surface(
    clip: &VideoClip,
    time_secs: f64,
    out_w: u32,
    out_h: u32,
    ctx: &VideoRenderContext<'_>,
) -> Surface {
    let w = out_w.max(16);
    let h = out_h.max(16);
    let mut canvas = Surface::new(w, h);
    if clip.is_audio_only() || time_secs < clip.start_secs || time_secs >= clip.end_secs() {
        return canvas;
    }
    composite_single_clip_into(&mut canvas, clip, time_secs, w, h, ctx);
    canvas
}

/// Sample the raw (effects + color-graded) texture frame of a video clip at `time_secs`!
/// Feeds live playing video directly onto ANY 3D Object (`TextureSource3D::LiveVideoClip(clip_id)`)!
pub fn sample_clip_texture_at(
    clip: &VideoClip,
    time_secs: f64,
    fallback_w: u32,
    fallback_h: u32,
    ctx: &VideoRenderContext<'_>,
) -> Option<Surface> {
    if clip.is_audio_only() {
        return None;
    }
    // Loop cleanly if playhead is outside clip bounds so a video mapped onto a 3D cube stays alive while scrubbing!
    let local_t = if time_secs >= clip.start_secs && time_secs < clip.end_secs() {
        time_secs - clip.start_secs
    } else {
        (time_secs.max(0.0)) % clip.duration_secs.max(0.1)
    };
    let mut surf = sample_clip_source(clip, local_t, fallback_w, fallback_h, ctx)?;
    if clip.chroma_key.enabled {
        apply_chroma_key(&mut surf, &clip.chroma_key);
    }
    if !clip.adjustments.is_identity() || clip.filter != VideoFilterKind::None {
        apply_color_grade(&mut surf, &clip.adjustments, clip.filter, clip.filter_intensity);
    }
    if clip.effect != VideoEffectKind::None && clip.effect_intensity > 0.01 {
        apply_video_effect(&mut surf, clip.effect, clip.effect_intensity, time_secs);
    }
    Some(surf)
}

fn composite_single_clip_into(
    canvas: &mut Surface,
    clip: &VideoClip,
    time_secs: f64,
    w: u32,
    h: u32,
    ctx: &VideoRenderContext<'_>,
) {
    let local_t = (time_secs - clip.start_secs).max(0.0);
    let Some(mut src_surf) = sample_clip_source(clip, local_t, w, h, ctx) else {
        return;
    };

    if clip.chroma_key.enabled {
        apply_chroma_key(&mut src_surf, &clip.chroma_key);
    }
    if !clip.adjustments.is_identity() || clip.filter != VideoFilterKind::None {
        apply_color_grade(&mut src_surf, &clip.adjustments, clip.filter, clip.filter_intensity);
    }
    if clip.effect != VideoEffectKind::None && clip.effect_intensity > 0.01 {
        apply_video_effect(&mut src_surf, clip.effect, clip.effect_intensity, time_secs);
    }

    let (mut px, mut py, mut scale, mut rot_deg, mut opacity) = clip.eval_transform(local_t);
    let mut wipe_clip_l = 0.0f32;
    let mut wipe_clip_r = 1.0f32;
    let mut extra_blur = 0.0f32;
    let mut extra_glitch = 0.0f32;

    if clip.anim_in != ClipAnimKind::None && clip.anim_in_secs > 0.01 && local_t < clip.anim_in_secs as f64 {
        let u = clip.anim_easing.eval((local_t / clip.anim_in_secs as f64) as f32);
        apply_clip_anim_delta(
            clip.anim_in,
            u,
            true,
            &mut px,
            &mut py,
            &mut scale,
            &mut rot_deg,
            &mut opacity,
            &mut wipe_clip_l,
            &mut wipe_clip_r,
            &mut extra_blur,
            &mut extra_glitch,
        );
    }
    let rem = clip.duration_secs - local_t;
    if clip.anim_out != ClipAnimKind::None && clip.anim_out_secs > 0.01 && rem < clip.anim_out_secs as f64 {
        let u = clip.anim_easing.eval((rem / clip.anim_out_secs as f64) as f32);
        apply_clip_anim_delta(
            clip.anim_out,
            u,
            false,
            &mut px,
            &mut py,
            &mut scale,
            &mut rot_deg,
            &mut opacity,
            &mut wipe_clip_l,
            &mut wipe_clip_r,
            &mut extra_blur,
            &mut extra_glitch,
        );
    }
    if extra_blur > 0.25 {
        let sel = Selection::new(src_surf.width, src_surf.height);
        src_surf = EffectConfig::GaussianBlur {
            radius: (extra_blur * 12.0).clamp(1.0, 18.0),
        }
        .apply(&src_surf, &sel, ColorRgba::WHITE, ColorRgba::BLACK);
    }
    if extra_glitch > 0.05 {
        apply_video_effect(&mut src_surf, VideoEffectKind::GlitchRgb, extra_glitch, time_secs * 3.0);
    }
    if opacity <= 0.005 || scale <= 0.005 {
        return;
    }

    composite_clip_onto_canvas(
        canvas,
        &src_surf,
        px,
        py,
        scale,
        rot_deg,
        opacity.clamp(0.0, 1.0),
        clip.flip_h,
        clip.flip_v,
        clip.blend_mode,
        clip.mask_shape,
        clip.mask_feather,
        clip.mask_invert,
        wipe_clip_l,
        wipe_clip_r,
    );
}

/// Render a full composited RGBA frame of `project` at `time_secs` at requested output size `(out_w, out_h)`!
/// Uses `rayon` parallel scanlines so previewing stays super smooth even with multiple overlays, effects & animations!
#[allow(dead_code)]
pub fn compose_video_frame(
    project: &VideoProject,
    time_secs: f64,
    out_w: u32,
    out_h: u32,
    ctx: &VideoRenderContext<'_>,
) -> Surface {
    let w = out_w.max(16);
    let h = out_h.max(16);
    let mut canvas = Surface::filled(w, h, project.bg_color);

    let mut active_clips: Vec<&VideoClip> = project
        .clips
        .iter()
        .filter(|c| {
            !c.is_audio_only()
                && time_secs >= c.start_secs
                && time_secs < c.end_secs()
                && project.tracks.get(c.track_idx).map(|t| t.visible).unwrap_or(false)
        })
        .collect();

    active_clips.sort_by(|a, b| b.track_idx.cmp(&a.track_idx).then(a.id.cmp(&b.id)));

    for clip in active_clips {
        composite_single_clip_into(&mut canvas, clip, time_secs, w, h, ctx);
    }

    canvas
}

#[allow(clippy::too_many_arguments)]
fn apply_clip_anim_delta(
    kind: ClipAnimKind,
    u: f32,
    is_in: bool,
    px: &mut f32,
    py: &mut f32,
    scale: &mut f32,
    rot_deg: &mut f32,
    opacity: &mut f32,
    wipe_l: &mut f32,
    wipe_r: &mut f32,
    extra_blur: &mut f32,
    extra_glitch: &mut f32,
) {
    let inv = 1.0 - u;
    let dir = if is_in { 1.0 } else { -1.0 };
    match kind {
        ClipAnimKind::None => {}
        ClipAnimKind::Fade => *opacity *= u.clamp(0.0, 1.0),
        ClipAnimKind::SlideLeft => *px += inv * 1.1 * dir,
        ClipAnimKind::SlideRight => *px -= inv * 1.1 * dir,
        ClipAnimKind::SlideUp => *py += inv * 1.1 * dir,
        ClipAnimKind::SlideDown => *py -= inv * 1.1 * dir,
        ClipAnimKind::ZoomIn => {
            *scale *= 0.25 + 0.75 * u.max(0.0);
            *opacity *= u.clamp(0.0, 1.0);
        }
        ClipAnimKind::ZoomOut => {
            *scale *= 1.0 + 0.85 * inv;
            *opacity *= u.clamp(0.0, 1.0);
        }
        ClipAnimKind::PopBounce => {
            *scale *= u.max(0.01);
            *opacity *= (u * 2.0).clamp(0.0, 1.0);
        }
        ClipAnimKind::Spin => {
            *rot_deg += inv * 180.0 * dir;
            *scale *= 0.3 + 0.7 * u.max(0.0);
            *opacity *= u.clamp(0.0, 1.0);
        }
        ClipAnimKind::WipeLeft => {
            if is_in {
                *wipe_r = (*wipe_r).min(u.clamp(0.0, 1.0));
            } else {
                *wipe_l = (*wipe_l).max(inv.clamp(0.0, 1.0));
            }
        }
        ClipAnimKind::WipeRight => {
            if is_in {
                *wipe_l = (*wipe_l).max(inv.clamp(0.0, 1.0));
            } else {
                *wipe_r = (*wipe_r).min(u.clamp(0.0, 1.0));
            }
        }
        ClipAnimKind::Blur => {
            *extra_blur = (*extra_blur).max(inv);
            *opacity *= u.clamp(0.0, 1.0);
        }
        ClipAnimKind::Glitch => {
            *extra_glitch = (*extra_glitch).max(inv);
            *opacity *= (u * 1.6).clamp(0.0, 1.0);
        }
    }
}

fn sample_clip_source(
    clip: &VideoClip,
    local_t: f64,
    proj_w: u32,
    proj_h: u32,
    ctx: &VideoRenderContext<'_>,
) -> Option<Surface> {
    let speed = clip.speed.clamp(0.1, 16.0) as f64;
    let src_t = if clip.reversed {
        // Subtract a tiny epsilon so local_t == 0 samples the final frame instead of wrapping to Frame 0!
        (clip.source_in_secs + ((clip.duration_secs - local_t) * speed - 1e-4).max(0.0)).max(0.0)
    } else {
        (clip.source_in_secs + local_t * speed).max(0.0)
    };

    match &clip.source {
        VideoClipSource::Image(s) | VideoClipSource::DrawingOverlay(s) => Some((**s).clone()),
        VideoClipSource::FrameByFrameGroup(fbf) => {
            fbf.surface_at(src_t).map(|s| (**s).clone())
        }
        VideoClipSource::AnimFrame { doc_id, frame_idx } => {
            // Strict doc_id match (NEVER fall back to another open document!)
            let doc = ctx.documents.iter().find(|d| d.id == *doc_id)?;
            if *frame_idx == doc.animation.current_frame {
                let non_3d: Vec<crate::engine::Layer> = doc
                    .layers
                    .iter()
                    .filter(|l| !l.is_scene3d() && !l.is_video() && !l.name.starts_with("Draw #") && l.visible)
                    .cloned()
                    .collect();
                let mut out = Surface::new(doc.width, doc.height);
                Compositor::composite_region(
                    &non_3d,
                    &mut out,
                    IntRect::new(0, 0, doc.width as i32, doc.height as i32),
                    doc.overlay.as_ref(),
                );
                Some(out)
            } else if let Some(fr) = doc.animation.frames.get(*frame_idx) {
                let non_3d: Vec<crate::engine::Layer> = fr
                    .layers
                    .iter()
                    .filter(|l| !l.is_scene3d() && !l.is_video() && !l.name.starts_with("Draw #") && l.visible)
                    .cloned()
                    .collect();
                Some(Compositor::flatten(&non_3d, doc.width, doc.height))
            } else {
                None
            }
        }
        VideoClipSource::StreamingVideo(handle) => {
            if ctx.exact_streaming {
                Some((*handle.sample_frame_exact(src_t)).clone())
            } else {
                Some((*handle.sample_frame_fast(src_t)).clone())
            }
        }
        VideoClipSource::FrameSequence { frames, source_fps } => {
            if frames.is_empty() {
                return None;
            }
            let fps = source_fps.max(1.0) as f64;
            let idx = ((src_t * fps).floor() as usize) % frames.len();
            Some(frames[idx].clone())
        }
        VideoClipSource::Object3DRef { .. } => None,
        VideoClipSource::LiveDocument { doc_id } => {
            let doc = ctx.documents.iter().find(|d| d.id == *doc_id)?;
            Some(doc.composite.clone())
        }
        VideoClipSource::LiveAnimation { doc_id } => {
            let doc = ctx.documents.iter().find(|d| d.id == *doc_id)?;
            let anim = &doc.animation;
            let count = anim.frames.len();
            if count <= 1 {
                return Some(doc.composite.clone());
            }
            let fps = anim.fps.max(1.0) as f64;
            let f_idx = ((src_t * fps).floor() as usize) % count;
            if f_idx == anim.current_frame {
                Some(doc.composite.clone())
            } else {
                let mut out = Surface::new(doc.width, doc.height);
                Compositor::composite_region(
                    &anim.frames[f_idx].layers,
                    &mut out,
                    IntRect::new(0, 0, doc.width as i32, doc.height as i32),
                    None,
                );
                Some(out)
            }
        }
        VideoClipSource::Live3DScene => {
            let render_fn = ctx.render_3d_frame?;
            Some(render_fn(proj_w, proj_h, src_t))
        }
        VideoClipSource::Text(tdata) => Some(render_animated_text(
            tdata,
            local_t,
            clip.duration_secs,
            clip.anim_in_secs,
            clip.anim_out_secs,
            proj_w,
            proj_h,
        )),
        VideoClipSource::AudioOnly { .. } => None,
    }
}

fn render_animated_text(
    td: &VideoTextData,
    local_t: f64,
    dur: f64,
    in_secs: f32,
    out_secs: f32,
    proj_w: u32,
    proj_h: u32,
) -> Surface {
    let mut surf = Surface::new(proj_w, proj_h);
    let sel = Selection::new(proj_w, proj_h);
    let in_dur = in_secs.max(0.25) as f64;
    let out_dur = out_secs.max(0.25) as f64;

    let mut text = td.text.clone();
    let mut y_off = 0.0f32;
    let mut scale_mul = 1.0f32;
    let mut alpha_mul = 1.0f32;

    if local_t < in_dur {
        let u = (local_t / in_dur).clamp(0.0, 1.0) as f32;
        match td.anim_in {
            TextAnimKind::None => {}
            TextAnimKind::Fade => alpha_mul *= u,
            TextAnimKind::Typewriter => {
                let chars: Vec<char> = text.chars().collect();
                let keep = ((chars.len() as f32 * u).ceil() as usize).clamp(1, chars.len().max(1));
                text = chars.into_iter().take(keep).collect();
            }
            TextAnimKind::PopBounce => {
                let b = super::EasingKind::BackBounce.eval(u);
                scale_mul *= b.max(0.1);
                alpha_mul *= (u * 2.0).clamp(0.0, 1.0);
            }
            TextAnimKind::SlideUp => {
                let e = super::EasingKind::EaseOutCubic.eval(u);
                y_off += (1.0 - e) * proj_h as f32 * 0.14;
                alpha_mul *= e;
            }
            TextAnimKind::ZoomStamp => {
                let e = super::EasingKind::EaseOutCubic.eval(u);
                scale_mul *= 1.0 + (1.0 - e) * 1.4;
                alpha_mul *= e;
            }
            TextAnimKind::Wave => {
                y_off += (local_t as f32 * 9.0).sin() * 14.0 * (1.0 - u);
                alpha_mul *= u;
            }
            TextAnimKind::Glitch => {
                y_off += if ((local_t * 40.0) as i32) % 2 == 0 { 6.0 } else { -6.0 } * (1.0 - u);
                alpha_mul *= (u * 1.5).clamp(0.0, 1.0);
            }
        }
    }

    let rem = dur - local_t;
    if rem < out_dur {
        let u = (rem / out_dur).clamp(0.0, 1.0) as f32;
        match td.anim_out {
            TextAnimKind::None => {}
            TextAnimKind::Fade | TextAnimKind::Typewriter => alpha_mul *= u,
            TextAnimKind::PopBounce => {
                scale_mul *= u.max(0.05);
                alpha_mul *= u;
            }
            TextAnimKind::SlideUp => {
                y_off -= (1.0 - u) * proj_h as f32 * 0.14;
                alpha_mul *= u;
            }
            TextAnimKind::ZoomStamp => {
                scale_mul *= 1.0 + (1.0 - u) * 0.8;
                alpha_mul *= u;
            }
            TextAnimKind::Wave => {
                y_off += (local_t as f32 * 10.0).sin() * 12.0 * (1.0 - u);
                alpha_mul *= u;
            }
            TextAnimKind::Glitch => alpha_mul *= u,
        }
    }

    if text.is_empty() || alpha_mul <= 0.01 {
        return surf;
    }

    let font_px = (td.font_size * (proj_h as f32 / 720.0) * scale_mul).clamp(10.0, 320.0);
    let cx = proj_w as f32 * 0.5;
    let cy = proj_h as f32 * 0.5 + y_off - font_px * 0.55;

    if td.bg_box_enabled {
        let est_w = (text.chars().count() as f32 * font_px * 0.56 + 48.0).min(proj_w as f32 * 0.9);
        let est_h = font_px * 1.45;
        let x0 = ((cx - est_w * 0.5).max(0.0)) as u32;
        let y0 = ((cy - font_px * 0.12).max(0.0)) as u32;
        let x1 = ((cx + est_w * 0.5).min(proj_w as f32)) as u32;
        let y1 = ((y0 as f32 + est_h).min(proj_h as f32)) as u32;
        let mut c = td.bg_box_color;
        c.a = (c.a as f32 * alpha_mul) as u8;
        let px_arr = c.to_array();
        for y in y0..y1 {
            for x in x0..x1 {
                surf.set_pixel(x, y, px_arr);
            }
        }
    }

    if td.shadow_enabled {
        let shadow_col = ColorRgba::new(0, 0, 0, (175.0 * alpha_mul) as u8);
        render_text(
            &mut surf,
            &sel,
            &text,
            [cx + 3.0, cy + 4.0],
            shadow_col,
            &td.font_family,
            font_px,
            true,
            false,
            false,
            TextAlign::Center,
            true,
        );
    }

    if td.stroke_enabled && td.stroke_width > 0.5 {
        let sw = (td.stroke_width * (proj_h as f32 / 720.0)).clamp(1.0, 12.0);
        let mut sc = td.stroke_color;
        sc.a = (sc.a as f32 * alpha_mul) as u8;
        for &(dx, dy) in &[
            (-sw, 0.0),
            (sw, 0.0),
            (0.0, -sw),
            (0.0, sw),
            (-sw * 0.7, -sw * 0.7),
            (sw * 0.7, -sw * 0.7),
            (-sw * 0.7, sw * 0.7),
            (sw * 0.7, sw * 0.7),
        ] {
            render_text(
                &mut surf,
                &sel,
                &text,
                [cx + dx, cy + dy],
                sc,
                &td.font_family,
                font_px,
                true,
                false,
                false,
                TextAlign::Center,
                true,
            );
        }
    }

    let mut main_col = td.color;
    main_col.a = (main_col.a as f32 * alpha_mul) as u8;
    render_text(
        &mut surf,
        &sel,
        &text,
        [cx, cy],
        main_col,
        &td.font_family,
        font_px,
        true,
        false,
        false,
        TextAlign::Center,
        true,
    );

    surf
}

fn apply_chroma_key(surf: &mut Surface, ck: &super::ChromaKeySettings) {
    let kr = ck.key_color.r as f32 / 255.0;
    let kg = ck.key_color.g as f32 / 255.0;
    let kb = ck.key_color.b as f32 / 255.0;
    let kcb = -0.1687 * kr - 0.3313 * kg + 0.5 * kb;
    let kcr = 0.5 * kr - 0.4187 * kg - 0.0813 * kb;
    let tol = ck.tolerance.clamp(0.02, 0.9);
    let soft = ck.softness.max(0.01);
    let spill = ck.spill_suppress.clamp(0.0, 1.0);

    surf.data.par_chunks_exact_mut(4).for_each(|p| {
        if p[3] == 0 {
            return;
        }
        let r = p[0] as f32 / 255.0;
        let g = p[1] as f32 / 255.0;
        let b = p[2] as f32 / 255.0;
        let cb = -0.1687 * r - 0.3313 * g + 0.5 * b;
        let cr = 0.5 * r - 0.4187 * g - 0.0813 * b;
        let dist = ((cb - kcb).powi(2) + (cr - kcr).powi(2)).sqrt();
        let mask = ((dist - tol) / soft).clamp(0.0, 1.0);
        p[3] = (p[3] as f32 * mask) as u8;
        if spill > 0.01 && kg > kr && kg > kb {
            let max_rb = r.max(b);
            if g > max_rb {
                let ng = g - (g - max_rb) * spill * (1.0 - mask * 0.5);
                p[1] = (ng.clamp(0.0, 1.0) * 255.0) as u8;
            }
        }
    });
}

fn apply_color_grade(
    surf: &mut Surface,
    adj: &VideoAdjustments,
    filter: VideoFilterKind,
    filter_amt: f32,
) {
    let w = surf.width as f32;
    let h = surf.height as f32;
    let exp_mul = 2.0f32.powf(adj.exposure * 1.6);
    let cont = 1.0 + adj.contrast * 0.9;
    let sat = (1.0 + adj.saturation).max(0.0);
    let f_amt = filter_amt.clamp(0.0, 1.0);

    surf.data
        .par_chunks_exact_mut(surf.width as usize * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let ny = (y as f32 / h.max(1.0) - 0.5) * 2.0;
            for x in 0..surf.width as usize {
                let p = &mut row[x * 4..x * 4 + 4];
                if p[3] == 0 {
                    continue;
                }
                let mut r = p[0] as f32 / 255.0;
                let mut g = p[1] as f32 / 255.0;
                let mut b = p[2] as f32 / 255.0;

                r = (r * exp_mul + adj.brightness * 0.4 - 0.5) * cont + 0.5;
                g = (g * exp_mul + adj.brightness * 0.4 - 0.5) * cont + 0.5;
                b = (b * exp_mul + adj.brightness * 0.4 - 0.5) * cont + 0.5;

                r += adj.temperature * 0.14;
                b -= adj.temperature * 0.14;
                g += adj.tint * 0.12;

                let luma = 0.299 * r + 0.587 * g + 0.114 * b;
                r = luma + (r - luma) * sat;
                g = luma + (g - luma) * sat;
                b = luma + (b - luma) * sat;

                if adj.fade > 0.005 {
                    let lift = adj.fade * 0.18;
                    r = lift + r * (1.0 - lift);
                    g = lift + g * (1.0 - lift);
                    b = lift + b * (1.0 - lift);
                }

                if filter != VideoFilterKind::None && f_amt > 0.01 {
                    let (fr, fg, fb) = eval_color_filter(filter, r, g, b);
                    r = r + (fr - r) * f_amt;
                    g = g + (fg - g) * f_amt;
                    b = b + (fb - b) * f_amt;
                }

                if adj.vignette > 0.005 {
                    let nx = (x as f32 / w.max(1.0) - 0.5) * 2.0;
                    let d2 = (nx * nx + ny * ny) * 0.5;
                    let vig = (1.0 - d2 * adj.vignette * 0.95).clamp(0.1, 1.0);
                    r *= vig;
                    g *= vig;
                    b *= vig;
                }

                p[0] = (r.clamp(0.0, 1.0) * 255.0) as u8;
                p[1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
                p[2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            }
        });
}

#[inline]
fn eval_color_filter(kind: VideoFilterKind, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let luma = (0.299 * r + 0.587 * g + 0.114 * b).clamp(0.0, 1.0);
    match kind {
        VideoFilterKind::None => (r, g, b),
        VideoFilterKind::TealOrange => {
            let hi = luma.powf(0.8);
            let sh = 1.0 - hi;
            (
                r * (1.0 + hi * 0.25) - sh * 0.08,
                g * (1.0 + sh * 0.05),
                b * (1.0 + sh * 0.26) - hi * 0.12,
            )
        }
        VideoFilterKind::WarmGolden => (r * 1.16 + 0.04, g * 1.04 + 0.01, b * 0.84),
        VideoFilterKind::CoolCyber => (r * 0.84, g * 1.02, b * 1.2 + 0.04),
        VideoFilterKind::MoodyNoir => {
            let c = ((luma - 0.5) * 1.45 + 0.46).clamp(0.0, 1.0);
            (c * 0.96, c * 0.98, c * 1.04)
        }
        VideoFilterKind::VintageFilm => (
            (r * 1.08 + 0.05).min(1.0),
            (g * 0.96 + 0.04).min(1.0),
            (b * 0.80 + 0.08).min(1.0),
        ),
        VideoFilterKind::VividPop => (
            luma + (r - luma) * 1.45,
            luma + (g - luma) * 1.45,
            luma + (b - luma) * 1.45,
        ),
        VideoFilterKind::PastelDream => (r * 0.78 + 0.22, g * 0.78 + 0.20, b * 0.78 + 0.24),
        VideoFilterKind::EmeraldTpx => (r * 0.65, (g * 1.22 + 0.05).min(1.0), b * 0.85 + 0.04),
        VideoFilterKind::SunsetGlow => ((r * 1.24 + 0.06).min(1.0), g * 0.92 + 0.02, b * 0.98 + 0.05),
        VideoFilterKind::BleachBypass => {
            let sat_r = luma + (r - luma) * 0.45;
            let sat_g = luma + (g - luma) * 0.45;
            let sat_b = luma + (b - luma) * 0.45;
            (
                (sat_r - 0.5) * 1.38 + 0.5,
                (sat_g - 0.5) * 1.38 + 0.5,
                (sat_b - 0.5) * 1.38 + 0.5,
            )
        }
        VideoFilterKind::CyberpunkNeon => ((r * 1.28 + 0.06).min(1.0), g * 0.85, (b * 1.32 + 0.08).min(1.0)),
        VideoFilterKind::MatteFade => (0.09 + r * 0.84, 0.09 + g * 0.85, 0.11 + b * 0.84),
    }
}

fn apply_video_effect(surf: &mut Surface, kind: VideoEffectKind, intensity: f32, time_secs: f64) {
    let amt = intensity.clamp(0.0, 1.0);
    let sel = Selection::new(surf.width, surf.height);
    let run_eff = |s: &Surface, cfg: EffectConfig| cfg.apply(s, &sel, ColorRgba::WHITE, ColorRgba::BLACK);

    match kind {
        VideoEffectKind::None => {}
        VideoEffectKind::GaussianBlur => {
            *surf = run_eff(surf, EffectConfig::GaussianBlur { radius: (amt * 16.0).max(1.0) });
        }
        VideoEffectKind::MotionBlur => {
            *surf = run_eff(surf, EffectConfig::MotionBlur { angle: 0.0, distance: (amt * 24.0).round().max(2.0) as u32 });
        }
        VideoEffectKind::RadialZoomBlur => {
            *surf = run_eff(surf, EffectConfig::ZoomBlur { amount: amt * 45.0 });
        }
        VideoEffectKind::Pixelate => {
            *surf = run_eff(surf, EffectConfig::Pixelate { cell_size: (2.0 + amt * 24.0) as u32 });
        }
        VideoEffectKind::Mosaic => {
            *surf = run_eff(surf, EffectConfig::StainedGlass { cell_size: (8.0 + amt * 26.0) as u32, border_width: 1.5, seed: 42 });
        }
        VideoEffectKind::GlitchRgb => {
            let seed = (time_secs * 18.0) as u32;
            *surf = run_eff(surf, EffectConfig::GlitchVhs { intensity: amt, slice_count: 14, rgb_shift: amt * 22.0, seed });
        }
        VideoEffectKind::ChromaticAberration => {
            *surf = run_eff(surf, EffectConfig::ChromaticAberration { strength: 1.0 + amt * 16.0, radial: true });
        }
        VideoEffectKind::VhsCrt => {
            *surf = run_eff(surf, EffectConfig::CrtScanlines { line_spacing: 3, darkness: amt * 0.75, curvature: amt * 0.25 });
        }
        VideoEffectKind::FilmGrain => {
            let seed = (time_secs * 24.0) as u32;
            *surf = run_eff(surf, EffectConfig::VintageFilm { grain: amt * 0.85, fade: amt * 0.15, warmth: amt * 0.2, seed });
        }
        VideoEffectKind::Vignette => {
            *surf = run_eff(surf, EffectConfig::Vignette { radius: 0.65, density: amt * 0.9 });
        }
        VideoEffectKind::BloomGlow => {
            *surf = run_eff(surf, EffectConfig::CinematicBloom { threshold: 175.0, intensity: amt * 1.4, anamorphic_streak: amt * 0.35 });
        }
        VideoEffectKind::ComicInk => {
            *surf = run_eff(surf, EffectConfig::Outline { thickness: 2, intensity: 40.0 + amt * 45.0 });
        }
        VideoEffectKind::Halftone => {
            *surf = run_eff(surf, EffectConfig::ComicHalftone { dot_size: 4.0 + amt * 8.0, angle: 30.0, color_mode: true });
        }
        VideoEffectKind::OilPaint => {
            *surf = run_eff(surf, EffectConfig::OilPainting { brush_size: (2.0 + amt * 3.0) as u32, coarseness: 16 });
        }
        VideoEffectKind::Crystallize => {
            *surf = run_eff(surf, EffectConfig::Kuwahara { radius: (2.0 + amt * 3.0) as u32 });
        }
        VideoEffectKind::Sharpen => {
            *surf = run_eff(surf, EffectConfig::Sharpen { amount: amt * 2.0 });
        }
        VideoEffectKind::EdgeGlow => {
            *surf = run_eff(surf, EffectConfig::EdgeDetect { angle: 45.0 });
        }
        VideoEffectKind::MirrorSplit => {
            let w = surf.width as usize;
            let half = w / 2;
            surf.data.par_chunks_exact_mut(w * 4).for_each(|row| {
                for x in half..w {
                    let src_x = (w - 1 - x).min(half.saturating_sub(1));
                    let s = [row[src_x * 4], row[src_x * 4 + 1], row[src_x * 4 + 2], row[src_x * 4 + 3]];
                    row[x * 4..x * 4 + 4].copy_from_slice(&s);
                }
            });
        }
        VideoEffectKind::Kaleidoscope => {
            *surf = run_eff(surf, EffectConfig::Kaleidoscope { segments: 6, rotation: (time_secs * 20.0) as f32 });
        }
        VideoEffectKind::CameraShake => {
            let dx = ((time_secs * 37.0).sin() as f32 * amt * 18.0) as i32;
            let dy = ((time_secs * 53.0).cos() as f32 * amt * 14.0) as i32;
            let src = surf.clone();
            let w = surf.width as i32;
            let h = surf.height as i32;
            surf.data.par_chunks_exact_mut(w as usize * 4).enumerate().for_each(|(y, row)| {
                let sy = (y as i32 + dy).clamp(0, h - 1) as u32;
                for x in 0..w as usize {
                    let sx = (x as i32 + dx).clamp(0, w - 1) as u32;
                    row[x * 4..x * 4 + 4].copy_from_slice(&src.get_pixel(sx, sy));
                }
            });
        }
        VideoEffectKind::ZoomPulse => {
            let pulse = 1.0f32 + ((time_secs * 8.0).sin().abs() as f32) * amt * 0.16;
            let src = surf.clone();
            let w = surf.width as f32;
            let h = surf.height as f32;
            surf.data.par_chunks_exact_mut(surf.width as usize * 4).enumerate().for_each(|(y, row)| {
                let sy = ((y as f32 - h * 0.5) / pulse + h * 0.5).clamp(0.0, h - 1.0) as u32;
                for x in 0..surf.width as usize {
                    let sx = ((x as f32 - w * 0.5) / pulse + w * 0.5).clamp(0.0, w - 1.0) as u32;
                    row[x * 4..x * 4 + 4].copy_from_slice(&src.get_pixel(sx, sy));
                }
            });
        }
        VideoEffectKind::FlashStrobe => {
            let flash = ((time_secs * 12.0).sin().max(0.0) as f32).powi(3) * amt * 0.85;
            if flash > 0.02 {
                surf.data.par_chunks_exact_mut(4).for_each(|p| {
                    p[0] = (p[0] as f32 + (255.0 - p[0] as f32) * flash) as u8;
                    p[1] = (p[1] as f32 + (255.0 - p[1] as f32) * flash) as u8;
                    p[2] = (p[2] as f32 + (255.0 - p[2] as f32) * flash) as u8;
                });
            }
        }
        VideoEffectKind::Grayscale => {
            surf.data.par_chunks_exact_mut(4).for_each(|p| {
                let g = (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) as u8;
                p[0] = (p[0] as f32 * (1.0 - amt) + g as f32 * amt) as u8;
                p[1] = (p[1] as f32 * (1.0 - amt) + g as f32 * amt) as u8;
                p[2] = (p[2] as f32 * (1.0 - amt) + g as f32 * amt) as u8;
            });
        }
        VideoEffectKind::Invert => {
            surf.data.par_chunks_exact_mut(4).for_each(|p| {
                p[0] = (p[0] as f32 * (1.0 - amt) + (255 - p[0]) as f32 * amt) as u8;
                p[1] = (p[1] as f32 * (1.0 - amt) + (255 - p[1]) as f32 * amt) as u8;
                p[2] = (p[2] as f32 * (1.0 - amt) + (255 - p[2]) as f32 * amt) as u8;
            });
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn composite_clip_onto_canvas(
    dst: &mut Surface,
    src: &Surface,
    pos_x: f32,
    pos_y: f32,
    scale: f32,
    rotation_deg: f32,
    opacity: f32,
    flip_h: bool,
    flip_v: bool,
    blend: BlendMode,
    mask_shape: ClipMaskShape,
    mask_feather: f32,
    mask_invert: bool,
    wipe_l: f32,
    wipe_r: f32,
) {
    let dw = dst.width as f32;
    let dh = dst.height as f32;
    let sw = src.width as f32;
    let sh = src.height as f32;
    if sw < 1.0 || sh < 1.0 {
        return;
    }

    let fit_scale = (dw / sw).min(dh / sh);
    let total_scale = (fit_scale * scale).max(1e-4);
    let inv_scale = 1.0 / total_scale;

    let cx = dw * (0.5 + pos_x);
    let cy = dh * (0.5 + pos_y);
    let dw_u = dst.width as usize;
    let dh_u = dst.height as usize;
    let sw_u = src.width as usize;
    let sh_u = src.height as usize;

    // Ultra-fast axis-aligned fast path (ZERO per-pixel trig/rotation/mask SDF!) — 5-8× faster for normal video/image clips!
    if rotation_deg.abs() < 1e-3 && mask_shape == ClipMaskShape::None && wipe_l <= 0.001 && wipe_r >= 0.999 {
        let half_w = sw * total_scale * 0.5;
        let half_h = sh * total_scale * 0.5;
        let x_min = ((cx - half_w).floor() as isize).clamp(0, dw_u as isize) as usize;
        let x_max = ((cx + half_w).ceil() as isize).clamp(0, dw_u as isize) as usize;
        let y_min = ((cy - half_h).floor() as isize).clamp(0, dh_u as isize) as usize;
        let y_max = ((cy + half_h).ceil() as isize).clamp(0, dh_u as isize) as usize;
        if x_min >= x_max || y_min >= y_max {
            return;
        }
        let op_u8 = (opacity * 255.0).round().clamp(0.0, 255.0) as u8;
        if op_u8 == 0 {
            return;
        }
        // Direct 1:1 fullscreen opaque fast-copy when sizes & position match!
        if !flip_h
            && !flip_v
            && blend == BlendMode::Normal
            && op_u8 == 255
            && sw_u == dw_u
            && sh_u == dh_u
            && pos_x.abs() < 1e-4
            && pos_y.abs() < 1e-4
            && (scale - 1.0).abs() < 1e-4
        {
            dst.data
                .par_chunks_exact_mut(dw_u * 4)
                .zip(src.data.par_chunks_exact(sw_u * 4))
                .for_each(|(drow, srow)| {
                    for x in 0..dw_u {
                        let i = x * 4;
                        let sa = srow[i + 3];
                        if sa == 0 {
                            continue;
                        }
                        if sa == 255 {
                            drow[i..i + 4].copy_from_slice(&srow[i..i + 4]);
                        } else {
                            let out_px = BlendMode::Normal.composite(
                                [drow[i], drow[i + 1], drow[i + 2], drow[i + 3]],
                                [srow[i], srow[i + 1], srow[i + 2], sa],
                                255,
                            );
                            drow[i..i + 4].copy_from_slice(&out_px);
                        }
                    }
                });
            return;
        }

        // Precompute source X byte offset LUT once for the visible horizontal span!
        let x_lut: Vec<usize> = (x_min..x_max)
            .map(|x| {
                let mut u = ((x as f32 + 0.5 - cx) * inv_scale) / sw + 0.5;
                if flip_h {
                    u = 1.0 - u;
                }
                ((u * sw).clamp(0.0, sw - 1.001) as usize) * 4
            })
            .collect();
        let src_data = &src.data;
        let is_normal_opaque = blend == BlendMode::Normal && op_u8 == 255;

        dst.data[y_min * dw_u * 4..y_max * dw_u * 4]
            .par_chunks_exact_mut(dw_u * 4)
            .enumerate()
            .for_each(|(dy_i, row)| {
                let y = y_min + dy_i;
                let mut v = ((y as f32 + 0.5 - cy) * inv_scale) / sh + 0.5;
                if flip_v {
                    v = 1.0 - v;
                }
                let sy = (v * sh).clamp(0.0, sh - 1.001) as usize;
                let srow_off = sy * sw_u * 4;
                for (dx_i, &sx_off) in x_lut.iter().enumerate() {
                    let si = srow_off + sx_off;
                    let sa = src_data[si + 3];
                    if sa == 0 {
                        continue;
                    }
                    let di = (x_min + dx_i) * 4;
                    if is_normal_opaque && sa == 255 {
                        row[di..di + 4].copy_from_slice(&src_data[si..si + 4]);
                    } else {
                        let out_px = blend.composite(
                            [row[di], row[di + 1], row[di + 2], row[di + 3]],
                            [src_data[si], src_data[si + 1], src_data[si + 2], sa],
                            op_u8,
                        );
                        row[di..di + 4].copy_from_slice(&out_px);
                    }
                }
            });
        return;
    }

    let rad = -rotation_deg.to_radians();
    let cos_r = rad.cos();
    let sin_r = rad.sin();
    let feather = mask_feather.max(0.005);

    dst.data
        .par_chunks_exact_mut(dst.width as usize * 4)
        .enumerate()
        .for_each(|(y, row)| {
            let dy = y as f32 + 0.5 - cy;
            for x in 0..dst.width as usize {
                let dx = x as f32 + 0.5 - cx;
                let rx = (dx * cos_r - dy * sin_r) * inv_scale;
                let ry = (dx * sin_r + dy * cos_r) * inv_scale;

                let mut u = rx / sw + 0.5;
                let mut v = ry / sh + 0.5;
                if u < 0.0 || u >= 1.0 || v < 0.0 || v >= 1.0 {
                    continue;
                }
                if u < wipe_l || u > wipe_r {
                    continue;
                }

                let mut mask_a = 1.0f32;
                if mask_shape != ClipMaskShape::None {
                    let mu = u * 2.0 - 1.0;
                    let mv = v * 2.0 - 1.0;
                    let sdf = match mask_shape {
                        ClipMaskShape::None => -1.0,
                        ClipMaskShape::Rectangle => mu.abs().max(mv.abs()) - 0.82,
                        ClipMaskShape::Circle => (mu * mu + mv * mv).sqrt() - 0.88,
                        ClipMaskShape::SplitLeft => mu,
                        ClipMaskShape::SplitTop => mv,
                        ClipMaskShape::Heart => {
                            let hx = mu * 1.25;
                            let hy = -mv * 1.25 + 0.15;
                            let a = hx * hx + hy * hy - 0.72;
                            a * a * a - hx * hx * hy * hy * hy
                        }
                    };
                    let mut m = (0.5 - sdf / (feather * 2.0)).clamp(0.0, 1.0);
                    if mask_invert {
                        m = 1.0 - m;
                    }
                    mask_a = m;
                    if mask_a <= 0.005 {
                        continue;
                    }
                }

                if flip_h {
                    u = 1.0 - u;
                }
                if flip_v {
                    v = 1.0 - v;
                }
                let sx = (u * sw).clamp(0.0, sw - 1.001) as u32;
                let sy = (v * sh).clamp(0.0, sh - 1.001) as u32;
                let sp = src.get_pixel(sx, sy);
                if sp[3] == 0 {
                    continue;
                }
                let eff_op = (opacity * mask_a * 255.0).round().clamp(0.0, 255.0) as u8;
                let out_px = blend.composite(
                    [row[x * 4], row[x * 4 + 1], row[x * 4 + 2], row[x * 4 + 3]],
                    sp,
                    eff_op,
                );
                row[x * 4..x * 4 + 4].copy_from_slice(&out_px);
            }
        });
}
