use std::cell::RefCell;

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

/// 4-bit subpixel fixed-point scale (Direct3D / Vulkan standard: 16 subpixel units per pixel).
const FP_SCALE: f32 = 16.0;
const FP_SHIFT: i64 = 16;
/// 4× Rotated-Grid MSAA (RGSS) sample offsets in 1/16-pixel units relative to pixel center `(8, 8)`.
const MSAA_OFFSETS: [(i64, i64); 4] = [(-2, -6), (6, -2), (-6, 2), (2, 6)];

#[derive(Clone, Copy)]
struct ScreenTri {
    // Wireframe screen coords
    x0: f32, y0: f32,
    x1: f32, y1: f32,
    x2: f32, y2: f32,
    // 1/16-pixel fixed-point vertices (ALWAYS normalized to area_fp > 0 for watertight top-left fill!)
    ix0: i64, iy0: i64,
    ix1: i64, iy1: i64,
    ix2: i64, iy2: i64,
    // Precomputed edge deltas per 1/16-pixel step + top-left fill bias (0 or -1)
    dx0: i64, dy0: i64, bias0: i64,
    dx1: i64, dy1: i64, bias1: i64,
    dx2: i64, dy2: i64, bias2: i64,
    // Precomputed per-subsample edge offsets and depth deltas for 4x RGSS MSAA
    sub_e0: [i64; 4],
    sub_e1: [i64; 4],
    sub_e2: [i64; 4],
    sub_dz: [f32; 4],
    inv_area_fp: f32,
    z0: f32, z1: f32, z2: f32,
    inv_w0: f32, inv_w1: f32, inv_w2: f32,
    // Perspective pre-multiplied attributes (attr * inv_w) for fast inner-loop interpolation!
    wpos_w0: Vec3, wpos_w1: Vec3, wpos_w2: Vec3,
    n_w0: Vec3, n_w1: Vec3, n_w2: Vec3,
    uv_w0: [f32; 2], uv_w1: [f32; 2], uv_w2: [f32; 2],
    flat_normal: Option<Vec3>,
    is_translucent: bool,
    sort_depth: f32,
    obj_idx: usize,
    /// When `Some((plane_idx, is_back))`, this triangle belongs to a double-sided 2D/Video Screen Plane in 3D space!
    plane_idx: Option<(usize, bool)>,
    min_x: i32, max_x: i32,
    min_y: i32, max_y: i32,
}

#[derive(Clone, Copy)]
struct PrecompLight {
    kind: LightKind,
    position: Vec3,
    neg_dir: Vec3, // normalized -direction (towards light for Directional)
    spot_dir: Vec3, // normalized +direction (for Spot cone test)
    lr: f32,
    lg: f32,
    lb: f32,
    intensity: f32,
}

#[derive(Clone, Copy)]
struct PrecompMaterial<'a> {
    base_r: f32,
    base_g: f32,
    base_b: f32,
    base_lr: f32,
    base_lg: f32,
    base_lb: f32,
    metallic: f32,
    smooth: f32,
    alpha2: f32, // GGX roughness^4
    opacity: f32,
    emission: f32,
    uv_scale: f32,
    uv_tiled: bool,
    diff_k: f32,
    amb_i: f32,
    ibl_base: f32,
    is_sel: bool,
    is_live_video: bool,
    active_tex: Option<&'a Surface>,
}

/// Reusable scratch buffers to avoid ~75 MB/frame heap churn during 3D rendering & video export!
struct RenderScratch3D {
    zbuf: Vec<f32>,
    sel_mask: Vec<u8>,
    tris: Vec<ScreenTri>,
    band_bins: Vec<Vec<usize>>,
    xformed: Vec<([f32; 4], Vec3, Vec3, [f32; 2])>,
}

impl RenderScratch3D {
    fn new() -> Self {
        Self {
            zbuf: Vec::new(),
            sel_mask: Vec::new(),
            tris: Vec::with_capacity(4096),
            band_bins: Vec::new(),
            xformed: Vec::with_capacity(1024),
        }
    }
}

/// Band-local 4× RGSS MSAA tile buffers (L2-cache resident per rayon worker thread!).
struct BandMsaaScratch {
    rgba: Vec<[u8; 4]>,
    z: Vec<f32>,
    sel: Vec<u8>,
    touched: Vec<u8>,
}

impl BandMsaaScratch {
    fn new() -> Self {
        Self {
            rgba: Vec::new(),
            z: Vec::new(),
            sel: Vec::new(),
            touched: Vec::new(),
        }
    }
}

