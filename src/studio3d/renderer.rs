use rayon::prelude::*;

use crate::engine::Surface;

use super::mesh::{Mat4, Vec3};
use super::{
    Camera3D, ExternalTextures3D, GizmoMode3D, LightKind, Scene3D, ShadingMode, TextureSource3D,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoAxis {
    X,
    Y,
    Z,
}

#[derive(Clone, Copy)]
struct ScreenTri {
    x0: f32, y0: f32, z0: f32, inv_w0: f32,
    x1: f32, y1: f32, z1: f32, inv_w1: f32,
    x2: f32, y2: f32, z2: f32, inv_w2: f32,
    wpos0: Vec3, wpos1: Vec3, wpos2: Vec3,
    n0: Vec3, n1: Vec3, n2: Vec3,
    uv0: [f32; 2], uv1: [f32; 2], uv2: [f32; 2],
    obj_idx: usize,
    min_x: i32, max_x: i32,
    min_y: i32, max_y: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct RayHit3D {
    pub object_id: u64,
    pub object_idx: usize,
    pub distance: f32,
    pub uv: [f32; 2],
}

/// Test whether normalized canvas pointer `(nx, ny)` hits the X/Y/Z axis handle of the selected object's 3D gizmo!
pub fn pick_gizmo_axis(scene: &Scene3D, nx: f32, ny: f32, aspect: f32) -> Option<GizmoAxis> {
    let sel = scene.selected_object()?;
    let vp = scene.camera.view_proj(aspect);
    let p = sel.position;
    let len = (scene.camera.distance * 0.24).clamp(0.65, 2.2);

    let (ox, oy) = project_norm(vp, p)?;
    let axes = [
        (GizmoAxis::X, p.add(Vec3::new(len, 0.0, 0.0))),
        (GizmoAxis::Y, p.add(Vec3::new(0.0, len, 0.0))),
        (GizmoAxis::Z, p.add(Vec3::new(0.0, 0.0, len))),
    ];

    let mut best: Option<(GizmoAxis, f32)> = None;
    for (axis, tip) in axes {
        if let Some((tx, ty)) = project_norm(vp, tip) {
            let d = point_seg_dist(nx, ny, ox, oy, tx, ty);
            if d < 0.032 && best.map(|(_, bd)| d < bd).unwrap_or(true) {
                best = Some((axis, d));
            }
        }
    }
    best.map(|(a, _)| a)
}

fn point_seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    if l2 < 1e-6 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * vx + (py - ay) * vy) / l2).clamp(0.0, 1.0);
    let cx = ax + vx * t;
    let cy = ay + vy * t;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Cast a camera ray from normalized viewport coordinates `nx, ny in [0..1]` into the 3D scene!
/// Powers click-to-select objects, drag-video-onto-3D-object targeting, AND real-time 3D Surface Painting!
pub fn raycast_scene(scene: &Scene3D, nx: f32, ny: f32, aspect: f32) -> Option<RayHit3D> {
    let (ray_o, ray_d) = scene.camera.screen_ray(nx, ny, aspect);
    let mut best: Option<RayHit3D> = None;

    for (obj_idx, obj) in scene.objects.iter().enumerate() {
        if !obj.visible {
            continue;
        }
        let model = Mat4::trs(obj.position, obj.rotation_deg, obj.scale);
        let mesh = &obj.cached_mesh;
        for &[i0, i1, i2] in &mesh.indices {
            let v0 = model.transform_point(mesh.vertices[i0].pos);
            let v1 = model.transform_point(mesh.vertices[i1].pos);
            let v2 = model.transform_point(mesh.vertices[i2].pos);

            let e1 = v1.sub(v0);
            let e2 = v2.sub(v0);
            let h = ray_d.cross(e2);
            let a = e1.dot(h);
            if a.abs() < 1e-6 {
                continue;
            }
            let f = 1.0 / a;
            let s = ray_o.sub(v0);
            let u = f * s.dot(h);
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = f * ray_d.dot(q);
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = f * e2.dot(q);
            if t > 0.05 && best.map(|b| t < b.distance).unwrap_or(true) {
                let w = 1.0 - u - v;
                let uv0 = mesh.vertices[i0].uv;
                let uv1 = mesh.vertices[i1].uv;
                let uv2 = mesh.vertices[i2].uv;
                best = Some(RayHit3D {
                    object_id: obj.id,
                    object_idx: obj_idx,
                    distance: t,
                    uv: [
                        uv0[0] * w + uv1[0] * u + uv2[0] * v,
                        uv0[1] * w + uv1[1] * u + uv2[1] * v,
                    ],
                });
            }
        }
    }
    best
}

