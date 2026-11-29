use rayon::prelude::*;

use crate::engine::Surface;

use super::mesh::{Mat4, Vec3};
use super::{
    Camera3D, ExternalTextures3D, GizmoMode3D, LightKind, Scene3D, ScreenPlane3D, ShadingMode,
    TextureSource3D,
};

/// Exact Blender-style transform gizmo handle — Move arrows, Rotate orbital rings, AND Scale cubes!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoHandle {
    MoveX,
    MoveY,
    MoveZ,
    RotateX,
    RotateY,
    RotateZ,
    ScaleX,
    ScaleY,
    ScaleZ,
    ScaleUniform,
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
    /// When `Some(plane_idx)`, this triangle belongs to a double-sided 2D/Video Screen Plane in 3D space!
    plane_idx: Option<(usize, bool)>, // (plane_idx, is_back_face)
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

/// Project a world 3D point into normalized viewport coordinates `(nx, ny)` in `[0..1]`.
pub fn project_world_to_norm(scene: &Scene3D, p: Vec3, aspect: f32) -> Option<(f32, f32)> {
    let vp = scene.camera.view_proj(aspect);
    project_norm(vp, p)
}

/// Project a world-space unit axis direction `(axis_dir)` at `world_origin` into a normalized 2D screen direction!
/// Powers 100% Blender-accurate axis dragging from ANY 360° camera angle!
pub fn project_axis_screen_dir(
    scene: &Scene3D,
    world_origin: Vec3,
    axis_dir: Vec3,
    aspect: f32,
) -> Option<(f32, f32)> {
    let vp = scene.camera.view_proj(aspect);
    let (ox, oy) = project_norm(vp, world_origin)?;
    let (tx, ty) = project_norm(vp, world_origin.add(axis_dir))?;
    let dx = (tx - ox) * aspect;
    let dy = ty - oy;
    let len = dx.hypot(dy);
    if len < 1e-4 {
        return None;
    }
    Some((dx / len, dy / len))
}

fn gizmo_world_pos(_scene: &Scene3D, obj: &super::Object3D, ext_base_z: f32) -> Vec3 {
    Vec3::new(obj.position.x, obj.position.y, obj.position.z + ext_base_z)
}

/// Pick the exact Blender gizmo handle under normalized pointer `(nx, ny)` for the selected 3D object.
#[allow(dead_code)]
pub fn pick_gizmo_handle(
    scene: &Scene3D,
    nx: f32,
    ny: f32,
    aspect: f32,
    obj_base_z: f32,
) -> Option<GizmoHandle> {
    let sel = scene.selected_object()?;
    let p = gizmo_world_pos(scene, sel, obj_base_z);
    pick_gizmo_handle_at(scene, p, nx, ny, aspect)
}