thread_local! {
    static SCRATCH_3D: RefCell<RenderScratch3D> = RefCell::new(RenderScratch3D::new());
    static BAND_MSAA: RefCell<BandMsaaScratch> = RefCell::new(BandMsaaScratch::new());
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
        let mesh = &obj.cached_mesh;
        if mesh.indices.is_empty() {
            continue;
        }
        // Fast bounding-sphere early-out before per-triangle ray intersection
        let mut max_r2 = 0.0f32;
        for v in &mesh.vertices {
            let r2 = v.pos.x * v.pos.x + v.pos.y * v.pos.y + v.pos.z * v.pos.z;
            if r2 > max_r2 {
                max_r2 = r2;
            }
        }
        let max_scale = obj.scale.x.abs().max(obj.scale.y.abs()).max(obj.scale.z.abs()).max(1e-4);
        let bound_r = max_r2.sqrt() * max_scale + 0.05;
        let oc = ray_o.sub(world_pos);
        let b_sph = oc.dot(ray_d);
        let c_sph = oc.dot(oc) - bound_r * bound_r;
        if c_sph > 0.0 && b_sph > 0.0 {
            continue;
        }
        if b_sph * b_sph - c_sph < 0.0 {
            continue;
        }

        let model = Mat4::trs(world_pos, obj.rotation_deg, obj.scale);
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

/// **High-Performance Unified 2D+Video+3D Rasterizer (v2.7.0)**:
/// - Exact 1/16-pixel fixed-point (`i64`) half-space edge rasterizer with Direct3D/Vulkan **Top-Left Fill Rule**
///   (zero convex-edge teeth, zero UV opposite-edge wrap seams, zero translucent diagonal cracks!).
/// - **Band-Local 4× Rotated-Grid MSAA (RGSS)** in L2-resident tile buffers — razor-sharp anti-aliased 3D edges
///   even in the live interactive viewport with only 1 PBR shade/pixel and zero blur on flat 2D/video planes!
/// - **GGX Trowbridge-Reitz PBR + Softbox IBL + ACES Filmic Tone Mapping** with precomputed lights/materials,
///   vertex-transform caching, `flat_normal` fast path, and zero-alloc thread-local scratch buffers.
/// - Clean **Blender-style screen-space selection silhouette outline** (no more jagged grazing-face neon bands!).
pub fn render_scene_3d(
    scene: &Scene3D,
    width: u32,
    height: u32,
    show_gizmos: bool,
    ext_tex: &ExternalTextures3D<'_>,
) -> Surface {
    let target_w = width.max(32);
    let target_h = height.max(32);

    // Check if there is any actual 3D geometry (meshes or perspective-tilted planes) before engaging 2×2 SSAA.
    let cam_is_front = scene.camera.is_front_default();
    let has_3d_geo = scene.objects.iter().any(|o| {
        o.visible
            && ext_tex
                .active_obj_base_z
                .as_ref()
                .map(|m| m.contains_key(&o.id))
                .unwrap_or(true)
    }) || ext_tex
        .screen_planes
        .iter()
        .any(|p| !(cam_is_front && p.is_flat_screen_locked()));

    // Interactive performance boost while dragging/playing (`0.68x` + bilinear upscale),
    // native resolution + 4x RGSS MSAA for viewport & HighCrisp (`quality_aa <= 1`, crisp & fast!),
    // or full 2x2 SSAA (`quality_aa >= 2`, UltraStudio) when 3D geometry exists!
    let (rw, rh, use_msaa) = if ext_tex.interactive_fast && target_w > 720 {
        let s = (854.0 / target_w as f32).min(0.68);
        (
            ((target_w as f32 * s) as u32).max(320),
            ((target_h as f32 * s) as u32).max(180),
            false,
        )
    } else if !ext_tex.interactive_fast && ext_tex.quality_aa >= 2 && has_3d_geo {
        // Exact integer 2x2 SSAA (capped cleanly at 3840px) — zero phase-jitter wobble!
        let max_dim = target_w.max(target_h);
        if max_dim * 2 <= 3840 {
            (target_w * 2, target_h * 2, false)
        } else {
            // Very large canvas (4K+): use native 4x RGSS MSAA (avoids 66MB+ buffer & stays crisp!)
            (target_w, target_h, true)
        }
    } else {
        // Live Viewport (`quality_aa == 0`) & High/Balanced (`quality_aa == 1`):
        // Native 1x resolution + Band-Local 4x Rotated-Grid MSAA on 3D geometry!
        (target_w, target_h, !ext_tex.interactive_fast && has_3d_geo)
    };

    let mut surf = render_scene_3d_internal(scene, rw, rh, show_gizmos, ext_tex, use_msaa);

    if rw == target_w * 2 && rh == target_h * 2 {
        // Exact 2x2 integer box downsample with premultiplied alpha + proper rounding (`+ sa/2`, `+ 2`)
        let mut down = Surface::new(target_w, target_h);
        let sw = rw as usize;
        let dw = target_w as usize;
        let src = &surf.data;
        down.data
            .par_chunks_exact_mut(dw * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let row0 = (y * 2) * sw * 4;
                let row1 = (y * 2 + 1) * sw * 4;
                for x in 0..dw {
                    let i00 = row0 + (x * 2) * 4;
                    let i10 = i00 + 4;
                    let i01 = row1 + (x * 2) * 4;
                    let i11 = i01 + 4;
                    let a00 = src[i00 + 3] as u32;
                    let a10 = src[i10 + 3] as u32;
                    let a01 = src[i01 + 3] as u32;
                    let a11 = src[i11 + 3] as u32;
                    let sa = a00 + a10 + a01 + a11;
                    let di = x * 4;
                    if sa == 1020 {
                        // Fast fully-opaque 2x2 average (no divisions!)
                        row[di] = ((src[i00] as u32 + src[i10] as u32 + src[i01] as u32 + src[i11] as u32 + 2) >> 2) as u8;
                        row[di + 1] = ((src[i00 + 1] as u32 + src[i10 + 1] as u32 + src[i01 + 1] as u32 + src[i11 + 1] as u32 + 2) >> 2) as u8;
                        row[di + 2] = ((src[i00 + 2] as u32 + src[i10 + 2] as u32 + src[i01 + 2] as u32 + src[i11 + 2] as u32 + 2) >> 2) as u8;
                        row[di + 3] = 255;
                    } else if sa > 0 {
                        let sr = src[i00] as u32 * a00 + src[i10] as u32 * a10 + src[i01] as u32 * a01 + src[i11] as u32 * a11;
                        let sg = src[i00 + 1] as u32 * a00 + src[i10 + 1] as u32 * a10 + src[i01 + 1] as u32 * a01 + src[i11 + 1] as u32 * a11;
                        let sb = src[i00 + 2] as u32 * a00 + src[i10 + 2] as u32 * a10 + src[i01 + 2] as u32 * a01 + src[i11 + 2] as u32 * a11;
                        let half = sa >> 1;
                        row[di] = ((sr + half) / sa).min(255) as u8;
                        row[di + 1] = ((sg + half) / sa).min(255) as u8;
                        row[di + 2] = ((sb + half) / sa).min(255) as u8;
                        row[di + 3] = ((sa + 2) >> 2).min(255) as u8;
                    }
                }
            });
        surf = down;
    } else if rw != target_w || rh != target_h {
        // Fast parallel bilinear upscale for interactive drag/orbit mode (smooth edges instead of nearest-neighbor stairs!)
        let mut upscaled = Surface::new(target_w, target_h);
        let sw = rw as usize;
        let sh = rh as usize;
        let dw = target_w as usize;
        let dh = target_h as usize;
        let src = &surf.data;
        let x_lut: Vec<(usize, usize, u32)> = (0..dw)
            .map(|x| {
                let fx = ((x as f32 + 0.5) * sw as f32 / dw as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
                let x0 = fx.floor() as usize;
                let x1 = (x0 + 1).min(sw - 1);
                let wx = ((fx - x0 as f32) * 256.0).round() as u32;
                (x0 * 4, x1 * 4, wx)
            })
            .collect();
        upscaled
            .data
            .par_chunks_exact_mut(dw * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let fy = ((y as f32 + 0.5) * sh as f32 / dh as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
                let y0 = fy.floor() as usize;
                let y1 = (y0 + 1).min(sh - 1);
                let wy = ((fy - y0 as f32) * 256.0).round() as u32;
                let iwy = 256 - wy;
                let r0 = y0 * sw * 4;
                let r1 = y1 * sw * 4;
                for (x, &(x0o, x1o, wx)) in x_lut.iter().enumerate() {
                    let iwx = 256 - wx;
                    let w00 = iwx * iwy;
                    let w10 = wx * iwy;
                    let w01 = iwx * wy;
                    let w11 = wx * wy;
                    let p00 = r0 + x0o;
                    let p10 = r0 + x1o;
                    let p01 = r1 + x0o;
                    let p11 = r1 + x1o;
                    let di = x * 4;
                    for c in 0..4 {
                        let v = src[p00 + c] as u32 * w00
                            + src[p10 + c] as u32 * w10
                            + src[p01 + c] as u32 * w01
                            + src[p11 + c] as u32 * w11;
                        row[di + c] = ((v + 32768) >> 16) as u8;
                    }
                }
            });
        surf = upscaled;
    }
    surf
}

#[inline(always)]
fn sample_tex_fast(tex: &Surface, u: f32, v: f32, bilinear: bool) -> [u8; 4] {
    let w = tex.width as usize;
    let h = tex.height as usize;
    if w == 0 || h == 0 {
        return [0, 0, 0, 0];
    }
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    let fx = u * (w - 1) as f32;
    let fy = v * (h - 1) as f32;
    if !bilinear {
        let sx = (fx as usize).min(w - 1);
        let sy = (fy as usize).min(h - 1);
        let i = (sy * w + sx) * 4;
        return [tex.data[i], tex.data[i + 1], tex.data[i + 2], tex.data[i + 3]];
    }
    let x0 = fx as usize;
    let y0 = fy as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = ((fx - x0 as f32) * 256.0) as u32;
    let ty = ((fy - y0 as f32) * 256.0) as u32;
    let itx = 256 - tx;
    let ity = 256 - ty;
    let w00 = itx * ity;
    let w10 = tx * ity;
    let w01 = itx * ty;
    let w11 = tx * ty;
    let r0 = y0 * w * 4;
    let r1 = y1 * w * 4;
    let i00 = r0 + x0 * 4;
    let i10 = r0 + x1 * 4;
    let i01 = r1 + x0 * 4;
    let i11 = r1 + x1 * 4;
    let d = &tex.data;
    [
        ((d[i00] as u32 * w00 + d[i10] as u32 * w10 + d[i01] as u32 * w01 + d[i11] as u32 * w11 + 32768) >> 16) as u8,
        ((d[i00 + 1] as u32 * w00 + d[i10 + 1] as u32 * w10 + d[i01 + 1] as u32 * w01 + d[i11 + 1] as u32 * w11 + 32768) >> 16) as u8,
        ((d[i00 + 2] as u32 * w00 + d[i10 + 2] as u32 * w10 + d[i01 + 2] as u32 * w01 + d[i11 + 2] as u32 * w11 + 32768) >> 16) as u8,
        ((d[i00 + 3] as u32 * w00 + d[i10 + 3] as u32 * w10 + d[i01 + 3] as u32 * w01 + d[i11 + 3] as u32 * w11 + 32768) >> 16) as u8,
    ]
}

#[inline(always)]
fn aces_tonemap_srgb(x: f32) -> f32 {
    let v = (x * 1.15).max(0.0);
    ((v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14))
        .clamp(0.0, 1.0)
        .sqrt()
}

#[inline(always)]
fn blend_over_rgba(dst: &mut [u8; 4], src_r: f32, src_g: f32, src_b: f32, op: f32) {
    let dst_a = dst[3] as f32 * (1.0 / 255.0);
    let inv = 1.0 - op;
    let out_a = op + dst_a * inv;
    if out_a > 1e-4 {
        let inv_out = 1.0 / out_a;
        let da_inv = dst_a * inv;
        dst[0] = ((src_r * op + dst[0] as f32 * da_inv) * inv_out).clamp(0.0, 255.0) as u8;
        dst[1] = ((src_g * op + dst[1] as f32 * da_inv) * inv_out).clamp(0.0, 255.0) as u8;
        dst[2] = ((src_b * op + dst[2] as f32 * da_inv) * inv_out).clamp(0.0, 255.0) as u8;
        dst[3] = (out_a * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    }
}

#[allow(clippy::too_many_arguments)]
fn build_screen_tri(
    a: ClipVert3D,
    b: ClipVert3D,
    c: ClipVert3D,
    wf: f32,
    hf: f32,
    obj_idx: usize,
    plane_idx: Option<(usize, bool)>,
    is_translucent: bool,
    sort_depth: f32,
    double_sided: bool,
    wireframe: bool,
) -> Option<ScreenTri> {
    let iw0 = 1.0 / a.clip[3];
    let iw1 = 1.0 / b.clip[3];
    let iw2 = 1.0 / c.clip[3];

    let x0 = (a.clip[0] * iw0 * 0.5 + 0.5) * wf;
    let y0 = (0.5 - a.clip[1] * iw0 * 0.5) * hf;
    let z0 = a.clip[2] * iw0;

    let mut x1 = (b.clip[0] * iw1 * 0.5 + 0.5) * wf;
    let mut y1 = (0.5 - b.clip[1] * iw1 * 0.5) * hf;
    let mut z1 = b.clip[2] * iw1;
    let mut iw1 = iw1;

    let mut x2 = (c.clip[0] * iw2 * 0.5 + 0.5) * wf;
    let mut y2 = (0.5 - c.clip[1] * iw2 * 0.5) * hf;
    let mut z2 = c.clip[2] * iw2;
    let mut iw2 = iw2;

    let area_raw = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0);
    // In Y-down screen space, front-facing CCW 3D triangles have negative signed area.
    if plane_idx.is_none() && !double_sided && !wireframe && area_raw > 0.0 {
        return None;
    }
    let is_backface = plane_idx.is_none() && area_raw > 0.0;

    let ix0 = (x0 * FP_SCALE).round() as i64;
    let iy0 = (y0 * FP_SCALE).round() as i64;
    let mut ix1 = (x1 * FP_SCALE).round() as i64;
    let mut iy1 = (y1 * FP_SCALE).round() as i64;
    let mut ix2 = (x2 * FP_SCALE).round() as i64;
    let mut iy2 = (y2 * FP_SCALE).round() as i64;

    let mut area_fp = (ix1 - ix0) * (iy2 - iy0) - (iy1 - iy0) * (ix2 - ix0);
    if area_fp == 0 {
        return None;
    }

    let wpos0 = a.wpos;
    let mut wpos1 = b.wpos;
    let mut wpos2 = c.wpos;
    let n0 = if is_backface { a.normal.scale(-1.0) } else { a.normal };
    let mut n1 = if is_backface { b.normal.scale(-1.0) } else { b.normal };
    let mut n2 = if is_backface { c.normal.scale(-1.0) } else { c.normal };
    let uv0 = a.uv;
    let mut uv1 = b.uv;
    let mut uv2 = c.uv;

    // Normalize ALL triangles to positive fixed-point area (`area_fp > 0`, CW in Y-down)
    // so edge functions & top-left fill rules are 100% uniform and watertight!
    if area_fp < 0 {
        area_fp = -area_fp;
        std::mem::swap(&mut x1, &mut x2);
        std::mem::swap(&mut y1, &mut y2);
        std::mem::swap(&mut z1, &mut z2);
        std::mem::swap(&mut iw1, &mut iw2);
        std::mem::swap(&mut ix1, &mut ix2);
        std::mem::swap(&mut iy1, &mut iy2);
        std::mem::swap(&mut wpos1, &mut wpos2);
        std::mem::swap(&mut n1, &mut n2);
        std::mem::swap(&mut uv1, &mut uv2);
    }

    let min_x = ((ix0.min(ix1).min(ix2) >> 4) as i32).max(0);
    let max_x = (((ix0.max(ix1).max(ix2) + 15) >> 4) as i32).min(wf as i32 - 1);
    let min_y = ((iy0.min(iy1).min(iy2) >> 4) as i32).max(0);
    let max_y = (((iy0.max(iy1).max(iy2) + 15) >> 4) as i32).min(hf as i32 - 1);
    if min_x > max_x || min_y > max_y {
        return None;
    }

    // Half-space edge equations per 1/16-pixel unit:
    // Edge 0 (v1 -> v2, opposite v0): e0(px,py) = (ix2-ix1)*(py-iy1) - (iy2-iy1)*(px-ix1)
    let dx0 = iy1 - iy2;
    let dy0 = ix2 - ix1;
    let bias0 = if (iy2 < iy1) || (iy2 == iy1 && ix2 > ix1) { 0 } else { -1 };

    // Edge 1 (v2 -> v0, opposite v1)
    let dx1 = iy2 - iy0;
    let dy1 = ix0 - ix2;
    let bias1 = if (iy0 < iy2) || (iy0 == iy2 && ix0 > ix2) { 0 } else { -1 };

    // Edge 2 (v0 -> v1, opposite v2)
    let dx2 = iy0 - iy1;
    let dy2 = ix1 - ix0;
    let bias2 = if (iy1 < iy0) || (iy1 == iy0 && ix1 > ix0) { 0 } else { -1 };

    let inv_area_fp = 1.0 / area_fp as f32;
    let dz_dsubx = (z0 * dx0 as f32 + z1 * dx1 as f32 + z2 * dx2 as f32) * inv_area_fp;
    let dz_dsuby = (z0 * dy0 as f32 + z1 * dy1 as f32 + z2 * dy2 as f32) * inv_area_fp;

    let mut sub_e0 = [0i64; 4];
    let mut sub_e1 = [0i64; 4];
    let mut sub_e2 = [0i64; 4];
    let mut sub_dz = [0.0f32; 4];
    for s in 0..4 {
        let (ox, oy) = MSAA_OFFSETS[s];
        sub_e0[s] = dx0 * ox + dy0 * oy;
        sub_e1[s] = dx1 * ox + dy1 * oy;
        sub_e2[s] = dx2 * ox + dy2 * oy;
        sub_dz[s] = ox as f32 * dz_dsubx + oy as f32 * dz_dsuby;
    }

    // Flat-normal detection (true for 100% of cubes, planes, pyramids -> skips per-pixel normal lerp & sqrt!)
    let d01 = n0.sub(n1);
    let d02 = n0.sub(n2);
    let flat_normal = if d01.dot(d01) < 1e-6 && d02.dot(d02) < 1e-6 {
        Some(n0.normalized())
    } else {
        None
    };

    Some(ScreenTri {
        x0, y0, x1, y1, x2, y2,
        ix0, iy0, ix1, iy1, ix2, iy2,
        dx0, dy0, bias0,
        dx1, dy1, bias1,
        dx2, dy2, bias2,
        sub_e0, sub_e1, sub_e2, sub_dz,
        inv_area_fp,
        z0, z1, z2,
        inv_w0: iw0, inv_w1: iw1, inv_w2: iw2,
        wpos_w0: wpos0.scale(iw0),
        wpos_w1: wpos1.scale(iw1),
        wpos_w2: wpos2.scale(iw2),
        n_w0: n0.scale(iw0),
        n_w1: n1.scale(iw1),
        n_w2: n2.scale(iw2),
        uv_w0: [uv0[0] * iw0, uv0[1] * iw0],
        uv_w1: [uv1[0] * iw1, uv1[1] * iw1],
        uv_w2: [uv2[0] * iw2, uv2[1] * iw2],
        flat_normal,
        is_translucent,
        sort_depth,
        obj_idx,
        plane_idx,
        min_x, max_x, min_y, max_y,
    })
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn shade_mesh_pixel(
    tri: &ScreenTri,
    pm: &PrecompMaterial<'_>,
    lights: &[PrecompLight],
    shading: ShadingMode,
    bilinear_tex: bool,
    orthographic: bool,
    ortho_view_dir: Vec3,
    eye: Vec3,
    sky_rgb: [f32; 3],
    gnd_rgb: [f32; 3],
    b0: f32,
    b1: f32,
    b2: f32,
) -> Option<([u8; 3], f32)> {
    let w_interp = tri.inv_w0 * b0 + tri.inv_w1 * b1 + tri.inv_w2 * b2;
    if w_interp <= 1e-6 {
        return None;
    }
    let inv_wi = 1.0 / w_interp;

    let wpos = Vec3::new(
        (tri.wpos_w0.x * b0 + tri.wpos_w1.x * b1 + tri.wpos_w2.x * b2) * inv_wi,
        (tri.wpos_w0.y * b0 + tri.wpos_w1.y * b1 + tri.wpos_w2.y * b2) * inv_wi,
        (tri.wpos_w0.z * b0 + tri.wpos_w1.z * b1 + tri.wpos_w2.z * b2) * inv_wi,
    );
    let n = if let Some(fnorm) = tri.flat_normal {
        fnorm
    } else {
        Vec3::new(
            tri.n_w0.x * b0 + tri.n_w1.x * b1 + tri.n_w2.x * b2,
            tri.n_w0.y * b0 + tri.n_w1.y * b1 + tri.n_w2.y * b2,
            tri.n_w0.z * b0 + tri.n_w1.z * b1 + tri.n_w2.z * b2,
        )
        .normalized()
    };
    let view_dir = if orthographic {
        ortho_view_dir
    } else {
        eye.sub(wpos).normalized()
    };

    let (lar, lag, lab, tex_alpha) = if shading == ShadingMode::SolidClay {
        (0.5776f32, 0.6084f32, 0.6400f32, 1.0f32)
    } else if let Some(tex) = pm.active_tex {
        let base_u = ((tri.uv_w0[0] * b0 + tri.uv_w1[0] * b1 + tri.uv_w2[0] * b2) * inv_wi).clamp(0.0, 1.0);
        let base_v = ((tri.uv_w0[1] * b0 + tri.uv_w1[1] * b1 + tri.uv_w2[1] * b2) * inv_wi).clamp(0.0, 1.0);
        let (u, v) = if pm.uv_tiled {
            let su = base_u * pm.uv_scale;
            let sv = base_v * pm.uv_scale;
            (su - su.floor(), sv - sv.floor())
        } else {
            (base_u, base_v)
        };
        let tp = sample_tex_fast(tex, u, v, bilinear_tex);
        let ta = tp[3] as f32 * (1.0 / 255.0);
        if ta < 0.04 {
            return None;
        }
        let r = tp[0] as f32 * (1.0 / 255.0);
        let g = tp[1] as f32 * (1.0 / 255.0);
        let b = tp[2] as f32 * (1.0 / 255.0);
        if pm.is_live_video {
            (r * r, g * g, b * b, ta)
        } else {
            let mr = r * pm.base_r;
            let mg = g * pm.base_g;
            let mb = b * pm.base_b;
            (mr * mr, mg * mg, mb * mb, ta)
        }
    } else {
        (pm.base_lr, pm.base_lg, pm.base_lb, 1.0f32)
    };

    // Front-face normal is NOT flipped on smooth grazing silhouettes — clamp ndv softly instead!
    let ndv = n.dot(view_dir).clamp(1e-4, 1.0);
    let one_m = 1.0 - ndv;
    let one_m2 = one_m * one_m;
    let fresnel = one_m2 * one_m2 * one_m;

    let dielec_f0 = 0.04 * (1.0 - pm.metallic);
    let f0_r = dielec_f0 + lar * pm.metallic;
    let f0_g = dielec_f0 + lag * pm.metallic;
    let f0_b = dielec_f0 + lab * pm.metallic;
    let fr_r = f0_r + (1.0 - f0_r) * fresnel;
    let fr_g = f0_g + (1.0 - f0_g) * fresnel;
    let fr_b = f0_b + (1.0 - f0_b) * fresnel;

    // Hemisphere studio sky/ground ambient
    let hemi = (n.y * 0.5 + 0.5).clamp(0.0, 1.0);
    let inv_hemi = 1.0 - hemi;
    let amb_scale = pm.diff_k * pm.amb_i;
    let mut cr = lar * amb_scale * (gnd_rgb[0] * inv_hemi + sky_rgb[0] * hemi);
    let mut cg = lag * amb_scale * (gnd_rgb[1] * inv_hemi + sky_rgb[1] * hemi);
    let mut cb = lab * amb_scale * (gnd_rgb[2] * inv_hemi + sky_rgb[2] * hemi);

    // Procedural Studio Softbox IBL Environment Reflection (rvec.y directly, zero sqrt!)
    if !pm.is_live_video && shading != ShadingMode::ToonCel {
        let rvec_y = (2.0 * ndv * n.y - view_dir.y).clamp(-1.0, 1.0);
        let r_up = rvec_y * 0.5 + 0.5;
        let inv_rup = 1.0 - r_up;
        let sb_t = ((rvec_y - 0.35) * 2.2).clamp(0.0, 1.0);
        let softbox = sb_t * sb_t * (0.45 + 0.55 * pm.smooth);
        let env_r = (gnd_rgb[0] * inv_rup + sky_rgb[0] * r_up) * 0.55 + softbox * 0.85;
        let env_g = (gnd_rgb[1] * inv_rup + sky_rgb[1] * r_up) * 0.55 + softbox * 0.88;
        let env_b = (gnd_rgb[2] * inv_rup + sky_rgb[2] * r_up) * 0.55 + softbox * 0.92;
        let ibl_k = pm.ibl_base * (0.35 + 0.65 * pm.metallic + fresnel * 0.5);
        cr += env_r * fr_r * ibl_k;
        cg += env_g * fr_g * ibl_k;
        cb += env_b * fr_b * ibl_k;
    }

    // GGX Trowbridge-Reitz PBR Direct Lighting (ZERO powf, ZERO redundant sqrt!)
    let a2 = pm.alpha2;
    for light in lights {
        let (ldir, atten) = match light.kind {
            LightKind::Directional => (light.neg_dir, 1.0f32),
            LightKind::Point => {
                let d = light.position.sub(wpos);
                let dist2 = d.dot(d);
                let dist = dist2.sqrt().max(0.05);
                (d.scale(1.0 / dist), 1.0 / (1.0 + 0.08 * dist + 0.025 * dist2))
            }
            LightKind::Spot => {
                let d = light.position.sub(wpos);
                let dist2 = d.dot(d);
                let dist = dist2.sqrt().max(0.05);
                let l = d.scale(1.0 / dist);
                let spot_cos = -(l.dot(light.spot_dir));
                let cone = ((spot_cos - 0.72) * (1.0 / 0.22)).clamp(0.0, 1.0);
                if cone <= 0.0 {
                    continue;
                }
                (l, cone / (1.0 + 0.07 * dist + 0.02 * dist2))
            }
        };

        let mut ndl = n.dot(ldir).max(0.0);
        if shading == ShadingMode::ToonCel {
            ndl = if ndl > 0.65 { 1.0 } else if ndl > 0.22 { 0.55 } else { 0.14 };
        }
        let li = light.intensity * atten;
        let diff_term = pm.diff_k * ndl;
        if ndl > 0.0 && shading != ShadingMode::ToonCel {
            let hvec = ldir.add(view_dir).normalized();
            let ndh = n.dot(hvec).max(0.0);
            let denom = ndh * ndh * (a2 - 1.0) + 1.0;
            let ggx_d = a2 / (std::f32::consts::PI * denom * denom).max(1e-5);
            // Smooth energy-balanced GGX specular lobe
            let spec_lobe = (ggx_d * 0.26 * (0.28 + 0.72 * pm.smooth)).min(6.0) * ndl;
            cr += (lar * diff_term + fr_r * spec_lobe) * light.lr * li;
            cg += (lag * diff_term + fr_g * spec_lobe) * light.lg * li;
            cb += (lab * diff_term + fr_b * spec_lobe) * light.lb * li;
        } else if diff_term > 0.0 {
            cr += (lar * diff_term) * light.lr * li;
            cg += (lag * diff_term) * light.lg * li;
            cb += (lab * diff_term) * light.lb * li;
        }
    }

    if pm.emission > 0.005 {
        let em = pm.emission * 1.4;
        cr += lar * em;
        cg += lag * em;
        cb += lab * em;
    }

    let tr = (aces_tonemap_srgb(cr) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let tg = (aces_tonemap_srgb(cg) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let tb = (aces_tonemap_srgb(cb) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let op = (pm.opacity * tex_alpha).clamp(0.0, 1.0);
    Some(([tr, tg, tb], op))
}

fn render_scene_3d_internal(
    scene: &Scene3D,
    width: u32,
    height: u32,
    show_gizmos: bool,
    ext_tex: &ExternalTextures3D<'_>,
    use_msaa: bool,
) -> Surface {
    let w = width.max(32) as usize;
    let h = height.max(32) as usize;
    let wf = w as f32;
    let hf = h as f32;
    let aspect = wf / hf;

    let mut surf = Surface::new(width.max(32), height.max(32));

    let cam_is_front = scene.camera.is_front_default();
    let eye = scene.camera.eye_position();
    let ortho_view_dir = eye.sub(scene.camera.target).normalized();
    let vp = scene.camera.view_proj(aspect);
    let view_fwd = scene.camera.target.sub(eye).normalized();
    let bilinear_tex = !ext_tex.interactive_fast;

    // 1. Background Sky Gradient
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

    // 2. Subtle Floor Grid when editing 3D with gizmos
    if show_gizmos && scene.show_grid {
        draw_world_grid(&mut surf, vp, w, h);
    }

    // Reuse thread-local scratch buffers (eliminates ~75 MB/frame heap churn!)
    SCRATCH_3D.with(|cell| {
        let mut scratch = cell.borrow_mut();
        let pixel_count = w * h;
        scratch.zbuf.resize(pixel_count, f32::INFINITY);
        scratch.zbuf.fill(f32::INFINITY);

        let want_sel_outline = show_gizmos
            && scene.selected_obj_id.is_some()
            && scene.shading != ShadingMode::Wireframe;
        if want_sel_outline {
            scratch.sel_mask.resize(pixel_count, 0);
            scratch.sel_mask.fill(0);
        }

        // 3. Screen-Locked Distortion-Free 2D / Video Planes (100% safe parallel rows — zero UB!)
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
            let same_dim = sw == w && sh == h;

            surf.data
                .par_chunks_exact_mut(w * 4)
                .zip(scratch.zbuf.par_chunks_exact_mut(w))
                .enumerate()
                .for_each(|(y, (rgba_row, z_row))| {
                    let sy = if same_dim { y } else { ((y * sh) / h).min(sh - 1) };
                    let sy_off = sy * sw * 4;
                    if same_dim && op >= 0.995 {
                        for x in 0..w {
                            let si = sy_off + x * 4;
                            let sa_u8 = src.data[si + 3];
                            if sa_u8 < 4 {
                                continue;
                            }
                            let di = x * 4;
                            if sa_u8 >= 252 {
                                rgba_row[di] = src.data[si];
                                rgba_row[di + 1] = src.data[si + 1];
                                rgba_row[di + 2] = src.data[si + 2];
                                rgba_row[di + 3] = 255;
                                z_row[x] = z_row[x].min(ndc_z);
                            } else {
                                let sa = sa_u8 as f32 * (1.0 / 255.0);
                                let mut px = [rgba_row[di], rgba_row[di + 1], rgba_row[di + 2], rgba_row[di + 3]];
                                blend_over_rgba(&mut px, src.data[si] as f32, src.data[si + 1] as f32, src.data[si + 2] as f32, sa);
                                rgba_row[di..di + 4].copy_from_slice(&px);
                                if sa >= 0.45 {
                                    z_row[x] = z_row[x].min(ndc_z);
                                }
                            }
                        }
                    } else {
                        for x in 0..w {
                            let sx = if same_dim { x } else { ((x * sw) / w).min(sw - 1) };
                            let si = sy_off + sx * 4;
                            let sa_u8 = src.data[si + 3];
                            if sa_u8 < 4 {
                                continue;
                            }
                            let sa = (sa_u8 as f32 * (1.0 / 255.0)) * op;
                            let di = x * 4;
                            if sa >= 0.985 {
                                rgba_row[di] = src.data[si];
                                rgba_row[di + 1] = src.data[si + 1];
                                rgba_row[di + 2] = src.data[si + 2];
                                rgba_row[di + 3] = 255;
                                z_row[x] = z_row[x].min(ndc_z);
                            } else {
                                let mut px = [rgba_row[di], rgba_row[di + 1], rgba_row[di + 2], rgba_row[di + 3]];
                                blend_over_rgba(&mut px, src.data[si] as f32, src.data[si + 1] as f32, src.data[si + 2] as f32, sa);
                                rgba_row[di..di + 4].copy_from_slice(&px);
                                if sa >= 0.45 {
                                    z_row[x] = z_row[x].min(ndc_z);
                                }
                            }
                        }
                    }
                });
        }

        // 4. Precompute scene lighting & per-object materials ONCE per frame!
        let sky_rgb = [
            (scene.ambient_sky.r as f32 * (1.0 / 255.0)).powi(2),
            (scene.ambient_sky.g as f32 * (1.0 / 255.0)).powi(2),
            (scene.ambient_sky.b as f32 * (1.0 / 255.0)).powi(2),
        ];
        let gnd_rgb = [
            (scene.ambient_ground.r as f32 * (1.0 / 255.0)).powi(2),
            (scene.ambient_ground.g as f32 * (1.0 / 255.0)).powi(2),
            (scene.ambient_ground.b as f32 * (1.0 / 255.0)).powi(2),
        ];
        let precomp_lights: Vec<PrecompLight> = scene
            .lights
            .iter()
            .filter(|l| l.enabled)
            .map(|l| {
                let d = l.direction.normalized();
                PrecompLight {
                    kind: l.kind,
                    position: l.position,
                    neg_dir: d.scale(-1.0),
                    spot_dir: d,
                    lr: (l.color.r as f32 * (1.0 / 255.0)).powi(2),
                    lg: (l.color.g as f32 * (1.0 / 255.0)).powi(2),
                    lb: (l.color.b as f32 * (1.0 / 255.0)).powi(2),
                    intensity: l.intensity,
                }
            })
            .collect();

        let precomp_mats: Vec<PrecompMaterial<'_>> = scene
            .objects
            .iter()
            .map(|obj| {
                let mat = &obj.material;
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
                let is_live_video =
                    matches!(mat.texture_source, TextureSource3D::LiveVideoClip(_)) && active_tex.is_some();
                let base_r = mat.base_color.r as f32 * (1.0 / 255.0);
                let base_g = mat.base_color.g as f32 * (1.0 / 255.0);
                let base_b = mat.base_color.b as f32 * (1.0 / 255.0);
                let rough = mat.roughness.clamp(0.06, 1.0);
                let smooth = 1.0 - rough;
                let a = rough * rough;
                PrecompMaterial {
                    base_r,
                    base_g,
                    base_b,
                    base_lr: base_r * base_r,
                    base_lg: base_g * base_g,
                    base_lb: base_b * base_b,
                    metallic: mat.metallic,
                    smooth,
                    alpha2: (a * a).max(1e-4),
                    opacity: mat.opacity.clamp(0.0, 1.0),
                    emission: mat.emission,
                    uv_scale: mat.uv_scale,
                    uv_tiled: (mat.uv_scale - 1.0).abs() > 1e-4,
                    diff_k: if is_live_video { 1.0 } else { 1.0 - mat.metallic * 0.72 },
                    amb_i: if is_live_video {
                        scene.ambient_intensity.max(0.72)
                    } else {
                        scene.ambient_intensity * 0.92
                    },
                    ibl_base: 0.14 + smooth * smooth * 0.58,
                    is_sel: scene.selected_obj_id == Some(obj.id),
                    is_live_video,
                    active_tex,
                }
            })
            .collect();

        // 5. Transform, Clip & Project Triangles in exact draw order:
        //    Pass A: Opaque 3D Meshes (writes Z)
        //    Pass B: 3D Screen Planes sorted back-to-front (opaque writes Z, alpha blends over Z)
        //    Pass C: Translucent 3D Meshes sorted back-to-front (tests Z, blends without writing Z)
        scratch.tris.clear();
        let is_wire = scene.shading == ShadingMode::Wireframe;

        // 5A. 3D Scene Objects (per-vertex transform cache -> transforms each vertex ONCE, not 4-6×!)
        let mut translucent_tris: Vec<ScreenTri> = Vec::new();
        for (obj_idx, obj) in scene.objects.iter().enumerate() {
            if !obj.visible {
                continue;
            }
            let base_z = if let Some(map) = &ext_tex.active_obj_base_z {
                match map.get(&obj.id) {
                    Some(&z) => z,
                    None => continue,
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
            let obj_translucent = obj.material.opacity < 0.99;

            scratch.xformed.clear();
            scratch.xformed.reserve(mesh.vertices.len());
            for v in &mesh.vertices {
                let c = mvp.project_clip(v.pos);
                let wp = model.transform_point(v.pos);
                let wn = rot_mat
                    .transform_dir(Vec3::new(
                        v.normal.x * inv_sx,
                        v.normal.y * inv_sy,
                        v.normal.z * inv_sz,
                    ))
                    .normalized();
                scratch.xformed.push((c, wp, wn, v.uv));
            }

            for &[i0, i1, i2] in &mesh.indices {
                let (c0, wp0, wn0, uv0) = scratch.xformed[i0];
                let (c1, wp1, wn1, uv1) = scratch.xformed[i1];
                let (c2, wp2, wn2, uv2) = scratch.xformed[i2];

                // Quick frustum reject (all 3 outside near or far plane)
                if (c0[2] + c0[3] < 0.0 && c1[2] + c1[3] < 0.0 && c2[2] + c2[3] < 0.0)
                    || (c0[3] - c0[2] < 0.0 && c1[3] - c1[2] < 0.0 && c2[3] - c2[2] < 0.0)
                {
                    continue;
                }

                let cv0 = ClipVert3D { clip: c0, wpos: wp0, normal: wn0, uv: uv0 };
                let cv1 = ClipVert3D { clip: c1, wpos: wp1, normal: wn1, uv: uv1 };
                let cv2 = ClipVert3D { clip: c2, wpos: wp2, normal: wn2, uv: uv2 };
                let (clipped, count) = clip_tri_frustum(cv0, cv1, cv2);
                for ct in clipped.iter().take(count) {
                    let [a, b, c] = *ct;
                    let depth = if obj_translucent {
                        let mid = a.wpos.add(b.wpos).add(c.wpos).scale(1.0 / 3.0);
                        mid.sub(eye).dot(view_fwd)
                    } else {
                        0.0
                    };
                    if let Some(st) = build_screen_tri(
                        a,
                        b,
                        c,
                        wf,
                        hf,
                        obj_idx,
                        None,
                        obj_translucent,
                        depth,
                        obj.material.double_sided,
                        is_wire,
                    ) {
                        if obj_translucent {
                            translucent_tris.push(st);
                        } else {
                            scratch.tris.push(st);
                        }
                    }
                }
            }
        }

        // 5B. Double-Sided 2D/Video/Image Screen Planes in 3D Space (sorted BACK-to-FRONT)
        let base_dist = 5.0f32;
        let screen_half_h = base_dist * (scene.camera.fov_deg.to_radians() * 0.5).tan();
        let screen_half_w = screen_half_h * aspect;
        let mut planes_3d: Vec<(usize, &ScreenPlane3D<'_>, f32)> = ext_tex
            .screen_planes
            .iter()
            .enumerate()
            .filter(|(_, p)| !(cam_is_front && p.is_flat_screen_locked()))
            .map(|(pi, p)| (pi, p, p.pos_3d.sub(eye).dot(view_fwd)))
            .collect();
        planes_3d.sort_by(|a, b| b.2.total_cmp(&a.2));

        for (pi, plane, depth) in planes_3d {
            let model = Mat4::trs(plane.pos_3d, plane.rot_3d_deg, plane.scale_3d);
            let rot_mat = Mat4::rotation_euler_deg(plane.rot_3d_deg);
            let front_normal = rot_mat.transform_dir(Vec3::new(0.0, 0.0, 1.0)).normalized();
            let view_to_eye = if scene.camera.orthographic {
                ortho_view_dir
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
            for &[i0, i1, i2] in &[[0usize, 2, 1], [0, 3, 2]] {
                let (p0, uv0) = quad_verts[i0];
                let (p1, uv1) = quad_verts[i1];
                let (p2, uv2) = quad_verts[i2];
                let cv0 = ClipVert3D { clip: vp.project_clip(p0), wpos: p0, normal: n, uv: uv0 };
                let cv1 = ClipVert3D { clip: vp.project_clip(p1), wpos: p1, normal: n, uv: uv1 };
                let cv2 = ClipVert3D { clip: vp.project_clip(p2), wpos: p2, normal: n, uv: uv2 };
                let (clipped, count) = clip_tri_frustum(cv0, cv1, cv2);
                for ct in clipped.iter().take(count) {
                    let [a, b, c] = *ct;
                    if let Some(st) = build_screen_tri(
                        a,
                        b,
                        c,
                        wf,
                        hf,
                        0,
                        Some((pi, is_back)),
                        false,
                        depth,
                        true,
                        is_wire,
                    ) {
                        scratch.tris.push(st);
                    }
                }
            }
        }

        // 5C. Append translucent 3D mesh triangles sorted BACK-to-FRONT
        if !translucent_tris.is_empty() {
            translucent_tris.sort_by(|a, b| b.sort_depth.total_cmp(&a.sort_depth));
            scratch.tris.extend_from_slice(&translucent_tris);
        }

        // Split scratch fields cleanly via `&mut *scratch` for zero-copy disjoint parallel borrowing!
        let RenderScratch3D {
            ref mut zbuf,
            ref mut sel_mask,
            ref tris,
            ref mut band_bins,
            ..
        } = *scratch;

        // 6. Parallel Safe Band Rasterizer (Band-Local 4× RGSS MSAA OR 1× Top-Left Fill Rule!)
        if is_wire {
            for tri in tris {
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
        } else if !tris.is_empty() {
            let band_h = 16usize;
            let num_bands = (h + band_h - 1) / band_h;
            if band_bins.len() < num_bands {
                band_bins.resize_with(num_bands, Vec::new);
            }
            for bin in &mut band_bins[..num_bands] {
                bin.clear();
            }
            for (ti, tri) in tris.iter().enumerate() {
                let b0 = (tri.min_y.max(0) as usize) / band_h;
                let b1 = ((tri.max_y.max(0) as usize) / band_h).min(num_bands - 1);
                for b in b0..=b1 {
                    band_bins[b].push(ti);
                }
            }

            let tris_ref: &[ScreenTri] = tris;
            let bins_ref = &band_bins[..num_bands];
            let zbuf_ref: &mut [f32] = zbuf;
            let sel_ref: &mut [u8] = sel_mask;
            let shading = scene.shading;
            let orthographic = scene.camera.orthographic;

            // 100% safe disjoint band slices — ZERO unsafe aliasing UB!
            if want_sel_outline {
                surf.data
                    .par_chunks_mut(band_h * w * 4)
                    .zip(zbuf_ref.par_chunks_mut(band_h * w))
                    .zip(sel_ref.par_chunks_mut(band_h * w))
                    .zip(bins_ref.par_iter())
                    .enumerate()
                    .for_each(|(bi, (((rgba_band, z_band), sel_band), bin))| {
                        if bin.is_empty() {
                            return;
                        }
                        let y_start = (bi * band_h) as i32;
                        let band_rows = z_band.len() / w;
                        let y_end = y_start + band_rows as i32 - 1;
                        rasterize_band(
                            w,
                            band_rows,
                            y_start,
                            y_end,
                            rgba_band,
                            z_band,
                            Some(sel_band),
                            bin,
                            tris_ref,
                            &precomp_mats,
                            &precomp_lights,
                            ext_tex,
                            shading,
                            bilinear_tex,
                            orthographic,
                            ortho_view_dir,
                            eye,
                            sky_rgb,
                            gnd_rgb,
                            use_msaa,
                        );
                    });
            } else {
                surf.data
                    .par_chunks_mut(band_h * w * 4)
                    .zip(zbuf_ref.par_chunks_mut(band_h * w))
                    .zip(bins_ref.par_iter())
                    .enumerate()
                    .for_each(|(bi, ((rgba_band, z_band), bin))| {
                        if bin.is_empty() {
                            return;
                        }
                        let y_start = (bi * band_h) as i32;
                        let band_rows = z_band.len() / w;
                        let y_end = y_start + band_rows as i32 - 1;
                        rasterize_band(
                            w,
                            band_rows,
                            y_start,
                            y_end,
                            rgba_band,
                            z_band,
                            None,
                            bin,
                            tris_ref,
                            &precomp_mats,
                            &precomp_lights,
                            ext_tex,
                            shading,
                            bilinear_tex,
                            orthographic,
                            ortho_view_dir,
                            eye,
                            sky_rgb,
                            gnd_rgb,
                            use_msaa,
                        );
                    });
            }

            // 7. Crisp Blender-style Screen-Space Selection Silhouette Outline (ZERO flat-face neon bands!)
            if want_sel_outline {
                draw_selection_outline(&mut surf, sel_mask, w, h);
            }
        }
    });

    // 8. Crisp Blender-Style Simultaneous Transform Gizmo (Move Arrows + Rotate Rings + Scale Cubes!) + Light Bulbs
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

/// Rasterize one 16px horizontal band using either **Band-Local 4× RGSS MSAA** (zero seams,
/// zero background bleed on internal edges, 1 shade/pixel!) or **1× Watertight Top-Left Fill**.
#[allow(clippy::too_many_arguments)]
fn rasterize_band(
    w: usize,
    band_rows: usize,
    y_start: i32,
    y_end: i32,
    rgba_band: &mut [u8],
    z_band: &mut [f32],
    mut sel_band: Option<&mut [u8]>,
    bin: &[usize],
    tris: &[ScreenTri],
    precomp_mats: &[PrecompMaterial<'_>],
    precomp_lights: &[PrecompLight],
    ext_tex: &ExternalTextures3D<'_>,
    shading: ShadingMode,
    bilinear_tex: bool,
    orthographic: bool,
    ortho_view_dir: Vec3,
    eye: Vec3,
    sky_rgb: [f32; 3],
    gnd_rgb: [f32; 3],
    use_msaa: bool,
) {
    if use_msaa {
        BAND_MSAA.with(|cell| {
            let mut msaa = cell.borrow_mut();
            let npix = band_rows * w;
            let nsub = npix * 4;
            if msaa.rgba.len() < nsub {
                msaa.rgba.resize(nsub, [0; 4]);
                msaa.z.resize(nsub, f32::INFINITY);
                msaa.sel.resize(nsub, 0);
                msaa.touched.resize(npix, 0);
            }
            msaa.touched[..npix].fill(0);

            let want_sel = sel_band.is_some();

            for &ti in bin {
                let tri = &tris[ti];
                let ty0 = tri.min_y.max(y_start);
                let ty1 = tri.max_y.min(y_end);
                if ty0 > ty1 {
                    continue;
                }

                let start_px = (tri.min_x as i64) * FP_SHIFT + 8;
                let start_py = (ty0 as i64) * FP_SHIFT + 8;
                let mut e0_row = (tri.ix2 - tri.ix1) * (start_py - tri.iy1)
                    - (tri.iy2 - tri.iy1) * (start_px - tri.ix1)
                    + tri.bias0;
                let mut e1_row = (tri.ix0 - tri.ix2) * (start_py - tri.iy2)
                    - (tri.iy0 - tri.iy2) * (start_px - tri.ix2)
                    + tri.bias1;
                let mut e2_row = (tri.ix1 - tri.ix0) * (start_py - tri.iy0)
                    - (tri.iy1 - tri.iy0) * (start_px - tri.ix0)
                    + tri.bias2;

                let step_x0 = tri.dx0 * FP_SHIFT;
                let step_x1 = tri.dx1 * FP_SHIFT;
                let step_x2 = tri.dx2 * FP_SHIFT;
                let step_y0 = tri.dy0 * FP_SHIFT;
                let step_y1 = tri.dy1 * FP_SHIFT;
                let step_y2 = tri.dy2 * FP_SHIFT;

                if let Some((pi, is_back)) = tri.plane_idx {
                    let plane = &ext_tex.screen_planes[pi];
                    let active_surf: Option<&Surface> = if is_back {
                        plane.back.or_else(|| if plane.mirror_back { Some(plane.front) } else { None })
                    } else {
                        Some(plane.front)
                    };
                    let back_col = plane.back_color.to_array();
                    let plane_op = plane.opacity.clamp(0.0, 1.0);

                    for y in ty0..=ty1 {
                        let local_y = (y - y_start) as usize;
                        let row_off = local_y * w;
                        let mut e0 = e0_row;
                        let mut e1 = e1_row;
                        let mut e2 = e2_row;
                        for x in tri.min_x..=tri.max_x {
                            // Evaluate 4 RGSS subsamples via pure integer adds!
                            let mut cov_mask = 0u8;
                            for s in 0..4 {
                                if ((e0 + tri.sub_e0[s]) | (e1 + tri.sub_e1[s]) | (e2 + tri.sub_e2[s])) >= 0 {
                                    cov_mask |= 1 << s;
                                }
                            }
                            if cov_mask != 0 {
                                let p_idx = row_off + x as usize;
                                // Lazily initialize 4 MSAA subsamples from band background on first touch!
                                if msaa.touched[p_idx] == 0 {
                                    msaa.touched[p_idx] = 1;
                                    let bg = [
                                        rgba_band[p_idx * 4],
                                        rgba_band[p_idx * 4 + 1],
                                        rgba_band[p_idx * 4 + 2],
                                        rgba_band[p_idx * 4 + 3],
                                    ];
                                    let bz = z_band[p_idx];
                                    let base = p_idx * 4;
                                    msaa.rgba[base] = bg;
                                    msaa.rgba[base + 1] = bg;
                                    msaa.rgba[base + 2] = bg;
                                    msaa.rgba[base + 3] = bg;
                                    msaa.z[base] = bz;
                                    msaa.z[base + 1] = bz;
                                    msaa.z[base + 2] = bz;
                                    msaa.z[base + 3] = bz;
                                    if want_sel {
                                        msaa.sel[base] = 0;
                                        msaa.sel[base + 1] = 0;
                                        msaa.sel[base + 2] = 0;
                                        msaa.sel[base + 3] = 0;
                                    }
                                }

                                // Center depth + per-subsample depth test BEFORE texture shading!
                                let e0_raw = e0 - tri.bias0;
                                let e1_raw = e1 - tri.bias1;
                                let e2_raw = e2 - tri.bias2;
                                let z_center = (tri.z0 * e0_raw as f32
                                    + tri.z1 * e1_raw as f32
                                    + tri.z2 * e2_raw as f32)
                                    * tri.inv_area_fp;
                                let base = p_idx * 4;
                                let mut pass_mask = 0u8;
                                let mut z_sub = [0.0f32; 4];
                                for s in 0..4 {
                                    if (cov_mask & (1 << s)) != 0 {
                                        let zs = z_center + tri.sub_dz[s];
                                        if zs >= -1.0 && zs <= 1.0 && zs < msaa.z[base + s] {
                                            pass_mask |= 1 << s;
                                            z_sub[s] = zs;
                                        }
                                    }
                                }
                                if pass_mask != 0 {
                                    // Centroid barycentrics guaranteed 100% inside triangle (zero UV bleed!)
                                    let (b0, b1, b2) = if pass_mask == 0b1111 {
                                        let b0 = e0_raw as f32 * tri.inv_area_fp;
                                        let b1 = e1_raw as f32 * tri.inv_area_fp;
                                        (b0, b1, (1.0 - b0 - b1).max(0.0))
                                    } else {
                                        let mut ce0 = 0i64;
                                        let mut ce1 = 0i64;
                                        let mut cnt = 0i64;
                                        for s in 0..4 {
                                            if (pass_mask & (1 << s)) != 0 {
                                                ce0 += e0_raw + tri.sub_e0[s];
                                                ce1 += e1_raw + tri.sub_e1[s];
                                                cnt += 1;
                                            }
                                        }
                                        let inv_c = tri.inv_area_fp / cnt as f32;
                                        let b0 = (ce0 as f32 * inv_c).clamp(0.0, 1.0);
                                        let b1 = (ce1 as f32 * inv_c).clamp(0.0, 1.0);
                                        (b0, b1, (1.0 - b0 - b1).clamp(0.0, 1.0))
                                    };
                                    let wi = tri.inv_w0 * b0 + tri.inv_w1 * b1 + tri.inv_w2 * b2;
                                    if wi > 1e-6 {
                                        let inv_wi = 1.0 / wi;
                                        let mut u = ((tri.uv_w0[0] * b0 + tri.uv_w1[0] * b1 + tri.uv_w2[0] * b2) * inv_wi).clamp(0.0, 1.0);
                                        if is_back {
                                            u = 1.0 - u;
                                        }
                                        let v = ((tri.uv_w0[1] * b0 + tri.uv_w1[1] * b1 + tri.uv_w2[1] * b2) * inv_wi).clamp(0.0, 1.0);
                                        let px_rgba = if let Some(s) = active_surf {
                                            sample_tex_fast(s, u, v, bilinear_tex)
                                        } else {
                                            back_col
                                        };
                                        let sa = (px_rgba[3] as f32 * (1.0 / 255.0)) * plane_op;
                                        if sa >= 0.03 {
                                            if sa >= 0.985 {
                                                let col = [px_rgba[0], px_rgba[1], px_rgba[2], 255];
                                                for s in 0..4 {
                                                    if (pass_mask & (1 << s)) != 0 {
                                                        msaa.z[base + s] = z_sub[s];
                                                        msaa.rgba[base + s] = col;
                                                        if want_sel {
                                                            msaa.sel[base + s] = 0;
                                                        }
                                                    }
                                                }
                                            } else {
                                                let sr = px_rgba[0] as f32;
                                                let sg = px_rgba[1] as f32;
                                                let sb = px_rgba[2] as f32;
                                                for s in 0..4 {
                                                    if (pass_mask & (1 << s)) != 0 {
                                                        blend_over_rgba(&mut msaa.rgba[base + s], sr, sg, sb, sa);
                                                        if sa >= 0.45 {
                                                            msaa.z[base + s] = z_sub[s];
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            e0 += step_x0;
                            e1 += step_x1;
                            e2 += step_x2;
                        }
                        e0_row += step_y0;
                        e1_row += step_y1;
                        e2_row += step_y2;
                    }
                    continue;
                }

                // 3D Mesh Triangle — 4× RGSS MSAA (1 PBR shade per pixel, 4 depth + color subsamples!)
                let pm = &precomp_mats[tri.obj_idx];
                let sel_val = if pm.is_sel { 1u8 } else { 0u8 };

                for y in ty0..=ty1 {
                    let local_y = (y - y_start) as usize;
                    let row_off = local_y * w;
                    let mut e0 = e0_row;
                    let mut e1 = e1_row;
                    let mut e2 = e2_row;
                    for x in tri.min_x..=tri.max_x {
                        let mut cov_mask = 0u8;
                        for s in 0..4 {
                            if ((e0 + tri.sub_e0[s]) | (e1 + tri.sub_e1[s]) | (e2 + tri.sub_e2[s])) >= 0 {
                                cov_mask |= 1 << s;
                            }
                        }
                        if cov_mask != 0 {
                            let p_idx = row_off + x as usize;
                            if msaa.touched[p_idx] == 0 {
                                msaa.touched[p_idx] = 1;
                                let bg = [
                                    rgba_band[p_idx * 4],
                                    rgba_band[p_idx * 4 + 1],
                                    rgba_band[p_idx * 4 + 2],
                                    rgba_band[p_idx * 4 + 3],
                                ];
                                let bz = z_band[p_idx];
                                let base = p_idx * 4;
                                msaa.rgba[base] = bg;
                                msaa.rgba[base + 1] = bg;
                                msaa.rgba[base + 2] = bg;
                                msaa.rgba[base + 3] = bg;
                                msaa.z[base] = bz;
                                msaa.z[base + 1] = bz;
                                msaa.z[base + 2] = bz;
                                msaa.z[base + 3] = bz;
                                if want_sel {
                                    msaa.sel[base] = 0;
                                    msaa.sel[base + 1] = 0;
                                    msaa.sel[base + 2] = 0;
                                    msaa.sel[base + 3] = 0;
                                }
                            }

                            let e0_raw = e0 - tri.bias0;
                            let e1_raw = e1 - tri.bias1;
                            let e2_raw = e2 - tri.bias2;
                            let z_center = (tri.z0 * e0_raw as f32
                                + tri.z1 * e1_raw as f32
                                + tri.z2 * e2_raw as f32)
                                * tri.inv_area_fp;
                            let base = p_idx * 4;
                            let mut pass_mask = 0u8;
                            let mut z_sub = [0.0f32; 4];
                            for s in 0..4 {
                                if (cov_mask & (1 << s)) != 0 {
                                    let zs = z_center + tri.sub_dz[s];
                                    if zs >= -1.0 && zs <= 1.0 && zs < msaa.z[base + s] {
                                        pass_mask |= 1 << s;
                                        z_sub[s] = zs;
                                    }
                                }
                            }
                            if pass_mask != 0 {
                                let (b0, b1, b2) = if pass_mask == 0b1111 {
                                    let b0 = e0_raw as f32 * tri.inv_area_fp;
                                    let b1 = e1_raw as f32 * tri.inv_area_fp;
                                    (b0, b1, (1.0 - b0 - b1).max(0.0))
                                } else {
                                    let mut ce0 = 0i64;
                                    let mut ce1 = 0i64;
                                    let mut cnt = 0i64;
                                    for s in 0..4 {
                                        if (pass_mask & (1 << s)) != 0 {
                                            ce0 += e0_raw + tri.sub_e0[s];
                                            ce1 += e1_raw + tri.sub_e1[s];
                                            cnt += 1;
                                        }
                                    }
                                    let inv_c = tri.inv_area_fp / cnt as f32;
                                    let b0 = (ce0 as f32 * inv_c).clamp(0.0, 1.0);
                                    let b1 = (ce1 as f32 * inv_c).clamp(0.0, 1.0);
                                    (b0, b1, (1.0 - b0 - b1).clamp(0.0, 1.0))
                                };

                                if let Some((rgb, op)) = shade_mesh_pixel(
                                    tri,
                                    pm,
                                    precomp_lights,
                                    shading,
                                    bilinear_tex,
                                    orthographic,
                                    ortho_view_dir,
                                    eye,
                                    sky_rgb,
                                    gnd_rgb,
                                    b0,
                                    b1,
                                    b2,
                                ) {
                                    if op >= 0.99 && !tri.is_translucent {
                                        let col = [rgb[0], rgb[1], rgb[2], 255];
                                        if pass_mask == 0b1111 {
                                            msaa.rgba[base] = col;
                                            msaa.rgba[base + 1] = col;
                                            msaa.rgba[base + 2] = col;
                                            msaa.rgba[base + 3] = col;
                                            msaa.z[base] = z_sub[0];
                                            msaa.z[base + 1] = z_sub[1];
                                            msaa.z[base + 2] = z_sub[2];
                                            msaa.z[base + 3] = z_sub[3];
                                            if want_sel {
                                                msaa.sel[base] = sel_val;
                                                msaa.sel[base + 1] = sel_val;
                                                msaa.sel[base + 2] = sel_val;
                                                msaa.sel[base + 3] = sel_val;
                                            }
                                        } else {
                                            for s in 0..4 {
                                                if (pass_mask & (1 << s)) != 0 {
                                                    msaa.rgba[base + s] = col;
                                                    msaa.z[base + s] = z_sub[s];
                                                    if want_sel {
                                                        msaa.sel[base + s] = sel_val;
                                                    }
                                                }
                                            }
                                        }
                                    } else {
                                        let sr = rgb[0] as f32;
                                        let sg = rgb[1] as f32;
                                        let sb = rgb[2] as f32;
                                        for s in 0..4 {
                                            if (pass_mask & (1 << s)) != 0 {
                                                blend_over_rgba(&mut msaa.rgba[base + s], sr, sg, sb, op);
                                                if want_sel && sel_val != 0 && op >= 0.15 {
                                                    msaa.sel[base + s] = 1;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        e0 += step_x0;
                        e1 += step_x1;
                        e2 += step_x2;
                    }
                    e0_row += step_y0;
                    e1_row += step_y1;
                    e2_row += step_y2;
                }
            }

            // Resolve touched pixels from 4× RGSS MSAA tile back into output band (premultiplied alpha!)
            for p_idx in 0..npix {
                if msaa.touched[p_idx] == 0 {
                    continue;
                }
                let base = p_idx * 4;
                let c0 = msaa.rgba[base];
                let c1 = msaa.rgba[base + 1];
                let c2 = msaa.rgba[base + 2];
                let c3 = msaa.rgba[base + 3];
                let a0 = c0[3] as u32;
                let a1 = c1[3] as u32;
                let a2 = c2[3] as u32;
                let a3 = c3[3] as u32;
                let sa = a0 + a1 + a2 + a3;
                let di = p_idx * 4;
                if sa == 1020 {
                    rgba_band[di] = ((c0[0] as u32 + c1[0] as u32 + c2[0] as u32 + c3[0] as u32 + 2) >> 2) as u8;
                    rgba_band[di + 1] = ((c0[1] as u32 + c1[1] as u32 + c2[1] as u32 + c3[1] as u32 + 2) >> 2) as u8;
                    rgba_band[di + 2] = ((c0[2] as u32 + c1[2] as u32 + c2[2] as u32 + c3[2] as u32 + 2) >> 2) as u8;
                    rgba_band[di + 3] = 255;
                } else if sa > 0 {
                    let sr = c0[0] as u32 * a0 + c1[0] as u32 * a1 + c2[0] as u32 * a2 + c3[0] as u32 * a3;
                    let sg = c0[1] as u32 * a0 + c1[1] as u32 * a1 + c2[1] as u32 * a2 + c3[1] as u32 * a3;
                    let sb = c0[2] as u32 * a0 + c1[2] as u32 * a1 + c2[2] as u32 * a2 + c3[2] as u32 * a3;
                    let half = sa >> 1;
                    rgba_band[di] = ((sr + half) / sa).min(255) as u8;
                    rgba_band[di + 1] = ((sg + half) / sa).min(255) as u8;
                    rgba_band[di + 2] = ((sb + half) / sa).min(255) as u8;
                    rgba_band[di + 3] = ((sa + 2) >> 2).min(255) as u8;
                }
                z_band[p_idx] = msaa.z[base]
                    .min(msaa.z[base + 1])
                    .min(msaa.z[base + 2])
                    .min(msaa.z[base + 3]);
                if let Some(ref mut sb) = sel_band {
                    sb[p_idx] = msaa.sel[base]
                        + msaa.sel[base + 1]
                        + msaa.sel[base + 2]
                        + msaa.sel[base + 3];
                }
            }
        });
        return;
    }

    // 1× Watertight Fixed-Point Top-Left Fill Path (used inside 2×2 SSAA and interactive_fast!)
    for &ti in bin {
        let tri = &tris[ti];
        let ty0 = tri.min_y.max(y_start);
        let ty1 = tri.max_y.min(y_end);
        if ty0 > ty1 {
            continue;
        }

        let start_px = (tri.min_x as i64) * FP_SHIFT + 8;
        let start_py = (ty0 as i64) * FP_SHIFT + 8;
        let mut e0_row = (tri.ix2 - tri.ix1) * (start_py - tri.iy1)
            - (tri.iy2 - tri.iy1) * (start_px - tri.ix1)
            + tri.bias0;
        let mut e1_row = (tri.ix0 - tri.ix2) * (start_py - tri.iy2)
            - (tri.iy0 - tri.iy2) * (start_px - tri.ix2)
            + tri.bias1;
        let mut e2_row = (tri.ix1 - tri.ix0) * (start_py - tri.iy0)
            - (tri.iy1 - tri.iy0) * (start_px - tri.ix0)
            + tri.bias2;

        let step_x0 = tri.dx0 * FP_SHIFT;
        let step_x1 = tri.dx1 * FP_SHIFT;
        let step_x2 = tri.dx2 * FP_SHIFT;
        let step_y0 = tri.dy0 * FP_SHIFT;
        let step_y1 = tri.dy1 * FP_SHIFT;
        let step_y2 = tri.dy2 * FP_SHIFT;

        if let Some((pi, is_back)) = tri.plane_idx {
            let plane = &ext_tex.screen_planes[pi];
            let active_surf: Option<&Surface> = if is_back {
                plane.back.or_else(|| if plane.mirror_back { Some(plane.front) } else { None })
            } else {
                Some(plane.front)
            };
            let back_col = plane.back_color.to_array();
            let plane_op = plane.opacity.clamp(0.0, 1.0);

            for y in ty0..=ty1 {
                let row_off = (y - y_start) as usize * w;
                let mut e0 = e0_row;
                let mut e1 = e1_row;
                let mut e2 = e2_row;
                for x in tri.min_x..=tri.max_x {
                    if (e0 | e1 | e2) >= 0 {
                        let b0 = (e0 - tri.bias0) as f32 * tri.inv_area_fp;
                        let b1 = (e1 - tri.bias1) as f32 * tri.inv_area_fp;
                        let b2 = (1.0 - b0 - b1).max(0.0);
                        let z = tri.z0 * b0 + tri.z1 * b1 + tri.z2 * b2;
                        let p_idx = row_off + x as usize;
                        if z >= -1.0 && z <= 1.0 && z < z_band[p_idx] {
                            let wi = tri.inv_w0 * b0 + tri.inv_w1 * b1 + tri.inv_w2 * b2;
                            if wi > 1e-6 {
                                let inv_wi = 1.0 / wi;
                                let mut u = ((tri.uv_w0[0] * b0 + tri.uv_w1[0] * b1 + tri.uv_w2[0] * b2) * inv_wi).clamp(0.0, 1.0);
                                if is_back {
                                    u = 1.0 - u;
                                }
                                let v = ((tri.uv_w0[1] * b0 + tri.uv_w1[1] * b1 + tri.uv_w2[1] * b2) * inv_wi).clamp(0.0, 1.0);
                                let px_rgba = if let Some(s) = active_surf {
                                    sample_tex_fast(s, u, v, bilinear_tex)
                                } else {
                                    back_col
                                };
                                let sa = (px_rgba[3] as f32 * (1.0 / 255.0)) * plane_op;
                                if sa >= 0.03 {
                                    let out_off = p_idx * 4;
                                    if sa >= 0.985 {
                                        z_band[p_idx] = z;
                                        rgba_band[out_off] = px_rgba[0];
                                        rgba_band[out_off + 1] = px_rgba[1];
                                        rgba_band[out_off + 2] = px_rgba[2];
                                        rgba_band[out_off + 3] = 255;
                                        if let Some(ref mut sb) = sel_band {
                                            sb[p_idx] = 0;
                                        }
                                    } else {
                                        let mut px = [rgba_band[out_off], rgba_band[out_off + 1], rgba_band[out_off + 2], rgba_band[out_off + 3]];
                                        blend_over_rgba(&mut px, px_rgba[0] as f32, px_rgba[1] as f32, px_rgba[2] as f32, sa);
                                        rgba_band[out_off..out_off + 4].copy_from_slice(&px);
                                        if sa >= 0.45 {
                                            z_band[p_idx] = z;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    e0 += step_x0;
                    e1 += step_x1;
                    e2 += step_x2;
                }
                e0_row += step_y0;
                e1_row += step_y1;
                e2_row += step_y2;
            }
            continue;
        }

        let pm = &precomp_mats[tri.obj_idx];
        let sel_val = if pm.is_sel { 4u8 } else { 0u8 };

        for y in ty0..=ty1 {
            let row_off = (y - y_start) as usize * w;
            let mut e0 = e0_row;
            let mut e1 = e1_row;
            let mut e2 = e2_row;
            for x in tri.min_x..=tri.max_x {
                if (e0 | e1 | e2) >= 0 {
                    let b0 = (e0 - tri.bias0) as f32 * tri.inv_area_fp;
                    let b1 = (e1 - tri.bias1) as f32 * tri.inv_area_fp;
                    let b2 = (1.0 - b0 - b1).max(0.0);
                    let z = tri.z0 * b0 + tri.z1 * b1 + tri.z2 * b2;
                    let p_idx = row_off + x as usize;
                    if z >= -1.0 && z <= 1.0 && z < z_band[p_idx] {
                        if let Some((rgb, op)) = shade_mesh_pixel(
                            tri,
                            pm,
                            precomp_lights,
                            shading,
                            bilinear_tex,
                            orthographic,
                            ortho_view_dir,
                            eye,
                            sky_rgb,
                            gnd_rgb,
                            b0,
                            b1,
                            b2,
                        ) {
                            let out_off = p_idx * 4;
                            if op >= 0.99 && !tri.is_translucent {
                                z_band[p_idx] = z;
                                rgba_band[out_off] = rgb[0];
                                rgba_band[out_off + 1] = rgb[1];
                                rgba_band[out_off + 2] = rgb[2];
                                rgba_band[out_off + 3] = 255;
                                if let Some(ref mut sb) = sel_band {
                                    sb[p_idx] = sel_val;
                                }
                            } else {
                                let mut px = [rgba_band[out_off], rgba_band[out_off + 1], rgba_band[out_off + 2], rgba_band[out_off + 3]];
                                blend_over_rgba(&mut px, rgb[0] as f32, rgb[1] as f32, rgb[2] as f32, op);
                                rgba_band[out_off..out_off + 4].copy_from_slice(&px);
                                if let Some(ref mut sb) = sel_band {
                                    if sel_val != 0 && op >= 0.15 {
                                        sb[p_idx] = 4;
                                    }
                                }
                            }
                        }
                    }
                }
                e0 += step_x0;
                e1 += step_x1;
                e2 += step_x2;
            }
            e0_row += step_y0;
            e1_row += step_y1;
            e2_row += step_y2;
        }
    }
}

/// Clean Blender-style 1.5px anti-aliased emerald silhouette outline around the selected 3D object.
/// Replaces the old discontinuous `if rim > 0.42` flat-face glow!
fn draw_selection_outline(surf: &mut Surface, sel_mask: &[u8], w: usize, h: usize) {
    if w < 3 || h < 3 || sel_mask.len() < w * h {
        return;
    }
    let out_col = [56.0f32, 245.0, 152.0];
    surf.data
        .par_chunks_exact_mut(w * 4)
        .enumerate()
        .for_each(|(y, row)| {
            if y == 0 || y + 1 >= h {
                return;
            }
            let r_up = (y - 1) * w;
            let r_mid = y * w;
            let r_dn = (y + 1) * w;
            for x in 1..(w - 1) {
                let c = sel_mask[r_mid + x];
                if c >= 4 {
                    continue; // Strictly inside selected object
                }
                // Check 4-connected + 8-connected neighbors for clean anti-aliased outer silhouette
                let n4 = sel_mask[r_mid + x - 1]
                    .max(sel_mask[r_mid + x + 1])
                    .max(sel_mask[r_up + x])
                    .max(sel_mask[r_dn + x]);
                let n8 = sel_mask[r_up + x - 1]
                    .max(sel_mask[r_up + x + 1])
                    .max(sel_mask[r_dn + x - 1])
                    .max(sel_mask[r_dn + x + 1]);
                let strength = if n4 > 0 {
                    (n4 as f32 * 0.25) * 0.82
                } else if n8 > 0 {
                    (n8 as f32 * 0.25) * 0.42
                } else {
                    0.0
                };
                if strength > 0.02 {
                    let di = x * 4;
                    let mut px = [row[di], row[di + 1], row[di + 2], row[di + 3]];
                    blend_over_rgba(&mut px, out_col[0], out_col[1], out_col[2], strength);
                    row[di..di + 4].copy_from_slice(&px);
                }
            }
        });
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

/// Fast Sutherland-Hodgman frustum & guard-band clipper (handles BOTH Perspective & Orthographic!).
/// Clips against near (`z >= -w`), far (`z <= w`), and ±2w X/Y guard-band so close-zoom triangles
/// never overflow fixed-point screen precision!
fn clip_tri_frustum(
    v0: ClipVert3D,
    v1: ClipVert3D,
    v2: ClipVert3D,
) -> ([[ClipVert3D; 3]; 10], usize) {
    let inside_fast = |v: &ClipVert3D| -> bool {
        let w = v.clip[3];
        w >= 1e-4
            && v.clip[2] >= -w
            && v.clip[2] <= w
            && v.clip[0] >= -2.0 * w
            && v.clip[0] <= 2.0 * w
            && v.clip[1] >= -2.0 * w
            && v.clip[1] <= 2.0 * w
    };
    let mut out_tris = [[v0, v1, v2]; 10];
    if inside_fast(&v0) && inside_fast(&v1) && inside_fast(&v2) {
        return (out_tris, 1);
    }

    let mut poly_a = [v0; 12];
    let mut poly_b = [v0; 12];
    poly_a[0] = v0;
    poly_a[1] = v1;
    poly_a[2] = v2;
    let mut n = 3usize;

    // 6 clip planes: near (z + w >= 0), far (w - z >= 0), guard-band ±2w X/Y
    let eval_plane = |p: usize, v: &ClipVert3D| -> f32 {
        match p {
            0 => v.clip[2] + v.clip[3],        // Near (works for both perspective & ortho!)
            1 => v.clip[3] - v.clip[2],        // Far
            2 => 2.0 * v.clip[3] + v.clip[0],  // Left guard-band
            3 => 2.0 * v.clip[3] - v.clip[0],  // Right guard-band
            4 => 2.0 * v.clip[3] + v.clip[1],  // Bottom guard-band
            _ => 2.0 * v.clip[3] - v.clip[1],  // Top guard-band
        }
    };

    for plane in 0..6 {
        if n < 3 {
            return (out_tris, 0);
        }
        let mut out_n = 0usize;
        for k in 0..n {
            let a = poly_a[k];
            let b = poly_a[(k + 1) % n];
            let da = eval_plane(plane, &a);
            let db = eval_plane(plane, &b);
            let a_in = da >= 0.0;
            let b_in = db >= 0.0;
            if a_in && out_n < 12 {
                poly_b[out_n] = a;
                out_n += 1;
            }
            if a_in != b_in && out_n < 12 {
                let denom = da - db;
                let t = if denom.abs() > 1e-6 {
                    (da / denom).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                poly_b[out_n] = a.lerp(b, t);
                out_n += 1;
            }
        }
        poly_a[..out_n].copy_from_slice(&poly_b[..out_n]);
        n = out_n;
    }

    if n < 3 {
        return (out_tris, 0);
    }
    let mut tri_count = 0usize;
    for i in 1..(n - 1) {
        if tri_count < 10 && poly_a[0].clip[3] > 1e-5 && poly_a[i].clip[3] > 1e-5 && poly_a[i + 1].clip[3] > 1e-5 {
            out_tris[tri_count] = [poly_a[0], poly_a[i], poly_a[i + 1]];
            tri_count += 1;
        }
    }
    (out_tris, tri_count)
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