/// High-quality parallel `rayon` Z-buffered 3D Rasterizer (Quality > Performance!):
/// - Smooth bilinear-filtered textures (crisp LIVE VIDEO frames & 2D drawings mapped onto 3D faces!)
/// - Perspective-correct Blinn-Phong + Metallic/Roughness + Hemisphere Ambient + Fresnel Specular
/// - True transparent alpha compositing so 3D scenes layer freely in front of or between 2D & Video layers!
/// - Crisp Blender-style XYZ Move/Rotate/Scale Gizmo & subtle Grid when `show_gizmos` is enabled.
pub fn render_scene_3d(
    scene: &Scene3D,
    width: u32,
    height: u32,
    show_gizmos: bool,
    ext_tex: &ExternalTextures3D<'_>,
) -> Surface {
    let w = width.max(32) as usize;
    let h = height.max(32) as usize;
    let wf = w as f32;
    let hf = h as f32;
    let aspect = wf / hf;

    let mut surf = Surface::new(width.max(32), height.max(32));

    // 1. Optional Background Sky Gradient (skipped when `transparent_bg == true` so 2D/Video shows behind!)
    if !scene.transparent_bg {
        let top = scene.sky_top;
        let bot = scene.sky_bottom;
        surf.data
            .par_chunks_exact_mut(w * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let t = y as f32 / hf;
                let r = (top.r as f32 * (1.0 - t) + bot.r as f32 * t) as u8;
                let g = (top.g as f32 * (1.0 - t) + bot.g as f32 * t) as u8;
                let b = (top.b as f32 * (1.0 - t) + bot.b as f32 * t) as u8;
                for px in row.chunks_exact_mut(4) {
                    px[0] = r;
                    px[1] = g;
                    px[2] = b;
                    px[3] = 255;
                }
            });
    }

    let eye = scene.camera.eye_position();
    let vp = scene.camera.view_proj(aspect);

    // 2. Transform & project triangles
    let mut tris: Vec<ScreenTri> = Vec::with_capacity(4096);
    for (obj_idx, obj) in scene.objects.iter().enumerate() {
        if !obj.visible {
            continue;
        }
        let model = Mat4::trs(obj.position, obj.rotation_deg, obj.scale);
        let rot_mat = Mat4::rotation_euler_deg(obj.rotation_deg);
        let mvp = vp.mul(model);
        let mesh = &obj.cached_mesh;

        for &[i0, i1, i2] in &mesh.indices {
            let v0 = mesh.vertices[i0];
            let v1 = mesh.vertices[i1];
            let v2 = mesh.vertices[i2];

            let c0 = mvp.project_clip(v0.pos);
            let c1 = mvp.project_clip(v1.pos);
            let c2 = mvp.project_clip(v2.pos);
            if c0[3] <= 0.08 || c1[3] <= 0.08 || c2[3] <= 0.08 {
                continue;
            }
            let iw0 = 1.0 / c0[3];
            let iw1 = 1.0 / c1[3];
            let iw2 = 1.0 / c2[3];

            let x0 = (c0[0] * iw0 * 0.5 + 0.5) * wf;
            let y0 = (0.5 - c0[1] * iw0 * 0.5) * hf;
            let z0 = c0[2] * iw0;
            let x1 = (c1[0] * iw1 * 0.5 + 0.5) * wf;
            let y1 = (0.5 - c1[1] * iw1 * 0.5) * hf;
            let z1 = c1[2] * iw1;
            let x2 = (c2[0] * iw2 * 0.5 + 0.5) * wf;
            let y2 = (0.5 - c2[1] * iw2 * 0.5) * hf;
            let z2 = c2[2] * iw2;

            let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
            if !obj.material.double_sided && scene.shading != ShadingMode::Wireframe && area > 0.0 {
                continue;
            }
            if area.abs() < 0.08 {
                continue;
            }

            let min_x = x0.min(x1).min(x2).floor().max(0.0) as i32;
            let max_x = x0.max(x1).max(x2).ceil().min(wf - 1.0) as i32;
            let min_y = y0.min(y1).min(y2).floor().max(0.0) as i32;
            let max_y = y0.max(y1).max(y2).ceil().min(hf - 1.0) as i32;
            if min_x > max_x || min_y > max_y {
                continue;
            }

            tris.push(ScreenTri {
                x0, y0, z0, inv_w0: iw0,
                x1, y1, z1, inv_w1: iw1,
                x2, y2, z2, inv_w2: iw2,
                wpos0: model.transform_point(v0.pos),
                wpos1: model.transform_point(v1.pos),
                wpos2: model.transform_point(v2.pos),
                n0: rot_mat.transform_dir(v0.normal).normalized(),
                n1: rot_mat.transform_dir(v1.normal).normalized(),
                n2: rot_mat.transform_dir(v2.normal).normalized(),
                uv0: v0.uv,
                uv1: v1.uv,
                uv2: v2.uv,
                obj_idx,
                min_x, max_x, min_y, max_y,
            });
        }
    }

    // 3. Optional Subtle Floor Grid (drawn only when editing 3D with gizmos visible!)
    let mut zbuf = vec![f32::INFINITY; w * h];
    if show_gizmos && scene.show_grid {
        draw_world_grid(&mut surf, vp, w, h);
    }

    // 4. Parallel Band Rasterization with Crisp Bilinear Texture Filtering!
    if scene.shading == ShadingMode::Wireframe {
        for tri in &tris {
            let is_sel = scene.selected_obj_id == Some(scene.objects[tri.obj_idx].id);
            let col = if is_sel { [30, 238, 118, 255] } else { [175, 200, 195, 220] };
            draw_line_2d(&mut surf, tri.x0, tri.y0, tri.x1, tri.y1, col, 1);
            draw_line_2d(&mut surf, tri.x1, tri.y1, tri.x2, tri.y2, col, 1);
            draw_line_2d(&mut surf, tri.x2, tri.y2, tri.x0, tri.y0, col, 1);
        }
    } else {
        let band_h = 16usize;
        let num_bands = (h + band_h - 1) / band_h;
        let data_ptr = surf.data.as_mut_ptr() as usize;
        let z_ptr = zbuf.as_mut_ptr() as usize;

        (0..num_bands).into_par_iter().for_each(|bi| {
            let y_start = (bi * band_h) as i32;
            let y_end = ((bi + 1) * band_h).min(h) as i32 - 1;
            let rgba_slice = unsafe { std::slice::from_raw_parts_mut(data_ptr as *mut u8, w * h * 4) };
            let z_slice = unsafe { std::slice::from_raw_parts_mut(z_ptr as *mut f32, w * h) };

            for tri in &tris {
                if tri.max_y < y_start || tri.min_y > y_end {
                    continue;
                }
                let ty0 = tri.min_y.max(y_start);
                let ty1 = tri.max_y.min(y_end);
                let area = (tri.x1 - tri.x0) * (tri.y2 - tri.y0) - (tri.y1 - tri.y0) * (tri.x2 - tri.x0);
                let inv_area = 1.0 / area;
                let obj = &scene.objects[tri.obj_idx];
                let mat = &obj.material;
                let is_sel = scene.selected_obj_id == Some(obj.id);

                // Resolve active texture source (Live Video Clip -> Live 2D Layer -> Static/Painted -> Solid!)
                let active_tex: Option<&Surface> = match mat.texture_source {
                    TextureSource3D::LiveVideoClip(cid) => ext_tex.video_frames.get(&cid),
                    TextureSource3D::Live2DLayer(lid) => ext_tex.layer_surfaces.get(&lid).copied(),
                    TextureSource3D::StaticOrPainted => obj.texture.as_ref(),
                    TextureSource3D::SolidColor => None,
                };
                let is_live_video = matches!(mat.texture_source, TextureSource3D::LiveVideoClip(_));

                for y in ty0..=ty1 {
                    let py = y as f32 + 0.5;
                    let row_off = y as usize * w;
                    for x in tri.min_x..=tri.max_x {
                        let px = x as f32 + 0.5;
                        let b0 = ((tri.x1 - px) * (tri.y2 - py) - (tri.y1 - py) * (tri.x2 - px)) * inv_area;
                        let b1 = ((tri.x2 - px) * (tri.y0 - py) - (tri.y2 - py) * (tri.x0 - px)) * inv_area;
                        let b2 = 1.0 - b0 - b1;
                        if b0 < 0.0 || b1 < 0.0 || b2 < 0.0 {
                            continue;
                        }

                        let w_interp = b0 * tri.inv_w0 + b1 * tri.inv_w1 + b2 * tri.inv_w2;
                        let z = b0 * tri.z0 + b1 * tri.z1 + b2 * tri.z2;
                        let p_idx = row_off + x as usize;
                        if z >= z_slice[p_idx] || z < -1.0 || z > 1.0 {
                            continue;
                        }

                        let inv_wi = 1.0 / w_interp.max(1e-6);
                        let pw0 = b0 * tri.inv_w0 * inv_wi;
                        let pw1 = b1 * tri.inv_w1 * inv_wi;
                        let pw2 = b2 * tri.inv_w2 * inv_wi;

                        let wpos = Vec3::new(
                            tri.wpos0.x * pw0 + tri.wpos1.x * pw1 + tri.wpos2.x * pw2,
                            tri.wpos0.y * pw0 + tri.wpos1.y * pw1 + tri.wpos2.y * pw2,
                            tri.wpos0.z * pw0 + tri.wpos1.z * pw1 + tri.wpos2.z * pw2,
                        );
                        let mut n = Vec3::new(
                            tri.n0.x * pw0 + tri.n1.x * pw1 + tri.n2.x * pw2,
                            tri.n0.y * pw0 + tri.n1.y * pw1 + tri.n2.y * pw2,
                            tri.n0.z * pw0 + tri.n1.z * pw1 + tri.n2.z * pw2,
                        )
                        .normalized();
                        let view_dir = eye.sub(wpos).normalized();
                        if n.dot(view_dir) < 0.0 {
                            n = n.scale(-1.0);
                        }

                        // High-quality Bilinear Texture Sampling!
                        let (ar, ag, ab, tex_alpha) = if scene.shading == ShadingMode::SolidClay {
                            (0.76f32, 0.78f32, 0.80f32, 1.0f32)
                        } else if let Some(tex) = active_tex {
                            let u = ((tri.uv0[0] * pw0 + tri.uv1[0] * pw1 + tri.uv2[0] * pw2) * mat.uv_scale).rem_euclid(1.0);
                            let v = ((tri.uv0[1] * pw0 + tri.uv1[1] * pw1 + tri.uv2[1] * pw2) * mat.uv_scale).rem_euclid(1.0);
                            let tp = tex.sample_bilinear(
                                u * (tex.width.saturating_sub(1)) as f32,
                                v * (tex.height.saturating_sub(1)) as f32,
                            );
                            // Live videos keep vibrant true colors without tint darkening!
                            if is_live_video {
                                (tp[0] as f32 / 255.0, tp[1] as f32 / 255.0, tp[2] as f32 / 255.0, tp[3] as f32 / 255.0)
                            } else {
                                (
                                    (tp[0] as f32 / 255.0) * (mat.base_color.r as f32 / 255.0),
                                    (tp[1] as f32 / 255.0) * (mat.base_color.g as f32 / 255.0),
                                    (tp[2] as f32 / 255.0) * (mat.base_color.b as f32 / 255.0),
                                    tp[3] as f32 / 255.0,
                                )
                            }
                        } else {
                            (
                                mat.base_color.r as f32 / 255.0,
                                mat.base_color.g as f32 / 255.0,
                                mat.base_color.b as f32 / 255.0,
                                1.0,
                            )
                        };

                        if tex_alpha < 0.04 {
                            continue;
                        }

                        // Hemisphere Ambient + Slight self-lit boost for Video screens so video stays vivid!
                        let hemi = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
                        let amb_i = if is_live_video { scene.ambient_intensity.max(0.62) } else { scene.ambient_intensity };
                        let mut cr = ar * amb_i * (scene.ambient_ground.r as f32 * (1.0 - hemi) + scene.ambient_sky.r as f32 * hemi) / 255.0;
                        let mut cg = ag * amb_i * (scene.ambient_ground.g as f32 * (1.0 - hemi) + scene.ambient_sky.g as f32 * hemi) / 255.0;
                        let mut cb = ab * amb_i * (scene.ambient_ground.b as f32 * (1.0 - hemi) + scene.ambient_sky.b as f32 * hemi) / 255.0;

                        let shininess = 2.0 + (1.0 - mat.roughness.clamp(0.04, 1.0)).powi(2) * 110.0;
                        let fresnel = (1.0 - n.dot(view_dir).clamp(0.0, 1.0)).powi(4);
                        let spec_strength = (0.16 + mat.metallic * 0.72 + fresnel * 0.22).min(1.0);

                        for light in &scene.lights {
                            if !light.enabled {
                                continue;
                            }
                            let (ldir, atten) = match light.kind {
                                LightKind::Directional => (light.direction.scale(-1.0).normalized(), 1.0f32),
                                LightKind::Point => {
                                    let d = light.position.sub(wpos);
                                    let dist = d.len().max(0.05);
                                    (d.scale(1.0 / dist), 1.0 / (1.0 + 0.08 * dist + 0.025 * dist * dist))
                                }
                                LightKind::Spot => {
                                    let d = light.position.sub(wpos);
                                    let dist = d.len().max(0.05);
                                    let l = d.scale(1.0 / dist);
                                    let spot_cos = l.scale(-1.0).dot(light.direction.normalized());
                                    let cone = ((spot_cos - 0.72) / 0.22).clamp(0.0, 1.0);
                                    (l, cone / (1.0 + 0.07 * dist + 0.02 * dist * dist))
                                }
                            };

                            let mut ndl = n.dot(ldir).max(0.0);
                            if scene.shading == ShadingMode::ToonCel {
                                ndl = if ndl > 0.65 { 1.0 } else if ndl > 0.22 { 0.55 } else { 0.14 };
                            }
                            let hvec = ldir.add(view_dir).normalized();
                            let spec = if ndl > 0.0 {
                                n.dot(hvec).max(0.0).powf(shininess) * spec_strength
                            } else {
                                0.0
                            };
                            let li = light.intensity * atten;
                            let lr = light.color.r as f32 / 255.0;
                            let lg = light.color.g as f32 / 255.0;
                            let lb = light.color.b as f32 / 255.0;

                            cr += (ar * ndl * (1.0 - mat.metallic * 0.45) + spec * (1.0 - mat.metallic + ar * mat.metallic)) * lr * li;
                            cg += (ag * ndl * (1.0 - mat.metallic * 0.45) + spec * (1.0 - mat.metallic + ag * mat.metallic)) * lg * li;
                            cb += (ab * ndl * (1.0 - mat.metallic * 0.45) + spec * (1.0 - mat.metallic + ab * mat.metallic)) * lb * li;
                        }

                        if mat.emission > 0.005 {
                            cr += ar * mat.emission;
                            cg += ag * mat.emission;
                            cb += ab * mat.emission;
                        }

                        if show_gizmos && is_sel {
                            let rim = (1.0 - n.dot(view_dir).abs()).powi(3);
                            if rim > 0.42 {
                                cr = cr * 0.65 + 0.12 * rim;
                                cg = cg * 0.65 + 0.94 * rim;
                                cb = cb * 0.65 + 0.48 * rim;
                            }
                        }

                        // Film-like soft shoulder tone-mapping
                        let tr = (cr / (1.0 + cr * 0.20)).clamp(0.0, 1.0);
                        let tg = (cg / (1.0 + cg * 0.20)).clamp(0.0, 1.0);
                        let tb = (cb / (1.0 + cb * 0.20)).clamp(0.0, 1.0);

                        z_slice[p_idx] = z;
                        let out_off = p_idx * 4;
                        let op = (mat.opacity * tex_alpha).clamp(0.0, 1.0);
                        if op >= 0.99 {
                            rgba_slice[out_off] = (tr * 255.0) as u8;
                            rgba_slice[out_off + 1] = (tg * 255.0) as u8;
                            rgba_slice[out_off + 2] = (tb * 255.0) as u8;
                            rgba_slice[out_off + 3] = 255;
                        } else {
                            let dst_a = rgba_slice[out_off + 3] as f32 / 255.0;
                            let out_a = op + dst_a * (1.0 - op);
                            if out_a > 1e-4 {
                                rgba_slice[out_off] = (((tr * 255.0 * op) + (rgba_slice[out_off] as f32 * dst_a * (1.0 - op))) / out_a) as u8;
                                rgba_slice[out_off + 1] = (((tg * 255.0 * op) + (rgba_slice[out_off + 1] as f32 * dst_a * (1.0 - op))) / out_a) as u8;
                                rgba_slice[out_off + 2] = (((tb * 255.0 * op) + (rgba_slice[out_off + 2] as f32 * dst_a * (1.0 - op))) / out_a) as u8;
                                rgba_slice[out_off + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                            }
                        }
                    }
                }
            }
        });
    }

    // 5. Crisp Blender-Style Transform Gizmo & Light Icons (drawn ONLY when `show_gizmos` is true!)
    if show_gizmos {
        for light in &scene.lights {
            if !light.enabled || light.kind == LightKind::Directional {
                continue;
            }
            if let Some((sx, sy)) = project_point(vp, light.position, wf, hf) {
                draw_circle_2d(&mut surf, sx, sy, 6.0, [light.color.r, light.color.g, light.color.b, 255]);
            }
        }
        if let Some(sel) = scene.selected_object() {
            let p = sel.position;
            let len = (scene.camera.distance * 0.24).clamp(0.65, 2.2);
            if let Some((ox, oy)) = project_point(vp, p, wf, hf) {
                let draw_axis = |surf: &mut Surface, dir: Vec3, col: [u8; 4]| {
                    if let Some((tx, ty)) = project_point(vp, p.add(dir.scale(len)), wf, hf) {
                        draw_line_2d(surf, ox, oy, tx, ty, col, 2);
                        match scene.gizmo_mode {
                            GizmoMode3D::Move => draw_circle_2d(surf, tx, ty, 5.5, col),
                            GizmoMode3D::Rotate => draw_ring_2d(surf, tx, ty, 7.0, col),
                            GizmoMode3D::Scale => draw_box_2d(surf, tx, ty, 5, col),
                        }
                    }
                };
                draw_axis(&mut surf, Vec3::new(1.0, 0.0, 0.0), [245, 72, 82, 255]);
                draw_axis(&mut surf, Vec3::new(0.0, 1.0, 0.0), [36, 238, 118, 255]);
                draw_axis(&mut surf, Vec3::new(0.0, 0.0, 1.0), [78, 165, 255, 255]);
                draw_circle_2d(&mut surf, ox, oy, 4.0, [255, 255, 255, 255]);
            }
        }
    }

    surf
}

