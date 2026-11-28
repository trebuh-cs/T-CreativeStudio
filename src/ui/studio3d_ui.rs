use egui::{
    vec2, Color32, ComboBox, Context, DragValue, Key, RichText, ScrollArea, Window,
};
use image::ImageReader;

use crate::effects::procedural::{generate_procedural_texture, ProceduralTexKind};
use crate::engine::{ColorRgba, Surface};
use crate::studio3d::{
    GizmoHandle, GizmoMode3D, LightKind, Mesh3D, Modifier3D, Primitive3D, Scene3D,
    ScreenBackTexture, ShadingMode, TextureSource3D, Vec3,
};
use crate::video::{VideoClip, VideoProject};

use super::curve_editor::render_curve_editor;
use super::{TPX_EMERALD, TPX_MINT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inspector3DTab {
    Transform,
    Animate,
    Modifiers,
    Material,
    Lighting,
}

impl Inspector3DTab {
    pub const ALL: [Self; 5] = [
        Self::Transform,
        Self::Animate,
        Self::Modifiers,
        Self::Material,
        Self::Lighting,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Transform => "Transform",
            Self::Animate => "Keyframes",
            Self::Modifiers => "Modifiers",
            Self::Material => "Material/Vid",
            Self::Lighting => "Lighting",
        }
    }
}

pub enum Studio3DSignal {
    Toast(String),
    /// Opens a 3D object's texture directly in a live-linked 2D Document tab!
    OpenTextureIn2D {
        obj_id: u64,
        obj_name: String,
        texture: Surface,
    },
    SyncLinkedTexturesFrom2D,
    /// Extrudes the currently selected SVG Logo Studio shape straight into a 3D mesh!
    ExtrudeActiveSvgLogo,
    /// Focus/Select 3D editing mode on the unified canvas!
    Select3DLayerInDoc,
    /// Newly added 3D object -> automatically gets a duration stretch on the Unified Timeline!
    ObjectAdded { obj_id: u64, name: String },
    /// Deleted 3D object -> remove its stretch from the Unified Timeline!
    ObjectDeleted(u64),
}

pub struct Studio3DUiState {
    pub inspector_tab: Inspector3DTab,
    pub add_prim: Primitive3D,
    pub proc_tex_kind: ProceduralTexKind,
    pub proc_tex_scale: f32,
    /// Active Blender-style 3D gizmo drag handle (Move / Rotate / Scale) on the unified canvas!
    pub active_gizmo_handle: Option<GizmoHandle>,
    pub gizmo_last_norm: Option<(f32, f32)>,
    pub selected_kf_idx: Option<usize>,
}

impl Default for Studio3DUiState {
    fn default() -> Self {
        Self {
            inspector_tab: Inspector3DTab::Transform,
            add_prim: Primitive3D::Cube,
            proc_tex_kind: ProceduralTexKind::VoronoiCrystals,
            proc_tex_scale: 6.0,
            active_gizmo_handle: None,
            gizmo_last_norm: None,
            selected_kf_idx: None,
        }
    }
}

/// Render the **3D Studio Inspector** either **docked seamlessly inside the app UI** (default!)
/// or as a **movable floating pop-out window** when the user explicitly pops it out!
#[allow(clippy::too_many_arguments)]
pub fn render_studio_3d_floating_window(
    ctx: &Context,
    scene: &mut Scene3D,
    state: &mut Studio3DUiState,
    video_project: &VideoProject,
    layer_list: &[(u64, String)],
    dragging_video_clip: Option<u64>,
    open_flag: &mut bool,
    docked_flag: &mut bool,
    signals: &mut Vec<Studio3DSignal>,
) {
    if !*open_flag || *docked_flag {
        return;
    }
    let mut open = *open_flag;
    let right_dock_edge = (ctx.screen_rect().max.x - 586.0).max(520.0);
    let win_resp = Window::new("3D Studio (Pop-Out)")
        .id(egui::Id::new("tcs_studio3d_overlay_win"))
        .open(&mut open)
        .default_size(vec2(308.0, 490.0))
        .default_pos(egui::pos2(right_dock_edge, 102.0))
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Floating 3D Studio").strong().size(10.5).color(Color32::from_rgb(205, 130, 255)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("Dock Back")
                        .on_hover_text("Snap 3D Studio back into the integrated side panel")
                        .clicked()
                    {
                        *docked_flag = true;
                    }
                });
            });
            ui.separator();
            render_studio_3d_contents(ctx, ui, scene, state, video_project, layer_list, dragging_video_clip, signals);
        });

    if let Some(wr) = win_resp {
        if wr.response.hovered() && !ctx.wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Delete)) {
            if scene.delete_selected_object() {
                signals.push(Studio3DSignal::Toast("Deleted 3D object".into()));
            }
        }
    }
    *open_flag = open;
}

