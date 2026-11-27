use egui::{
    pos2, vec2, Color32, ColorImage, ComboBox, Context, DragValue, Rect, RichText, ScrollArea,
    Sense, Stroke, TextureHandle, TextureOptions, Ui,
};
use image::ImageReader;

use crate::effects::procedural::{generate_procedural_texture, ProceduralTexKind};
use crate::engine::{ColorRgba, Surface};
use crate::studio3d::{
    raycast_scene, render_scene_3d, step_physics, LightKind, Mesh3D, Modifier3D, PhysicsBodyMode,
    PhysicsCollider, Primitive3D, Scene3D, ShadingMode, Vec3,
};

use super::{TPX_EMERALD, TPX_MINT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inspector3DTab {
    Transform,
    Modifiers,
    Material,
    Physics,
    Lighting,
}

impl Inspector3DTab {
    pub const ALL: [Self; 5] = [
        Self::Transform,
        Self::Modifiers,
        Self::Material,
        Self::Physics,
        Self::Lighting,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Transform => "Transform",
            Self::Modifiers => "Modifiers",
            Self::Material => "Material/Tex",
            Self::Physics => "Physics",
            Self::Lighting => "Lighting",
        }
    }
}

pub enum Studio3DSignal {
    Toast(String),
    /// Opens a 3D object's texture inside the 2D Painting Studio with live sync link!
    OpenTextureIn2D {
        obj_id: u64,
        obj_name: String,
        texture: Surface,
    },
    /// Pulls latest 2D canvas edits back onto the linked 3D object!
    SyncLinkedTexturesFrom2D,
    /// Stamps a crisp RGBA render of the current 3D viewport directly onto a new 2D layer!
    Render3DTo2DLayer(Surface),
    /// Extrudes the currently selected SVG Logo Studio shape straight into a 3D mesh!
    ExtrudeActiveSvgLogo,
}

pub struct Studio3DUiState {
    pub inspector_tab: Inspector3DTab,
    pub viewport_tex: Option<TextureHandle>,
    pub last_render_key: (u64, u32, u32),
    pub last_tick_time: f64,
    pub add_prim: Primitive3D,
    pub proc_tex_kind: ProceduralTexKind,
    pub proc_tex_scale: f32,
}

impl Default for Studio3DUiState {
    fn default() -> Self {
        Self {
            inspector_tab: Inspector3DTab::Transform,
            viewport_tex: None,
            last_render_key: (0, 0, 0),
            last_tick_time: 0.0,
            add_prim: Primitive3D::Cube,
            proc_tex_kind: ProceduralTexKind::VoronoiCrystals,
            proc_tex_scale: 6.0,
        }
    }
}

