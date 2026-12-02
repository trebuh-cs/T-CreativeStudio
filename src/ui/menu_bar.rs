use egui::{vec2, Align, Color32, ComboBox, Layout, RichText, Stroke, Ui};

use crate::app::{AppAction, PaintItApp};
use crate::effects::{procedural::ProceduralTexKind, CurveChannel, DitherMode, EffectConfig};
use crate::engine::{AlignKind, ColorRgba, SelectionCombineMode};
use crate::tools::{
    text::system_fonts, BooleanOp, BrushPreset, DashStyle, FillPattern, FloodMode, GradientKind,
    GradientMode, GradientRepeat, LiquifyMode, LogoShapeKind, PickerAfterClick, PickerSampleMode,
    RecolorSamplingMode, SelectionConstraint, ShapeDrawMode, ShapeKind, SymmetryMode, TextAlign,
    ToolId, TransformSampling, VectorEditMode,
};

use super::{TPX_EMERALD, TPX_MINT};

pub fn render_top_bars(ctx: &egui::Context, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    egui::TopBottomPanel::top("paintit_top_stack")
        .frame(egui::Frame::side_top_panel(&ctx.style()).inner_margin(egui::Margin::symmetric(6, 3)))
        .show(ctx, |ui| {
            render_menu_bar(ui, app, actions);
            ui.add_space(2.0);
            ui.separator();
            render_document_strip(ui, app, actions);
            if app.show_2d_workspace {
                ui.separator();
                render_tool_options_bar(ui, app, actions);
            }
        });
}