/// Core 3D Studio controls — rendered inside the **integrated right inspector dock** by default
/// (or inside the floating pop-out window when undocked by the user).
#[allow(clippy::too_many_arguments)]
pub fn render_studio_3d_contents(
    ctx: &Context,
    ui: &mut egui::Ui,
    scene: &mut Scene3D,
    state: &mut Studio3DUiState,
    video_project: &VideoProject,
    layer_list: &[(u64, String)],
    dragging_video_clip: Option<u64>,
    signals: &mut Vec<Studio3DSignal>,
) {
    let playhead = video_project.playhead_secs;
    let mut dirty = false;

            // 1. QUICK ADD + GIZMO + PAINT BAR
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
                ComboBox::from_id_salt("s3d_ov_prim")
                    .width(96.0)
                    .selected_text(state.add_prim.name())
                    .show_ui(ui, |ui| {
                        for p in Primitive3D::ALL {
                            ui.selectable_value(&mut state.add_prim, p, p.name());
                        }
                    });
                if ui
                    .add(
                        egui::Button::new(RichText::new("+ Mesh").strong().size(11.0).color(Color32::from_rgb(12, 20, 16)))
                            .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    let oid = scene.add_primitive(state.add_prim);
                    let oname = scene.objects.iter().find(|o| o.id == oid).map(|o| o.name.clone()).unwrap_or_else(|| "3D Object".into());
                    signals.push(Studio3DSignal::ObjectAdded { obj_id: oid, name: oname });
                    signals.push(Studio3DSignal::Select3DLayerInDoc);
                }
                if ui.small_button("+ SVG->3D").on_hover_text("Extrude active SVG Logo shape into 3D!").clicked() {
                    signals.push(Studio3DSignal::ExtrudeActiveSvgLogo);
                }
                if ui.small_button("OBJ In").on_hover_text("Import Wavefront .obj (or drag & drop .obj onto window!)").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("T-CreativeStudio — Import 3D OBJ")
                        .add_filter("Wavefront OBJ", &["obj"])
                        .pick_file()
                    {
                        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Mesh").to_string();
                        match Mesh3D::import_obj(&path) {
                            Ok(mesh) => {
                                let oid = scene.add_custom_mesh(name.clone(), mesh, ColorRgba::WHITE);
                                signals.push(Studio3DSignal::ObjectAdded { obj_id: oid, name: name.clone() });
                                signals.push(Studio3DSignal::Toast(format!("Imported 3D mesh '{name}'!")));
                            }
                            Err(e) => signals.push(Studio3DSignal::Toast(e)),
                        }
                    }
                }
                if ui.small_button("OBJ Out").clicked() {
                    if let Some(obj) = scene.selected_object() {
                        if let Some(path) = rfd::FileDialog::new()
                            .set_title("T-CreativeStudio — Export 3D OBJ")
                            .set_file_name(format!("{}.obj", obj.name.replace(' ', "_")))
                            .add_filter("Wavefront OBJ", &["obj"])
                            .save_file()
                        {
                            match obj.cached_mesh.export_obj(&path) {
                                Ok(b) => signals.push(Studio3DSignal::Toast(format!("Exported OBJ ({:.1} KB)", b as f64 / 1024.0))),
                                Err(e) => signals.push(Studio3DSignal::Toast(e)),
                            }
                        }
                    }
                }
            });

            // Gizmo Mode + Shading + 3D Direct Paint
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 3.0);
                for gm in GizmoMode3D::ALL {
                    if ui
                        .selectable_label(scene.gizmo_mode == gm, RichText::new(gm.name()).size(10.5))
                        .clicked()
                    {
                        scene.gizmo_mode = gm;
                        dirty = true;
                    }
                }
                ui.separator();
                let paint_on = scene.paint_3d_mode;
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(if paint_on { "Paint 3D: ON" } else { "Paint 3D" })
                                .strong()
                                .size(10.5)
                                .color(if paint_on { Color32::from_rgb(12, 20, 16) } else { Color32::from_rgb(255, 205, 80) }),
                        )
                        .fill(if paint_on { Color32::from_rgb(255, 205, 80) } else { Color32::from_rgb(38, 34, 24) }),
                    )
                    .on_hover_text("Paint directly onto 3D surfaces on the main canvas using your active 2D Brush color!")
                    .clicked()
                {
                    scene.paint_3d_mode = !scene.paint_3d_mode;
                    signals.push(Studio3DSignal::Select3DLayerInDoc);
                }
            });

            // Quick Camera & View Options
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                ComboBox::from_id_salt("s3d_ov_shade")
                    .width(96.0)
                    .selected_text(scene.shading.name())
                    .show_ui(ui, |ui| {
                        for s in ShadingMode::ALL {
                            dirty |= ui.selectable_value(&mut scene.shading, s, s.name()).changed();
                        }
                    });
                if ui.small_button("Cam (R)").on_hover_text("Reset viewport work camera back to the actual keyframed camera (R)").clicked() {
                    scene.reset_view_to_actual_camera(playhead);
                    dirty = true;
                }
                if ui.small_button("Front").on_hover_text("Reset camera to standard front view (+Z forward, -Z back) (Ctrl+R)").clicked() {
                    scene.reset_camera_to_standard();
                    dirty = true;
                }
                if ui.small_button("3D Orbit").on_hover_text("Angle viewport work camera into 3D space (press R to snap back!)").clicked() {
                    scene.camera.orthographic = false;
                    scene.camera.yaw_deg = 28.0;
                    scene.camera.pitch_deg = 14.0;
                    scene.camera_view_overridden = true;
                    dirty = true;
                }
                if ui.small_button("Back 180°").on_hover_text("Orbit directly behind the 2D screen to view its custom Back-Side Texture!").clicked() {
                    scene.camera.orthographic = false;
                    scene.camera.yaw_deg = 180.0;
                    scene.camera.pitch_deg = 0.0;
                    scene.camera_view_overridden = true;
                    dirty = true;
                }
                if ui.small_button("Top").clicked() {
                    scene.camera.yaw_deg = 0.0;
                    scene.camera.pitch_deg = 84.0;
                    scene.camera_view_overridden = true;
                    dirty = true;
                }
                dirty |= ui.checkbox(&mut scene.show_grid, "Grid").changed();
                dirty |= ui.checkbox(&mut scene.show_2d_screen_in_3d, "2D Screen").on_hover_text("Show your 2D canvas & video layers inside 3D space (orbit 360° around front & back!)").changed();
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 2.0);
                ui.label(RichText::new("Screen Back:").size(9.8).color(TPX_MINT));
                let back_label = match &scene.screen_back_texture {
                    ScreenBackTexture::SolidColor(_) => "Solid Color".to_string(),
                    ScreenBackTexture::MirrorFront => "Mirror Front".to_string(),
                    ScreenBackTexture::CustomImage(_) => "Custom Image".to_string(),
                    ScreenBackTexture::LiveVideoClip(id) => format!("Video #{id}"),
                    ScreenBackTexture::Live2DLayer(id) => format!("2D Layer #{id}"),
                };
                ComboBox::from_id_salt("s3d_screen_back_tex")
                    .width(106.0)
                    .selected_text(back_label)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(matches!(scene.screen_back_texture, ScreenBackTexture::SolidColor(_)), "Solid Color").clicked() {
                            scene.screen_back_texture = ScreenBackTexture::SolidColor(scene.screen_back_color);
                            dirty = true;
                        }
                        if ui.selectable_label(matches!(scene.screen_back_texture, ScreenBackTexture::MirrorFront), "Mirror Front").clicked() {
                            scene.screen_back_texture = ScreenBackTexture::MirrorFront;
                            dirty = true;
                        }
                        for vc in video_project.clips.iter().filter(|c| !c.is_audio_only() && c.is_3d_object_ref().is_none()) {
                            if ui.selectable_label(matches!(scene.screen_back_texture, ScreenBackTexture::LiveVideoClip(id) if id == vc.id), format!("Video: {}", vc.name)).clicked() {
                                scene.screen_back_texture = ScreenBackTexture::LiveVideoClip(vc.id);
                                dirty = true;
                            }
                        }
                        for (lid, lname) in layer_list {
                            if ui.selectable_label(matches!(scene.screen_back_texture, ScreenBackTexture::Live2DLayer(id) if id == *lid), format!("Layer: {lname}")).clicked() {
                                scene.screen_back_texture = ScreenBackTexture::Live2DLayer(*lid);
                                dirty = true;
                            }
                        }
                    });
                let mut bc = scene.screen_back_color.to_egui();
                if ui.color_edit_button_srgba(&mut bc).on_hover_text("Back-of-screen color").changed() {
                    scene.screen_back_color = ColorRgba::new(bc.r(), bc.g(), bc.b(), 255);
                    if matches!(scene.screen_back_texture, ScreenBackTexture::SolidColor(_)) {
                        scene.screen_back_texture = ScreenBackTexture::SolidColor(scene.screen_back_color);
                    }
                    dirty = true;
                }
                if ui.small_button("Img...").on_hover_text("Load custom image for the BACK of the 2D screen!").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp"])
                        .pick_file()
                    {
                        if let Ok(img) = ImageReader::open(&p).and_then(|r| r.decode().map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))) {
                            scene.screen_back_texture = ScreenBackTexture::CustomImage(Surface::from_rgba_image(img.to_rgba8()));
                            dirty = true;
                        }
                    }
                }
            });
            ui.label(
                RichText::new("On Canvas (3D Focus): LMB Drag Move/Rot/Scale Gizmos · RMB Orbit 360° · Shift+RMB Pan · Auto-Keyframes when >=1 KF!")
                    .weak()
                    .size(9.2),
            );

            ui.separator();

            // 2. SCENE OUTLINER (Also accepts DROPPED VIDEO CLIPS from the Timeline!)
            ui.horizontal(|ui| {
                ui.label(RichText::new("3D Objects").strong().size(11.5).color(TPX_EMERALD));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Sync 2D Tex").clicked() {
                        signals.push(Studio3DSignal::SyncLinkedTexturesFrom2D);
                    }
                    if ui.small_button("Focus 3D Layer").clicked() {
                        signals.push(Studio3DSignal::Select3DLayerInDoc);
                    }
                });
            });

            let mut del_id = None;
            let mut dup_id = None;
            let mut dropped_vid_on: Option<(u64, u64)> = None;

            ScrollArea::vertical()
                .id_salt("s3d_ov_outliner")
                .max_height(104.0)
                .show(ui, |ui| {
                    for obj in &mut scene.objects {
                        let is_sel = scene.selected_obj_id == Some(obj.id);
                        let row = ui.horizontal(|ui| {
                            dirty |= ui.checkbox(&mut obj.visible, "").changed();
                            let tag = match obj.material.texture_source {
                                TextureSource3D::LiveVideoClip(_) => "[VID]",
                                TextureSource3D::Live2DLayer(_) => "[2D]",
                                TextureSource3D::StaticOrPainted => "[TEX]",
                                TextureSource3D::SolidColor => "",
                            };
                            let kf_tag = if obj.keyframes.is_empty() {
                                String::new()
                            } else {
                                format!(" ({}KF)", obj.keyframes.len())
                            };
                            let lbl_resp = ui.selectable_label(
                                is_sel,
                                RichText::new(format!("{} {tag}{kf_tag}", obj.name)).size(11.0),
                            );
                            if lbl_resp.clicked() {
                                scene.selected_obj_id = Some(obj.id);
                                dirty = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.small_button("x").on_hover_text("Delete 3D object (Del / Entf)").clicked() {
                                    del_id = Some(obj.id);
                                }
                                if ui.small_button("Dup").clicked() {
                                    dup_id = Some(obj.id);
                                }
                            });
                            lbl_resp
                        });
                        // Drop target highlight when dragging a video clip from the Timeline over this 3D object!
                        if let Some(vid_cid) = dragging_video_clip {
                            if row.response.hovered() || row.inner.hovered() {
                                ui.painter().rect_stroke(
                                    row.response.rect,
                                    3.0,
                                    egui::Stroke::new(2.0, TPX_EMERALD),
                                    egui::StrokeKind::Inside,
                                );
                                if ctx.input(|i| i.pointer.primary_released()) {
                                    dropped_vid_on = Some((obj.id, vid_cid));
                                }
                            }
                        }
                    }
                });

            if let Some((oid, cid)) = dropped_vid_on {
                if let Some(o) = scene.objects.iter_mut().find(|o| o.id == oid) {
                    o.material.texture_source = TextureSource3D::LiveVideoClip(cid);
                    o.material.base_color = ColorRgba::WHITE;
                    dirty = true;
                    signals.push(Studio3DSignal::Toast(format!("Mapped live video onto '{}'!", o.name)));
                }
            }
            if let Some(id) = del_id {
                scene.objects.retain(|o| o.id != id);
                if scene.selected_obj_id == Some(id) {
                    scene.selected_obj_id = scene.objects.last().map(|o| o.id);
                }
                signals.push(Studio3DSignal::ObjectDeleted(id));
                dirty = true;
            }
            if let Some(id) = dup_id {
                if let Some(orig) = scene.objects.iter().find(|o| o.id == id).cloned() {
                    let nid = scene.next_id;
                    scene.next_id += 1;
                    let mut copy = orig;
                    copy.id = nid;
                    copy.name = format!("{} Copy", copy.name);
                    copy.position.x += 0.9;
                    let cname = copy.name.clone();
                    scene.objects.push(copy);
                    scene.selected_obj_id = Some(nid);
                    signals.push(Studio3DSignal::ObjectAdded { obj_id: nid, name: cname });
                    dirty = true;
                }
            }

            ui.separator();

            // 3. TABBED INSPECTOR (Transform | Keyframes+Curve | Modifiers | Material/Video | Lighting)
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

            let video_clips: Vec<&VideoClip> = video_project.clips.iter().filter(|c| !c.is_audio_only()).collect();

            ScrollArea::vertical().id_salt("s3d_ov_insp").show(ui, |ui| {
                match state.inspector_tab {
                    Inspector3DTab::Lighting => {
                        ui.label(RichText::new("Global Environment Lighting").strong().color(TPX_MINT));
                        dirty |= ui.add(egui::Slider::new(&mut scene.ambient_intensity, 0.0..=1.5).text("Ambient")).changed();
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
                            if ui.small_button("+ Point").clicked() { scene.add_light(LightKind::Point); }
                            if ui.small_button("+ Sun").clicked() { scene.add_light(LightKind::Directional); }
                            if ui.small_button("+ Spot").clicked() { scene.add_light(LightKind::Spot); }
                        });
                        let mut rm_l = None;
                        for (li, l) in scene.lights.iter_mut().enumerate() {
                            ui.group(|ui| {
                                ui.horizontal(|ui| {
                                    dirty |= ui.checkbox(&mut l.enabled, RichText::new(&l.name).strong().size(10.5)).changed();
                                    let mut lc = l.color.to_egui();
                                    if ui.color_edit_button_srgba(&mut lc).changed() {
                                        l.color = ColorRgba::new(lc.r(), lc.g(), lc.b(), 255);
                                        dirty = true;
                                    }
                                    if ui.small_button("x").clicked() { rm_l = Some(li); }
                                });
                                dirty |= ui.add(egui::Slider::new(&mut l.intensity, 0.0..=4.0).text("Power")).changed();
                                if l.kind != LightKind::Directional {
                                    ui.horizontal(|ui| {
                                        dirty |= ui.add(DragValue::new(&mut l.position.x).speed(0.1).prefix("X:")).changed();
                                        dirty |= ui.add(DragValue::new(&mut l.position.y).speed(0.1).prefix("Y:")).changed();
                                        dirty |= ui.add(DragValue::new(&mut l.position.z).speed(0.1).prefix("Z:")).changed();
                                    });
                                } else {
                                    ui.horizontal(|ui| {
                                        dirty |= ui.add(DragValue::new(&mut l.direction.x).speed(0.05).prefix("dX:")).changed();
                                        dirty |= ui.add(DragValue::new(&mut l.direction.y).speed(0.05).prefix("dY:")).changed();
                                        dirty |= ui.add(DragValue::new(&mut l.direction.z).speed(0.05).prefix("dZ:")).changed();
                                    });
                                }
                            });
                        }
                        if let Some(i) = rm_l {
                            scene.lights.remove(i);
                            dirty = true;
                        }
                    }

                    Inspector3DTab::Animate => {
                        let sel_clip_start = scene
                            .selected_obj_id
                            .map(|oid| video_project.clip_start_for_3d_object(oid))
                            .unwrap_or(0.0);
                        let local_t = (playhead - sel_clip_start).max(0.0);
                        ui.label(RichText::new(format!("3D Animation Keyframes @ local {:.2}s (clip +{:.2}s)", local_t, sel_clip_start)).strong().color(TPX_EMERALD));
                        ui.horizontal_wrapped(|ui| {
                            let def_e = scene.default_easing;
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("+ Keyframe Object").strong().size(11.0).color(Color32::from_rgb(12, 20, 16)))
                                        .fill(TPX_EMERALD),
                                )
                                .clicked()
                            {
                                if let Some(obj) = scene.selected_object_mut() {
                                    obj.add_or_update_keyframe(local_t, def_e);
                                    dirty = true;
                                }
                            }
                            if ui.small_button("Spin 360°").on_hover_text("Insert smooth 360° Y-rotation keyframes (sticks to clip!)").clicked() {
                                scene.add_spin_360_preset(local_t, 3.0);
                                dirty = true;
                            }
                            if ui.small_button("Float Bob").on_hover_text("Insert smooth floating bob + tilt keyframes (sticks to clip!)").clicked() {
                                scene.add_float_bob_preset(local_t, 2.5);
                                dirty = true;
                            }
                            if ui.small_button("+ Cam KF").on_hover_text("Keyframe current 3D camera angle at playhead!").clicked() {
                                scene.camera.add_or_update_keyframe(playhead, def_e);
                                scene.camera_view_overridden = false;
                                dirty = true;
                            }
                        });
                        ui.separator();

                        let mut show_default_curve = false;
                        if let Some(obj) = scene.selected_object_mut() {
                            let active_kf = state
                                .selected_kf_idx
                                .filter(|&i| i < obj.keyframes.len())
                                .or_else(|| obj.keyframes.iter().rposition(|k| k.time_secs <= local_t + 0.05));
                            if let Some(ki) = active_kf {
                                ui.label(RichText::new(format!("Curve from KF #{} (+{:.2}s) -> Next:", ki + 1, obj.keyframes[ki].time_secs)).size(10.5));
                                if render_curve_editor(ui, "s3d_kf_curve", &mut obj.keyframes[ki].easing) {
                                    dirty = true;
                                }
                            } else {
                                show_default_curve = true;
                            }

                            if !obj.keyframes.is_empty() {
                                ui.separator();
                                let mut del_k = None;
                                for (i, k) in obj.keyframes.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let sel = state.selected_kf_idx == Some(i);
                                        if ui
                                            .selectable_label(sel, RichText::new(format!("#{}: +{:.2}s · Rot({:.0},{:.0},{:.0}) · {}", i + 1, k.time_secs, k.rotation_deg.x, k.rotation_deg.y, k.rotation_deg.z, k.easing.name())).size(9.8))
                                            .clicked()
                                        {
                                            state.selected_kf_idx = Some(i);
                                        }
                                        if ui.small_button("x").clicked() {
                                            del_k = Some(i);
                                        }
                                    });
                                }
                                if let Some(i) = del_k {
                                    obj.keyframes.remove(i);
                                    dirty = true;
                                }
                            }
                        }
                        if show_default_curve {
                            ui.label(RichText::new("Motion Curve for New 3D Keyframes:").size(10.5).weak());
                            render_curve_editor(ui, "s3d_default_curve", &mut scene.default_easing);
                        } else if scene.selected_object().is_none() {
                            ui.label(RichText::new("Select a 3D object to animate its keyframes.").weak());
                        }
                    }

                    _ => {
                        let def_ease = scene.default_easing;
                        let sel_clip_start = scene
                            .selected_obj_id
                            .map(|oid| video_project.clip_start_for_3d_object(oid))
                            .unwrap_or(0.0);
                        let local_t = (playhead - sel_clip_start).max(0.0);
                        let mut open_tex_req: Option<(u64, String, Surface)> = None;
                        let Some(obj) = scene.selected_object_mut() else {
                            ui.label(RichText::new("Select a 3D object above.").weak());
                            return;
                        };
                        match state.inspector_tab {
                            Inspector3DTab::Transform => {
                                ui.text_edit_singleline(&mut obj.name);
                                let mut tr_changed = false;
                                ui.label(RichText::new("Position (+Z = Front, -Z = Back)").strong().size(11.0));
                                ui.horizontal(|ui| {
                                    tr_changed |= ui.add(DragValue::new(&mut obj.position.x).speed(0.05).prefix("X:")).changed();
                                    tr_changed |= ui.add(DragValue::new(&mut obj.position.y).speed(0.05).prefix("Y:")).changed();
                                    tr_changed |= ui.add(DragValue::new(&mut obj.position.z).speed(0.05).prefix("Z:")).changed();
                                });
                                ui.label(RichText::new("Rotation (deg)").strong().size(11.0));
                                ui.horizontal(|ui| {
                                    tr_changed |= ui.add(DragValue::new(&mut obj.rotation_deg.x).speed(1.0).prefix("X:")).changed();
                                    tr_changed |= ui.add(DragValue::new(&mut obj.rotation_deg.y).speed(1.0).prefix("Y:")).changed();
                                    tr_changed |= ui.add(DragValue::new(&mut obj.rotation_deg.z).speed(1.0).prefix("Z:")).changed();
                                });
                                ui.label(RichText::new("Scale").strong().size(11.0));
                                ui.horizontal(|ui| {
                                    tr_changed |= ui.add(DragValue::new(&mut obj.scale.x).range(0.05..=25.0).speed(0.05).prefix("X:")).changed();
                                    tr_changed |= ui.add(DragValue::new(&mut obj.scale.y).range(0.05..=25.0).speed(0.05).prefix("Y:")).changed();
                                    tr_changed |= ui.add(DragValue::new(&mut obj.scale.z).range(0.05..=25.0).speed(0.05).prefix("Z:")).changed();
                                });
                                if tr_changed {
                                    obj.auto_keyframe_if_animated(local_t, def_ease);
                                    dirty = true;
                                }
                                ui.separator();
                                ui.label(RichText::new(format!("{} verts · {} tris", obj.cached_mesh.vertices.len(), obj.cached_mesh.indices.len())).weak().size(10.0));
                                ui.horizontal(|ui| {
                                    if ui.small_button("Inflate").clicked() {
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
                                ui.horizontal_wrapped(|ui| {
                                    if ui.small_button("+ Subdivide").clicked() { obj.modifiers.push(Modifier3D::Subdivide { levels: 1 }); obj.rebuild_mesh(); dirty = true; }
                                    if ui.small_button("+ Bevel").clicked() { obj.modifiers.push(Modifier3D::Bevel { amount: 0.2 }); obj.rebuild_mesh(); dirty = true; }
                                    if ui.small_button("+ Mirror").clicked() { obj.modifiers.push(Modifier3D::Mirror { axis_x: true, axis_y: false, axis_z: false }); obj.rebuild_mesh(); dirty = true; }
                                    if ui.small_button("+ Array").clicked() { obj.modifiers.push(Modifier3D::Array { count: 3, offset: Vec3::new(1.2, 0.0, 0.0), rot_y_deg: 0.0 }); obj.rebuild_mesh(); dirty = true; }
                                    if ui.small_button("+ Twist").clicked() { obj.modifiers.push(Modifier3D::Twist { angle_deg: 90.0 }); obj.rebuild_mesh(); dirty = true; }
                                    if ui.small_button("+ Bend").clicked() { obj.modifiers.push(Modifier3D::Bend { angle_deg: 60.0 }); obj.rebuild_mesh(); dirty = true; }
                                    if ui.small_button("+ Taper").clicked() { obj.modifiers.push(Modifier3D::Taper { factor: 0.4 }); obj.rebuild_mesh(); dirty = true; }
                                });
                                ui.separator();
                                let mut rm_mod = None;
                                let mut rebuild = false;
                                for (mi, m) in obj.modifiers.iter_mut().enumerate() {
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(m.name()).strong().size(10.5));
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui.small_button("x").clicked() { rm_mod = Some(mi); }
                                            });
                                        });
                                        match m {
                                            Modifier3D::Subdivide { levels } => { rebuild |= ui.add(egui::Slider::new(levels, 1..=2).text("Lv")).changed(); }
                                            Modifier3D::Bevel { amount } => { rebuild |= ui.add(egui::Slider::new(amount, 0.02..=0.45).text("Amt")).changed(); }
                                            Modifier3D::Mirror { axis_x, axis_y, axis_z } => {
                                                ui.horizontal(|ui| {
                                                    rebuild |= ui.checkbox(axis_x, "X").changed();
                                                    rebuild |= ui.checkbox(axis_y, "Y").changed();
                                                    rebuild |= ui.checkbox(axis_z, "Z").changed();
                                                });
                                            }
                                            Modifier3D::Array { count, offset, rot_y_deg } => {
                                                rebuild |= ui.add(egui::Slider::new(count, 1..=10).text("Cnt")).changed();
                                                ui.horizontal(|ui| {
                                                    rebuild |= ui.add(DragValue::new(&mut offset.x).speed(0.05).prefix("dX:")).changed();
                                                    rebuild |= ui.add(DragValue::new(&mut offset.y).speed(0.05).prefix("dY:")).changed();
                                                    rebuild |= ui.add(DragValue::new(&mut offset.z).speed(0.05).prefix("dZ:")).changed();
                                                });
                                                rebuild |= ui.add(egui::Slider::new(rot_y_deg, -180.0..=180.0).text("Rot°")).changed();
                                            }
                                            Modifier3D::Twist { angle_deg } => { rebuild |= ui.add(egui::Slider::new(angle_deg, -360.0..=360.0).text("Twist°")).changed(); }
                                            Modifier3D::Bend { angle_deg } => { rebuild |= ui.add(egui::Slider::new(angle_deg, -180.0..=180.0).text("Bend°")).changed(); }
                                            Modifier3D::Taper { factor } => { rebuild |= ui.add(egui::Slider::new(factor, 0.1..=2.5).text("Top")).changed(); }
                                        }
                                    });
                                }
                                if let Some(i) = rm_mod {
                                    obj.modifiers.remove(i);
                                    rebuild = true;
                                }
                                if rebuild {
                                    obj.rebuild_mesh();
                                    dirty = true;
                                }
                            }

                            Inspector3DTab::Material => {
                                // LIVE TEXTURE SOURCE SELECTOR (Video Clip, 2D Layer, Painted/File, or Solid!)
                                ui.label(RichText::new("Live Texture Binding (Video / 2D / Painted)").strong().color(TPX_EMERALD));
                                let cur_src_lbl = match obj.material.texture_source {
                                    TextureSource3D::SolidColor => "Solid Color".to_string(),
                                    TextureSource3D::StaticOrPainted => "Image / 3D Painted Texture".to_string(),
                                    TextureSource3D::LiveVideoClip(cid) => {
                                        let nm = video_clips.iter().find(|c| c.id == cid).map(|c| c.name.as_str()).unwrap_or("Video");
                                        format!("LIVE VIDEO: {nm}")
                                    }
                                    TextureSource3D::Live2DLayer(lid) => {
                                        let nm = layer_list.iter().find(|(id, _)| *id == lid).map(|(_, n)| n.as_str()).unwrap_or("Layer");
                                        format!("LIVE 2D LAYER: {nm}")
                                    }
                                };
                                ComboBox::from_id_salt("s3d_tex_source")
                                    .width(240.0)
                                    .selected_text(cur_src_lbl)
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(obj.material.texture_source == TextureSource3D::SolidColor, "Solid Color").clicked() {
                                            obj.material.texture_source = TextureSource3D::SolidColor;
                                            dirty = true;
                                        }
                                        if obj.texture.is_some()
                                            && ui.selectable_label(obj.material.texture_source == TextureSource3D::StaticOrPainted, "Image / Painted Texture").clicked()
                                        {
                                            obj.material.texture_source = TextureSource3D::StaticOrPainted;
                                            dirty = true;
                                        }
                                        if !video_clips.is_empty() {
                                            ui.separator();
                                            ui.label(RichText::new("Timeline Videos (Live!)").weak().size(9.5));
                                            for vc in &video_clips {
                                                if ui
                                                    .selectable_label(
                                                        obj.material.texture_source == TextureSource3D::LiveVideoClip(vc.id),
                                                        format!("Video: {}", vc.name),
                                                    )
                                                    .clicked()
                                                {
                                                    obj.material.texture_source = TextureSource3D::LiveVideoClip(vc.id);
                                                    obj.material.base_color = ColorRgba::WHITE;
                                                    dirty = true;
                                                }
                                            }
                                        }
                                        if !layer_list.is_empty() {
                                            ui.separator();
                                            ui.label(RichText::new("2D Layers (Live!)").weak().size(9.5));
                                            for (lid, lname) in layer_list {
                                                if ui
                                                    .selectable_label(
                                                        obj.material.texture_source == TextureSource3D::Live2DLayer(*lid),
                                                        format!("2D Layer: {lname}"),
                                                    )
                                                    .clicked()
                                                {
                                                    obj.material.texture_source = TextureSource3D::Live2DLayer(*lid);
                                                    obj.material.base_color = ColorRgba::WHITE;
                                                    dirty = true;
                                                }
                                            }
                                        }
                                    });

                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    if ui.small_button("Load File...").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .set_title("T-CreativeStudio — Load 3D Texture")
                                            .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp"])
                                            .pick_file()
                                        {
                                            if let Ok(img) = ImageReader::open(&path).and_then(|r| r.decode().map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))) {
                                                let rgba = img.to_rgba8();
                                                obj.texture = Some(Surface::from_rgba_vec(rgba.width(), rgba.height(), rgba.into_raw()));
                                                obj.material.texture_source = TextureSource3D::StaticOrPainted;
                                                obj.material.base_color = ColorRgba::WHITE;
                                                dirty = true;
                                            }
                                        }
                                    }
                                    if ui
                                        .add(egui::Button::new(RichText::new("Edit Texture in 2D").strong().size(10.5).color(Color32::from_rgb(12, 20, 16))).fill(TPX_MINT))
                                        .clicked()
                                    {
                                        let tex = obj.ensure_paint_texture().clone();
                                        open_tex_req = Some((obj.id, obj.name.clone(), tex));
                                        dirty = true;
                                    }
                                });

                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.label("Color:");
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
                                dirty |= ui.add(egui::Slider::new(&mut obj.material.uv_scale, 0.25..=8.0).text("UV Tile")).changed();
                                dirty |= ui.checkbox(&mut obj.material.double_sided, "Double-Sided").changed();

                                ui.group(|ui| {
                                    ui.label(RichText::new("Procedural Texture").strong().size(10.5));
                                    ComboBox::from_id_salt("s3d_ov_proc")
                                        .selected_text(state.proc_tex_kind.name())
                                        .show_ui(ui, |ui| {
                                            for k in ProceduralTexKind::ALL {
                                                ui.selectable_value(&mut state.proc_tex_kind, k, k.name());
                                            }
                                        });
                                    if ui.small_button("Apply Procedural").clicked() {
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
                                        obj.material.texture_source = TextureSource3D::StaticOrPainted;
                                        obj.material.base_color = ColorRgba::WHITE;
                                        dirty = true;
                                    }
                                });
                            }

                            _ => {}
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

            if dirty {
                scene.revision = scene.revision.wrapping_add(1);
            }
}
