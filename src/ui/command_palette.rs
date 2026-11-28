use egui::{vec2, Color32, Context, Key, RichText, ScrollArea, Window};

use crate::app::{AppAction, PaintItApp};
use crate::effects::{procedural::ProceduralTexKind, EffectConfig};
use crate::tools::{LogoShapeKind, ToolId};

use super::{TPX_EMERALD, TPX_MINT};

struct PaletteEntry {
    title: &'static str,
    category: &'static str,
    shortcut: &'static str,
    run: fn(&mut PaintItApp, &mut Vec<AppAction>),
}

const ENTRIES: &[PaletteEntry] = &[
    // Unified Overlay Workspace Toggles (Combine 2D + Video + 3D + Audio freely!)
    PaletteEntry { title: "Toggle 2D Drawing / Sketching Tools Overlay", category: "Workspace", shortcut: "Alt+1", run: |a, _| a.toggle_2d_workspace() },
    PaletteEntry { title: "Toggle Video Timeline & Clip Inspector Overlay", category: "Workspace", shortcut: "Alt+2", run: |a, _| a.toggle_video_overlay() },
    PaletteEntry { title: "Toggle 3D Studio Scene Layer & Inspector Overlay", category: "Workspace", shortcut: "Alt+3", run: |a, _| a.toggle_3d_overlay() },
    PaletteEntry { title: "Toggle Audio Studio Pop-Out (Audacity DSP + Noise Reduction)", category: "Workspace", shortcut: "Alt+4", run: |a, _| a.show_audio_popout = !a.show_audio_popout },
    PaletteEntry { title: "Toggle Master Unified Timeline (2D Anim + 3D KFs + Video)", category: "Timeline", shortcut: "F11", run: |a, _| a.show_timeline_panel = !a.show_timeline_panel },
    PaletteEntry { title: "Timeline: Step 1 Frame Back", category: "Timeline", shortcut: "Left / ,", run: |a, _| a.step_unified_frame(-1) },
    PaletteEntry { title: "Timeline: Step 1 Frame Forward", category: "Timeline", shortcut: "Right / .", run: |a, _| a.step_unified_frame(1) },
    PaletteEntry { title: "2D Animation: Add New Frame", category: "Animation", shortcut: "Alt+N", run: |a, _| a.add_new_2d_anim_frame() },
    PaletteEntry { title: "2D Animation: Duplicate Current/Last Frame", category: "Animation", shortcut: "Alt+D", run: |a, _| a.duplicate_2d_anim_frame() },
    PaletteEntry { title: "Drawing on Video: Create 1-Frame Transparent Drawing Overlay", category: "Timeline", shortcut: "", run: |a, _| a.create_drawing_overlay_at_playhead() },
    PaletteEntry { title: "3D Camera: Reset Viewport to Keyframed Camera", category: "3D", shortcut: "R", run: |a, _| { let ph = a.video_project.playhead_secs; a.scene_3d.reset_view_to_actual_camera(ph); } },
    PaletteEntry { title: "3D Camera: Reset to Standard Front View (+Z Forward)", category: "3D", shortcut: "Ctrl+R", run: |a, _| { a.scene_3d.reset_camera_to_standard(); } },
    PaletteEntry { title: "3D Camera: Orbit Behind 2D Screen (180° Back View)", category: "3D", shortcut: "", run: |a, _| { a.scene_3d.camera.yaw_deg = 180.0; a.scene_3d.camera.pitch_deg = 0.0; a.scene_3d.camera_view_overridden = true; a.scene_3d.revision = a.scene_3d.revision.wrapping_add(1); } },
    PaletteEntry { title: "Toggle SVG Logo Studio Inspector", category: "Studio", shortcut: "F12", run: |a, _| a.show_vector_logo_panel = !a.show_vector_logo_panel },
    PaletteEntry { title: "Open Alternate History Timelines Graph", category: "History", shortcut: "Ctrl+H", run: |_, act| act.push(AppAction::OpenHistoryGraph) },
    // Key Tools
    PaletteEntry { title: "Tool: SVG Logo Creator (Booleans & Spline Bend)", category: "Tools", shortcut: "Y", run: |_, act| act.push(AppAction::SelectTool(ToolId::VectorLogo)) },
    PaletteEntry { title: "Tool: Brush / Sketch Engine (26+ Brushes)", category: "Tools", shortcut: "B", run: |_, act| act.push(AppAction::SelectTool(ToolId::Paintbrush)) },
    PaletteEntry { title: "Tool: Vector Pen (Bezier Curves)", category: "Tools", shortcut: "N", run: |_, act| act.push(AppAction::SelectTool(ToolId::VectorPen)) },
    PaletteEntry { title: "Tool: Paint Bucket (Smart Close-Gap Fill)", category: "Tools", shortcut: "F", run: |_, act| act.push(AppAction::SelectTool(ToolId::PaintBucket)) },
    PaletteEntry { title: "Tool: Line / Fast Spline Curve", category: "Tools", shortcut: "O", run: |_, act| act.push(AppAction::SelectTool(ToolId::LineCurve)) },
    PaletteEntry { title: "Tool: Text Studio", category: "Tools", shortcut: "T", run: |_, act| act.push(AppAction::SelectTool(ToolId::Text)) },
    PaletteEntry { title: "Tool: Mesh Warp Grid", category: "Tools", shortcut: "", run: |_, act| act.push(AppAction::StartMeshWarp) },
    PaletteEntry { title: "Tool: 4-Corner Perspective Transform", category: "Tools", shortcut: "", run: |_, act| act.push(AppAction::StartPerspectiveTransform) },
    // Quick Procedural Textures (2D Layer Generator!)
    PaletteEntry { title: "Generate Procedural Texture: Perlin Clouds", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::PerlinClouds)) },
    PaletteEntry { title: "Generate Procedural Texture: Voronoi Crystals", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::VoronoiCrystals)) },
    PaletteEntry { title: "Generate Procedural Texture: Brushed Metal", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::BrushedMetal)) },
    PaletteEntry { title: "Generate Procedural Texture: Natural Wood Grain", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::WoodGrain)) },
    PaletteEntry { title: "Generate Procedural Texture: Artist Paper / Canvas", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::PaperCanvas)) },
    PaletteEntry { title: "Generate Procedural Texture: Sci-Fi Hex Grid", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::HexGrid)) },
    PaletteEntry { title: "Generate Procedural Texture: Deep Space Starfield", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::Starfield)) },
    PaletteEntry { title: "Generate Procedural Texture: Polished Marble", category: "Texture", shortcut: "", run: |_, act| act.push(AppAction::GenerateProceduralLayer(ProceduralTexKind::MarbleVeins)) },
    // SVG Logo Quick Shapes
    PaletteEntry { title: "Add SVG Logo Shape: Bendable Arrow", category: "SVG Logo", shortcut: "", run: |_, act| act.push(AppAction::AddVectorLogoShape(LogoShapeKind::Arrow)) },
    PaletteEntry { title: "Add SVG Logo Shape: 5-Point Star", category: "SVG Logo", shortcut: "", run: |_, act| act.push(AppAction::AddVectorLogoShape(LogoShapeKind::Star5)) },
    PaletteEntry { title: "Add SVG Logo Shape: Shield Crest", category: "SVG Logo", shortcut: "", run: |_, act| act.push(AppAction::AddVectorLogoShape(LogoShapeKind::Shield)) },
    PaletteEntry { title: "Export Infinitely Scalable Vector Logo (.SVG)", category: "Export", shortcut: "", run: |_, act| act.push(AppAction::ExportSvgVector) },
    // Effects & Actions
    PaletteEntry { title: "Effect: Gaussian Blur", category: "Effects", shortcut: "", run: |_, act| act.push(AppAction::OpenEffect(EffectConfig::GaussianBlur { radius: 8.0 })) },
    PaletteEntry { title: "Effect: Cinematic Bloom Glow", category: "Effects", shortcut: "", run: |_, act| act.push(AppAction::OpenEffect(EffectConfig::CinematicBloom { threshold: 185.0, intensity: 1.2, anamorphic_streak: 0.4 })) },
    PaletteEntry { title: "Effect: Glitch / VHS RGB Split", category: "Effects", shortcut: "", run: |_, act| act.push(AppAction::OpenEffect(EffectConfig::GlitchVhs { intensity: 0.55, slice_count: 14, rgb_shift: 12.0, seed: 7 })) },
    PaletteEntry { title: "Effect: Oil Paint Stylize", category: "Effects", shortcut: "", run: |_, act| act.push(AppAction::OpenEffect(EffectConfig::OilPainting { brush_size: 4, coarseness: 20 })) },
    PaletteEntry { title: "Quick Remove Background (Auto Transparency)", category: "Image", shortcut: "", run: |_, act| act.push(AppAction::QuickRemoveBackground) },
    PaletteEntry { title: "New Image Document...", category: "File", shortcut: "Ctrl+N", run: |_, act| act.push(AppAction::OpenNewDialog) },
    PaletteEntry { title: "Export Unified Video (Native H.264 MP4 + Audio / AVI / GIF)...", category: "Export", shortcut: "", run: |_, act| act.push(AppAction::ExportUnifiedVideo) },
    PaletteEntry { title: "Smart Export (PNG / JPG / WebP / SVG / TCS)...", category: "Export", shortcut: "", run: |_, act| act.push(AppAction::OpenExportDialog) },
    PaletteEntry { title: "Open Timelapse Player & GIF Export...", category: "Animation", shortcut: "", run: |_, act| act.push(AppAction::OpenTimelapseDialog) },
];