/// Pick the exact Blender gizmo handle at ANY world position `p` (powers 3D gizmos on BOTH 3D objects AND 2D/Video/Image clips!).
pub fn pick_gizmo_handle_at(
    scene: &Scene3D,
    p: Vec3,
    nx: f32,
    ny: f32,
    aspect: f32,
) -> Option<GizmoHandle> {
    let vp = scene.camera.view_proj(aspect);
    let len = (scene.camera.distance * 0.24).clamp(0.65, 2.4);
    let (ox, oy) = project_norm(vp, p)?;

    let mut best: Option<(GizmoHandle, f32)> = None;
    let mut consider = |h: GizmoHandle, d: f32, thresh: f32| {
        if d < thresh && best.map(|(_, bd)| d < bd).unwrap_or(true) {
            best = Some((h, d));
        }
    };

    let show_move = matches!(scene.gizmo_mode, GizmoMode3D::All | GizmoMode3D::Move);
    let show_rot = matches!(scene.gizmo_mode, GizmoMode3D::All | GizmoMode3D::Rotate);
    let show_scale = matches!(scene.gizmo_mode, GizmoMode3D::All | GizmoMode3D::Scale);

    // 1. Scale handles (cubes at 0.62*len in All mode, or 1.0*len in Scale mode) + center uniform ring
    //    Checked BEFORE Move shafts so clicking directly on a Scale cube is NEVER stolen by the underlying shaft!
    if show_scale {
        let s_frac = if scene.gizmo_mode == GizmoMode3D::All { 0.62 } else { 1.0 };
        for (h, dir) in [
            (GizmoHandle::ScaleX, Vec3::new(len * s_frac, 0.0, 0.0)),
            (GizmoHandle::ScaleY, Vec3::new(0.0, len * s_frac, 0.0)),
            (GizmoHandle::ScaleZ, Vec3::new(0.0, 0.0, len * s_frac)),
        ] {
            if let Some((tx, ty)) = project_norm(vp, p.add(dir)) {
                let d = ((nx - tx) * aspect).hypot(ny - ty);
                consider(h, d * 0.60, 0.028);
            }
        }
        let d_center = ((nx - ox) * aspect).hypot(ny - oy);
        if (d_center - 0.036).abs() < 0.012 {
            consider(GizmoHandle::ScaleUniform, (d_center - 0.036).abs(), 0.014);
        }
    }

    // 2. Move arrow tips (high priority)
    if show_move {
        for (h, dir) in [
            (GizmoHandle::MoveX, Vec3::new(len, 0.0, 0.0)),
            (GizmoHandle::MoveY, Vec3::new(0.0, len, 0.0)),
            (GizmoHandle::MoveZ, Vec3::new(0.0, 0.0, len)),
        ] {
            if let Some((tx, ty)) = project_norm(vp, p.add(dir)) {
                let d_tip = ((nx - tx) * aspect).hypot(ny - ty);
                consider(h, d_tip * 0.68, 0.032);
            }
        }
    }

    // 3. Rotate orbital rings (radius = 0.80 * len in world space!)
    if show_rot {
        let r = len * 0.80;
        let segs = 28usize;
        let rings = [
            (GizmoHandle::RotateX, Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            (GizmoHandle::RotateY, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
            (GizmoHandle::RotateZ, Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        ];
        for (h, u_ax, v_ax) in rings {
            let mut prev: Option<(f32, f32)> = None;
            for i in 0..=segs {
                let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
                let wp = p.add(u_ax.scale(ang.cos() * r)).add(v_ax.scale(ang.sin() * r));
                let cur = project_norm(vp, wp);
                if let (Some((ax, ay)), Some((bx, by))) = (prev, cur) {
                    let d = point_seg_dist(nx * aspect, ny, ax * aspect, ay, bx * aspect, by);
                    consider(h, d, 0.020);
                }
                prev = cur;
            }
        }
    }

    // 4. Move shafts (fallback when not directly on a Scale cube, Move tip, Uniform ring, or Rotate ring)
    drop(consider);
    if show_move && best.is_none() {
        for (h, dir) in [
            (GizmoHandle::MoveX, Vec3::new(len, 0.0, 0.0)),
            (GizmoHandle::MoveY, Vec3::new(0.0, len, 0.0)),
            (GizmoHandle::MoveZ, Vec3::new(0.0, 0.0, len)),
        ] {
            if let Some((tx, ty)) = project_norm(vp, p.add(dir)) {
                let d_seg = point_seg_dist(nx * aspect, ny, ox * aspect, oy, tx * aspect, ty);
                if d_seg < 0.024 && best.map(|(_, bd)| d_seg < bd).unwrap_or(true) {
                    best = Some((h, d_seg));
                }
            }
        }
    }

    best.map(|(h, _)| h)
}

fn point_seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let l2 = vx * vx + vy * vy;
    if l2 < 1e-6 {
        return (px - ax).hypot(py - ay);
    }
    let t = (((px - ax) * vx + (py - ay) * vy) / l2).clamp(0.0, 1.0);
    let cx = ax + vx * t;
    let cy = ay + vy * t;
    (px - cx).hypot(py - cy)
}

/// Project a 2D plane UV (`[u, v]` in `[0..1]`) onto normalized viewport coordinates `(nx, ny)` in `[0..1]`.
/// Powers accurate 2D brush cursor rings & overlays on moved/tilted/zoomed 3D planes!
#[allow(clippy::too_many_arguments)]
pub fn project_plane_uv_to_norm(
    cam: &Camera3D,
    uv: [f32; 2],
    aspect: f32,
    pos_3d: Vec3,
    rot_3d_deg: Vec3,
    scale_3d: Vec3,
    flat_locked: bool,
) -> Option<(f32, f32)> {
    if cam.is_front_default() && flat_locked {
        return Some((uv[0], uv[1]));
    }
    let vp = cam.view_proj(aspect);
    let base_dist = 5.0f32;
    let screen_half_h = base_dist * (cam.fov_deg.to_radians() * 0.5).tan();
    let screen_half_w = screen_half_h * aspect;
    let model = Mat4::trs(pos_3d, rot_3d_deg, scale_3d);
    let lx = (uv[0] * 2.0 - 1.0) * screen_half_w;
    let ly = (1.0 - uv[1] * 2.0) * screen_half_h;
    let wp = model.transform_point(Vec3::new(lx, ly, 0.0));
    project_norm(vp, wp)
}

/// Raycast a single double-sided 2D/Video/Image `ScreenPlane3D` using only `&Camera3D` (zero heap allocation!).
#[allow(clippy::too_many_arguments)]
pub fn raycast_plane_uv_cam(
    cam: &Camera3D,
    nx: f32,
    ny: f32,
    aspect: f32,
    pos_3d: Vec3,
    rot_3d_deg: Vec3,
    scale_3d: Vec3,
    flat_locked: bool,
) -> Option<(f32, [f32; 2])> {
    let (ray_o, ray_d) = cam.screen_ray(nx, ny, aspect);
    if cam.is_front_default() && flat_locked {
        if (0.0..=1.0).contains(&nx) && (0.0..=1.0).contains(&ny) {
            // Exact Euclidean distance along camera ray (not perpendicular dz!) so background planes never beat front cubes near viewport edges.
            let t = if ray_d.z.abs() > 1e-5 {
                ((pos_3d.z - ray_o.z) / ray_d.z).max(0.05)
            } else {
                (5.0 - pos_3d.z).max(0.05)
            };
            return Some((t, [nx, ny]));
        }
        return None;
    }

    let base_dist = 5.0f32;
    let screen_half_h = base_dist * (cam.fov_deg.to_radians() * 0.5).tan();
    let screen_half_w = screen_half_h * aspect;
    let model = Mat4::trs(pos_3d, rot_3d_deg, scale_3d);

    let verts = [
        (model.transform_point(Vec3::new(-screen_half_w, screen_half_h, 0.0)), [0.0f32, 0.0]),
        (model.transform_point(Vec3::new(screen_half_w, screen_half_h, 0.0)), [1.0, 0.0]),
        (model.transform_point(Vec3::new(screen_half_w, -screen_half_h, 0.0)), [1.0, 1.0]),
        (model.transform_point(Vec3::new(-screen_half_w, -screen_half_h, 0.0)), [0.0, 1.0]),
    ];

    let mut best: Option<(f32, [f32; 2])> = None;
    for &[i0, i1, i2] in &[[0usize, 2, 1], [0, 3, 2]] {
        let (v0, uv0) = verts[i0];
        let (v1, uv1) = verts[i1];
        let (v2, uv2) = verts[i2];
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
        if t > 0.05 && best.map(|(bd, _)| t < bd).unwrap_or(true) {
            let w = 1.0 - u - v;
            best = Some((
                t,
                [
                    uv0[0] * w + uv1[0] * u + uv2[0] * v,
                    uv0[1] * w + uv1[1] * u + uv2[1] * v,
                ],
            ));
        }
    }
    best
}

/// Raycast a single double-sided 2D/Video/Image `ScreenPlane3D` transformed by `(pos_3d, rot_3d_deg, scale_3d)`.
#[allow(clippy::too_many_arguments)]
pub fn raycast_plane_uv(
    scene: &Scene3D,
    nx: f32,
    ny: f32,
    aspect: f32,
    pos_3d: Vec3,
    rot_3d_deg: Vec3,
    scale_3d: Vec3,
    flat_locked: bool,
) -> Option<(f32, [f32; 2])> {
    raycast_plane_uv_cam(&scene.camera, nx, ny, aspect, pos_3d, rot_3d_deg, scale_3d, flat_locked)
}

/// Cast a camera ray from normalized viewport coordinates `nx, ny in [0..1]` into the 3D scene!
/// Respects active timeline Z-offsets (`active_obj_base_z`) so raycasts match rendered 3D objects 1:1!
pub fn raycast_scene(scene: &Scene3D, nx: f32, ny: f32, aspect: f32) -> Option<RayHit3D> {
    raycast_scene_with_z(scene, nx, ny, aspect, None)
}

pub fn raycast_scene_with_z(
    scene: &Scene3D,
    nx: f32,
    ny: f32,
    aspect: f32,
    active_obj_base_z: Option<&std::collections::HashMap<u64, f32>>,
) -> Option<RayHit3D> {
    let (ray_o, ray_d) = scene.camera.screen_ray(nx, ny, aspect);
    let mut best: Option<RayHit3D> = None;

    for (obj_idx, obj) in scene.objects.iter().enumerate() {
        if !obj.visible {
            continue;
        }
        let base_z = if let Some(map) = active_obj_base_z {
            match map.get(&obj.id) {
                Some(&z) => z,
                None => continue, // Hidden outside its timeline duration stretch!
            }
        } else {
            0.0
        };
        let world_pos = Vec3::new(obj.position.x, obj.position.y, obj.position.z + base_z);
        let model = Mat4::trs(world_pos, obj.rotation_deg, obj.scale);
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

/// **High-Performance Unified 2D+Video+3D Rasterizer**:
/// - Pre-binned 16px parallel horizontal bands (`rayon`) -> 4-6× faster on complex meshes!
/// - **True Unified Z-Buffer across 2D Screen Planes, Video Layers & 3D Meshes**:
///   - When camera is front-default (`yaw=0, pitch=0`) and `!plane.perspective_3d`: blits 2D/Video
///     pixel-perfect (ZERO perspective distortion!) while writing exact world Z depth into the Z-buffer
///     so 3D cubes smoothly pass IN FRONT OF, THROUGH, and BEHIND videos!
///   - When camera orbits in 3D space (or `plane.perspective_3d == true`): renders EVERY 2D/Video plane
///     as a real **double-sided 3D screen quad** you can freely orbit 360° around (with a custom Back-Side texture!).
/// - Adaptive interactive resolution (`ext_tex.interactive_fast`) for buttery 60+ FPS dragging/playback!
pub fn render_scene_3d(
    scene: &Scene3D,
    width: u32,
    height: u32,
    show_gizmos: bool,
    ext_tex: &ExternalTextures3D<'_>,
) -> Surface {
    let target_w = width.max(32);
    let target_h = height.max(32);

    // Interactive performance boost while dragging/playing (`0.68x`), OR supersampled SSAA
    // (`1.5x` or `2x2`) on High/Ultra renders & video exports for razor-sharp anti-aliased 3D edges!
    let (rw, rh) = if ext_tex.interactive_fast && target_w > 720 {
        let s = (854.0 / target_w as f32).min(0.68);
        (((target_w as f32 * s) as u32).max(320), ((target_h as f32 * s) as u32).max(180))
    } else if !ext_tex.interactive_fast && ext_tex.quality_aa >= 2 {
        let scale = (3840.0 / target_w.max(target_h) as f32).min(2.0).max(1.0);
        (((target_w as f32 * scale).round() as u32).max(target_w), ((target_h as f32 * scale).round() as u32).max(target_h))
    } else if !ext_tex.interactive_fast && ext_tex.quality_aa == 1 {
        let scale = (2880.0 / target_w.max(target_h) as f32).min(1.5).max(1.0);
        (((target_w as f32 * scale).round() as u32).max(target_w), ((target_h as f32 * scale).round() as u32).max(target_h))
    } else {
        (target_w, target_h)
    };

    let mut surf = render_scene_3d_internal(scene, rw, rh, show_gizmos, ext_tex);

    if rw > target_w || rh > target_h {
        // High-quality parallel box/area SSAA downsample -> razor-sharp anti-aliased 3D silhouettes & planes!
        let mut down = Surface::new(target_w, target_h);
        let sw = rw as usize;
        let sh = rh as usize;
        let dw = target_w as usize;
        let dh = target_h as usize;
        let src = &surf.data;
        let sx_f = sw as f32 / dw as f32;
        let sy_f = sh as f32 / dh as f32;
        down.data
            .par_chunks_exact_mut(dw * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let y0 = ((y as f32 * sy_f).floor() as usize).min(sh - 1);
                let y1 = (((y + 1) as f32 * sy_f).ceil() as usize).clamp(y0 + 1, sh);
                for x in 0..dw {
                    let x0 = ((x as f32 * sx_f).floor() as usize).min(sw - 1);
                    let x1 = (((x + 1) as f32 * sx_f).ceil() as usize).clamp(x0 + 1, sw);
                    let mut sr = 0u32;
                    let mut sg = 0u32;
                    let mut sb = 0u32;
                    let mut sa = 0u32;
                    let mut cnt = 0u32;
                    for sy in y0..y1 {
                        let row_off = sy * sw * 4;
                        for sx in x0..x1 {
                            let i = row_off + sx * 4;
                            let a = src[i + 3] as u32;
                            sr += src[i] as u32 * a;
                            sg += src[i + 1] as u32 * a;
                            sb += src[i + 2] as u32 * a;
                            sa += a;
                            cnt += 1;
                        }
                    }
                    let di = x * 4;
                    if sa > 0 && cnt > 0 {
                        row[di] = (sr / sa).min(255) as u8;
                        row[di + 1] = (sg / sa).min(255) as u8;
                        row[di + 2] = (sb / sa).min(255) as u8;
                        row[di + 3] = (sa / cnt).min(255) as u8;
                    }
                }
            });
        surf = down;
    } else if rw != target_w || rh != target_h {
        let mut upscaled = Surface::new(target_w, target_h);
        let sw = rw as usize;
        let sh = rh as usize;
        let dw = target_w as usize;
        let dh = target_h as usize;
        let src = &surf.data;
        upscaled
            .data
            .par_chunks_exact_mut(dw * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let sy = ((y * sh) / dh).min(sh - 1);
                let sy_off = sy * sw * 4;
                for x in 0..dw {
                    let sx = ((x * sw) / dw).min(sw - 1);
                    let si = sy_off + sx * 4;
                    let di = x * 4;
                    row[di] = src[si];
                    row[di + 1] = src[si + 1];
                    row[di + 2] = src[si + 2];
                    row[di + 3] = src[si + 3];
                }
            });
        surf = upscaled;
    }
    surf
}

fn render_scene_3d_internal(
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
    let mut zbuf = vec![f32::INFINITY; w * h];

    let cam_is_front = scene.camera.is_front_default();
    let eye = scene.camera.eye_position();
    let vp = scene.camera.view_proj(aspect);

    // 1. Background Sky Gradient:
    //    Drawn whenever transparent_bg is off, camera is orbited, ANY 2D/Video plane was moved/rotated/scaled in 3D,
    //    OR `ext_tex.opaque_studio_bg` is requested — guarantees ZERO ghost immovable layers ever bleed through from underneath!
    let any_plane_3d = ext_tex.screen_planes.iter().any(|p| !p.is_flat_screen_locked());
    if !scene.transparent_bg
        || ext_tex.opaque_studio_bg
        || ((!cam_is_front || any_plane_3d) && !ext_tex.screen_planes.is_empty())
    {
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

    // 2. Subtle Floor Grid when editing 3D with gizmos (drawn behind opaque geometry cleanly!)
    if show_gizmos && scene.show_grid {
        draw_world_grid(&mut surf, vp, w, h);
    }

    // 3. Screen-Locked Distortion-Free 2D / Video Planes (when cam is front-default AND plane has identity 3D transform)!
    //    Sorted BACK-to-FRONT by `pos_3d.z` so alpha compositing between 2D layers is exact,
    //    AND write each opaque pixel's exact projected NDC Z depth into `zbuf` so 3D meshes intersect & occlude!
    let mut flat_planes: Vec<&ScreenPlane3D<'_>> = ext_tex
        .screen_planes
        .iter()
        .filter(|p| cam_is_front && p.is_flat_screen_locked())
        .collect();
    flat_planes.sort_by(|a, b| a.pos_3d.z.total_cmp(&b.pos_3d.z));

    for plane in &flat_planes {
        let clip_z = vp.project_clip(Vec3::new(0.0, 0.0, plane.pos_3d.z));
        if clip_z[3] <= 0.05 {
            continue;
        }
        let ndc_z = clip_z[2] / clip_z[3];
        if !(-1.0..=1.0).contains(&ndc_z) {
            continue;
        }
        let src = plane.front;
        let sw = src.width as usize;
        let sh = src.height as usize;
        if sw == 0 || sh == 0 {
            continue;
        }
        let op = plane.opacity.clamp(0.0, 1.0);
        let data_ptr = surf.data.as_mut_ptr() as usize;
        let z_ptr = zbuf.as_mut_ptr() as usize;

        (0..h).into_par_iter().for_each(|y| {
            let sy = ((y * sh) / h).min(sh - 1);
            let sy_off = sy * sw * 4;
            let row_off = y * w;
            let rgba = unsafe { std::slice::from_raw_parts_mut(data_ptr as *mut u8, w * h * 4) };
            let zb = unsafe { std::slice::from_raw_parts_mut(z_ptr as *mut f32, w * h) };
            for x in 0..w {
                let sx = ((x * sw) / w).min(sw - 1);
                let si = sy_off + sx * 4;
                let sa_u8 = src.data[si + 3];
                if sa_u8 < 4 {
                    continue;
                }
                let p_idx = row_off + x;
                let sa = (sa_u8 as f32 / 255.0) * op;
                let di = p_idx * 4;
                if sa >= 0.985 {
                    rgba[di] = src.data[si];
                    rgba[di + 1] = src.data[si + 1];
                    rgba[di + 2] = src.data[si + 2];
                    rgba[di + 3] = 255;
                    zb[p_idx] = zb[p_idx].min(ndc_z);
                } else {
                    let da = rgba[di + 3] as f32 / 255.0;
                    let out_a = sa + da * (1.0 - sa);
                    if out_a > 1e-4 {
                        let inv = 1.0 - sa;
                        rgba[di] = ((src.data[si] as f32 * sa + rgba[di] as f32 * da * inv) / out_a) as u8;
                        rgba[di + 1] = ((src.data[si + 1] as f32 * sa + rgba[di + 1] as f32 * da * inv) / out_a) as u8;
                        rgba[di + 2] = ((src.data[si + 2] as f32 * sa + rgba[di + 2] as f32 * da * inv) / out_a) as u8;
                        rgba[di + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                        if sa >= 0.45 {
                            zb[p_idx] = zb[p_idx].min(ndc_z);
                        }
                    }
                }
            }
        });
    }

    // 4. Transform & project ALL 3D Mesh Triangles + 3D-Mode Double-Sided Screen Planes!
    let mut tris: Vec<ScreenTri> = Vec::with_capacity(4096);

    // 4A. Double-Sided 2D/Video/Image Screen Planes in 3D Space!
    // Sorted BACK-to-FRONT along view direction so translucent 2D/Drawing planes composite cleanly over videos!
    let base_dist = 5.0f32;
    let screen_half_h = base_dist * (scene.camera.fov_deg.to_radians() * 0.5).tan();
    let screen_half_w = screen_half_h * aspect;
    let view_fwd = scene.camera.target.sub(eye).normalized();

    let mut planes_3d: Vec<(usize, &ScreenPlane3D<'_>, f32)> = ext_tex
        .screen_planes
        .iter()
        .enumerate()
        .filter(|(_, p)| !(cam_is_front && p.is_flat_screen_locked()))
        .map(|(pi, p)| {
            let depth = p.pos_3d.sub(eye).dot(view_fwd);
            (pi, p, depth)
        })
        .collect();
    // Farthest first (descending depth along view_fwd)
    planes_3d.sort_by(|a, b| b.2.total_cmp(&a.2));

    for (pi, plane, _depth) in planes_3d {
        let model = Mat4::trs(plane.pos_3d, plane.rot_3d_deg, plane.scale_3d);
        let rot_mat = Mat4::rotation_euler_deg(plane.rot_3d_deg);
        let front_normal = rot_mat.transform_dir(Vec3::new(0.0, 0.0, 1.0)).normalized();
        let view_to_eye = if scene.camera.orthographic {
            eye.sub(scene.camera.target)
        } else {
            eye.sub(plane.pos_3d)
        };
        let is_back = view_to_eye.dot(front_normal) < 0.0;
        let n = if is_back { front_normal.scale(-1.0) } else { front_normal };

        let tl = model.transform_point(Vec3::new(-screen_half_w, screen_half_h, 0.0));
        let tr = model.transform_point(Vec3::new(screen_half_w, screen_half_h, 0.0));
        let br = model.transform_point(Vec3::new(screen_half_w, -screen_half_h, 0.0));
        let bl = model.transform_point(Vec3::new(-screen_half_w, -screen_half_h, 0.0));

        let quad_verts = [
            (tl, [0.0f32, 0.0]),
            (tr, [1.0, 0.0]),
            (br, [1.0, 1.0]),
            (bl, [0.0, 1.0]),
        ];
        // Two triangles covering the double-sided screen quad, clipped cleanly against near plane w >= 0.08!
        for &[i0, i1, i2] in &[[0usize, 2, 1], [0, 3, 2]] {
            let (p0, uv0) = quad_verts[i0];
            let (p1, uv1) = quad_verts[i1];
            let (p2, uv2) = quad_verts[i2];
            let cv0 = ClipVert3D { clip: vp.project_clip(p0), wpos: p0, normal: n, uv: uv0 };
            let cv1 = ClipVert3D { clip: vp.project_clip(p1), wpos: p1, normal: n, uv: uv1 };
            let cv2 = ClipVert3D { clip: vp.project_clip(p2), wpos: p2, normal: n, uv: uv2 };
            let (clipped, count) = clip_tri_near_w(cv0, cv1, cv2, 0.08);
            for ct in clipped.iter().take(count) {
                let [a, b, c] = *ct;
                let iw0 = 1.0 / a.clip[3];
                let iw1 = 1.0 / b.clip[3];
                let iw2 = 1.0 / c.clip[3];
                let x0 = (a.clip[0] * iw0 * 0.5 + 0.5) * wf;
                let y0 = (0.5 - a.clip[1] * iw0 * 0.5) * hf;
                let z0 = a.clip[2] * iw0;
                let x1 = (b.clip[0] * iw1 * 0.5 + 0.5) * wf;
                let y1 = (0.5 - b.clip[1] * iw1 * 0.5) * hf;
                let z1 = b.clip[2] * iw1;
                let x2 = (c.clip[0] * iw2 * 0.5 + 0.5) * wf;
                let y2 = (0.5 - c.clip[1] * iw2 * 0.5) * hf;
                let z2 = c.clip[2] * iw2;
                let area = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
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
                    wpos0: a.wpos, wpos1: b.wpos, wpos2: c.wpos,
                    n0: a.normal, n1: b.normal, n2: c.normal,
                    uv0: a.uv, uv1: b.uv, uv2: c.uv,
                    obj_idx: 0,
                    plane_idx: Some((pi, is_back)),
                    min_x, max_x, min_y, max_y,
                });
            }
        }
    }

    // 4B. 3D Scene Objects (respecting Unified Timeline visibility stretch & base Z!)
    for (obj_idx, obj) in scene.objects.iter().enumerate() {
        if !obj.visible {
            continue;
        }
        let base_z = if let Some(map) = &ext_tex.active_obj_base_z {
            match map.get(&obj.id) {
                Some(&z) => z,
                None => continue, // Outside its timeline stretch -> hidden!
            }
        } else {
            0.0
        };
        let world_pos = Vec3::new(obj.position.x, obj.position.y, obj.position.z + base_z);
        let model = Mat4::trs(world_pos, obj.rotation_deg, obj.scale);
        let rot_mat = Mat4::rotation_euler_deg(obj.rotation_deg);
        let inv_sx = if obj.scale.x.abs() > 1e-4 { 1.0 / obj.scale.x } else { 1.0 };
        let inv_sy = if obj.scale.y.abs() > 1e-4 { 1.0 / obj.scale.y } else { 1.0 };
        let inv_sz = if obj.scale.z.abs() > 1e-4 { 1.0 / obj.scale.z } else { 1.0 };
        let mvp = vp.mul(model);
        let mesh = &obj.cached_mesh;

        for &[i0, i1, i2] in &mesh.indices {
            let v0 = mesh.vertices[i0];
            let v1 = mesh.vertices[i1];
            let v2 = mesh.vertices[i2];

            let c0 = mvp.project_clip(v0.pos);
            let c1 = mvp.project_clip(v1.pos);
            let c2 = mvp.project_clip(v2.pos);
            if c0[3] <= 0.08 && c1[3] <= 0.08 && c2[3] <= 0.08 {
                continue;
            }
            let wn0 = rot_mat
                .transform_dir(Vec3::new(v0.normal.x * inv_sx, v0.normal.y * inv_sy, v0.normal.z * inv_sz))
                .normalized();
            let wn1 = rot_mat
                .transform_dir(Vec3::new(v1.normal.x * inv_sx, v1.normal.y * inv_sy, v1.normal.z * inv_sz))
                .normalized();
            let wn2 = rot_mat
                .transform_dir(Vec3::new(v2.normal.x * inv_sx, v2.normal.y * inv_sy, v2.normal.z * inv_sz))
                .normalized();
            let cv0 = ClipVert3D { clip: c0, wpos: model.transform_point(v0.pos), normal: wn0, uv: v0.uv };
            let cv1 = ClipVert3D { clip: c1, wpos: model.transform_point(v1.pos), normal: wn1, uv: v1.uv };
            let cv2 = ClipVert3D { clip: c2, wpos: model.transform_point(v2.pos), normal: wn2, uv: v2.uv };

            let (clipped, count) = clip_tri_near_w(cv0, cv1, cv2, 0.08);
            for ct in clipped.iter().take(count) {
                let [a, b, c] = *ct;
                let iw0 = 1.0 / a.clip[3];
                let iw1 = 1.0 / b.clip[3];
                let iw2 = 1.0 / c.clip[3];

                let x0 = (a.clip[0] * iw0 * 0.5 + 0.5) * wf;
                let y0 = (0.5 - a.clip[1] * iw0 * 0.5) * hf;
                let z0 = a.clip[2] * iw0;
                let x1 = (b.clip[0] * iw1 * 0.5 + 0.5) * wf;
                let y1 = (0.5 - b.clip[1] * iw1 * 0.5) * hf;
                let z1 = b.clip[2] * iw1;
                let x2 = (c.clip[0] * iw2 * 0.5 + 0.5) * wf;
                let y2 = (0.5 - c.clip[1] * iw2 * 0.5) * hf;
                let z2 = c.clip[2] * iw2;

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
                    wpos0: a.wpos,
                    wpos1: b.wpos,
                    wpos2: c.wpos,
                    n0: a.normal,
                    n1: b.normal,
                    n2: c.normal,
                    uv0: a.uv,
                    uv1: b.uv,
                    uv2: c.uv,
                    obj_idx,
                    plane_idx: None,
                    min_x, max_x, min_y, max_y,
                });
            }
        }
    }

    // 5. Pre-bin triangles into 16px horizontal strips for ultra-fast parallel rasterization!
    if scene.shading == ShadingMode::Wireframe {
        for tri in &tris {
            let col = if tri.plane_idx.is_some() {
                [73, 236, 193, 220]
            } else if scene.selected_obj_id == Some(scene.objects[tri.obj_idx].id) {
                [30, 238, 118, 255]
            } else {
                [175, 200, 195, 220]
            };
            draw_line_2d(&mut surf, tri.x0, tri.y0, tri.x1, tri.y1, col, 1);
            draw_line_2d(&mut surf, tri.x1, tri.y1, tri.x2, tri.y2, col, 1);
            draw_line_2d(&mut surf, tri.x2, tri.y2, tri.x0, tri.y0, col, 1);
        }
    } else {
        let band_h = 16usize;
        let num_bands = (h + band_h - 1) / band_h;
        let mut band_bins: Vec<Vec<usize>> = vec![Vec::new(); num_bands];
        for (ti, tri) in tris.iter().enumerate() {
            let b0 = (tri.min_y.max(0) as usize) / band_h;
            let b1 = ((tri.max_y.max(0) as usize) / band_h).min(num_bands - 1);
            for b in b0..=b1 {
                band_bins[b].push(ti);
            }
        }

        let data_ptr = surf.data.as_mut_ptr() as usize;
        let z_ptr = zbuf.as_mut_ptr() as usize;

        band_bins.par_iter().enumerate().for_each(|(bi, bin)| {
            if bin.is_empty() {
                return;
            }
            let y_start = (bi * band_h) as i32;
            let y_end = ((bi + 1) * band_h).min(h) as i32 - 1;
            let rgba_slice = unsafe { std::slice::from_raw_parts_mut(data_ptr as *mut u8, w * h * 4) };
            let z_slice = unsafe { std::slice::from_raw_parts_mut(z_ptr as *mut f32, w * h) };

            for &ti in bin {
                let tri = &tris[ti];
                let ty0 = tri.min_y.max(y_start);
                let ty1 = tri.max_y.min(y_end);
                let area = (tri.x1 - tri.x0) * (tri.y2 - tri.y0) - (tri.y1 - tri.y0) * (tri.x2 - tri.x0);
                let inv_area = 1.0 / area;

                // Fast unlit double-sided 2D Screen Plane path!
                if let Some((pi, is_back)) = tri.plane_idx {
                    let plane = &ext_tex.screen_planes[pi];
                    let active_surf: Option<&Surface> = if is_back {
                        plane.back.or_else(|| if plane.mirror_back { Some(plane.front) } else { None })
                    } else {
                        Some(plane.front)
                    };
                    let back_col = plane.back_color;
                    let op = plane.opacity.clamp(0.0, 1.0);

                    for y in ty0..=ty1 {
                        let py = y as f32 + 0.5;
                        let row_off = y as usize * w;
                        for x in tri.min_x..=tri.max_x {
                            let px = x as f32 + 0.5;
                            let w0 = ((tri.x1 - px) * (tri.y2 - py) - (tri.y1 - py) * (tri.x2 - px)) * inv_area;
                            let w1 = ((tri.x2 - px) * (tri.y0 - py) - (tri.y2 - py) * (tri.x0 - px)) * inv_area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                                continue;
                            }
                            let z = tri.z0 * w0 + tri.z1 * w1 + tri.z2 * w2;
                            let p_idx = row_off + x as usize;
                            if z >= z_slice[p_idx] || z < -1.0 || z > 1.0 {
                                continue;
                            }
                            let wi = tri.inv_w0 * w0 + tri.inv_w1 * w1 + tri.inv_w2 * w2;
                            if wi <= 1e-6 {
                                continue;
                            }
                            let inv_wi = 1.0 / wi;
                            let pw0 = w0 * tri.inv_w0 * inv_wi;
                            let pw1 = w1 * tri.inv_w1 * inv_wi;
                            let pw2 = w2 * tri.inv_w2 * inv_wi;

                            let mut u = (tri.uv0[0] * pw0 + tri.uv1[0] * pw1 + tri.uv2[0] * pw2).clamp(0.0, 1.0);
                            if is_back {
                                u = 1.0 - u; // Un-mirror back texture so text on the back reads naturally!
                            }
                            let v = (tri.uv0[1] * pw0 + tri.uv1[1] * pw1 + tri.uv2[1] * pw2).clamp(0.0, 1.0);

                            let px_rgba = if let Some(s) = active_surf {
                                if ext_tex.interactive_fast {
                                    let sx = ((u * (s.width.saturating_sub(1)) as f32) as u32).min(s.width - 1);
                                    let sy = ((v * (s.height.saturating_sub(1)) as f32) as u32).min(s.height - 1);
                                    s.get_pixel(sx, sy)
                                } else {
                                    s.sample_bilinear(
                                        u * (s.width.saturating_sub(1)) as f32,
                                        v * (s.height.saturating_sub(1)) as f32,
                                    )
                                }
                            } else {
                                back_col.to_array()
                            };
                            let sa = (px_rgba[3] as f32 / 255.0) * op;
                            if sa < 0.03 {
                                continue;
                            }
                            let out_off = p_idx * 4;
                            if sa >= 0.985 {
                                z_slice[p_idx] = z;
                                rgba_slice[out_off] = px_rgba[0];
                                rgba_slice[out_off + 1] = px_rgba[1];
                                rgba_slice[out_off + 2] = px_rgba[2];
                                rgba_slice[out_off + 3] = 255;
                            } else {
                                let da = rgba_slice[out_off + 3] as f32 / 255.0;
                                let out_a = sa + da * (1.0 - sa);
                                if out_a > 1e-4 {
                                    let inv = 1.0 - sa;
                                    rgba_slice[out_off] = ((px_rgba[0] as f32 * sa + rgba_slice[out_off] as f32 * da * inv) / out_a) as u8;
                                    rgba_slice[out_off + 1] = ((px_rgba[1] as f32 * sa + rgba_slice[out_off + 1] as f32 * da * inv) / out_a) as u8;
                                    rgba_slice[out_off + 2] = ((px_rgba[2] as f32 * sa + rgba_slice[out_off + 2] as f32 * da * inv) / out_a) as u8;
                                    rgba_slice[out_off + 3] = (out_a * 255.0).clamp(0.0, 255.0) as u8;
                                    if sa >= 0.45 {
                                        z_slice[p_idx] = z;
                                    }
                                }
                            }
                        }
                    }
                    continue;
                }

                // 3D Mesh Triangle Shading Path
                let obj = &scene.objects[tri.obj_idx];
                let mat = &obj.material;
                let is_sel = scene.selected_obj_id == Some(obj.id);
                let active_tex: Option<&Surface> = match mat.texture_source {
                    TextureSource3D::SolidColor => None,
                    TextureSource3D::StaticOrPainted => obj.texture.as_ref(),
                    TextureSource3D::LiveVideoClip(cid) => {
                        ext_tex.video_frames.get(&cid).or(obj.texture.as_ref())
                    }
                    TextureSource3D::Live2DLayer(lid) => {
                        ext_tex.layer_surfaces.get(&lid).copied().or(obj.texture.as_ref())
                    }
                };
                let is_live_video = matches!(mat.texture_source, TextureSource3D::LiveVideoClip(_)) && active_tex.is_some();

                for y in ty0..=ty1 {
                    let py = y as f32 + 0.5;
                    let row_off = y as usize * w;
                    for x in tri.min_x..=tri.max_x {
                        let px = x as f32 + 0.5;
                        let b0 = ((tri.x1 - px) * (tri.y2 - py) - (tri.y1 - py) * (tri.x2 - px)) * inv_area;
                        let b1 = ((tri.x2 - px) * (tri.y0 - py) - (tri.y2 - py) * (tri.x0 - px)) * inv_area;
                        let b2 = 1.0 - b0 - b1;
                        if b0 < -1e-4 || b1 < -1e-4 || b2 < -1e-4 {
                            continue;
                        }
                        let w_interp = tri.inv_w0 * b0 + tri.inv_w1 * b1 + tri.inv_w2 * b2;
                        if w_interp <= 1e-6 {
                            continue;
                        }
                        let z = tri.z0 * b0 + tri.z1 * b1 + tri.z2 * b2;
                        let p_idx = row_off + x as usize;
                        if z >= z_slice[p_idx] || z < -1.0 || z > 1.0 {
                            continue;
                        }

                        let inv_wi = 1.0 / w_interp;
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

                        let (ar, ag, ab, tex_alpha) = if scene.shading == ShadingMode::SolidClay {
                            (0.76f32, 0.78f32, 0.80f32, 1.0f32)
                        } else if let Some(tex) = active_tex {
                            let u = ((tri.uv0[0] * pw0 + tri.uv1[0] * pw1 + tri.uv2[0] * pw2) * mat.uv_scale).rem_euclid(1.0);
                            let v = ((tri.uv0[1] * pw0 + tri.uv1[1] * pw1 + tri.uv2[1] * pw2) * mat.uv_scale).rem_euclid(1.0);
                            let tp = if ext_tex.interactive_fast {
                                let sx = ((u * (tex.width.saturating_sub(1)) as f32) as u32).min(tex.width - 1);
                                let sy = ((v * (tex.height.saturating_sub(1)) as f32) as u32).min(tex.height - 1);
                                tex.get_pixel(sx, sy)
                            } else {
                                tex.sample_bilinear(
                                    u * (tex.width.saturating_sub(1)) as f32,
                                    v * (tex.height.saturating_sub(1)) as f32,
                                )
                            };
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

                        // Linear-space PBR-inspired Studio Lighting + Hemisphere IBL Reflection + ACES Filmic Tone Mapping!
                        let lar = ar * ar;
                        let lag = ag * ag;
                        let lab = ab * ab;

                        let ndv = n.dot(view_dir).clamp(0.0, 1.0);
                        let rough = mat.roughness.clamp(0.05, 1.0);
                        let smooth = 1.0 - rough;
                        let fresnel = (1.0 - ndv).powi(5);
                        let f0_r = 0.04 * (1.0 - mat.metallic) + lar * mat.metallic;
                        let f0_g = 0.04 * (1.0 - mat.metallic) + lag * mat.metallic;
                        let f0_b = 0.04 * (1.0 - mat.metallic) + lab * mat.metallic;
                        let fr_r = f0_r + (1.0 - f0_r) * fresnel;
                        let fr_g = f0_g + (1.0 - f0_g) * fresnel;
                        let fr_b = f0_b + (1.0 - f0_b) * fresnel;

                        // Hemisphere studio sky/ground ambient + subtle directional AO grounding
                        let hemi = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
                        let sky_r = (scene.ambient_sky.r as f32 / 255.0).powi(2);
                        let sky_g = (scene.ambient_sky.g as f32 / 255.0).powi(2);
                        let sky_b = (scene.ambient_sky.b as f32 / 255.0).powi(2);
                        let gnd_r = (scene.ambient_ground.r as f32 / 255.0).powi(2);
                        let gnd_g = (scene.ambient_ground.g as f32 / 255.0).powi(2);
                        let gnd_b = (scene.ambient_ground.b as f32 / 255.0).powi(2);
                        let amb_i = if is_live_video { scene.ambient_intensity.max(0.72) } else { scene.ambient_intensity * 0.92 };
                        let diff_k = if is_live_video { 1.0 } else { 1.0 - mat.metallic * 0.72 };

                        let mut cr = lar * diff_k * amb_i * (gnd_r * (1.0 - hemi) + sky_r * hemi);
                        let mut cg = lag * diff_k * amb_i * (gnd_g * (1.0 - hemi) + sky_g * hemi);
                        let mut cb = lab * diff_k * amb_i * (gnd_b * (1.0 - hemi) + sky_b * hemi);

                        // Procedural Studio Softbox IBL Environment Reflection along reflected view ray!
                        if !is_live_video && scene.shading != ShadingMode::ToonCel {
                            let rvec = n.scale(2.0 * ndv).sub(view_dir).normalized();
                            let r_up = (rvec.y * 0.5 + 0.5).clamp(0.0, 1.0);
                            // Crisp overhead studio softbox band + soft horizon glow
                            let softbox = ((rvec.y - 0.35) * 2.2).clamp(0.0, 1.0).powi(2) * (0.45 + 0.55 * smooth);
                            let env_r = (gnd_r * (1.0 - r_up) + sky_r * r_up) * 0.55 + softbox * 0.85;
                            let env_g = (gnd_g * (1.0 - r_up) + sky_g * r_up) * 0.55 + softbox * 0.88;
                            let env_b = (gnd_b * (1.0 - r_up) + sky_b * r_up) * 0.55 + softbox * 0.92;
                            let ibl_k = (0.14 + smooth * smooth * 0.58) * (0.35 + 0.65 * mat.metallic + fresnel * 0.5);
                            cr += env_r * fr_r * ibl_k;
                            cg += env_g * fr_g * ibl_k;
                            cb += env_b * fr_b * ibl_k;
                        }

                        // Energy-conserving Blinn-Phong GGX-shaped specular exponent
                        let shininess = 4.0 + smooth * smooth * 180.0;
                        let spec_norm = (shininess + 8.0) / 28.0;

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
                            let spec_lobe = if ndl > 0.0 && scene.shading != ShadingMode::ToonCel {
                                n.dot(hvec).max(0.0).powf(shininess) * spec_norm * (0.28 + 0.72 * smooth)
                            } else {
                                0.0
                            };
                            let li = light.intensity * atten;
                            let lr = (light.color.r as f32 / 255.0).powi(2);
                            let lg = (light.color.g as f32 / 255.0).powi(2);
                            let lb = (light.color.b as f32 / 255.0).powi(2);

                            cr += (lar * diff_k * ndl + fr_r * spec_lobe * ndl.sqrt()) * lr * li;
                            cg += (lag * diff_k * ndl + fr_g * spec_lobe * ndl.sqrt()) * lg * li;
                            cb += (lab * diff_k * ndl + fr_b * spec_lobe * ndl.sqrt()) * lb * li;
                        }

                        if mat.emission > 0.005 {
                            cr += lar * mat.emission * 1.4;
                            cg += lag * mat.emission * 1.4;
                            cb += lab * mat.emission * 1.4;
                        }

                        if show_gizmos && is_sel {
                            let rim = (1.0 - ndv).powi(3);
                            if rim > 0.42 {
                                cr = cr * 0.65 + 0.06 * rim;
                                cg = cg * 0.65 + 0.88 * rim;
                                cb = cb * 0.65 + 0.30 * rim;
                            }
                        }

                        // ACES Filmic Tone Mapping + Gamma-accurate sRGB output!
                        let aces = |x: f32| -> f32 {
                            let v = (x * 1.15).max(0.0);
                            ((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14))
                                .clamp(0.0, 1.0)
                                .sqrt()
                        };
                        let tr = aces(cr);
                        let tg = aces(cg);
                        let tb = aces(cb);

                        let out_off = p_idx * 4;
                        let op = (mat.opacity * tex_alpha).clamp(0.0, 1.0);
                        if op >= 0.99 {
                            z_slice[p_idx] = z;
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
                                if op >= 0.45 {
                                    z_slice[p_idx] = z;
                                }
                            }
                        }
                    }
                }
            }
        });
    }

    // 6. Crisp Blender-Style Simultaneous Transform Gizmo (Move Arrows + Rotate Rings + Scale Cubes!) + Light Bulbs
    if show_gizmos {
        for l in &scene.lights {
            if !l.enabled || l.kind == LightKind::Directional {
                continue;
            }
            if let Some((lx, ly)) = project_point(vp, l.position, wf, hf) {
                draw_circle_2d(&mut surf, lx, ly, 5.5, l.color.to_array());
            }
        }
        let gizmo_pos: Option<Vec3> = if let Some(p) = ext_tex.gizmo_override_pos {
            Some(p)
        } else if let Some(sel) = scene.selected_object() {
            let visible_now = ext_tex
                .active_obj_base_z
                .as_ref()
                .map(|m| m.contains_key(&sel.id))
                .unwrap_or(true);
            if visible_now {
                let base_z = ext_tex
                    .active_obj_base_z
                    .as_ref()
                    .and_then(|m| m.get(&sel.id).copied())
                    .unwrap_or(0.0);
                Some(gizmo_world_pos(scene, sel, base_z))
            } else {
                None
            }
        } else {
            None
        };

        if let Some(p) = gizmo_pos {
            let len = (scene.camera.distance * 0.24).clamp(0.65, 2.4);
            let show_move = matches!(scene.gizmo_mode, GizmoMode3D::All | GizmoMode3D::Move);
            let show_rot = matches!(scene.gizmo_mode, GizmoMode3D::All | GizmoMode3D::Rotate);
            let show_scale = matches!(scene.gizmo_mode, GizmoMode3D::All | GizmoMode3D::Scale);

            // Rotate Orbital Rings (3D projected!)
            if show_rot {
                let r = len * 0.80;
                let segs = 32usize;
                for (u_ax, v_ax, col) in [
                    (Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, 0.0, 1.0), [245, 78, 92, 215]),
                    (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), [42, 238, 128, 215]),
                    (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), [72, 160, 255, 215]),
                ] {
                    let mut prev: Option<(f32, f32)> = None;
                    for i in 0..=segs {
                        let ang = (i as f32 / segs as f32) * std::f32::consts::TAU;
                        let wp = p.add(u_ax.scale(ang.cos() * r)).add(v_ax.scale(ang.sin() * r));
                        let cur = project_point(vp, wp, wf, hf);
                        if let (Some((ax, ay)), Some((bx, by))) = (prev, cur) {
                            draw_line_2d(&mut surf, ax, ay, bx, by, col, 2);
                        }
                        prev = cur;
                    }
                }
            }

            if let Some((ox, oy)) = project_point(vp, p, wf, hf) {
                // Move Arrows (RGB X/Y/Z with crisp arrowheads!)
                if show_move {
                    for (tip, col) in [
                        (p.add(Vec3::new(len, 0.0, 0.0)), [250, 72, 88, 255]),
                        (p.add(Vec3::new(0.0, len, 0.0)), [40, 240, 128, 255]),
                        (p.add(Vec3::new(0.0, 0.0, len)), [75, 160, 255, 255]),
                    ] {
                        if let Some((tx, ty)) = project_point(vp, tip, wf, hf) {
                            draw_line_2d(&mut surf, ox, oy, tx, ty, col, 2);
                            draw_circle_2d(&mut surf, tx, ty, 5.0, col);
                        }
                    }
                }

                // Scale Cube Handles (at 0.62*len in All mode, 1.0*len in Scale mode!) + white uniform ring
                if show_scale {
                    let sf = if scene.gizmo_mode == GizmoMode3D::All { 0.62 } else { 1.0 };
                    for (tip, col) in [
                        (p.add(Vec3::new(len * sf, 0.0, 0.0)), [255, 100, 115, 255]),
                        (p.add(Vec3::new(0.0, len * sf, 0.0)), [75, 250, 150, 255]),
                        (p.add(Vec3::new(0.0, 0.0, len * sf)), [105, 185, 255, 255]),
                    ] {
                        if let Some((tx, ty)) = project_point(vp, tip, wf, hf) {
                            if !show_move {
                                draw_line_2d(&mut surf, ox, oy, tx, ty, col, 2);
                            }
                            draw_box_2d(&mut surf, tx, ty, 4, col);
                        }
                    }
                    let ring_r = (0.036 * hf).clamp(10.0, 42.0);
                    draw_ring_2d(&mut surf, ox, oy, ring_r, [245, 250, 248, 210]);
                }
                draw_circle_2d(&mut surf, ox, oy, 3.5, [255, 255, 255, 255]);
            }
        }
    }

    surf
}

