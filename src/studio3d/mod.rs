pub mod mesh;
pub mod physics;
pub mod renderer;

use serde::{Deserialize, Serialize};

use crate::engine::{ColorRgba, Surface};

pub use mesh::{Mesh3D, Modifier3D, Primitive3D, Vec3};
pub use physics::step_physics;
pub use renderer::{raycast_scene, render_scene_3d};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LightKind {
    Directional,
    Point,
    Spot,
}

impl LightKind {
    #[allow(dead_code)]
    pub const ALL: [Self; 3] = [Self::Directional, Self::Point, Self::Spot];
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicsBodyMode {
    Off,
    Static,
    Dynamic,
}

impl PhysicsBodyMode {
    pub const ALL: [Self; 3] = [Self::Off, Self::Static, Self::Dynamic];
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Static => "Static (Floor/Wall)",
            Self::Dynamic => "Dynamic (Falls & Collides)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PhysicsCollider {
    Box,
    Sphere,
    GroundPlane,
}

impl PhysicsCollider {
    pub const ALL: [Self; 3] = [Self::Box, Self::Sphere, Self::GroundPlane];
    pub fn name(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Sphere => "Sphere",
            Self::GroundPlane => "Ground Plane",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhysicsProps {
    pub mode: PhysicsBodyMode,
    pub collider: PhysicsCollider,
    pub mass: f32,
    pub restitution: f32,
    pub friction: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub velocity: Vec3,
    pub angular_vel: Vec3,
    /// Saved initial pose so Reset Simulation restores cleanly!
    pub initial_pos: Vec3,
    pub initial_rot: Vec3,
    pub initial_vel: Vec3,
}

impl Default for PhysicsProps {
    fn default() -> Self {
        Self {
            mode: PhysicsBodyMode::Dynamic,
            collider: PhysicsCollider::Box,
            mass: 1.0,
            restitution: 0.45,
            friction: 0.55,
            linear_damping: 0.08,
            angular_damping: 0.25,
            velocity: Vec3::ZERO,
            angular_vel: Vec3::ZERO,
            initial_pos: Vec3::ZERO,
            initial_rot: Vec3::ZERO,
            initial_vel: Vec3::ZERO,
        }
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
}

impl Default for Material3D {
    fn default() -> Self {
        Self {
            base_color: ColorRgba::WHITE,
            metallic: 0.15,
            roughness: 0.35,
            emission: 0.0,
            opacity: 1.0,
            uv_scale: 1.0,
            double_sided: false,
        }
    }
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
    /// Optional 2D RGBA Texture — can be loaded from disk, painted directly in 3D, OR opened live in our 2D Editor!
    pub texture: Option<Surface>,
    /// Live link back to a 2D Document ID when user clicked "Open Texture in 2D Editor"!
    pub linked_doc_id: Option<u64>,
    pub physics: PhysicsProps,
}

impl Object3D {
    pub fn from_primitive(id: u64, kind: Primitive3D, pos: Vec3) -> Self {
        let base_mesh = Mesh3D::primitive(kind);
        let collider = match kind {
            Primitive3D::Sphere | Primitive3D::Icosphere => PhysicsCollider::Sphere,
            Primitive3D::Plane => PhysicsCollider::GroundPlane,
            _ => PhysicsCollider::Box,
        };
        let mode = if kind == Primitive3D::Plane {
            PhysicsBodyMode::Static
        } else {
            PhysicsBodyMode::Dynamic
        };
        let mut phys = PhysicsProps {
            mode,
            collider,
            initial_pos: pos,
            ..Default::default()
        };
        if kind == Primitive3D::Plane {
            phys.restitution = 0.5;
            phys.friction = 0.6;
        }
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
            physics: phys,
        }
    }

    pub fn rebuild_mesh(&mut self) {
        self.cached_mesh = self.base_mesh.apply_modifiers(&self.modifiers);
    }

    /// Ensure this object has a paintable 512x512 RGBA texture (filled with its base color if empty).
    pub fn ensure_paint_texture(&mut self) -> &mut Surface {
        if self.texture.is_none() {
            let fill = self.material.base_color;
            self.texture = Some(Surface::filled(512, 512, fill));
            self.material.base_color = ColorRgba::WHITE;
        }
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
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 0.8, 0.0),
            yaw_deg: 35.0,
            pitch_deg: 24.0,
            distance: 6.5,
            fov_deg: 46.0,
            orthographic: false,
        }
    }
}

/// Complete Blender-lite 3D Studio Scene with Physics, Lights, Materials & 2D Texture Sync!
pub struct Scene3D {
    pub objects: Vec<Object3D>,
    pub lights: Vec<Light3D>,
    pub camera: Camera3D,
    pub shading: ShadingMode,
    pub show_grid: bool,
    pub transparent_bg: bool,
    pub sky_top: ColorRgba,
    pub sky_bottom: ColorRgba,
    pub ambient_sky: ColorRgba,
    pub ambient_ground: ColorRgba,
    pub ambient_intensity: f32,
    pub gravity: Vec3,
    pub physics_running: bool,
    pub sim_time: f64,
    pub selected_obj_id: Option<u64>,
    pub paint_3d_mode: bool,
    pub paint_3d_radius: f32,
    #[allow(dead_code)]
    pub edit_mode: bool,
    #[allow(dead_code)]
    pub selected_vertex_idx: Option<usize>,
    pub next_id: u64,
    pub revision: u64,
}

impl Default for Scene3D {
    fn default() -> Self {
        Self::new_starter()
    }
}

impl Scene3D {
    pub fn new_starter() -> Self {
        // Starter Scene: Dark matte floor + TPX Emerald Cube + Mint Metallic Sphere ready to drop with Physics!
        let mut floor = Object3D::from_primitive(1, Primitive3D::Plane, Vec3::ZERO);
        floor.name = "Studio Floor".into();
        floor.scale = Vec3::new(6.0, 1.0, 6.0);
        floor.material.base_color = ColorRgba::new(34, 40, 44, 255);
        floor.material.roughness = 0.75;
        floor.material.double_sided = true;

        let mut cube = Object3D::from_primitive(2, Primitive3D::Cube, Vec3::new(-0.9, 1.8, 0.0));
        cube.name = "TPX Emerald Cube".into();
        cube.rotation_deg = Vec3::new(18.0, 28.0, 12.0);
        cube.physics.initial_rot = cube.rotation_deg;
        cube.material.base_color = ColorRgba::TPX_EMERALD;
        cube.material.metallic = 0.25;
        cube.material.roughness = 0.28;

        let mut sphere = Object3D::from_primitive(3, Primitive3D::Sphere, Vec3::new(1.1, 2.7, 0.2));
        sphere.name = "Bouncy Mint Sphere".into();
        sphere.physics.restitution = 0.78;
        sphere.material.base_color = ColorRgba::TPX_MINT;
        sphere.material.metallic = 0.55;
        sphere.material.roughness = 0.18;

        let sun = Light3D {
            id: 10,
            name: "Key Sun Light".into(),
            kind: LightKind::Directional,
            enabled: true,
            position: Vec3::new(4.0, 6.0, 4.0),
            direction: Vec3::new(-0.6, -1.0, -0.5).normalized(),
            color: ColorRgba::new(255, 248, 236, 255),
            intensity: 1.15,
        };
        let rim_bulb = Light3D {
            id: 11,
            name: "Emerald Rim Point".into(),
            kind: LightKind::Point,
            enabled: true,
            position: Vec3::new(-3.2, 2.4, -2.2),
            direction: Vec3::new(0.0, -1.0, 0.0),
            color: ColorRgba::new(73, 236, 193, 255),
            intensity: 1.4,
        };

        Self {
            objects: vec![floor, cube, sphere],
            lights: vec![sun, rim_bulb],
            camera: Camera3D::default(),
            shading: ShadingMode::LitTextured,
            show_grid: true,
            transparent_bg: false,
            sky_top: ColorRgba::new(16, 24, 30, 255),
            sky_bottom: ColorRgba::new(8, 10, 14, 255),
            ambient_sky: ColorRgba::new(175, 210, 225, 255),
            ambient_ground: ColorRgba::new(38, 44, 48, 255),
            ambient_intensity: 0.34,
            gravity: Vec3::new(0.0, -9.81, 0.0),
            physics_running: false,
            sim_time: 0.0,
            selected_obj_id: Some(2),
            paint_3d_mode: false,
            paint_3d_radius: 18.0,
            edit_mode: false,
            selected_vertex_idx: None,
            next_id: 20,
            revision: 1,
        }
    }