pub fn render_command_palette(ctx: &Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    if !app.show_command_palette {
        return;
    }

    let mut close = false;
    let mut run_idx: Option<usize> = None;

    let esc = ctx.input(|i| i.key_pressed(Key::Escape));
    let enter = ctx.input(|i| i.key_pressed(Key::Enter));
    if esc {
        app.show_command_palette = false;
        return;
    }

    Window::new("Command Palette (Ctrl+K)")
        .id(egui::Id::new("tcs_cmd_palette"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, vec2(0.0, 74.0))
        .fixed_size(vec2(520.0, 340.0))
        .show(ctx, |ui| {
            let te = ui.add_sized(
                vec2(500.0, 26.0),
                egui::TextEdit::singleline(&mut app.command_palette_query)
                    .hint_text("Type to search Studios, Tools, Audio/Video/3D, Procedural Textures, Effects..."),
            );
            te.request_focus();

            ui.separator();

            let q = app.command_palette_query.trim().to_ascii_lowercase();
            let matches: Vec<(usize, &PaletteEntry)> = ENTRIES
                .iter()
                .enumerate()
                .filter(|(_, e)| {
                    if q.is_empty() {
                        true
                    } else {
                        let hay = format!("{} {}", e.title, e.category).to_ascii_lowercase();
                        q.split_whitespace().all(|tok| hay.contains(tok))
                    }
                })
                .collect();

            if enter && !matches.is_empty() {
                run_idx = Some(matches[0].0);
                close = true;
            }

            ScrollArea::vertical().max_height(275.0).show(ui, |ui| {
                for (i, (orig_idx, entry)) in matches.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("[{}]", entry.category))
                                .monospace()
                                .size(10.0)
                                .color(if i == 0 { TPX_EMERALD } else { TPX_MINT }),
                        );
                        if ui
                            .selectable_label(i == 0, RichText::new(entry.title).size(12.0))
                            .clicked()
                        {
                            run_idx = Some(*orig_idx);
                            close = true;
                        }
                        if !entry.shortcut.is_empty() {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(RichText::new(entry.shortcut).weak().monospace().size(10.0).color(Color32::GRAY));
                            });
                        }
                    });
                }
                if matches.is_empty() {
                    ui.label(RichText::new("No matching commands.").weak());
                }
            });
        });

    if let Some(idx) = run_idx {
        (ENTRIES[idx].run)(app, actions);
    }
    if close {
        app.show_command_palette = false;
        app.command_palette_query.clear();
    }
}