fn render_menu_bar(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    egui::menu::bar(ui, |ui| {
        if let Some(tex) = &app.tpx_logo_tex {
            ui.image((tex.id(), vec2(28.0, 28.0)));
        }
        ui.label(
            RichText::new("T-CreativeStudio")
                .strong()
                .size(15.0)
                .color(if app.config.dark_mode {
                    TPX_EMERALD
                } else {
                    Color32::from_rgb(12, 145, 70)
                }),
        );
        ui.separator();

        // FILE
        ui.menu_button("File", |ui| {
            if ui.button("New...   (Ctrl+N)").clicked() {
                actions.push(AppAction::OpenNewDialog);
                ui.close_menu();
            }
            if ui.button("Open (PNG/JPG/WebP/PSD/SVG/TCS/PIT)...   (Ctrl+O)").clicked() {
                actions.push(AppAction::OpenFileDialog);
                ui.close_menu();
            }
            ui.menu_button("Open Recent", |ui| {
                if app.config.recent_files.is_empty() {
                    ui.label(RichText::new("(No recent files)").weak());
                } else {
                    let recents = app.config.recent_files.clone();
                    for path in recents {
                        let label = path.file_name().and_then(|s| s.to_str()).unwrap_or("File");
                        if ui.button(label).on_hover_text(path.display().to_string()).clicked() {
                            actions.push(AppAction::OpenFilePath(path));
                            ui.close_menu();
                        }
                    }
                }
            });
            ui.separator();
            if ui.button("Save   (Ctrl+S)").clicked() {
                actions.push(AppAction::Save);
                ui.close_menu();
            }
            if ui.button("Save As...   (Ctrl+Shift+S)").clicked() {
                actions.push(AppAction::SaveAs);
                ui.close_menu();
            }
            if ui.button("Smart Export Image (PNG / JPG / WebP / SVG)...").clicked() {
                actions.push(AppAction::OpenExportDialog);
                ui.close_menu();
            }
            if ui
                .button(RichText::new("Export Video (MP4 / AVI / GIF)...").strong().color(TPX_EMERALD))
                .clicked()
            {
                actions.push(AppAction::ExportUnifiedVideo);
                ui.close_menu();
            }
            if ui.button("Export SVG Vector Logo (.svg)...").clicked() {
                actions.push(AppAction::ExportSvgVector);
                ui.close_menu();
            }
            if ui.button("Timelapse Player & GIF Export...").clicked() {
                actions.push(AppAction::OpenTimelapseDialog);
                ui.close_menu();
            }
            ui.menu_button("Export Animation", |ui| {
                if ui.button("Export Animated GIF...").clicked() {
                    actions.push(AppAction::ExportAnimationGif);
                    ui.close_menu();
                }
                if ui.button("Export Game Sprite Sheet PNG...").clicked() {
                    actions.push(AppAction::OpenSpriteSheetDialog);
                    ui.close_menu();
                }
                if ui.button("Export PNG Frame Sequence...").clicked() {
                    actions.push(AppAction::ExportAnimationPngSeq);
                    ui.close_menu();
                }
            });
            ui.separator();
            if ui.button("Load Custom Brush Tip PNG...").clicked() {
                actions.push(AppAction::LoadCustomBrushTip);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Close Tab   (Ctrl+W)").clicked() {
                actions.push(AppAction::CloseActiveDoc);
                ui.close_menu();
            }
            if ui.button("Exit").clicked() {
                actions.push(AppAction::Exit);
                ui.close_menu();
            }
        });

        // EDIT
        ui.menu_button("Edit", |ui| {
            let can_undo = app.active_doc().map(|d| d.history.can_undo()).unwrap_or(false);
            let can_redo = app.active_doc().map(|d| d.history.can_redo()).unwrap_or(false);
            let has_sel = app.active_doc().map(|d| d.selection.is_active()).unwrap_or(false);
            if ui.add_enabled(can_undo, egui::Button::new("Undo   (Ctrl+Z)")).clicked() {
                actions.push(AppAction::Undo);
                ui.close_menu();
            }
            if ui.add_enabled(can_redo, egui::Button::new("Redo   (Ctrl+Y)")).clicked() {
                actions.push(AppAction::Redo);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Cut   (Ctrl+X)").clicked() {
                actions.push(AppAction::Cut);
                ui.close_menu();
            }
            if ui.button("Copy   (Ctrl+C)").clicked() {
                actions.push(AppAction::Copy);
                ui.close_menu();
            }
            if ui.button("Copy Merged   (Ctrl+Shift+C)").clicked() {
                actions.push(AppAction::CopyMerged);
                ui.close_menu();
            }
            if ui.button("Paste   (Ctrl+V)").clicked() {
                actions.push(AppAction::Paste);
                ui.close_menu();
            }
            if ui.button("Paste into New Layer   (Ctrl+Shift+V)").clicked() {
                actions.push(AppAction::PasteNewLayer);
                ui.close_menu();
            }
            if ui.button("Paste into New Image   (Ctrl+Alt+V)").clicked() {
                actions.push(AppAction::PasteNewImage);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Erase Selection   (Del)").clicked() {
                actions.push(AppAction::EraseSelection);
                ui.close_menu();
            }
            if ui.button("Fill Selection   (Backspace)").clicked() {
                actions.push(AppAction::FillSelection);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new("Content-Aware Fill Selection"))
                .clicked()
            {
                actions.push(AppAction::ContentAwareFillSelection);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Select All   (Ctrl+A)").clicked() {
                actions.push(AppAction::SelectAll);
                ui.close_menu();
            }
            if ui.button("Deselect   (Ctrl+D)").clicked() {
                actions.push(AppAction::Deselect);
                ui.close_menu();
            }
            if ui.button("Invert Selection   (Ctrl+I)").clicked() {
                actions.push(AppAction::InvertSelection);
                ui.close_menu();
            }
            if ui
                .add_enabled(has_sel, egui::Button::new("Refine Selection (Feather / Expand / Smooth)..."))
                .clicked()
            {
                actions.push(AppAction::OpenRefineSelectionDialog);
                ui.close_menu();
            }
            if ui.button("Color Range Selection...").clicked() {
                actions.push(AppAction::OpenColorRangeDialog);
                ui.close_menu();
            }
            let qmask = app.active_doc().map(|d| d.quick_mask_mode).unwrap_or(false);
            if ui
                .button(if qmask { "Exit Quick Mask Mode   (Shift+Q)" } else { "Quick Mask Selection Paint   (Shift+Q)" })
                .clicked()
            {
                actions.push(AppAction::ToggleQuickMask);
                ui.close_menu();
            }
        });

        // VIEW
        ui.menu_button("View", |ui| {
            if ui.button("Zoom In   (Ctrl++)").clicked() {
                actions.push(AppAction::ZoomIn);
                ui.close_menu();
            }
            if ui.button("Zoom Out   (Ctrl+-)").clicked() {
                actions.push(AppAction::ZoomOut);
                ui.close_menu();
            }
            if ui.button("Zoom to Window   (Ctrl+B)").clicked() {
                actions.push(AppAction::ZoomFit);
                ui.close_menu();
            }
            if ui.button("Actual Size 100%   (Ctrl+0)").clicked() {
                actions.push(AppAction::Zoom100);
                ui.close_menu();
            }
            ui.separator();
            if ui.checkbox(&mut app.config.show_pixel_grid, "Pixel Grid (>= 400% zoom)").changed() {
                app.config.save();
            }
            if ui.checkbox(&mut app.config.show_rulers, "Rulers (Drag from rulers to add Guides!)").changed() {
                app.config.save();
            }
            if let Some(doc) = app.active_doc_mut() {
                ui.checkbox(&mut doc.show_guides, "Show Guides");
                ui.checkbox(&mut doc.snap_to_guides, "Snap to Guides & Center");
                ui.separator();
                ui.checkbox(&mut doc.seamless_tile_mode, "Seamless Tile / Wrap-Around Mode (3x3)");
            }
            if ui.button("Clear All Guides").clicked() {
                actions.push(AppAction::ClearGuides);
                ui.close_menu();
            }
            ui.separator();
            if ui.checkbox(&mut app.config.dark_mode, "Dark Theme (TPX Obsidian)").changed() {
                super::apply_theme(ui.ctx(), app.config.dark_mode);
                app.config.save();
            }
        });

        // IMAGE
        ui.menu_button("Image", |ui| {
            let has_sel = app.active_doc().map(|d| d.selection.is_active()).unwrap_or(false);
            if ui.add_enabled(has_sel, egui::Button::new("Crop to Selection   (Ctrl+Shift+X)")).clicked() {
                actions.push(AppAction::CropToSelection);
                ui.close_menu();
            }
            if ui.button("Resize...   (Ctrl+R)").clicked() {
                actions.push(AppAction::OpenResizeDialog);
                ui.close_menu();
            }
            if ui.button("Canvas Size...   (Ctrl+Shift+R)").clicked() {
                actions.push(AppAction::OpenCanvasSizeDialog);
                ui.close_menu();
            }
            if ui.button("Perspective / 4-Corner Transform   (V)").clicked() {
                actions.push(AppAction::StartPerspectiveTransform);
                ui.close_menu();
            }
            if ui.button("Mesh Warp (3x3 / 4x4 Grid)   (D)").clicked() {
                actions.push(AppAction::StartMeshWarp);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("One-Click Remove Background").clicked() {
                actions.push(AppAction::QuickRemoveBackground);
                ui.close_menu();
            }
            if ui.button("Remove Background (Interactive Cutout)...").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::RemoveBackground {
                    tolerance: 18.0,
                    edge_softness: 1.0,
                }));
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Flip Horizontal").clicked() {
                actions.push(AppAction::FlipHorizontal);
                ui.close_menu();
            }
            if ui.button("Flip Vertical").clicked() {
                actions.push(AppAction::FlipVertical);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Rotate 90° Clockwise").clicked() {
                actions.push(AppAction::Rotate90Cw);
                ui.close_menu();
            }
            if ui.button("Rotate 90° Counter-Clockwise").clicked() {
                actions.push(AppAction::Rotate90Ccw);
                ui.close_menu();
            }
            if ui.button("Rotate 180°").clicked() {
                actions.push(AppAction::Rotate180);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Flatten   (Ctrl+Shift+F)").clicked() {
                actions.push(AppAction::Flatten);
                ui.close_menu();
            }
        });

        // LAYERS
        ui.menu_button("Layers", |ui| {
            let has_mask = app.active_doc().map(|d| d.active_layer_ref().mask.is_some()).unwrap_or(false);
            let is_smart = app.active_doc().map(|d| d.active_layer_ref().is_smart()).unwrap_or(false);
            if ui.button("Add New Layer   (Ctrl+Shift+N)").clicked() {
                actions.push(AppAction::AddLayer);
                ui.close_menu();
            }
            if ui.button("Add Layer Group / Folder   (Ctrl+G)").clicked() {
                actions.push(AppAction::AddGroup);
                ui.close_menu();
            }
            ui.menu_button("Add Adjustment Layer (Non-Destructive)", |ui| {
                if ui.button("Brightness / Contrast").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::BrightnessContrast { brightness: 10.0, contrast: 15.0 }));
                    ui.close_menu();
                }
                if ui.button("Hue / Saturation").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::HueSaturation { hue: 0.0, saturation: 120.0, lightness: 0.0 }));
                    ui.close_menu();
                }
                if ui.button("Curves").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::Curves {
                        points: vec![[0.0, 0.0], [0.5, 0.55], [1.0, 1.0]],
                        channel: CurveChannel::Rgb,
                    }));
                    ui.close_menu();
                }
                if ui.button("Levels").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::Levels {
                        in_black: 10, in_white: 245, gamma: 1.0, out_black: 0, out_white: 255,
                    }));
                    ui.close_menu();
                }
                if ui.button("Color Balance").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::ColorBalance {
                        shadows: [0.0; 3], midtones: [8.0, 0.0, -8.0], highlights: [0.0; 3],
                    }));
                    ui.close_menu();
                }
                if ui.button("Shadows / Highlights").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::ShadowsHighlights {
                        shadows_lift: 25.0, highlights_recover: 20.0,
                    }));
                    ui.close_menu();
                }
                if ui.button("Selective Color").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::SelectiveColor {
                        target_hue: 0.0, hue_shift: 15.0, sat_shift: 20.0, light_shift: 0.0,
                    }));
                    ui.close_menu();
                }
                if ui.button("Gradient Map").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::GradientMap {
                        dark: ColorRgba::from_rgb(16, 18, 42),
                        mid: ColorRgba::TPX_EMERALD,
                        light: ColorRgba::from_rgb(245, 250, 232),
                    }));
                    ui.close_menu();
                }
                if ui.button("Black & White").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::BlackAndWhite));
                    ui.close_menu();
                }
                if ui.button("Invert Colors").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::InvertColors));
                    ui.close_menu();
                }
                if ui.button("Sepia").clicked() {
                    actions.push(AppAction::AddAdjustmentLayer(EffectConfig::Sepia));
                    ui.close_menu();
                }
            });
            if ui.button("Delete Layer   (Ctrl+Shift+Del)").clicked() {
                actions.push(AppAction::DeleteLayer);
                ui.close_menu();
            }
            if ui.button("Duplicate Layer   (Ctrl+Shift+D)").clicked() {
                actions.push(AppAction::DuplicateLayer);
                ui.close_menu();
            }
            if ui.button("Merge Layer Down   (Ctrl+M)").clicked() {
                actions.push(AppAction::MergeLayerDown);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Layer Styles (Drop Shadow / Glow / Stroke / Bevel)...").clicked() {
                actions.push(AppAction::OpenLayerStylesDialog);
                ui.close_menu();
            }
            ui.menu_button("Layer Mask", |ui| {
                if ui.button("Add Mask (Reveal All — White)").clicked() {
                    actions.push(AppAction::AddLayerMask(true));
                    ui.close_menu();
                }
                if ui.button("Add Mask (Hide All — Black)").clicked() {
                    actions.push(AppAction::AddLayerMask(false));
                    ui.close_menu();
                }
                if ui.add_enabled(has_mask, egui::Button::new("Invert Mask")).clicked() {
                    actions.push(AppAction::InvertLayerMask);
                    ui.close_menu();
                }
                if ui.add_enabled(has_mask, egui::Button::new("Apply (Bake) Mask")).clicked() {
                    actions.push(AppAction::ApplyLayerMask);
                    ui.close_menu();
                }
                if ui.add_enabled(has_mask, egui::Button::new("Delete Mask")).clicked() {
                    actions.push(AppAction::DeleteLayerMask);
                    ui.close_menu();
                }
            });
            if ui.button("Toggle Clipping Mask (Clip to Layer Below)").clicked() {
                actions.push(AppAction::ToggleClipMask);
                ui.close_menu();
            }
            if ui.add_enabled(is_smart, egui::Button::new("Rasterize Smart Layer")).clicked() {
                actions.push(AppAction::RasterizeLayer);
                ui.close_menu();
            }
            ui.separator();
            ui.menu_button("Align Layer on Canvas", |ui| {
                if ui.button("Align Left").clicked() {
                    actions.push(AppAction::AlignLayer(AlignKind::Left));
                    ui.close_menu();
                }
                if ui.button("Center Horizontally").clicked() {
                    actions.push(AppAction::AlignLayer(AlignKind::CenterH));
                    ui.close_menu();
                }
                if ui.button("Align Right").clicked() {
                    actions.push(AppAction::AlignLayer(AlignKind::Right));
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Align Top").clicked() {
                    actions.push(AppAction::AlignLayer(AlignKind::Top));
                    ui.close_menu();
                }
                if ui.button("Center Vertically").clicked() {
                    actions.push(AppAction::AlignLayer(AlignKind::CenterV));
                    ui.close_menu();
                }
                if ui.button("Align Bottom").clicked() {
                    actions.push(AppAction::AlignLayer(AlignKind::Bottom));
                    ui.close_menu();
                }
            });
            ui.separator();
            if ui.button("Import From File...").clicked() {
                actions.push(AppAction::ImportLayerFromFile);
                ui.close_menu();
            }
            if ui.button("Flip Layer Horizontal").clicked() {
                actions.push(AppAction::FlipLayerHorizontal);
                ui.close_menu();
            }
            if ui.button("Flip Layer Vertical").clicked() {
                actions.push(AppAction::FlipLayerVertical);
                ui.close_menu();
            }
            if ui.button("Layer Properties...   (F4)").clicked() {
                actions.push(AppAction::OpenLayerProperties);
                ui.close_menu();
            }
        });

        // ADJUSTMENTS
        ui.menu_button("Adjustments", |ui| {
            if ui.button("Auto-Level   (Ctrl+Shift+L)").clicked() {
                actions.push(AppAction::QuickAutoLevel);
                ui.close_menu();
            }
            if ui.button("Black and White   (Ctrl+Shift+G)").clicked() {
                actions.push(AppAction::QuickBlackAndWhite);
                ui.close_menu();
            }
            if ui.button("Brightness / Contrast...   (Ctrl+Shift+T)").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::BrightnessContrast {
                    brightness: 0.0,
                    contrast: 0.0,
                }));
                ui.close_menu();
            }
            if ui.button("Curves...   (Ctrl+Shift+M)").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::Curves {
                    points: vec![[0.0, 0.0], [0.5, 0.5], [1.0, 1.0]],
                    channel: CurveChannel::Rgb,
                }));
                ui.close_menu();
            }
            if ui.button("Hue / Saturation...   (Ctrl+Shift+U)").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::HueSaturation {
                    hue: 0.0,
                    saturation: 100.0,
                    lightness: 0.0,
                }));
                ui.close_menu();
            }
            if ui.button("Invert Colors   (Ctrl+Shift+I)").clicked() {
                actions.push(AppAction::QuickInvertColors);
                ui.close_menu();
            }
            if ui.button("Levels...   (Ctrl+L)").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::Levels {
                    in_black: 0,
                    in_white: 255,
                    gamma: 1.0,
                    out_black: 0,
                    out_white: 255,
                }));
                ui.close_menu();
            }
            if ui.button("Posterize...   (Ctrl+Shift+P)").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::Posterize { levels: 4 }));
                ui.close_menu();
            }
            if ui.button("Sepia   (Ctrl+Shift+E)").clicked() {
                actions.push(AppAction::QuickSepia);
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Temperature / Tint...").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::TemperatureTint {
                    temperature: 0.0,
                    tint: 0.0,
                }));
                ui.close_menu();
            }
            if ui.button("Color Balance (Shadows / Mid / Highlights)...").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::ColorBalance {
                    shadows: [0.0; 3],
                    midtones: [0.0; 3],
                    highlights: [0.0; 3],
                }));
                ui.close_menu();
            }
            if ui.button("Shadows / Highlights Recovery...").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::ShadowsHighlights {
                    shadows_lift: 25.0,
                    highlights_recover: 20.0,
                }));
                ui.close_menu();
            }
            if ui.button("Selective Color (Per-Hue)...").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::SelectiveColor {
                    target_hue: 0.0,
                    hue_shift: 0.0,
                    sat_shift: 20.0,
                    light_shift: 0.0,
                }));
                ui.close_menu();
            }
            if ui.button("Gradient Map...").clicked() {
                actions.push(AppAction::OpenEffect(EffectConfig::GradientMap {
                    dark: ColorRgba::from_rgb(16, 18, 42),
                    mid: ColorRgba::TPX_EMERALD,
                    light: ColorRgba::from_rgb(245, 250, 232),
                }));
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Extract Dominant Palette from Image").clicked() {
                actions.push(AppAction::ExtractImagePalette);
                ui.close_menu();
            }
        });

        // EFFECTS
        ui.menu_button("Effects", |ui| {
            if let Some(last) = app.last_effect.clone() {
                if ui.button(format!("Repeat {}   (Ctrl+F)", last.name())).clicked() {
                    actions.push(AppAction::RepeatLastEffect);
                    ui.close_menu();
                }
                ui.separator();
            }
            ui.menu_button("Blurs", |ui| {
                if ui.button("Gaussian Blur...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::GaussianBlur { radius: 4.0 }));
                    ui.close_menu();
                }
                if ui.button("Box Blur...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::BoxBlur { radius: 3 }));
                    ui.close_menu();
                }
                if ui.button("Motion Blur...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::MotionBlur { angle: 25.0, distance: 12 }));
                    ui.close_menu();
                }
                if ui.button("Radial Blur...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::RadialBlur { angle: 8.0 }));
                    ui.close_menu();
                }
                if ui.button("Zoom Blur...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::ZoomBlur { amount: 25.0 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Noise", |ui| {
                if ui.button("Add Noise...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::AddNoise {
                        intensity: 30.0,
                        saturation: 100.0,
                        coverage: 100.0,
                        seed: 1337,
                    }));
                    ui.close_menu();
                }
                if ui.button("Median...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Median { radius: 2, percentile: 50.0 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Photo", |ui| {
                if ui.button("Remove Background (Smart Cutout)...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::RemoveBackground {
                        tolerance: 18.0,
                        edge_softness: 1.0,
                    }));
                    ui.close_menu();
                }
                if ui.button("Sharpen...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Sharpen { amount: 6.0 }));
                    ui.close_menu();
                }
                if ui.button("Glow...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Glow {
                        radius: 6.0,
                        brightness: 10.0,
                        contrast: 10.0,
                    }));
                    ui.close_menu();
                }
                if ui.button("Vignette...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Vignette { radius: 0.75, density: 0.65 }));
                    ui.close_menu();
                }
                if ui.button("Cinematic Bloom & Anamorphic Streaks...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::CinematicBloom {
                        threshold: 175.0,
                        intensity: 0.85,
                        anamorphic_streak: 24.0,
                    }));
                    ui.close_menu();
                }
                if ui.button("Vintage 35mm Film Look...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::VintageFilm {
                        grain: 24.0,
                        fade: 0.22,
                        warmth: 0.3,
                        seed: 1994,
                    }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Stylize & Retro", |ui| {
                if ui.button("Chromatic Aberration (RGB Split)...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::ChromaticAberration {
                        strength: 8.0,
                        radial: true,
                    }));
                    ui.close_menu();
                }
                if ui.button("Glitch / VHS RGB Split...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::GlitchVhs {
                        intensity: 0.55,
                        slice_count: 14,
                        rgb_shift: 7.0,
                        seed: 2077,
                    }));
                    ui.close_menu();
                }
                if ui.button("Comic Halftone Screen...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::ComicHalftone {
                        dot_size: 7.0,
                        angle: 30.0,
                        color_mode: true,
                    }));
                    ui.close_menu();
                }
                if ui.button("CRT Monitor / Retro Scanlines...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::CrtScanlines {
                        line_spacing: 3,
                        darkness: 0.45,
                        curvature: 0.18,
                    }));
                    ui.close_menu();
                }
                if ui.button("Retro Dithering (Bayer 4x4 / Floyd-Steinberg)...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::RetroDither {
                        levels: 4,
                        mode: DitherMode::Bayer4x4,
                    }));
                    ui.close_menu();
                }
                if ui.button("Duotone Colorizer...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Duotone {
                        shadow: ColorRgba::from_rgb(20, 24, 58),
                        highlight: ColorRgba::TPX_EMERALD,
                        contrast: 1.15,
                    }));
                    ui.close_menu();
                }
                if ui.button("Pixel Sort Glitch...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::PixelSort {
                        low_thresh: 0.25,
                        high_thresh: 0.85,
                        vertical: false,
                    }));
                    ui.close_menu();
                }
                if ui.button("Kuwahara Painterly...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Kuwahara { radius: 4 }));
                    ui.close_menu();
                }
                if ui.button("Stained Glass (Voronoi Mosaic)...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::StainedGlass {
                        cell_size: 28,
                        border_width: 1.6,
                        seed: 42,
                    }));
                    ui.close_menu();
                }
                if ui.button("ASCII / Matrix Block Art...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::AsciiMatrix {
                        cell_size: 8,
                        green_matrix: true,
                    }));
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Edge Detect...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::EdgeDetect { angle: 45.0 }));
                    ui.close_menu();
                }
                if ui.button("Emboss...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Emboss { angle: 45.0 }));
                    ui.close_menu();
                }
                if ui.button("Outline...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Outline { thickness: 3, intensity: 50.0 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Distort", |ui| {
                if ui.button("Kaleidoscope Mirror...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Kaleidoscope {
                        segments: 8,
                        rotation: 0.0,
                    }));
                    ui.close_menu();
                }
                if ui.button("Wave / Water Ripple...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::WaveRipple {
                        amplitude: 10.0,
                        wavelength: 48.0,
                        phase: 0.0,
                    }));
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Pixelate...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Pixelate { cell_size: 8 }));
                    ui.close_menu();
                }
                if ui.button("Bulge / Pinch...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Bulge { amount: 45.0 }));
                    ui.close_menu();
                }
                if ui.button("Twist...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Twist { amount: 60.0, size: 1.0 }));
                    ui.close_menu();
                }
                if ui.button("Frosted Glass...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::FrostedGlass { scatter: 4, seed: 42 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Artistic", |ui| {
                if ui.button("Oil Painting...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::OilPainting { brush_size: 3, coarseness: 16 }));
                    ui.close_menu();
                }
                if ui.button("Pencil Sketch...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::PencilSketch { tip_size: 4, range: 0.0 }));
                    ui.close_menu();
                }
            });
            ui.menu_button("Render", |ui| {
                if ui.button("Clouds...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::Clouds {
                        scale: 120.0,
                        roughness: 0.5,
                        seed: 777,
                    }));
                    ui.close_menu();
                }
                if ui.button("Grid / Checkerboard...").clicked() {
                    actions.push(AppAction::OpenEffect(EffectConfig::GridLines { cell_size: 32, line_width: 1 }));
                    ui.close_menu();
                }
                ui.separator();
                ui.menu_button("Procedural Texture Layer", |ui| {
                    for kind in ProceduralTexKind::ALL {
                        if ui.button(kind.name()).clicked() {
                            actions.push(AppAction::GenerateProceduralLayer(kind));
                            ui.close_menu();
                        }
                    }
                });
            });
        });

        // WINDOW
        ui.menu_button("Window", |ui| {
            ui.label(RichText::new("Overlayable Creative Workspaces").strong().size(11.0).color(TPX_EMERALD));
            let mut v2d = app.show_2d_workspace;
            if ui.checkbox(&mut v2d, "2D Drawing & Photo Tools   (Alt+1)").changed() {
                app.toggle_2d_workspace();
            }
            let mut vvid = app.show_video_overlay;
            if ui.checkbox(&mut vvid, "Video Timeline & Clip Inspector   (Alt+2)").changed() {
                app.toggle_video_overlay();
            }
            let mut v3d = app.show_3d_overlay;
            if ui.checkbox(&mut v3d, "3D Studio Scene Layer & Gizmos   (Alt+3)").changed() {
                app.toggle_3d_overlay();
            }
            ui.checkbox(&mut app.show_audio_popout, "Audio Studio Pop-Out (Audacity DSP)   (Alt+4)");
            if ui.button("Command Palette...   (Ctrl+K)").clicked() {
                app.show_command_palette = true;
                ui.close_menu();
            }
            ui.separator();
            ui.checkbox(&mut app.show_tools_panel, "Tools   (F5)");
            ui.checkbox(&mut app.show_history_panel, "History   (F6)");
            ui.checkbox(&mut app.show_layers_panel, "Layers   (F7)");
            ui.checkbox(&mut app.show_colors_panel, "Colors   (F8)");
            ui.checkbox(&mut app.show_brushes_panel, "Brushes Library (26+ Presets)   (F9)");
            ui.separator();
            ui.checkbox(&mut app.show_navigator_panel, "Navigator & Reference Window   (F10)");
            ui.checkbox(&mut app.show_timeline_panel, "2D Frame Animation Studio   (F11)");
            ui.checkbox(&mut app.show_vector_logo_panel, "SVG Logo Studio Inspector   (F12)");
            if ui.button("Alternate History Timelines Tree...").clicked() {
                actions.push(AppAction::OpenHistoryGraph);
                ui.close_menu();
            }
            if ui.button("Timelapse Player & Export...").clicked() {
                actions.push(AppAction::OpenTimelapseDialog);
                ui.close_menu();
            }
        });

        // HELP
        ui.menu_button("Help", |ui| {
            if ui.button("Command Palette...   (Ctrl+K)").clicked() {
                app.show_command_palette = true;
                ui.close_menu();
            }
            if ui.button("About T-CreativeStudio (TPX)...").clicked() {
                app.show_about_dialog = true;
                ui.close_menu();
            }
        });

        ui.separator();

        // INDEPENDENT OVERLAY WORKSPACE TRIGGERS (2D + Video + 3D + Audio — combine ANY of them simultaneously!)
        let overlay_pill = |ui: &mut Ui, label: &str, active: bool, accent: Color32, tip: &str| -> bool {
            let btn = egui::Button::new(
                RichText::new(label)
                    .strong()
                    .size(11.0)
                    .color(if active {
                        Color32::from_rgb(12, 20, 16)
                    } else {
                        ui.visuals().text_color()
                    }),
            )
            .fill(if active { accent } else { Color32::TRANSPARENT })
            .stroke(if active {
                Stroke::NONE
            } else {
                Stroke::new(1.0, Color32::from_rgb(52, 62, 60))
            });
            ui.add(btn).on_hover_text(tip).clicked()
        };

        if overlay_pill(
            ui,
            "2D",
            app.show_2d_workspace,
            TPX_EMERALD,
            "Toggle 2D Drawing/Painting/SVG tools (Alt+1)",
        ) {
            app.toggle_2d_workspace();
        }
        if overlay_pill(
            ui,
            "Video",
            app.show_video_overlay,
            Color32::from_rgb(95, 185, 255),
            "Overlay Unified Video Timeline & Clip Inspector right over your canvas (Alt+2)",
        ) {
            app.toggle_video_overlay();
        }
        if overlay_pill(
            ui,
            "3D",
            app.show_3d_overlay,
            Color32::from_rgb(205, 130, 255),
            "Overlay 3D Scene Layer, Gizmos & Live Video-on-Mesh Inspector right on your canvas (Alt+3)",
        ) {
            app.toggle_3d_overlay();
        }
        if overlay_pill(
            ui,
            "Audio",
            app.show_audio_popout,
            TPX_MINT,
            "Open Audacity-Grade Audio Studio Pop-Out Window (Alt+4)",
        ) {
            app.show_audio_popout = !app.show_audio_popout;
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui
                .small_button(RichText::new("Cmd").color(TPX_MINT))
                .on_hover_text("Fuzzy Command Palette (Ctrl+K)")
                .clicked()
            {
                app.show_command_palette = !app.show_command_palette;
            }
            let tl_open = app.show_timeline_panel;
            ui.toggle_value(&mut app.show_timeline_panel, RichText::new("Anim").color(if tl_open { TPX_EMERALD } else { ui.visuals().text_color() }))
                .on_hover_text("Toggle 2D Frame Animation Studio (F11)");
            let logo_open = app.show_vector_logo_panel;
            ui.toggle_value(&mut app.show_vector_logo_panel, RichText::new("SVG").color(if logo_open { TPX_MINT } else { ui.visuals().text_color() }))
                .on_hover_text("Toggle SVG Logo Studio Inspector (F12)");
            ui.toggle_value(&mut app.show_navigator_panel, "Nav")
                .on_hover_text("Toggle Navigator Minimap & Reference Window (F10)");
            ui.toggle_value(&mut app.show_brushes_panel, "Brushes")
                .on_hover_text("Toggle 26+ Brush & Pen Library (F9)");
            ui.toggle_value(&mut app.show_colors_panel, "Colors")
                .on_hover_text("Toggle Colors panel (F8)");
            ui.toggle_value(&mut app.show_layers_panel, "Layers")
                .on_hover_text("Toggle Layers panel (F7)");
            ui.toggle_value(&mut app.show_history_panel, "History")
                .on_hover_text("Toggle History panel (F6)");
            ui.toggle_value(&mut app.show_tools_panel, "Tools")
                .on_hover_text("Toggle Tools panel (F5)");
            if let Some(doc) = app.active_doc_mut() {
                ui.separator();
                ui.toggle_value(&mut doc.seamless_tile_mode, "Tile")
                    .on_hover_text("Seamless 3x3 Wrap-Around Tile Painting Mode");
                let mut qm = doc.quick_mask_mode;
                if ui.toggle_value(&mut qm, "QM").on_hover_text("Quick Mask Selection Paint (Shift+Q)").changed() {
                    actions.push(AppAction::ToggleQuickMask);
                }
            }
        });
    });
}