fn project_norm(vp: Mat4, p: Vec3) -> Option<(f32, f32)> {
    let c = vp.project_clip(p);
    if c[3] <= 0.05 {
        return None;
    }
    let iw = 1.0 / c[3];
    Some((c[0] * iw * 0.5 + 0.5, 0.5 - c[1] * iw * 0.5))
}

fn project_point(vp: Mat4, p: Vec3, w: f32, h: f32) -> Option<(f32, f32)> {
    let (nx, ny) = project_norm(vp, p)?;
    Some((nx * w, ny * h))
}

fn draw_world_grid(surf: &mut Surface, vp: Mat4, w: usize, h: usize) {
    let wf = w as f32;
    let hf = h as f32;
    let grid_col = [85, 102, 98, 120];
    for i in -6..=6 {
        let f = i as f32;
        if let (Some((x0, y0)), Some((x1, y1))) = (
            project_point(vp, Vec3::new(f, -0.5, -6.0), wf, hf),
            project_point(vp, Vec3::new(f, -0.5, 6.0), wf, hf),
        ) {
            let col = if i == 0 { [75, 145, 240, 175] } else { grid_col };
            draw_line_2d(surf, x0, y0, x1, y1, col, 1);
        }
        if let (Some((x0, y0)), Some((x1, y1))) = (
            project_point(vp, Vec3::new(-6.0, -0.5, f), wf, hf),
            project_point(vp, Vec3::new(6.0, -0.5, f), wf, hf),
        ) {
            let col = if i == 0 { [230, 80, 90, 175] } else { grid_col };
            draw_line_2d(surf, x0, y0, x1, y1, col, 1);
        }
    }
}