    pub fn add_primitive(&mut self, kind: Primitive3D) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let y = if kind == Primitive3D::Plane { 0.0 } else { 2.2 };
        let mut obj = Object3D::from_primitive(id, kind, Vec3::new(0.0, y, 0.0));
        if kind == Primitive3D::Plane {
            obj.scale = Vec3::new(5.0, 1.0, 5.0);
            obj.material.double_sided = true;
        }
        self.objects.push(obj);
        self.selected_obj_id = Some(id);
        self.revision = self.revision.wrapping_add(1);
        id
    }

    pub fn add_custom_mesh(&mut self, name: impl Into<String>, mesh: Mesh3D, color: ColorRgba) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let pos = Vec3::new(0.0, 1.4, 0.0);
        let mut obj = Object3D::from_primitive(id, Primitive3D::Cube, pos);
        obj.name = name.into();
        obj.base_mesh = mesh.clone();
        obj.cached_mesh = mesh;
        obj.material.base_color = color;
        self.objects.push(obj);
        self.selected_obj_id = Some(id);
        self.revision = self.revision.wrapping_add(1);
        id
    }

    pub fn add_light(&mut self, kind: LightKind) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        self.lights.push(Light3D {
            id,
            name: format!("{} #{id}", kind.name()),
            kind,
            enabled: true,
            position: Vec3::new(2.0, 3.5, 2.0),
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

    pub fn snapshot_physics_initial_poses(&mut self) {
        for o in &mut self.objects {
            o.physics.initial_pos = o.position;
            o.physics.initial_rot = o.rotation_deg;
            o.physics.velocity = o.physics.initial_vel;
            o.physics.angular_vel = Vec3::ZERO;
        }
    }

    pub fn reset_physics(&mut self) {
        self.physics_running = false;
        self.sim_time = 0.0;
        for o in &mut self.objects {
            o.position = o.physics.initial_pos;
            o.rotation_deg = o.physics.initial_rot;
            o.physics.velocity = o.physics.initial_vel;
            o.physics.angular_vel = Vec3::ZERO;
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Render a deterministic frame at timeline time `t` (for Live 3D Clips inside the Video Editor!).
    pub fn render_for_video_time(&self, width: u32, height: u32, t_secs: f64) -> Surface {
        let mut clone_scene = Scene3D {
            objects: self.objects.clone(),
            lights: self.lights.clone(),
            camera: self.camera.clone(),
            shading: self.shading,
            show_grid: false,
            transparent_bg: self.transparent_bg,
            sky_top: self.sky_top,
            sky_bottom: self.sky_bottom,
            ambient_sky: self.ambient_sky,
            ambient_ground: self.ambient_ground,
            ambient_intensity: self.ambient_intensity,
            gravity: self.gravity,
            physics_running: false,
            sim_time: 0.0,
            selected_obj_id: None,
            paint_3d_mode: false,
            paint_3d_radius: self.paint_3d_radius,
            edit_mode: false,
            selected_vertex_idx: None,
            next_id: self.next_id,
            revision: self.revision,
        };
        // Reset to initial poses and advance physics cleanly to `t_secs`!
        clone_scene.reset_physics();
        let steps = (t_secs.clamp(0.0, 20.0) * 30.0).round() as usize;
        for _ in 0..steps {
            step_physics(&mut clone_scene, 1.0 / 30.0);
        }
        render_scene_3d(&clone_scene, width, height, false)
    }
}