fn render_document_strip(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    ui.horizontal(|ui| {
        if ui.button("New").on_hover_text("New Image (Ctrl+N)").clicked() {
            actions.push(AppAction::OpenNewDialog);
        }
        if ui.button("Open").on_hover_text("Open PNG/JPG/WebP/PSD/SVG/PIT (Ctrl+O)").clicked() {
            actions.push(AppAction::OpenFileDialog);
        }
        if ui.button("Save").on_hover_text("Save Image (Ctrl+S)").clicked() {
            actions.push(AppAction::Save);
        }
        if ui.button("Export").on_hover_text("Smart Export Image (PNG / JPG / WebP / SVG)").clicked() {
            actions.push(AppAction::OpenExportDialog);
        }
        if ui
            .add(
                egui::Button::new(RichText::new("Export Video").strong().color(Color32::from_rgb(12, 20, 16)))
                    .fill(TPX_EMERALD),
            )
            .on_hover_text("Export Unified Video (Native H.264 MP4 + Audio, AVI, or GIF — ZERO FFmpeg needed!)")
            .clicked()
        {
            actions.push(AppAction::ExportUnifiedVideo);
        }
        ui.separator();
        let can_undo = app.active_doc().map(|d| d.history.can_undo()).unwrap_or(false);
        let can_redo = app.active_doc().map(|d| d.history.can_redo()).unwrap_or(false);
        if ui.add_enabled(can_undo, egui::Button::new("Undo")).on_hover_text("Undo (Ctrl+Z)").clicked() {
            actions.push(AppAction::Undo);
        }
        if ui.add_enabled(can_redo, egui::Button::new("Redo")).on_hover_text("Redo (Ctrl+Y)").clicked() {
            actions.push(AppAction::Redo);
        }
        ui.separator();

        egui::ScrollArea::horizontal()
            .id_salt("doc_strip_scroll")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let mut switch_to = None;
                    let mut close_idx = None;
                    for (idx, doc) in app.documents.iter().enumerate() {
                        let is_active = idx == app.active_doc_idx;
                        let bg = if is_active {
                            if app.config.dark_mode {
                                Color32::from_rgb(24, 72, 46)
                            } else {
                                Color32::from_rgb(212, 240, 224)
                            }
                        } else if app.config.dark_mode {
                            Color32::from_rgb(34, 38, 45)
                        } else {
                            Color32::from_rgb(228, 232, 236)
                        };
                        let stroke = if is_active {
                            Stroke::new(1.5, TPX_EMERALD)
                        } else {
                            Stroke::new(1.0, Color32::from_rgb(65, 72, 82))
                        };

                        egui::Frame::NONE
                            .fill(bg)
                            .stroke(stroke)
                            .corner_radius(4.0)
                            .inner_margin(egui::Margin::symmetric(6, 3))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    if let Some(thumb) = app.doc_thumbnails.get(&doc.id) {
                                        let size = thumb.size_vec2();
                                        let scale = (22.0 / size.x.max(size.y).max(1.0)).min(1.0);
                                        let disp = vec2((size.x * scale).max(12.0), (size.y * scale).max(12.0));
                                        let (r, resp) = ui.allocate_exact_size(disp, egui::Sense::click());
                                        super::draw_checkerboard(ui.painter(), r, 4.0);
                                        ui.painter().image(
                                            thumb.id(),
                                            r,
                                            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                        if resp.clicked() {
                                            switch_to = Some(idx);
                                        }
                                    }

                                    let dirty = if doc.dirty_saved { "*" } else { "" };
                                    let label = format!("{}{}", doc.title, dirty);
                                    if ui
                                        .selectable_label(is_active, RichText::new(label).size(12.0))
                                        .clicked()
                                    {
                                        switch_to = Some(idx);
                                    }

                                    if ui.small_button("×").on_hover_text("Close tab").clicked() {
                                        close_idx = Some(idx);
                                    }
                                });
                            });
                    }

                    if ui.small_button("+").on_hover_text("New Image (Ctrl+N)").clicked() {
                        actions.push(AppAction::OpenNewDialog);
                    }

                    if let Some(i) = switch_to {
                        actions.push(AppAction::SwitchDoc(i));
                    }
                    if let Some(i) = close_idx {
                        actions.push(AppAction::CloseDoc(i));
                    }
                });
            });
    });
}