fn draw_line_2d(surf: &mut Surface, x0: f32, y0: f32, x1: f32, y1: f32, col: [u8; 4], thick: i32) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let steps = dx.abs().max(dy.abs()).min(2400.0) as i32;
    if steps <= 0 {
        return;
    }
    let sx = dx / steps as f32;
    let sy = dy / steps as f32;
    let mut x = x0;
    let mut y = y0;
    let w = surf.width as i32;
    let h = surf.height as i32;
    let r = (thick - 1).max(0);
    for _ in 0..=steps {
        let xi = x as i32;
        let yi = y as i32;
        for oy in -r..=r {
            for ox in -r..=r {
                let px = xi + ox;
                let py = yi + oy;
                if px >= 0 && py >= 0 && px < w && py < h {
                    if col[3] == 255 {
                        surf.set_pixel(px as u32, py as u32, col);
                    } else {
                        surf.blend_pixel(px as u32, py as u32, col);
                    }
                }
            }
        }
        x += sx;
        y += sy;
    }
}

fn draw_circle_2d(surf: &mut Surface, cx: f32, cy: f32, r: f32, col: [u8; 4]) {
    let ri = r.ceil() as i32;
    let w = surf.width as i32;
    let h = surf.height as i32;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            if (dx * dx + dy * dy) as f32 <= r * r {
                let x = cx as i32 + dx;
                let y = cy as i32 + dy;
                if x >= 0 && y >= 0 && x < w && y < h {
                    surf.set_pixel(x as u32, y as u32, col);
                }
            }
        }
    }
}