#[derive(Clone, Copy)]
struct ClipVert3D {
    clip: [f32; 4],
    wpos: Vec3,
    normal: Vec3,
    uv: [f32; 2],
}

impl ClipVert3D {
    fn lerp(self, other: Self, t: f32) -> Self {
        let u = 1.0 - t;
        Self {
            clip: [
                self.clip[0] * u + other.clip[0] * t,
                self.clip[1] * u + other.clip[1] * t,
                self.clip[2] * u + other.clip[2] * t,
                self.clip[3] * u + other.clip[3] * t,
            ],
            wpos: self.wpos.lerp(other.wpos, t),
            normal: self.normal.lerp(other.normal, t).normalized(),
            uv: [
                self.uv[0] * u + other.uv[0] * t,
                self.uv[1] * u + other.uv[1] * t,
            ],
        }
    }
}

/// Sutherland-Hodgman near-plane clip against `clip[3] >= near_w` so quads/meshes with 1-2 corners
/// behind the camera remain smoothly visible instead of disappearing!
fn clip_tri_near_w(
    v0: ClipVert3D,
    v1: ClipVert3D,
    v2: ClipVert3D,
    near_w: f32,
) -> ([[ClipVert3D; 3]; 2], usize) {
    let i0 = v0.clip[3] >= near_w;
    let i1 = v1.clip[3] >= near_w;
    let i2 = v2.clip[3] >= near_w;
    if i0 && i1 && i2 {
        return ([[v0, v1, v2], [v0, v1, v2]], 1);
    }
    if !i0 && !i1 && !i2 {
        return ([[v0, v1, v2], [v0, v1, v2]], 0);
    }
    let input = [v0, v1, v2];
    let mut out = [v0; 4];
    let mut n = 0usize;
    for k in 0..3 {
        let a = input[k];
        let b = input[(k + 1) % 3];
        let da = a.clip[3] - near_w;
        let db = b.clip[3] - near_w;
        let a_in = da >= 0.0;
        let b_in = db >= 0.0;
        if a_in {
            if n < 4 {
                out[n] = a;
                n += 1;
            }
        }
        if a_in != b_in {
            let denom = da - db;
            let t = if denom.abs() > 1e-6 {
                (da / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            if n < 4 {
                out[n] = a.lerp(b, t);
                n += 1;
            }
        }
    }
    match n {
        3 => ([[out[0], out[1], out[2]], [out[0], out[1], out[2]]], 1),
        4 => ([[out[0], out[1], out[2]], [out[0], out[2], out[3]]], 2),
        _ => ([[v0, v1, v2], [v0, v1, v2]], 0),
    }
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
    let grid_col = [85, 102, 98, 105];
    for i in -6..=6 {
        let f = i as f32;
        if let (Some((x0, y0)), Some((x1, y1))) = (
            project_point(vp, Vec3::new(f, -2.0, -6.0), wf, hf),
            project_point(vp, Vec3::new(f, -2.0, 6.0), wf, hf),
        ) {
            let col = if i == 0 { [75, 145, 240, 165] } else { grid_col };
            draw_line_2d(surf, x0, y0, x1, y1, col, 1);
        }
        if let (Some((x0, y0)), Some((x1, y1))) = (
            project_point(vp, Vec3::new(-6.0, -2.0, f), wf, hf),
            project_point(vp, Vec3::new(6.0, -2.0, f), wf, hf),
        ) {
            let col = if i == 0 { [230, 80, 90, 165] } else { grid_col };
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
            if (d - r).abs() <= 1.5 {
                let x = cx as i32 + dx;
                let y = cy as i32 + dy;
                if x >= 0 && y >= 0 && x < w && y < h {
                    surf.blend_pixel(x as u32, y as u32, col);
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