fn render_tool_options_bar(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("Tool: {}", app.active_tool.name()))
                .strong()
                .color(if app.config.dark_mode { TPX_MINT } else { Color32::from_rgb(15, 115, 95) }),
        );
        // Active mode badges (Mask Mode, Quick Mask, Seamless Tile)
        if app.active_doc().map(|d| d.active_layer_ref().editing_mask).unwrap_or(false) {
            ui.label(RichText::new("[MASK MODE]").strong().color(Color32::from_rgb(255, 200, 75)));
        }
        if app.active_doc().map(|d| d.quick_mask_mode).unwrap_or(false) {
            ui.label(RichText::new("[QUICK MASK]").strong().color(Color32::from_rgb(255, 90, 115)));
        }
        if app.active_doc().map(|d| d.seamless_tile_mode).unwrap_or(false) {
            ui.label(RichText::new("[SEAMLESS 3x3]").strong().color(TPX_MINT));
        }
        ui.separator();

        match app.active_tool {
            ToolId::RectSelect | ToolId::EllipseSelect | ToolId::LassoSelect => {
                ui.label("Mode:");
                ComboBox::from_id_salt("sel_combine_mode")
                    .width(96.0)
                    .selected_text(app.tool_settings.selection_mode.name())
                    .show_ui(ui, |ui| {
                        for m in SelectionCombineMode::ALL {
                            ui.selectable_value(&mut app.tool_settings.selection_mode, m, m.name());
                        }
                    });
                if matches!(app.active_tool, ToolId::RectSelect | ToolId::EllipseSelect) {
                    ComboBox::from_id_salt("sel_constraint")
                        .width(96.0)
                        .selected_text(app.tool_settings.selection_constraint.name())
                        .show_ui(ui, |ui| {
                            for c in SelectionConstraint::ALL {
                                ui.selectable_value(
                                    &mut app.tool_settings.selection_constraint,
                                    c,
                                    c.name(),
                                );
                            }
                        });
                    if app.tool_settings.selection_constraint != SelectionConstraint::Normal {
                        let suffix = if app.tool_settings.selection_constraint == SelectionConstraint::FixedSize {
                            " px"
                        } else {
                            ""
                        };
                        ui.add(
                            egui::DragValue::new(&mut app.tool_settings.selection_fixed_w)
                                .range(1.0..=16384.0)
                                .prefix("W:")
                                .suffix(suffix),
                        );
                        if ui.small_button("⇄").on_hover_text("Swap Width and Height").clicked() {
                            std::mem::swap(
                                &mut app.tool_settings.selection_fixed_w,
                                &mut app.tool_settings.selection_fixed_h,
                            );
                        }
                        ui.add(
                            egui::DragValue::new(&mut app.tool_settings.selection_fixed_h)
                                .range(1.0..=16384.0)
                                .prefix("H:")
                                .suffix(suffix),
                        );
                    }
                }
                if app.active_doc().map(|d| d.selection.is_active()).unwrap_or(false) {
                    if ui.small_button("Crop to Sel").on_hover_text("Crop canvas to selection (Ctrl+Shift+X)").clicked() {
                        actions.push(AppAction::CropToSelection);
                    }
                    if ui.small_button("Refine...").clicked() {
                        actions.push(AppAction::OpenRefineSelectionDialog);
                    }
                }
            }
            ToolId::MagicWand => {
                ComboBox::from_id_salt("wand_combine")
                    .width(96.0)
                    .selected_text(app.tool_settings.selection_mode.name())
                    .show_ui(ui, |ui| {
                        for m in SelectionCombineMode::ALL {
                            ui.selectable_value(&mut app.tool_settings.selection_mode, m, m.name());
                        }
                    });
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Contiguous, "Contiguous");
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Global, "Global");
                ui.add(egui::Slider::new(&mut app.tool_settings.tolerance, 0.0..=100.0).text("Tol %"));
                ui.selectable_value(&mut app.tool_settings.wand_sample_all, false, "Layer")
                    .on_hover_text("Sample colors from the active layer only");
                ui.selectable_value(&mut app.tool_settings.wand_sample_all, true, "Image")
                    .on_hover_text("Sample colors from the merged image (all visible layers)");
                if app.active_doc().map(|d| d.selection.is_active()).unwrap_or(false) {
                    if ui.small_button("Crop to Sel").clicked() {
                        actions.push(AppAction::CropToSelection);
                    }
                    if ui.small_button("Refine...").clicked() {
                        actions.push(AppAction::OpenRefineSelectionDialog);
                    }
                }
            }
            ToolId::PaintBucket => {
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Contiguous, "Contiguous");
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Global, "Global");
                ui.add(egui::Slider::new(&mut app.tool_settings.tolerance, 0.0..=100.0).text("Tol %"));
                ComboBox::from_id_salt("bucket_pattern")
                    .width(110.0)
                    .selected_text(app.tool_settings.bucket_pattern.name())
                    .show_ui(ui, |ui| {
                        for pat in FillPattern::ALL {
                            ui.selectable_value(&mut app.tool_settings.bucket_pattern, pat, pat.name());
                        }
                    });
                ui.checkbox(&mut app.tool_settings.bucket_sample_all, "All Layers")
                    .on_hover_text("Sample line-art from all visible layers while filling cleanly on active Color Layer!");
                ui.add(egui::DragValue::new(&mut app.tool_settings.bucket_close_gap).range(0..=6).prefix("Gap:").suffix("px"))
                    .on_hover_text("Auto-close tiny gaps in hand-drawn line art!");
                ui.add(egui::DragValue::new(&mut app.tool_settings.bucket_expand_px).range(0..=4).prefix("Exp:").suffix("px"))
                    .on_hover_text("Expand fill slightly under anti-aliased lines (zero white halos!)");
                ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal")
                    .on_hover_text("Blend color over existing pixels using alpha");
                ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite")
                    .on_hover_text("Replace destination RGBA directly (Paint.NET Overwrite mode)");
            }
            ToolId::Paintbrush => {
                ComboBox::from_id_salt("quick_brush_preset")
                    .width(142.0)
                    .selected_text(app.tool_settings.brush_preset.name())
                    .show_ui(ui, |ui| {
                        for p in BrushPreset::ALL_DRAW {
                            if ui.selectable_value(&mut app.tool_settings.brush_preset, p, p.name()).changed() {
                                app.tool_settings.brush_width = p.default_width();
                            }
                        }
                        if app.custom_brush_tip.is_some() {
                            ui.selectable_value(
                                &mut app.tool_settings.brush_preset,
                                BrushPreset::CustomTip,
                                "Custom PNG Tip",
                            );
                        }
                    });
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_width, 1.0..=300.0)
                        .logarithmic(true)
                        .text("Size"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.hardness, 0.0..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Hard"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_opacity, 0.05..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Flow"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.stabilizer, 0.0..=0.9)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Smooth"),
                );
                ui.checkbox(&mut app.tool_settings.antialiasing, "AA");
                ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal");
                ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite");
                ui.checkbox(&mut app.tool_settings.velocity_pressure, "Taper");
                ComboBox::from_id_salt("brush_sym")
                    .width(102.0)
                    .selected_text(app.tool_settings.symmetry.name())
                    .show_ui(ui, |ui| {
                        for s in SymmetryMode::ALL {
                            ui.selectable_value(&mut app.tool_settings.symmetry, s, s.name());
                        }
                    });
                if app.tool_settings.symmetry == SymmetryMode::Radial {
                    ui.add(egui::DragValue::new(&mut app.tool_settings.symmetry_radial_axes).range(3..=12).suffix("x"));
                }
            }
            ToolId::Eraser => {
                ComboBox::from_id_salt("quick_eraser_preset")
                    .width(148.0)
                    .selected_text(app.tool_settings.eraser_preset.name())
                    .show_ui(ui, |ui| {
                        for p in BrushPreset::ALL_ERASERS {
                            if ui.selectable_value(&mut app.tool_settings.eraser_preset, p, p.name()).changed() {
                                app.tool_settings.brush_width = p.default_width();
                            }
                        }
                    });
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_width, 1.0..=300.0)
                        .logarithmic(true)
                        .text("Size"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.hardness, 0.0..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Hard"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_opacity, 0.05..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Strength"),
                );
                ui.checkbox(&mut app.tool_settings.antialiasing, "AA");
                if app.tool_settings.eraser_preset == BrushPreset::BackgroundSmartEraser {
                    ui.add(egui::Slider::new(&mut app.tool_settings.tolerance, 2.0..=80.0).text("Tol %"));
                }
            }
            ToolId::CloneStamp | ToolId::Recolor | ToolId::HealingBrush => {
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_width, 2.0..=250.0)
                        .logarithmic(true)
                        .text("Size"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.hardness, 0.0..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Hard"),
                );
                if app.active_tool == ToolId::Recolor {
                    ui.add(egui::Slider::new(&mut app.tool_settings.tolerance, 0.0..=100.0).text("Tol %"));
                    ComboBox::from_id_salt("recolor_sampling")
                        .width(126.0)
                        .selected_text(app.tool_settings.recolor_mode.name())
                        .show_ui(ui, |ui| {
                            for m in RecolorSamplingMode::ALL {
                                ui.selectable_value(&mut app.tool_settings.recolor_mode, m, m.name());
                            }
                        });
                    ui.checkbox(&mut app.tool_settings.antialiasing, "AA");
                    ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal");
                    ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite");
                } else {
                    if app.active_tool == ToolId::CloneStamp {
                        ui.checkbox(&mut app.tool_settings.clone_aligned, "Aligned")
                            .on_hover_text("Keep the same source-to-target offset across strokes (Paint.NET default)");
                        ui.checkbox(&mut app.tool_settings.clone_sample_all, "All Layers")
                            .on_hover_text("Sample clone pixels from merged image (all visible layers)");
                        ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal");
                        ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite");
                    }
                    if let Some(anchor) = app.clone_anchor {
                        ui.label(RichText::new(format!("Src: ({:.0},{:.0})", anchor[0], anchor[1])).color(TPX_EMERALD));
                    } else {
                        ui.label(RichText::new("Ctrl+Click or Alt+Click to pick source").weak());
                    }
                }
            }
            ToolId::ContentAwareRemove => {
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_width, 4.0..=200.0)
                        .logarithmic(true)
                        .text("Brush Size"),
                );
                ui.label(RichText::new("Paint over unwanted object and release to inpaint cleanly!").weak());
            }
            ToolId::Smudge | ToolId::DodgeBurn | ToolId::BlurSharpen => {
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_width, 4.0..=220.0)
                        .logarithmic(true)
                        .text("Size"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.retouch_strength, 0.05..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Strength"),
                );
            }
            ToolId::Liquify => {
                ComboBox::from_id_salt("liquify_mode")
                    .selected_text(app.tool_settings.liquify_mode.name())
                    .show_ui(ui, |ui| {
                        for m in LiquifyMode::ALL {
                            ui.selectable_value(&mut app.tool_settings.liquify_mode, m, m.name());
                        }
                    });
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.brush_width, 12.0..=300.0)
                        .logarithmic(true)
                        .text("Size"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.retouch_strength, 0.1..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Strength"),
                );
            }
            ToolId::Pencil => {
                ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal");
                ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite");
                ui.label(RichText::new("1px crisp pixel-art pencil · Shift+Click for straight lines").weak());
            }
            ToolId::ColorPicker => {
                ui.selectable_value(&mut app.tool_settings.picker_sample_mode, PickerSampleMode::Image, "Image");
                ui.selectable_value(&mut app.tool_settings.picker_sample_mode, PickerSampleMode::Layer, "Layer");
                ui.separator();
                ui.label("Sample:");
                ui.selectable_value(&mut app.tool_settings.picker_sample_radius, 0, "1×1");
                ui.selectable_value(&mut app.tool_settings.picker_sample_radius, 1, "3×3");
                ui.selectable_value(&mut app.tool_settings.picker_sample_radius, 2, "5×5");
                ui.separator();
                ui.label("After click:");
                ComboBox::from_id_salt("picker_after_click")
                    .width(122.0)
                    .selected_text(app.tool_settings.picker_after_click.name())
                    .show_ui(ui, |ui| {
                        for a in PickerAfterClick::ALL {
                            if ui.selectable_value(&mut app.tool_settings.picker_after_click, a, a.name()).changed() {
                                app.tool_settings.picker_switch_back = a == PickerAfterClick::PreviousTool;
                            }
                        }
                    });
            }
            ToolId::Gradient => {
                ComboBox::from_id_salt("grad_kind")
                    .width(110.0)
                    .selected_text(app.tool_settings.gradient_kind.name())
                    .show_ui(ui, |ui| {
                        for k in GradientKind::ALL {
                            if ui.selectable_value(&mut app.tool_settings.gradient_kind, k, k.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                if ui.selectable_value(&mut app.tool_settings.gradient_mode, GradientMode::Color, "Color").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.gradient_mode, GradientMode::Transparency, "Alpha").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                ComboBox::from_id_salt("grad_repeat")
                    .width(116.0)
                    .selected_text(app.tool_settings.gradient_repeat.name())
                    .show_ui(ui, |ui| {
                        for rep in GradientRepeat::ALL {
                            if ui.selectable_value(&mut app.tool_settings.gradient_repeat, rep, rep.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            }
            ToolId::Shapes => {
                ComboBox::from_id_salt("shape_kind")
                    .width(120.0)
                    .selected_text(app.tool_settings.shape_kind.name())
                    .show_ui(ui, |ui| {
                        for k in ShapeKind::ALL {
                            if ui.selectable_value(&mut app.tool_settings.shape_kind, k, k.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                ComboBox::from_id_salt("shape_draw_mode")
                    .width(110.0)
                    .selected_text(app.tool_settings.shape_draw_mode.name())
                    .show_ui(ui, |ui| {
                        for m in ShapeDrawMode::ALL {
                            if ui.selectable_value(&mut app.tool_settings.shape_draw_mode, m, m.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                if ui.add(egui::Slider::new(&mut app.tool_settings.brush_width, 1.0..=100.0).text("Stroke")).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                ComboBox::from_id_salt("shape_dash")
                    .width(86.0)
                    .selected_text(app.tool_settings.dash_style.name())
                    .show_ui(ui, |ui| {
                        for d in DashStyle::ALL {
                            if ui.selectable_value(&mut app.tool_settings.dash_style, d, d.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                if app.tool_settings.shape_kind == ShapeKind::RoundedRectangle {
                    if ui.add(egui::Slider::new(&mut app.tool_settings.corner_radius, 0.0..=120.0).text("Radius")).changed() {
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
                if let Some(sh) = &mut app.interactive_shape {
                    let mut deg = sh.angle.to_degrees();
                    if ui.add(egui::DragValue::new(&mut deg).speed(1.0).prefix("Rot:").suffix("°")).changed() {
                        sh.angle = deg.to_radians();
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
                if ui.checkbox(&mut app.tool_settings.antialiasing, "AA").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                ui.checkbox(&mut app.tool_settings.create_smart_layers, "Editable Layer");
            }
            ToolId::LineCurve => {
                if ui.selectable_value(&mut app.tool_settings.curve_spline_mode, true, "Spline").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.curve_spline_mode, false, "Cubic Bezier").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.add(egui::Slider::new(&mut app.tool_settings.brush_width, 1.0..=100.0).text("Width")).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                ComboBox::from_id_salt("curve_dash")
                    .width(86.0)
                    .selected_text(app.tool_settings.dash_style.name())
                    .show_ui(ui, |ui| {
                        for d in DashStyle::ALL {
                            if ui.selectable_value(&mut app.tool_settings.dash_style, d, d.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                if ui.checkbox(&mut app.tool_settings.arrow_start, "Start ◀").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.checkbox(&mut app.tool_settings.arrow_end, "End ▶").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.checkbox(&mut app.tool_settings.antialiasing, "AA").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            }
            ToolId::VectorPen => {
                let n_nodes = app.vector_path.nodes.len();
                ui.label(RichText::new(format!("Nodes: {n_nodes}")).monospace());
                if ui
                    .add_enabled(n_nodes >= 2, egui::Button::new(RichText::new("Stroke w/ Brush").color(TPX_EMERALD)))
                    .on_hover_text("Stroke this Bezier path using your active Brush/Pen preset!")
                    .clicked()
                {
                    actions.push(AppAction::VectorPenStroke);
                }
                if ui
                    .add_enabled(n_nodes >= 3, egui::Button::new("Fill Path"))
                    .clicked()
                {
                    actions.push(AppAction::VectorPenFill);
                }
                if ui
                    .add_enabled(n_nodes >= 3, egui::Button::new("To Selection"))
                    .clicked()
                {
                    actions.push(AppAction::VectorPenToSelection);
                }
                if ui.toggle_value(&mut app.vector_path.closed, "Closed").clicked() {}
                if ui.add_enabled(n_nodes > 0, egui::Button::new("Clear")).clicked() {
                    app.vector_path.clear();
                }
            }
            ToolId::MeshWarp => {
                ui.label("Grid:");
                if ui.selectable_label(app.tool_settings.mesh_warp_grid == 3, "3x3").clicked() {
                    app.tool_settings.mesh_warp_grid = 3;
                    if let Some(mw) = &mut app.mesh_warp {
                        mw.reset_grid(3);
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
                if ui.selectable_label(app.tool_settings.mesh_warp_grid == 4, "4x4").clicked() {
                    app.tool_settings.mesh_warp_grid = 4;
                    if let Some(mw) = &mut app.mesh_warp {
                        mw.reset_grid(4);
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
                if ui.button("Reset Grid").clicked() {
                    if let Some(mw) = &mut app.mesh_warp {
                        let g = app.tool_settings.mesh_warp_grid;
                        mw.reset_grid(g);
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
            }
            ToolId::VectorLogo => {
                ComboBox::from_id_salt("bar_logo_kind")
                    .width(126.0)
                    .selected_text(app.tool_settings.logo_shape_kind.name())
                    .show_ui(ui, |ui| {
                        for k in LogoShapeKind::ALL {
                            ui.selectable_value(&mut app.tool_settings.logo_shape_kind, k, k.name());
                        }
                    });
                if ui.small_button(RichText::new("+ Add").color(TPX_EMERALD)).clicked() {
                    actions.push(AppAction::AddVectorLogoShape(app.tool_settings.logo_shape_kind));
                }
                ui.separator();
                for m in VectorEditMode::ALL {
                    ui.selectable_value(&mut app.tool_settings.vector_edit_mode, m, m.name());
                }
                ui.separator();
                ComboBox::from_id_salt("bar_logo_bool")
                    .width(106.0)
                    .selected_text(app.tool_settings.logo_boolean_op.name())
                    .show_ui(ui, |ui| {
                        for op in BooleanOp::ALL {
                            ui.selectable_value(&mut app.tool_settings.logo_boolean_op, op, op.name());
                        }
                    });
                if ui.small_button("Inspector (F12)").clicked() {
                    app.show_vector_logo_panel = !app.show_vector_logo_panel;
                }
                if ui.small_button(RichText::new("Export .SVG").strong().color(TPX_EMERALD)).clicked() {
                    actions.push(AppAction::ExportSvgVector);
                }
            }
            ToolId::Text => {
                let fonts = system_fonts();
                ComboBox::from_id_salt("text_font_family")
                    .width(135.0)
                    .selected_text(&app.tool_settings.font_family)
                    .show_ui(ui, |ui| {
                        for fam in &fonts.families {
                            if ui.selectable_value(&mut app.tool_settings.font_family, fam.clone(), fam).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                if ui.add(egui::DragValue::new(&mut app.tool_settings.font_size).range(8.0..=300.0).suffix(" px")).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.toggle_value(&mut app.tool_settings.font_bold, RichText::new("B").strong()).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.toggle_value(&mut app.tool_settings.font_italic, RichText::new("I").italics()).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.toggle_value(&mut app.tool_settings.font_underline, RichText::new("U").underline()).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.toggle_value(&mut app.tool_settings.font_strikethrough, RichText::new("S").strikethrough()).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.text_align, TextAlign::Left, "L").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.text_align, TextAlign::Center, "C").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.text_align, TextAlign::Right, "R").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.checkbox(&mut app.tool_settings.antialiasing, "AA").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, true, "Normal").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.alpha_blending, false, "Overwrite").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                ui.checkbox(&mut app.tool_settings.create_smart_layers, "Editable Layer");
            }
            ToolId::Zoom => {
                if ui.button("Zoom In").clicked() {
                    actions.push(AppAction::ZoomIn);
                }
                if ui.button("Zoom Out").clicked() {
                    actions.push(AppAction::ZoomOut);
                }
                if ui.button("Fit").clicked() {
                    actions.push(AppAction::ZoomFit);
                }
                if ui.button("100%").clicked() {
                    actions.push(AppAction::Zoom100);
                }
                ui.label(RichText::new("Click to zoom in · Right-click out · Drag box to fit").weak());
            }
            ToolId::MoveSelectedPixels => {
                ui.label("Quality:");
                for s in TransformSampling::ALL {
                    if ui.selectable_value(&mut app.tool_settings.transform_sampling, s, s.name()).changed() {
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
                if let Some(fp) = &mut app.floating_pixels {
                    ui.separator();
                    let mut w = fp.size[0];
                    let mut h = fp.size[1];
                    let mut deg = fp.angle.to_degrees();
                    let mut ch = false;
                    if ui.add(egui::DragValue::new(&mut w).range(1.0..=16384.0).prefix("W:").suffix("px")).changed() {
                        fp.size[0] = w.max(1.0);
                        ch = true;
                    }
                    if ui.add(egui::DragValue::new(&mut h).range(1.0..=16384.0).prefix("H:").suffix("px")).changed() {
                        fp.size[1] = h.max(1.0);
                        ch = true;
                    }
                    if ui.add(egui::DragValue::new(&mut deg).speed(1.0).prefix("Rot:").suffix("°")).changed() {
                        fp.angle = deg.to_radians();
                        ch = true;
                    }
                    if ui.small_button("Flip H").clicked() {
                        fp.flip_h = !fp.flip_h;
                        ch = true;
                    }
                    if ui.small_button("Flip V").clicked() {
                        fp.flip_v = !fp.flip_v;
                        ch = true;
                    }
                    if fp.pivot_offset != [0.0, 0.0] && ui.small_button("Reset Pivot").clicked() {
                        fp.pivot_offset = [0.0, 0.0];
                    }
                    if ch {
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                } else {
                    ui.separator();
                    ui.label(RichText::new(app.active_tool.status_hint()).weak());
                }
            }
            ToolId::MoveSelection => {
                if let Some(fs) = &mut app.floating_selection {
                    let mut w = fs.size[0];
                    let mut h = fs.size[1];
                    let mut deg = fs.angle.to_degrees();
                    let mut ch = false;
                    if ui.add(egui::DragValue::new(&mut w).range(1.0..=16384.0).prefix("W:").suffix("px")).changed() {
                        fs.size[0] = w.max(1.0);
                        ch = true;
                    }
                    if ui.add(egui::DragValue::new(&mut h).range(1.0..=16384.0).prefix("H:").suffix("px")).changed() {
                        fs.size[1] = h.max(1.0);
                        ch = true;
                    }
                    if ui.add(egui::DragValue::new(&mut deg).speed(1.0).prefix("Rot:").suffix("°")).changed() {
                        fs.angle = deg.to_radians();
                        ch = true;
                    }
                    if ui.small_button("Flip H").clicked() {
                        fs.flip_h = !fs.flip_h;
                        ch = true;
                    }
                    if ui.small_button("Flip V").clicked() {
                        fs.flip_v = !fs.flip_v;
                        ch = true;
                    }
                    if fs.pivot_offset != [0.0, 0.0] && ui.small_button("Reset Pivot").clicked() {
                        fs.pivot_offset = [0.0, 0.0];
                    }
                    if ch {
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                } else {
                    ui.label(RichText::new(app.active_tool.status_hint()).weak());
                }
            }
            ToolId::Pan | ToolId::PerspectiveWarp => {
                ui.label(RichText::new(app.active_tool.status_hint()).weak());
            }
        }

        if app.has_active_interactive() {
            ui.separator();
            if ui.button(RichText::new("Finish (Enter)").strong().color(TPX_EMERALD)).clicked() {
                actions.push(AppAction::CommitInteractive);
            }
            if ui.button("Cancel (Esc)").clicked() {
                actions.push(AppAction::CancelInteractive);
            }
        }
    });
}