fn draw_ring_2d(surf: &mut Surface, cx: f32, cy: f32, r: f32, col: [u8; 4]) {
    let ri = (r + 1.0).ceil() as i32;
    let w = surf.width as i32;
    let h = surf.height as i32;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            if (d - r).abs() <= 1.6 {
                let x = cx as i32 + dx;
                let y = cy as i32 + dy;
                if x >= 0 && y >= 0 && x < w && y < h {
                    surf.set_pixel(x as u32, y as u32, col);
                }
            }
        }
    }
}

fn draw_box_2d(surf: &mut Surface, cx: f32, cy: f32, half: i32, col: [u8; 4]) {
    let w = surf.width as i32;
    let h = surf.height as i32;
    for dy in -half..=half {
        for dx in -half..=half {
            let x = cx as i32 + dx;
            let y = cy as i32 + dy;
            if x >= 0 && y >= 0 && x < w && y < h {
                surf.set_pixel(x as u32, y as u32, col);
            }
        }
    }
}

impl Camera3D {
    pub fn eye_position(&self) -> Vec3 {
        let cy = self.yaw_deg.to_radians().cos();
        let sy = self.yaw_deg.to_radians().sin();
        let cp = self.pitch_deg.clamp(-85.0, 85.0).to_radians().cos();
        let sp = self.pitch_deg.clamp(-85.0, 85.0).to_radians().sin();
        Vec3::new(
            self.target.x + self.distance * cp * sy,
            self.target.y + self.distance * sp,
            self.target.z + self.distance * cp * cy,
        )
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let eye = self.eye_position();
        let view = Mat4::look_at(eye, self.target, Vec3::UP);
        let proj = if self.orthographic {
            let hh = self.distance * 0.45;
            Mat4::ortho(hh * aspect, hh, 0.05, 160.0)
        } else {
            Mat4::perspective(self.fov_deg, aspect, 0.08, 160.0)
        };
        proj.mul(view)
    }

    pub fn screen_ray(&self, nx: f32, ny: f32, aspect: f32) -> (Vec3, Vec3) {
        let eye = self.eye_position();
        let forward = self.target.sub(eye).normalized();
        let right = forward.cross(Vec3::UP).normalized();
        let up = right.cross(forward).normalized();

        let ndc_x = nx * 2.0 - 1.0;
        let ndc_y = 1.0 - ny * 2.0;

        if self.orthographic {
            let hh = self.distance * 0.45;
            let hw = hh * aspect;
            let origin = eye.add(right.scale(ndc_x * hw)).add(up.scale(ndc_y * hh));
            (origin, forward)
        } else {
            let half_h = (self.fov_deg.to_radians() * 0.5).tan();
            let half_w = half_h * aspect;
            let dir = forward
                .add(right.scale(ndc_x * half_w))
                .add(up.scale(ndc_y * half_h))
                .normalized();
            (eye, dir)
        }
    }
}