/// Render the Blender-lite **3D Studio** workspace (0% CPU when closed!).
pub fn render_studio_3d(
    ctx: &Context,
    ui: &mut Ui,
    scene: &mut Scene3D,
    state: &mut Studio3DUiState,
    active_paint_color: ColorRgba,
    signals: &mut Vec<Studio3DSignal>,
) {
    let now = ctx.input(|i| i.time);
    let dt = if state.last_tick_time > 0.0 {
        (now - state.last_tick_time).clamp(0.001, 0.04) as f32
    } else {
        1.0 / 60.0
    };
    state.last_tick_time = now;

    if scene.physics_running {
        step_physics(scene, dt);
        ctx.request_repaint();
    }

    // 1. TOP 3D TOOLBAR (Add Primitives / Extrude SVG / OBJ / Shading / Physics / 3D Paint / 2D Bridges)
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 4.0);

        ComboBox::from_id_salt("s3d_add_prim")
            .width(110.0)
            .selected_text(state.add_prim.name())
            .show_ui(ui, |ui| {
                for p in Primitive3D::ALL {
                    ui.selectable_value(&mut state.add_prim, p, p.name());
                }
            });
        if ui
            .add(
                egui::Button::new(
                    RichText::new("+ Add Mesh")
                        .strong()
                        .color(Color32::from_rgb(12, 20, 16)),
                )
                .fill(TPX_EMERALD),
            )
            .clicked()
        {
            scene.add_primitive(state.add_prim);
        }

        if ui
            .button(RichText::new("+ Extrude SVG Logo").color(TPX_MINT))
            .on_hover_text("Extrude the active shape from SVG Logo Studio into a real 3D mesh!")
            .clicked()
        {
            signals.push(Studio3DSignal::ExtrudeActiveSvgLogo);
        }

        if ui.button("Import .OBJ").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("T-CreativeStudio — Import 3D Wavefront OBJ")
                .add_filter("Wavefront OBJ", &["obj"])
                .pick_file()
            {
                let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Imported OBJ").to_string();
                match Mesh3D::import_obj(&path) {
                    Ok(mesh) => {
                        scene.add_custom_mesh(name.clone(), mesh, ColorRgba::WHITE);
                        signals.push(Studio3DSignal::Toast(format!("Imported 3D mesh '{name}'!")));
                    }
                    Err(e) => signals.push(Studio3DSignal::Toast(e)),
                }
            }
        }

        if ui.button("Export .OBJ").clicked() {
            if let Some(obj) = scene.selected_object() {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("T-CreativeStudio — Export 3D Mesh (.OBJ)")
                    .set_file_name(format!("{}.obj", obj.name.replace(' ', "_")))
                    .add_filter("Wavefront OBJ", &["obj"])
                    .save_file()
                {
                    match obj.cached_mesh.export_obj(&path) {
                        Ok(b) => signals.push(Studio3DSignal::Toast(format!(
                            "Exported OBJ ({:.1} KB)",
                            b as f64 / 1024.0
                        ))),
                        Err(e) => signals.push(Studio3DSignal::Toast(e)),
                    }
                }
            }
        }

        ui.separator();

        // Shading mode
        ComboBox::from_id_salt("s3d_shading")
            .width(108.0)
            .selected_text(scene.shading.name())
            .show_ui(ui, |ui| {
                for s in ShadingMode::ALL {
                    if ui.selectable_value(&mut scene.shading, s, s.name()).changed() {
                        scene.revision = scene.revision.wrapping_add(1);
                    }
                }
            });

        // 3D Direct Paint Mode Toggle!
        let paint_on = scene.paint_3d_mode;
        if ui
            .add(
                egui::Button::new(
                    RichText::new(if paint_on { "3D Paint: ON" } else { "Paint on 3D" })
                        .strong()
                        .color(if paint_on { Color32::from_rgb(12, 20, 16) } else { Color32::from_rgb(255, 205, 80) }),
                )
                .fill(if paint_on { Color32::from_rgb(255, 205, 80) } else { Color32::from_rgb(38, 34, 24) }),
            )
            .on_hover_text("Click & drag directly on ANY 3D surface to paint its texture in real time with your active brush color!")
            .clicked()
        {
            scene.paint_3d_mode = !scene.paint_3d_mode;
        }
        if scene.paint_3d_mode {
            ui.add(egui::Slider::new(&mut scene.paint_3d_radius, 4.0..=64.0).text("Brush"));
        }

        ui.separator();

        // Real-Time Rigid-Body Physics Controls!
        if ui
            .add(
                egui::Button::new(
                    RichText::new(if scene.physics_running { "|| Pause Physics" } else { "> Play Physics" })
                        .strong()
                        .color(if scene.physics_running { Color32::from_rgb(12, 20, 16) } else { TPX_EMERALD }),
                )
                .fill(if scene.physics_running { TPX_EMERALD } else { Color32::from_rgb(24, 38, 34) }),
            )
            .clicked()
        {
            if !scene.physics_running {
                if scene.sim_time < 0.001 {
                    scene.snapshot_physics_initial_poses();
                }
                scene.physics_running = true;
            } else {
                scene.physics_running = false;
            }
        }
        if ui.button("Reset Sim").on_hover_text("Restore all objects to starting poses").clicked() {
            scene.reset_physics();
        }
        if ui.small_button("+Step").clicked() {
            if scene.sim_time < 0.001 {
                scene.snapshot_physics_initial_poses();
            }
            step_physics(scene, 1.0 / 30.0);
        }

        ui.separator();

        if ui
            .button("Sync 2D Textures")
            .on_hover_text("Pull latest edits from any open 2D Texture tab back onto its 3D mesh!")
            .clicked()
        {
            signals.push(Studio3DSignal::SyncLinkedTexturesFrom2D);
        }
        if ui
            .button(RichText::new("Render -> 2D Layer").color(TPX_EMERALD))
            .on_hover_text("Render current 3D camera cleanly onto a new layer in your active 2D Document!")
            .clicked()
        {
            let surf = render_scene_3d(scene, 1280, 720, false);
            signals.push(Studio3DSignal::Render3DTo2DLayer(surf));
        }
    });

    ui.separator();

    // 2. MAIN SPLIT: 3D VIEWPORT (Left/Center) + OUTLINER & PROPERTIES (Right)
    let avail = ui.available_size();
    let side_w = 320.0f32.min(avail.x * 0.36);
    let view_w = (avail.x - side_w - 14.0).max(280.0);
    let view_h = (avail.y - 32.0).max(220.0);

    ui.horizontal_top(|ui| {
        // 3D INTERACTIVE VIEWPORT
        ui.vertical(|ui| {
            ui.set_width(view_w);
            // Quick Camera View Bar
            ui.horizontal(|ui| {
                ui.label(RichText::new("View:").size(10.5).weak());
                if ui.small_button("Persp").clicked() {
                    scene.camera.orthographic = false;
                    scene.camera.yaw_deg = 35.0;
                    scene.camera.pitch_deg = 24.0;
                    scene.revision = scene.revision.wrapping_add(1);
                }
                if ui.small_button("Front").clicked() {
                    scene.camera.yaw_deg = 0.0;
                    scene.camera.pitch_deg = 0.0;
                    scene.revision = scene.revision.wrapping_add(1);
                }
                if ui.small_button("Right").clicked() {
                    scene.camera.yaw_deg = 90.0;
                    scene.camera.pitch_deg = 0.0;
                    scene.revision = scene.revision.wrapping_add(1);
                }
                if ui.small_button("Top").clicked() {
                    scene.camera.yaw_deg = 0.0;
                    scene.camera.pitch_deg = 84.0;
                    scene.revision = scene.revision.wrapping_add(1);
                }
                if ui.checkbox(&mut scene.camera.orthographic, "Ortho").changed() {
                    scene.revision = scene.revision.wrapping_add(1);
                }
                if ui.checkbox(&mut scene.show_grid, "Grid").changed() {
                    scene.revision = scene.revision.wrapping_add(1);
                }
                if ui.checkbox(&mut scene.transparent_bg, "Alpha BG").changed() {
                    scene.revision = scene.revision.wrapping_add(1);
                }
                ui.label(
                    RichText::new(if scene.paint_3d_mode {
                        "LMB: Paint 3D Surface · RMB: Orbit · Shift+RMB: Pan · Scroll: Zoom"
                    } else {
                        "LMB: Select · RMB/MMB: Orbit · Shift+Drag: Pan · Scroll: Zoom"
                    })
                    .weak()
                    .size(9.5),
                );
            });

            let (vrect, vresp) = ui.allocate_exact_size(vec2(view_w, view_h), Sense::click_and_drag());
            let rw = (view_w as u32).clamp(240, 960);
            let rh = (view_h as u32).clamp(180, 640);
            let aspect = rw as f32 / rh as f32;

            // Mouse Controls: Orbit / Pan / Zoom / Click-Select / Live 3D Direct Paint!
            if vresp.hovered() {
                let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
                if scroll_y.abs() > 0.1 {
                    scene.camera.distance = (scene.camera.distance * (1.0 - scroll_y * 0.0015)).clamp(1.2, 40.0);
                    scene.revision = scene.revision.wrapping_add(1);
                }
            }
            let (lmb_down, rmb_down, mmb_down, shift_down) = ctx.input(|i| {
                (
                    i.pointer.primary_down(),
                    i.pointer.secondary_down(),
                    i.pointer.middle_down(),
                    i.modifiers.shift,
                )
            });

            if vresp.dragged() {
                let delta = vresp.drag_delta();
                if rmb_down || mmb_down || (!scene.paint_3d_mode && lmb_down && shift_down) {
                    if shift_down {
                        // Pan camera target
                        let yaw = scene.camera.yaw_deg.to_radians();
                        let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
                        let pan_speed = scene.camera.distance * 0.0022;
                        scene.camera.target = scene
                            .camera
                            .target
                            .sub(right.scale(delta.x * pan_speed))
                            .add(Vec3::new(0.0, delta.y * pan_speed, 0.0));
                    } else {
                        // Orbit camera
                        scene.camera.yaw_deg -= delta.x * 0.45;
                        scene.camera.pitch_deg = (scene.camera.pitch_deg + delta.y * 0.45).clamp(-84.0, 84.0);
                    }
                    scene.revision = scene.revision.wrapping_add(1);
                } else if lmb_down && scene.paint_3d_mode {
                    // REAL-TIME 3D DIRECT SURFACE PAINTING!
                    if let Some(pos) = vresp.interact_pointer_pos() {
                        let nx = ((pos.x - vrect.min.x) / vrect.width()).clamp(0.0, 1.0);
                        let ny = ((pos.y - vrect.min.y) / vrect.height()).clamp(0.0, 1.0);
                        if let Some(hit) = raycast_scene(scene, nx, ny, aspect) {
                            let radius = scene.paint_3d_radius;
                            scene.selected_obj_id = Some(hit.object_id);
                            scene.objects[hit.object_idx].paint_at_uv(hit.uv, active_paint_color, radius);
                            scene.revision = scene.revision.wrapping_add(1);
                        }
                    }
                } else if lmb_down && !scene.paint_3d_mode {
                    // Drag selected object along camera-horizontal XZ plane!
                    let yaw = scene.camera.yaw_deg.to_radians();
                    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
                    let speed = scene.camera.distance * 0.0025;
                    let at_start = !scene.physics_running && scene.sim_time < 0.001;
                    if let Some(obj) = scene.selected_object_mut() {
                        obj.position = obj
                            .position
                            .add(right.scale(delta.x * speed))
                            .add(Vec3::new(0.0, -delta.y * speed, 0.0));
                        if at_start {
                            obj.physics.initial_pos = obj.position;
                        }
                        scene.revision = scene.revision.wrapping_add(1);
                    }
                }
            } else if vresp.clicked() {
                if let Some(pos) = vresp.interact_pointer_pos() {
                    let nx = ((pos.x - vrect.min.x) / vrect.width()).clamp(0.0, 1.0);
                    let ny = ((pos.y - vrect.min.y) / vrect.height()).clamp(0.0, 1.0);
                    if let Some(hit) = raycast_scene(scene, nx, ny, aspect) {
                        scene.selected_obj_id = Some(hit.object_id);
                        if scene.paint_3d_mode {
                            let radius = scene.paint_3d_radius;
                            scene.objects[hit.object_idx].paint_at_uv(hit.uv, active_paint_color, radius);
                        }
                        scene.revision = scene.revision.wrapping_add(1);
                    }
                }
            }

            // Re-render 3D viewport ONLY when scene revision or viewport size changes (0% idle CPU!)
            let key = (scene.revision, rw, rh);
            if state.last_render_key != key || state.viewport_tex.is_none() {
                let surf = render_scene_3d(scene, rw, rh, true);
                let ci = ColorImage::from_rgba_unmultiplied([surf.width as usize, surf.height as usize], &surf.data);
                if let Some(tex) = &mut state.viewport_tex {
                    tex.set(ci, TextureOptions::LINEAR);
                } else {
                    state.viewport_tex = Some(ctx.load_texture("tcs_3d_viewport", ci, TextureOptions::LINEAR));
                }
                state.last_render_key = key;
            }

            let vp = ui.painter();
            vp.rect_filled(vrect, 4.0, Color32::from_rgb(10, 12, 16));
            if let Some(tex) = &state.viewport_tex {
                vp.image(
                    tex.id(),
                    vrect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            vp.rect_stroke(
                vrect,
                4.0,
                Stroke::new(
                    1.5,
                    if scene.paint_3d_mode {
                        Color32::from_rgb(255, 205, 80)
                    } else {
                        Color32::from_rgb(42, 56, 54)
                    },
                ),
                egui::StrokeKind::Inside,
            );
        });

        ui.separator();

        // RIGHT SIDEBAR: SCENE OUTLINER + TABBED INSPECTOR
        ui.vertical(|ui| {
            ui.set_width(side_w);
            render_3d_sidebar(ui, scene, state, signals);
        });
    });
}

fn render_3d_sidebar(
    ui: &mut Ui,
    scene: &mut Scene3D,
    state: &mut Studio3DUiState,
    signals: &mut Vec<Studio3DSignal>,
) {
    // Scene Outliner
    ui.label(RichText::new("Scene Outliner").strong().size(12.0).color(TPX_EMERALD));
    let mut del_obj_id = None;
    let mut dup_obj_id = None;
    let mut dirty = false;

    ScrollArea::vertical()
        .id_salt("s3d_outliner_scroll")
        .max_height(125.0)
        .show(ui, |ui| {
            for obj in &mut scene.objects {
                let is_sel = scene.selected_obj_id == Some(obj.id);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut obj.visible, "").changed() {
                        dirty = true;
                    }
                    let phys_tag = match obj.physics.mode {
                        PhysicsBodyMode::Dynamic => "[DYN]",
                        PhysicsBodyMode::Static => "[STA]",
                        PhysicsBodyMode::Off => "",
                    };
                    if ui
                        .selectable_label(is_sel, RichText::new(format!("{} {phys_tag}", obj.name)).size(11.0))
                        .clicked()
                    {
                        scene.selected_obj_id = Some(obj.id);
                        dirty = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("x").clicked() {
                            del_obj_id = Some(obj.id);
                        }
                        if ui.small_button("Dup").clicked() {
                            dup_obj_id = Some(obj.id);
                        }
                    });
                });
            }
        });

    if let Some(id) = del_obj_id {
        scene.objects.retain(|o| o.id != id);
        if scene.selected_obj_id == Some(id) {
            scene.selected_obj_id = scene.objects.last().map(|o| o.id);
        }
        dirty = true;
    }
    if let Some(id) = dup_obj_id {
        if let Some(orig) = scene.objects.iter().find(|o| o.id == id).cloned() {
            let nid = scene.next_id;
            scene.next_id += 1;
            let mut copy = orig;
            copy.id = nid;
            copy.name = format!("{} Copy", copy.name);
            copy.position.x += 0.8;
            copy.physics.initial_pos = copy.position;
            scene.objects.push(copy);
            scene.selected_obj_id = Some(nid);
            dirty = true;
        }
    }

    ui.separator();

    // Inspector Tabs
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        for tab in Inspector3DTab::ALL {
            if ui
                .selectable_label(state.inspector_tab == tab, RichText::new(tab.name()).size(10.5))
                .clicked()
            {
                state.inspector_tab = tab;
            }
        }
    });
    ui.separator();

    ScrollArea::vertical().id_salt("s3d_inspector_scroll").show(ui, |ui| {
        match state.inspector_tab {
            Inspector3DTab::Lighting => {
                ui.label(RichText::new("Global Environment Lighting").strong().color(TPX_MINT));
                ui.add(egui::Slider::new(&mut scene.ambient_intensity, 0.0..=1.5).text("Ambient")).changed().then(|| dirty = true);
                ui.horizontal(|ui| {
                    ui.label("Sky:");
                    let mut c1 = scene.ambient_sky.to_egui();
                    if ui.color_edit_button_srgba(&mut c1).changed() {
                        scene.ambient_sky = ColorRgba::new(c1.r(), c1.g(), c1.b(), 255);
                        dirty = true;
                    }
                    ui.label("Ground:");
                    let mut c2 = scene.ambient_ground.to_egui();
                    if ui.color_edit_button_srgba(&mut c2).changed() {
                        scene.ambient_ground = ColorRgba::new(c2.r(), c2.g(), c2.b(), 255);
                        dirty = true;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Scene Lights").strong().color(TPX_EMERALD));
                    if ui.small_button("+ Point").clicked() {
                        scene.add_light(LightKind::Point);
                    }
                    if ui.small_button("+ Sun").clicked() {
                        scene.add_light(LightKind::Directional);
                    }
                    if ui.small_button("+ Spot").clicked() {
                        scene.add_light(LightKind::Spot);
                    }
                });
                let mut rm_light = None;
                for (li, l) in scene.lights.iter_mut().enumerate() {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut l.enabled, RichText::new(&l.name).strong().size(11.0)).changed() {
                                dirty = true;
                            }
                            let mut lc = l.color.to_egui();
                            if ui.color_edit_button_srgba(&mut lc).changed() {
                                l.color = ColorRgba::new(lc.r(), lc.g(), lc.b(), 255);
                                dirty = true;
                            }
                            if ui.small_button("x").clicked() {
                                rm_light = Some(li);
                            }
                        });
                        ui.add(egui::Slider::new(&mut l.intensity, 0.0..=4.0).text("Power")).changed().then(|| dirty = true);
                        if l.kind != LightKind::Directional {
                            ui.horizontal(|ui| {
                                ui.label("Pos:");
                                dirty |= ui.add(DragValue::new(&mut l.position.x).speed(0.1).prefix("X:")).changed();
                                dirty |= ui.add(DragValue::new(&mut l.position.y).speed(0.1).prefix("Y:")).changed();
                                dirty |= ui.add(DragValue::new(&mut l.position.z).speed(0.1).prefix("Z:")).changed();
                            });
                        } else {
                            ui.horizontal(|ui| {
                                ui.label("Dir:");
                                dirty |= ui.add(DragValue::new(&mut l.direction.x).speed(0.05).prefix("X:")).changed();
                                dirty |= ui.add(DragValue::new(&mut l.direction.y).speed(0.05).prefix("Y:")).changed();
                                dirty |= ui.add(DragValue::new(&mut l.direction.z).speed(0.05).prefix("Z:")).changed();
                            });
                        }
                    });
                }
                if let Some(i) = rm_light {
                    scene.lights.remove(i);
                    dirty = true;
                }
            }

            _ => {
                let sim_at_start = !scene.physics_running && scene.sim_time < 0.001;
                let mut open_tex_req: Option<(u64, String, Surface)> = None;
                let Some(obj) = scene.selected_object_mut() else {
                    ui.label(RichText::new("Select a 3D object in the Outliner or Viewport.").weak());
                    return;
                };

                match state.inspector_tab {
                    Inspector3DTab::Transform => {
                        ui.text_edit_singleline(&mut obj.name);
                        ui.label(RichText::new("Position").strong());
                        ui.horizontal(|ui| {
                            dirty |= ui.add(DragValue::new(&mut obj.position.x).speed(0.05).prefix("X:")).changed();
                            dirty |= ui.add(DragValue::new(&mut obj.position.y).speed(0.05).prefix("Y:")).changed();
                            dirty |= ui.add(DragValue::new(&mut obj.position.z).speed(0.05).prefix("Z:")).changed();
                        });
                        ui.label(RichText::new("Rotation (deg)").strong());
                        ui.horizontal(|ui| {
                            dirty |= ui.add(DragValue::new(&mut obj.rotation_deg.x).speed(1.0).prefix("X:")).changed();
                            dirty |= ui.add(DragValue::new(&mut obj.rotation_deg.y).speed(1.0).prefix("Y:")).changed();
                            dirty |= ui.add(DragValue::new(&mut obj.rotation_deg.z).speed(1.0).prefix("Z:")).changed();
                        });
                        ui.label(RichText::new("Scale").strong());
                        ui.horizontal(|ui| {
                            dirty |= ui.add(DragValue::new(&mut obj.scale.x).range(0.05..=25.0).speed(0.05).prefix("X:")).changed();
                            dirty |= ui.add(DragValue::new(&mut obj.scale.y).range(0.05..=25.0).speed(0.05).prefix("Y:")).changed();
                            dirty |= ui.add(DragValue::new(&mut obj.scale.z).range(0.05..=25.0).speed(0.05).prefix("Z:")).changed();
                        });
                        if dirty && sim_at_start {
                            obj.physics.initial_pos = obj.position;
                            obj.physics.initial_rot = obj.rotation_deg;
                        }
                        ui.separator();
                        ui.label(
                            RichText::new(format!(
                                "Mesh: {} verts · {} tris",
                                obj.cached_mesh.vertices.len(),
                                obj.cached_mesh.indices.len()
                            ))
                            .weak()
                            .size(10.5),
                        );
                        ui.horizontal(|ui| {
                            if ui.small_button("Inflate +10%").clicked() {
                                for v in &mut obj.base_mesh.vertices {
                                    v.pos = v.pos.add(v.normal.scale(0.05));
                                }
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                            if ui.small_button("Smooth Normals").clicked() {
                                obj.base_mesh.recompute_normals();
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                        });
                    }

                    Inspector3DTab::Modifiers => {
                        ui.label(RichText::new("Add Non-Destructive Modifier").strong().color(TPX_EMERALD));
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("+ Subdivide").clicked() {
                                obj.modifiers.push(Modifier3D::Subdivide { levels: 1 });
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                            if ui.small_button("+ Bevel").clicked() {
                                obj.modifiers.push(Modifier3D::Bevel { amount: 0.2 });
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                            if ui.small_button("+ Mirror").clicked() {
                                obj.modifiers.push(Modifier3D::Mirror { axis_x: true, axis_y: false, axis_z: false });
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                            if ui.small_button("+ Array").clicked() {
                                obj.modifiers.push(Modifier3D::Array { count: 3, offset: Vec3::new(1.2, 0.0, 0.0), rot_y_deg: 0.0 });
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                            if ui.small_button("+ Twist").clicked() {
                                obj.modifiers.push(Modifier3D::Twist { angle_deg: 90.0 });
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                            if ui.small_button("+ Bend").clicked() {
                                obj.modifiers.push(Modifier3D::Bend { angle_deg: 60.0 });
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                            if ui.small_button("+ Taper").clicked() {
                                obj.modifiers.push(Modifier3D::Taper { factor: 0.4 });
                                obj.rebuild_mesh();
                                dirty = true;
                            }
                        });
                        ui.separator();
                        let mut remove_mod = None;
                        let mut rebuild = false;
                        for (mi, m) in obj.modifiers.iter_mut().enumerate() {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(m.name()).strong().size(11.0));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("x").clicked() {
                                            remove_mod = Some(mi);
                                        }
                                    });
                                });
                                match m {
                                    Modifier3D::Subdivide { levels } => {
                                        rebuild |= ui.add(egui::Slider::new(levels, 1..=2).text("Levels")).changed();
                                    }
                                    Modifier3D::Bevel { amount } => {
                                        rebuild |= ui.add(egui::Slider::new(amount, 0.02..=0.45).text("Amount")).changed();
                                    }
                                    Modifier3D::Mirror { axis_x, axis_y, axis_z } => {
                                        ui.horizontal(|ui| {
                                            rebuild |= ui.checkbox(axis_x, "X").changed();
                                            rebuild |= ui.checkbox(axis_y, "Y").changed();
                                            rebuild |= ui.checkbox(axis_z, "Z").changed();
                                        });
                                    }
                                    Modifier3D::Array { count, offset, rot_y_deg } => {
                                        rebuild |= ui.add(egui::Slider::new(count, 1..=10).text("Count")).changed();
                                        ui.horizontal(|ui| {
                                            rebuild |= ui.add(DragValue::new(&mut offset.x).speed(0.05).prefix("dX:")).changed();
                                            rebuild |= ui.add(DragValue::new(&mut offset.y).speed(0.05).prefix("dY:")).changed();
                                            rebuild |= ui.add(DragValue::new(&mut offset.z).speed(0.05).prefix("dZ:")).changed();
                                        });
                                        rebuild |= ui.add(egui::Slider::new(rot_y_deg, -180.0..=180.0).text("Step Rot°")).changed();
                                    }
                                    Modifier3D::Twist { angle_deg } => {
                                        rebuild |= ui.add(egui::Slider::new(angle_deg, -360.0..=360.0).text("Twist°")).changed();
                                    }
                                    Modifier3D::Bend { angle_deg } => {
                                        rebuild |= ui.add(egui::Slider::new(angle_deg, -180.0..=180.0).text("Bend°")).changed();
                                    }
                                    Modifier3D::Taper { factor } => {
                                        rebuild |= ui.add(egui::Slider::new(factor, 0.1..=2.5).text("Top Scale")).changed();
                                    }
                                }
                            });
                        }
                        if let Some(i) = remove_mod {
                            obj.modifiers.remove(i);
                            rebuild = true;
                        }
                        if rebuild {
                            obj.rebuild_mesh();
                            dirty = true;
                        }
                    }

                    Inspector3DTab::Material => {
                        ui.label(RichText::new("Surface Material").strong().color(TPX_EMERALD));
                        ui.horizontal(|ui| {
                            ui.label("Base Color:");
                            let mut c = obj.material.base_color.to_egui();
                            if ui.color_edit_button_srgba(&mut c).changed() {
                                obj.material.base_color = ColorRgba::new(c.r(), c.g(), c.b(), 255);
                                dirty = true;
                            }
                        });
                        dirty |= ui.add(egui::Slider::new(&mut obj.material.metallic, 0.0..=1.0).text("Metallic")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut obj.material.roughness, 0.05..=1.0).text("Roughness")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut obj.material.emission, 0.0..=2.0).text("Emission")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut obj.material.opacity, 0.05..=1.0).text("Opacity")).changed();
                        dirty |= ui.add(egui::Slider::new(&mut obj.material.uv_scale, 0.25..=8.0).text("UV Tiling")).changed();
                        dirty |= ui.checkbox(&mut obj.material.double_sided, "Double-Sided").changed();

                        ui.separator();
                        ui.label(RichText::new("Texture & 2D Studio Integration").strong().color(TPX_MINT));
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Load Texture File...").clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .set_title("T-CreativeStudio — Load 3D Texture")
                                    .add_filter("Image Texture", &["png", "jpg", "jpeg", "webp", "bmp"])
                                    .pick_file()
                                {
                                    if let Ok(img) = ImageReader::open(&path).and_then(|r| r.decode().map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))) {
                                        let rgba = img.to_rgba8();
                                        obj.texture = Some(Surface::from_rgba_vec(rgba.width(), rgba.height(), rgba.into_raw()));
                                        obj.material.base_color = ColorRgba::WHITE;
                                        dirty = true;
                                        signals.push(Studio3DSignal::Toast("Loaded image texture onto 3D object!".into()));
                                    }
                                }
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Open Texture in 2D Editor")
                                            .strong()
                                            .color(Color32::from_rgb(12, 20, 16)),
                                    )
                                    .fill(TPX_EMERALD),
                                )
                                .on_hover_text("Opens this 3D object's texture directly in our 2D Painting Studio so you can edit it with all 26+ brushes, layers & effects!")
                                .clicked()
                            {
                                let tex = obj.ensure_paint_texture().clone();
                                open_tex_req = Some((obj.id, obj.name.clone(), tex));
                                dirty = true;
                            }
                            if obj.texture.is_some() && ui.small_button("Clear Tex").clicked() {
                                obj.texture = None;
                                obj.linked_doc_id = None;
                                dirty = true;
                            }
                        });

                        ui.add_space(4.0);
                        ui.group(|ui| {
                            ui.label(RichText::new("Generate Procedural Texture").strong().size(11.0));
                            ComboBox::from_id_salt("s3d_proc_tex")
                                .selected_text(state.proc_tex_kind.name())
                                .show_ui(ui, |ui| {
                                    for k in ProceduralTexKind::ALL {
                                        ui.selectable_value(&mut state.proc_tex_kind, k, k.name());
                                    }
                                });
                            ui.add(egui::Slider::new(&mut state.proc_tex_scale, 2.0..=24.0).text("Scale"));
                            if ui.button("Apply Procedural Texture").clicked() {
                                let tex = generate_procedural_texture(
                                    state.proc_tex_kind,
                                    512,
                                    512,
                                    state.proc_tex_scale,
                                    42,
                                    ColorRgba::new(22, 32, 36, 255),
                                    obj.material.base_color,
                                );
                                obj.texture = Some(tex);
                                obj.material.base_color = ColorRgba::WHITE;
                                dirty = true;
                            }
                        });
                    }

                    Inspector3DTab::Physics => {
                        ui.label(RichText::new("Rigid-Body Physics").strong().color(TPX_EMERALD));
                        ComboBox::from_id_salt("s3d_phys_mode")
                            .selected_text(obj.physics.mode.name())
                            .show_ui(ui, |ui| {
                                for m in PhysicsBodyMode::ALL {
                                    ui.selectable_value(&mut obj.physics.mode, m, m.name());
                                }
                            });
                        ComboBox::from_id_salt("s3d_phys_col")
                            .selected_text(format!("Collider: {}", obj.physics.collider.name()))
                            .show_ui(ui, |ui| {
                                for c in PhysicsCollider::ALL {
                                    ui.selectable_value(&mut obj.physics.collider, c, c.name());
                                }
                            });
                        ui.add(egui::Slider::new(&mut obj.physics.mass, 0.1..=50.0).text("Mass (kg)"));
                        ui.add(egui::Slider::new(&mut obj.physics.restitution, 0.0..=0.98).text("Bounciness"));
                        ui.add(egui::Slider::new(&mut obj.physics.friction, 0.0..=1.0).text("Friction"));
                        ui.label("Initial Launch Velocity:");
                        ui.horizontal(|ui| {
                            ui.add(DragValue::new(&mut obj.physics.initial_vel.x).speed(0.1).prefix("Vx:"));
                            ui.add(DragValue::new(&mut obj.physics.initial_vel.y).speed(0.1).prefix("Vy:"));
                            ui.add(DragValue::new(&mut obj.physics.initial_vel.z).speed(0.1).prefix("Vz:"));
                        });
                    }

                    Inspector3DTab::Lighting => {}
                }

                if let Some((oid, oname, tex)) = open_tex_req {
                    signals.push(Studio3DSignal::OpenTextureIn2D {
                        obj_id: oid,
                        obj_name: oname,
                        texture: tex,
                    });
                }
            }
        }
    });

    // Global gravity control under Physics tab
    if state.inspector_tab == Inspector3DTab::Physics {
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Gravity Y:").size(10.5));
            ui.add(DragValue::new(&mut scene.gravity.y).range(-30.0..=30.0).speed(0.2).suffix(" m/s²"));
            if ui.small_button("Moon").clicked() { scene.gravity.y = -1.62; }
            if ui.small_button("Earth").clicked() { scene.gravity.y = -9.81; }
            if ui.small_button("Zero-G").clicked() { scene.gravity.y = 0.0; }
        });
    }

    if dirty {
        scene.revision = scene.revision.wrapping_add(1);
    }
}
