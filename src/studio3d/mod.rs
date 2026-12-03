pub mod mesh;
pub mod renderer;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::engine::{keyframes::CurveEasing, ColorRgba, Surface};

pub use mesh::{Mesh3D, Modifier3D, Primitive3D, Vec3};
pub use renderer::{
    pick_gizmo_handle_at, project_axis_screen_dir, project_plane_uv_to_norm,
    project_world_to_norm, raycast_plane_uv, raycast_plane_uv_cam, raycast_scene,
    render_scene_3d, GizmoHandle,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShadingMode {
    LitTextured,
    SolidClay,
    ToonCel,
    Wireframe,
}

impl ShadingMode {
    pub const ALL: [Self; 4] = [
        Self::LitTextured,
        Self::SolidClay,
        Self::ToonCel,
        Self::Wireframe,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::LitTextured => "Lit / Textured",
            Self::SolidClay => "Solid Clay",
            Self::ToonCel => "Toon Cel",
            Self::Wireframe => "Wireframe",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoMode3D {
    /// Simultaneous Move Arrows + Rotate Rings + Scale Cubes (Blender combined transform gizmo!)
    All,
    Move,
    Rotate,
    Scale,
}

impl GizmoMode3D {
    pub const ALL: [Self; 4] = [Self::All, Self::Move, Self::Rotate, Self::Scale];
    pub fn name(self) -> &'static str {
        match self {
            Self::All => "All (M+R+S)",
            Self::Move => "Move (G)",
            Self::Rotate => "Rotate (R)",
            Self::Scale => "Scale (S)",
        }
    }
}

/// Customizable Back-Side Texture for the 2D Project Screen when orbiting 180° behind it in 3D space!
#[derive(Clone)]
pub enum ScreenBackTexture {
    SolidColor(ColorRgba),
    MirrorFront,
    CustomImage(Surface),
    LiveVideoClip(u64),
    Live2DLayer(u64),
}

impl Default for ScreenBackTexture {
    fn default() -> Self {
        Self::SolidColor(ColorRgba::new(24, 34, 38, 255))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    Directional,
    Point,
    Spot,
}

impl LightKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Directional => "Sun (Directional)",
            Self::Point => "Point Bulb",
            Self::Spot => "Spotlight",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Light3D {
    pub id: u64,
    pub name: String,
    pub kind: LightKind,
    pub enabled: bool,
    pub position: Vec3,
    pub direction: Vec3,
    pub color: ColorRgba,
    pub intensity: f32,
}

/// Where a 3D Object gets its live surface texture!
/// Supports static files, direct 3D painting, LIVE 2D layers, AND LIVE VIDEO CLIPS dragged straight from the timeline!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureSource3D {
    SolidColor,
    StaticOrPainted,
    LiveVideoClip(u64),
    Live2DLayer(u64),
}

impl Default for TextureSource3D {
    fn default() -> Self {
        Self::SolidColor
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Material3D {
    pub base_color: ColorRgba,
    pub metallic: f32,
    pub roughness: f32,
    pub emission: f32,
    pub opacity: f32,
    pub uv_scale: f32,
    pub double_sided: bool,
    pub texture_source: TextureSource3D,
}

impl Default for Material3D {
    fn default() -> Self {
        Self {
            base_color: ColorRgba::WHITE,
            metallic: 0.15,
            roughness: 0.30,
            emission: 0.0,
            opacity: 1.0,
            uv_scale: 1.0,
            double_sided: false,
            texture_source: TextureSource3D::SolidColor,
        }
    }
}

/// Keyframe animating a 3D Object's Position, Rotation, and Scale with custom Cubic-Bezier easing!
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Keyframe3D {
    pub time_secs: f64,
    pub position: Vec3,
    pub rotation_deg: Vec3,
    pub scale: Vec3,
    /// Easing curve used from THIS keyframe to the NEXT keyframe!
    pub easing: CurveEasing,
}

/// Keyframe animating the 3D Scene Camera smoothly across the Master Timeline!
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct CameraKeyframe3D {
    pub time_secs: f64,
    pub target: Vec3,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance: f32,
    pub easing: CurveEasing,
}

#[derive(Clone)]
pub struct Object3D {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub position: Vec3,
    pub rotation_deg: Vec3,
    pub scale: Vec3,
    pub base_mesh: Mesh3D,
    pub modifiers: Vec<Modifier3D>,
    pub cached_mesh: Mesh3D,
    pub material: Material3D,
    /// Static/painted RGBA texture buffer (also used when `texture_source == StaticOrPainted`).
    pub texture: Option<Surface>,
    /// Live link back to a 2D Document ID when opened via "Open Texture in 2D Editor".
    pub linked_doc_id: Option<u64>,
    /// Sorted timeline keyframes animating Position, Rotation & Scale!
    pub keyframes: Vec<Keyframe3D>,
}

impl Object3D {
    pub fn from_primitive(id: u64, kind: Primitive3D, pos: Vec3) -> Self {
        let base_mesh = Mesh3D::primitive(kind);
        Self {
            id,
            name: format!("{} #{id}", kind.name()),
            visible: true,
            position: pos,
            rotation_deg: Vec3::ZERO,
            scale: Vec3::ONE,
            cached_mesh: base_mesh.clone(),
            base_mesh,
            modifiers: Vec::new(),
            material: Material3D::default(),
            texture: None,
            linked_doc_id: None,
            keyframes: Vec::new(),
        }
    }

    pub fn rebuild_mesh(&mut self) {
        self.cached_mesh = self.base_mesh.apply_modifiers(&self.modifiers);
    }

    pub fn add_or_update_keyframe(&mut self, time_secs: f64, easing: CurveEasing) {
        let t = time_secs.max(0.0);
        let kf = Keyframe3D {
            time_secs: t,
            position: self.position,
            rotation_deg: self.rotation_deg,
            scale: self.scale,
            easing,
        };
        if let Some(ex) = self.keyframes.iter_mut().find(|k| (k.time_secs - t).abs() < 0.04) {
            *ex = kf;
        } else {
            self.keyframes.push(kf);
            self.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
        }
    }

    #[allow(dead_code)]
    pub fn remove_keyframe_near(&mut self, time_secs: f64) -> bool {
        if let Some(pos) = self.keyframes.iter().position(|k| (k.time_secs - time_secs).abs() < 0.08) {
            self.keyframes.remove(pos);
            true
        } else {
            false
        }
    }

    /// Auto-Keyframe rule: if this 3D Object ALREADY has >= 1 keyframe, ANY edit automatically
    /// adds/updates a keyframe at the current unified timeline playhead!
    #[allow(dead_code)]
    pub fn auto_keyframe_if_animated(&mut self, playhead_secs: f64, easing: CurveEasing) {
        if !self.keyframes.is_empty() {
            self.add_or_update_keyframe(playhead_secs, easing);
        }
    }

    /// Evaluate animated `(position, rotation_deg, scale)` at `time_secs` using per-keyframe `CurveEasing`!
    pub fn eval_transform_at(&self, time_secs: f64) -> (Vec3, Vec3, Vec3) {
        if self.keyframes.is_empty() {
            return (self.position, self.rotation_deg, self.scale);
        }
        if self.keyframes.len() == 1 || time_secs <= self.keyframes[0].time_secs {
            let k = &self.keyframes[0];
            return (k.position, k.rotation_deg, k.scale);
        }
        let last = self.keyframes.last().unwrap();
        if time_secs >= last.time_secs {
            return (last.position, last.rotation_deg, last.scale);
        }
        for w in self.keyframes.windows(2) {
            if time_secs >= w[0].time_secs && time_secs <= w[1].time_secs {
                let span = (w[1].time_secs - w[0].time_secs).max(1e-6);
                let u = w[0].easing.eval(((time_secs - w[0].time_secs) / span) as f32);
                return (
                    w[0].position.lerp(w[1].position, u),
                    w[0].rotation_deg.lerp(w[1].rotation_deg, u),
                    w[0].scale.lerp(w[1].scale, u),
                );
            }
        }
        (self.position, self.rotation_deg, self.scale)
    }

    /// Ensure this object has a paintable 512x512 RGBA texture.
    pub fn ensure_paint_texture(&mut self) -> &mut Surface {
        if self.texture.is_none() {
            let fill = self.material.base_color;
            self.texture = Some(Surface::filled(512, 512, fill));
            self.material.base_color = ColorRgba::WHITE;
        }
        self.material.texture_source = TextureSource3D::StaticOrPainted;
        self.texture.as_mut().unwrap()
    }

    /// Paint a soft brush dab directly onto the object's UV texture at `uv = [u, v]`!
    pub fn paint_at_uv(&mut self, uv: [f32; 2], color: ColorRgba, radius_px: f32) {
        let scale = self.material.uv_scale;
        let tex = self.ensure_paint_texture();
        let u = (uv[0] * scale).rem_euclid(1.0);
        let v = (uv[1] * scale).rem_euclid(1.0);
        let cx = u * tex.width as f32;
        let cy = v * tex.height as f32;
        let r = radius_px.clamp(2.0, 80.0);
        let x0 = ((cx - r).floor().max(0.0)) as u32;
        let y0 = ((cy - r).floor().max(0.0)) as u32;
        let x1 = ((cx + r).ceil().min(tex.width as f32 - 1.0)) as u32;
        let y1 = ((cy + r).ceil().min(tex.height as f32 - 1.0)) as u32;
        let src = color.to_array();
        let r2 = r * r;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    let falloff = (1.0 - (d2 / r2).sqrt()).powf(0.5);
                    let a = (src[3] as f32 / 255.0) * falloff;
                    let dst = tex.get_pixel(x, y);
                    let inv = 1.0 - a;
                    let out = [
                        (src[0] as f32 * a + dst[0] as f32 * inv) as u8,
                        (src[1] as f32 * a + dst[1] as f32 * inv) as u8,
                        (src[2] as f32 * a + dst[2] as f32 * inv) as u8,
                        255,
                    ];
                    tex.set_pixel(x, y, out);
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Camera3D {
    pub target: Vec3,
    pub yaw_deg: f32,
    pub pitch_deg: f32,
    pub distance: f32,
    pub fov_deg: f32,
    pub orthographic: bool,
    pub keyframes: Vec<CameraKeyframe3D>,
}

impl Default for Camera3D {
    fn default() -> Self {
        // Standard Front-Facing 3D Room:
        // +Z = straight forward (toward camera), -Z = straight back, +X = right, +Y = up!
        Self {
            target: Vec3::ZERO,
            yaw_deg: 0.0,
            pitch_deg: 0.0,
            distance: 5.0,
            fov_deg: 45.0,
            orthographic: false,
            keyframes: Vec::new(),
        }
    }
}

impl Camera3D {
    pub fn is_front_default(&self) -> bool {
        self.yaw_deg.abs() < 0.05
            && self.pitch_deg.abs() < 0.05
            && self.target.x.abs() < 1e-3
            && self.target.y.abs() < 1e-3
            && self.target.z.abs() < 1e-3
            && (self.distance - 5.0).abs() < 0.02
            && !self.orthographic
    }

    pub fn reset_front(&mut self) {
        self.target = Vec3::ZERO;
        self.yaw_deg = 0.0;
        self.pitch_deg = 0.0;
        self.distance = 5.0;
        self.orthographic = false;
    }

    #[allow(dead_code)]
    pub fn auto_keyframe_if_animated(&mut self, playhead_secs: f64, easing: CurveEasing) {
        if !self.keyframes.is_empty() {
            self.add_or_update_keyframe(playhead_secs, easing);
        }
    }

    pub fn add_or_update_keyframe(&mut self, time_secs: f64, easing: CurveEasing) {
        let t = time_secs.max(0.0);
        let kf = CameraKeyframe3D {
            time_secs: t,
            target: self.target,
            yaw_deg: self.yaw_deg,
            pitch_deg: self.pitch_deg,
            distance: self.distance,
            easing,
        };
        if let Some(ex) = self.keyframes.iter_mut().find(|k| (k.time_secs - t).abs() < 0.04) {
            *ex = kf;
        } else {
            self.keyframes.push(kf);
            self.keyframes.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
        }
    }

    pub fn eval_at(&self, time_secs: f64) -> Self {
        if self.keyframes.is_empty() {
            return self.clone();
        }
        let mut out = self.clone();
        if self.keyframes.len() == 1 || time_secs <= self.keyframes[0].time_secs {
            let k = &self.keyframes[0];
            out.target = k.target;
            out.yaw_deg = k.yaw_deg;
            out.pitch_deg = k.pitch_deg;
            out.distance = k.distance;
            return out;
        }
        let last = self.keyframes.last().unwrap();
        if time_secs >= last.time_secs {
            out.target = last.target;
            out.yaw_deg = last.yaw_deg;
            out.pitch_deg = last.pitch_deg;
            out.distance = last.distance;
            return out;
        }
        for w in self.keyframes.windows(2) {
            if time_secs >= w[0].time_secs && time_secs <= w[1].time_secs {
                let span = (w[1].time_secs - w[0].time_secs).max(1e-6);
                let u = w[0].easing.eval(((time_secs - w[0].time_secs) / span) as f32);
                out.target = w[0].target.lerp(w[1].target, u);
                out.yaw_deg = w[0].yaw_deg + (w[1].yaw_deg - w[0].yaw_deg) * u;
                out.pitch_deg = w[0].pitch_deg + (w[1].pitch_deg - w[0].pitch_deg) * u;
                out.distance = w[0].distance + (w[1].distance - w[0].distance) * u;
                return out;
            }
        }
        out
    }
}

/// A 2D Canvas, Drawing, Image, Text, or Video plane placed freely in unified 3D World Space!
pub struct ScreenPlane3D<'a> {
    pub clip_id: Option<u64>,
    pub front: &'a Surface,
    pub back: Option<&'a Surface>,
    /// When true and `back` is `None`, the back face mirrors THIS plane's own `front` surface!
    pub mirror_back: bool,
    pub back_color: ColorRgba,
    /// Full 3D world-space transform (X, Y, Z where Z = track_base_z + z_offset + pos_3d.z)!
    pub pos_3d: Vec3,
    pub rot_3d_deg: Vec3,
    pub scale_3d: Vec3,
    pub perspective_3d: bool,
    pub opacity: f32,
}

impl<'a> ScreenPlane3D<'a> {
    /// True when the plane is flat at origin (no 3D translation/rotation/scale and `!perspective_3d`)
    /// so the straight-front camera can take the distortion-free pixel-perfect Z-buffer fast path!
    pub fn is_flat_screen_locked(&self) -> bool {
        !self.perspective_3d
            && self.pos_3d.x.abs() < 1e-4
            && self.pos_3d.y.abs() < 1e-4
            && self.rot_3d_deg.x.abs() < 1e-3
            && self.rot_3d_deg.y.abs() < 1e-3
            && self.rot_3d_deg.z.abs() < 1e-3
            && (self.scale_3d.x - 1.0).abs() < 1e-4
            && (self.scale_3d.y - 1.0).abs() < 1e-4
    }
}

/// External live texture & unified Z-depth plane context passed into the 3D renderer!
pub struct ExternalTextures3D<'a> {
    pub video_frames: HashMap<u64, Surface>,
    pub layer_surfaces: HashMap<u64, &'a Surface>,
    /// 2D Canvas / Video / Drawing planes embedded in 3D space with full 3D transforms!
    pub screen_planes: Vec<ScreenPlane3D<'a>>,
    /// Per-3D-object active visibility & track base Z from the Unified Timeline (`obj_id -> base_z`).
    pub active_obj_base_z: Option<HashMap<u64, f32>>,
    /// Optional override world position for the Blender Move+Rotate+Scale gizmo (used when moving ANY 2D/Video/Image clip in 3D space!).
    pub gizmo_override_pos: Option<Vec3>,
    /// Force opaque 3D studio sky gradient (prevents underlying 2D `doc.layers` from bleeding through as a ghost immovable duplicate!).
    pub opaque_studio_bg: bool,
    /// Fast adaptive interactive resolution while dragging/orbiting/playing!
    pub interactive_fast: bool,
    /// Supersampled 3D anti-aliasing level (`0` = 1x fast, `1` = 1.5x crisp SSAA, `2` = 2x2 ultra studio SSAA!).
    pub quality_aa: u8,
}

impl<'a> Default for ExternalTextures3D<'a> {
    fn default() -> Self {
        Self {
            video_frames: HashMap::new(),
            layer_surfaces: HashMap::new(),
            screen_planes: Vec::new(),
            active_obj_base_z: None,
            gizmo_override_pos: None,
            opaque_studio_bg: false,
            interactive_fast: false,
            quality_aa: 0,
        }
    }
}

/// Complete Unified Blender-Lite 3D Scene (renders directly with unified Z-depth across 2D, Video & 3D!).
#[derive(Clone)]
#[allow(dead_code)]
pub struct Scene3D {
    pub objects: Vec<Object3D>,
    pub lights: Vec<Light3D>,
    pub camera: Camera3D,
    /// True while the user is freely orbiting/panning/zooming the 3D viewport work camera without overwriting keyframes!
    /// Pressing `R` or disabling 3D resets straight back to the actual keyframed camera (and `Ctrl+R` resets to standard front)!
    pub camera_view_overridden: bool,
    pub shading: ShadingMode,
    pub gizmo_mode: GizmoMode3D,
    pub show_grid: bool,
    /// True by default so 3D composites cleanly over 2D/Video (switches to 3D space sky when orbiting!).
    pub transparent_bg: bool,
    /// Embed the 2D project screen & video layers right inside 3D space (orbit 360° around front & back!).
    pub show_2d_screen_in_3d: bool,
    /// Customizable texture shown on the **BACK** of the 2D screen when you orbit the camera behind it!
    pub screen_back_texture: ScreenBackTexture,
    pub screen_back_color: ColorRgba,
    pub sky_top: ColorRgba,
    pub sky_bottom: ColorRgba,
    pub ambient_sky: ColorRgba,
    pub ambient_ground: ColorRgba,
    pub ambient_intensity: f32,
    pub ground_shadow: bool,
    pub selected_obj_id: Option<u64>,
    pub paint_3d_mode: bool,
    pub paint_3d_radius: f32,
    pub default_easing: CurveEasing,
    pub next_id: u64,
    pub revision: u64,
}

impl Default for Scene3D {
    fn default() -> Self {
        Self::new_starter()
    }
}

#[allow(dead_code)]
impl Scene3D {
    pub fn new_starter() -> Self {
        // Sleek floating TPX Emerald Cube starting cleanly in front (+Z = 0.90) of the Z=0 2D Screen!
        let mut cube = Object3D::from_primitive(1, Primitive3D::Cube, Vec3::new(0.0, 0.0, 0.90));
        cube.name = "TPX Cube".into();
        cube.rotation_deg = Vec3::new(14.0, 28.0, 0.0);
        cube.scale = Vec3::new(1.15, 1.15, 1.15);
        cube.material.base_color = ColorRgba::TPX_EMERALD;
        cube.material.metallic = 0.22;
        cube.material.roughness = 0.26;

        let sun = Light3D {
            id: 10,
            name: "Key Studio Sun".into(),
            kind: LightKind::Directional,
            enabled: true,
            position: Vec3::new(4.0, 6.0, 4.0),
            direction: Vec3::new(-0.55, -0.85, -0.65).normalized(),
            color: ColorRgba::new(255, 250, 242, 255),
            intensity: 1.25,
        };
        let rim_bulb = Light3D {
            id: 11,
            name: "Mint Rim Light".into(),
            kind: LightKind::Point,
            enabled: true,
            position: Vec3::new(-3.0, 2.2, -2.0),
            direction: Vec3::new(0.0, -1.0, 0.0),
            color: ColorRgba::new(73, 236, 193, 255),
            intensity: 1.35,
        };

        Self {
            objects: vec![cube],
            lights: vec![sun, rim_bulb],
            camera: Camera3D::default(),
            camera_view_overridden: false,
            shading: ShadingMode::LitTextured,
            gizmo_mode: GizmoMode3D::All,
            show_grid: true,
            transparent_bg: true,
            show_2d_screen_in_3d: true,
            screen_back_texture: ScreenBackTexture::default(),
            screen_back_color: ColorRgba::new(26, 38, 44, 255),
            sky_top: ColorRgba::new(16, 24, 30, 255),
            sky_bottom: ColorRgba::new(8, 10, 14, 255),
            ambient_sky: ColorRgba::new(190, 220, 235, 255),
            ambient_ground: ColorRgba::new(50, 58, 64, 255),
            ambient_intensity: 0.40,
            ground_shadow: false,
            selected_obj_id: Some(1),
            paint_3d_mode: false,
            paint_3d_radius: 18.0,
            default_easing: CurveEasing::EaseInOut,
            next_id: 20,
            revision: 1,
        }
    }

    /// Reset the viewport work camera back to the **actual keyframed camera** at `playhead_secs`
    /// (or standard front camera if no camera keyframes exist)! Triggered by `R` or disabling 3D!
    pub fn reset_view_to_actual_camera(&mut self, playhead_secs: f64) {
        self.camera_view_overridden = false;
        if !self.camera.keyframes.is_empty() {
            let eval_cam = self.camera.eval_at(playhead_secs);
            self.camera.target = eval_cam.target;
            self.camera.yaw_deg = eval_cam.yaw_deg;
            self.camera.pitch_deg = eval_cam.pitch_deg;
            self.camera.distance = eval_cam.distance;
            self.camera.orthographic = false;
        } else {
            self.camera.reset_front();
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Always reset the camera to the **standard front-facing position** (`Ctrl+R` / `Strg+R`)!
    pub fn reset_camera_to_standard(&mut self) {
        self.camera.reset_front();
        // Keep the standard view active until playhead moves or user presses `R` to snap back to keyframes
        self.camera_view_overridden = !self.camera.keyframes.is_empty();
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn add_primitive(&mut self, kind: Primitive3D) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let offset_x = ((self.objects.len() % 4) as f32 - 1.0) * 0.65;
        let y = if kind == Primitive3D::Plane { -0.5 } else { 0.35 };
        let mut obj = Object3D::from_primitive(id, kind, Vec3::new(offset_x, y, 1.0));
        if kind == Primitive3D::Plane {
            obj.scale = Vec3::new(4.0, 1.0, 4.0);
            obj.material.double_sided = true;
            obj.material.base_color = ColorRgba::new(42, 48, 52, 255);
        }
        self.objects.push(obj);
        self.selected_obj_id = Some(id);
        self.revision = self.revision.wrapping_add(1);
        id
    }

    pub fn add_custom_mesh(&mut self, name: impl Into<String>, mesh: Mesh3D, color: ColorRgba) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut obj = Object3D::from_primitive(id, Primitive3D::Cube, Vec3::new(0.0, 0.35, 1.0));
        obj.name = name.into();
        obj.base_mesh = mesh.clone();
        obj.cached_mesh = mesh;
        obj.material.base_color = color;
        self.objects.push(obj);
        self.selected_obj_id = Some(id);
        self.revision = self.revision.wrapping_add(1);
        id
    }

    pub fn paste_object(&mut self, template: &Object3D) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let mut obj = template.clone();
        obj.id = id;
        if !obj.name.ends_with(" Copy") {
            obj.name = format!("{} Copy", obj.name);
        }
        obj.position.x += 0.45;
        for kf in &mut obj.keyframes {
            kf.position.x += 0.45;
        }
        self.objects.push(obj);
        self.selected_obj_id = Some(id);
        self.revision = self.revision.wrapping_add(1);
        id
    }

    pub fn delete_selected_object(&mut self) -> bool {
        let Some(id) = self.selected_obj_id else {
            return false;
        };
        let before = self.objects.len();
        self.objects.retain(|o| o.id != id);
        if self.objects.len() != before {
            self.selected_obj_id = self.objects.last().map(|o| o.id);
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    pub fn add_light(&mut self, kind: LightKind) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.lights.push(Light3D {
            id,
            name: format!("{} #{id}", kind.name()),
            kind,
            enabled: true,
            position: Vec3::new(2.0, 3.0, 2.5),
            direction: Vec3::new(-0.5, -1.0, -0.5).normalized(),
            color: ColorRgba::WHITE,
            intensity: 1.3,
        });
        self.revision = self.revision.wrapping_add(1);
        id
    }

    pub fn selected_object(&self) -> Option<&Object3D> {
        let id = self.selected_obj_id?;
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn selected_object_mut(&mut self) -> Option<&mut Object3D> {
        let id = self.selected_obj_id?;
        self.objects.iter_mut().find(|o| o.id == id)
    }

    /// Synchronize every keyframed 3D object (using clip-local time so keyframes stick to the object!)
    /// and optionally the 3D camera (skipped while user is freely orbiting the viewport work camera)!
    pub fn apply_timeline_time_with_clips(
        &mut self,
        playhead_secs: f64,
        obj_clip_starts: &HashMap<u64, f64>,
        eval_camera: bool,
    ) {
        let mut changed = false;
        for obj in &mut self.objects {
            if !obj.keyframes.is_empty() {
                let start = obj_clip_starts.get(&obj.id).copied().unwrap_or(0.0);
                let local_t = (playhead_secs - start).max(0.0);
                let (p, r, s) = obj.eval_transform_at(local_t);
                obj.position = p;
                obj.rotation_deg = r;
                obj.scale = s;
                changed = true;
            }
        }
        if eval_camera && !self.camera_view_overridden && !self.camera.keyframes.is_empty() {
            let eval_cam = self.camera.eval_at(playhead_secs);
            self.camera.target = eval_cam.target;
            self.camera.yaw_deg = eval_cam.yaw_deg;
            self.camera.pitch_deg = eval_cam.pitch_deg;
            self.camera.distance = eval_cam.distance;
            changed = true;
        }
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Synchronize every keyframed 3D object & camera to `time_secs` smoothly!
    pub fn apply_timeline_time(&mut self, time_secs: f64) {
        self.apply_timeline_time_with_clips(time_secs, &HashMap::new(), true);
    }

    /// Quick 1-click preset: add smooth 360° spin keyframes to the selected 3D object!
    pub fn add_spin_360_preset(&mut self, start_t: f64, dur_secs: f64) -> bool {
        let easing = self.default_easing;
        let Some(obj) = self.selected_object_mut() else {
            return false;
        };
        obj.add_or_update_keyframe(start_t, easing);
        let orig_rot = obj.rotation_deg;
        obj.rotation_deg.y += 360.0;
        obj.add_or_update_keyframe(start_t + dur_secs.max(0.5), easing);
        obj.rotation_deg = orig_rot;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Quick 1-click preset: add smooth floating bob + tilt keyframes to the selected 3D object!
    pub fn add_float_bob_preset(&mut self, start_t: f64, dur_secs: f64) -> bool {
        let Some(obj) = self.selected_object_mut() else {
            return false;
        };
        let p0 = obj.position;
        let r0 = obj.rotation_deg;
        obj.add_or_update_keyframe(start_t, CurveEasing::EaseInOut);
        obj.position.y = p0.y + 0.55;
        obj.rotation_deg.y = r0.y + 45.0;
        obj.add_or_update_keyframe(start_t + dur_secs * 0.5, CurveEasing::EaseInOut);
        obj.position = p0;
        obj.rotation_deg = r0;
        obj.add_or_update_keyframe(start_t + dur_secs, CurveEasing::EaseInOut);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn has_any_live_video_textures(&self) -> bool {
        self.objects
            .iter()
            .any(|o| o.visible && matches!(o.material.texture_source, TextureSource3D::LiveVideoClip(_)))
    }
}
