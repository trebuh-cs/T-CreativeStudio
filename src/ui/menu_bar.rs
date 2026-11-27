use egui::{vec2, Align, Color32, ComboBox, Layout, RichText, Stroke, Ui};

use crate::app::{AppAction, PaintItApp};
use crate::effects::{CurveChannel, EffectConfig};
use crate::engine::{AlignKind, SelectionCombineMode};
use crate::tools::{
    text::system_fonts, BrushPreset, DashStyle, FloodMode, GradientKind, GradientMode,
    LiquifyMode, PickerSampleMode, ShapeDrawMode, ShapeKind, SymmetryMode, TextAlign, ToolId,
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
            ui.separator();
            render_tool_options_bar(ui, app, actions);
        });
}

fn render_menu_bar(ui: &mut Ui, app: &mut PaintItApp, actions: &mut Vec<AppAction>) {
    egui::menu::bar(ui, |ui| {
        if let Some(tex) = &app.tpx_logo_tex {
            ui.image((tex.id(), vec2(20.0, 20.0)));
        }
        ui.label(
            RichText::new("PaintIt")
                .strong()
                .size(14.0)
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
            if ui.button("Open (PNG/JPG/WebP/PSD/SVG/PIT)...   (Ctrl+O)").clicked() {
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
            if ui.button("Smart Export (Live Size Preview)...").clicked() {
                actions.push(AppAction::OpenExportDialog);
                ui.close_menu();
            }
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
            });
            ui.menu_button("Stylize", |ui| {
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
            });
        });

        // WINDOW
        ui.menu_button("Window", |ui| {
            ui.checkbox(&mut app.show_tools_panel, "Tools   (F5)");
            ui.checkbox(&mut app.show_history_panel, "History   (F6)");
            ui.checkbox(&mut app.show_layers_panel, "Layers   (F7)");
            ui.checkbox(&mut app.show_colors_panel, "Colors   (F8)");
            ui.checkbox(&mut app.show_brushes_panel, "Brushes Library (26+ Presets)   (F9)");
        });

        // HELP
        ui.menu_button("Help", |ui| {
            if ui.button("About PaintIt (TPX)...").clicked() {
                app.show_about_dialog = true;
                ui.close_menu();
            }
        });

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
        if ui.button("Export").on_hover_text("Smart Export with Live File-Size Preview").clicked() {
            actions.push(AppAction::OpenExportDialog);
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
        // If actively painting a layer mask, show a crisp badge!
        if app.active_doc().map(|d| d.active_layer_ref().editing_mask).unwrap_or(false) {
            ui.label(RichText::new("[MASK MODE]").strong().color(Color32::from_rgb(255, 200, 75)));
        }
        ui.separator();

        match app.active_tool {
            ToolId::RectSelect | ToolId::EllipseSelect | ToolId::LassoSelect => {
                ui.label("Mode:");
                ComboBox::from_id_salt("sel_combine_mode")
                    .selected_text(app.tool_settings.selection_mode.name())
                    .show_ui(ui, |ui| {
                        for m in SelectionCombineMode::ALL {
                            ui.selectable_value(&mut app.tool_settings.selection_mode, m, m.name());
                        }
                    });
                if app.active_doc().map(|d| d.selection.is_active()).unwrap_or(false) {
                    if ui.small_button("Refine Selection...").clicked() {
                        actions.push(AppAction::OpenRefineSelectionDialog);
                    }
                }
            }
            ToolId::MagicWand => {
                ComboBox::from_id_salt("wand_combine")
                    .selected_text(app.tool_settings.selection_mode.name())
                    .show_ui(ui, |ui| {
                        for m in SelectionCombineMode::ALL {
                            ui.selectable_value(&mut app.tool_settings.selection_mode, m, m.name());
                        }
                    });
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Contiguous, "Contiguous");
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Global, "Global");
                ui.add(egui::Slider::new(&mut app.tool_settings.tolerance, 0.0..=100.0).text("Tol %"));
            }
            ToolId::PaintBucket => {
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Contiguous, "Contiguous");
                ui.selectable_value(&mut app.tool_settings.flood_mode, FloodMode::Global, "Global");
                ui.add(egui::Slider::new(&mut app.tool_settings.tolerance, 0.0..=100.0).text("Tol %"));
                ui.checkbox(&mut app.tool_settings.alpha_blending, "Alpha Blend");
            }
            ToolId::Paintbrush => {
                ComboBox::from_id_salt("quick_brush_preset")
                    .width(155.0)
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
                    egui::Slider::new(&mut app.tool_settings.brush_opacity, 0.05..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Flow"),
                );
                ui.add(
                    egui::Slider::new(&mut app.tool_settings.stabilizer, 0.0..=0.9)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Smooth"),
                );
                ui.checkbox(&mut app.tool_settings.velocity_pressure, "Taper");
                ComboBox::from_id_salt("brush_sym")
                    .width(115.0)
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
                    .width(155.0)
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
                    egui::Slider::new(&mut app.tool_settings.brush_opacity, 0.05..=1.0)
                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                        .text("Strength"),
                );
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
                if app.active_tool == ToolId::Recolor {
                    ui.add(egui::Slider::new(&mut app.tool_settings.tolerance, 0.0..=100.0).text("Tol %"));
                } else if let Some(anchor) = app.clone_anchor {
                    ui.label(RichText::new(format!("Source: ({:.0}, {:.0})", anchor[0], anchor[1])).color(TPX_EMERALD));
                } else {
                    ui.label(RichText::new("Ctrl+Click to pick clean source point").weak());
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
                ui.checkbox(&mut app.tool_settings.alpha_blending, "Alpha Blend");
                ui.label(RichText::new("1px crisp pixel-art pencil").weak());
            }
            ToolId::ColorPicker => {
                ui.selectable_value(&mut app.tool_settings.picker_sample_mode, PickerSampleMode::Image, "Image (Merged)");
                ui.selectable_value(&mut app.tool_settings.picker_sample_mode, PickerSampleMode::Layer, "Active Layer");
                ui.checkbox(&mut app.tool_settings.picker_switch_back, "Auto-return");
            }
            ToolId::Gradient => {
                ComboBox::from_id_salt("grad_kind")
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
                if ui.selectable_value(&mut app.tool_settings.gradient_mode, GradientMode::Transparency, "Transparency").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
            }
            ToolId::Shapes => {
                ComboBox::from_id_salt("shape_kind")
                    .selected_text(app.tool_settings.shape_kind.name())
                    .show_ui(ui, |ui| {
                        for k in ShapeKind::ALL {
                            if ui.selectable_value(&mut app.tool_settings.shape_kind, k, k.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                ComboBox::from_id_salt("shape_draw_mode")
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
                if app.tool_settings.shape_kind == ShapeKind::RoundedRectangle {
                    if ui.add(egui::Slider::new(&mut app.tool_settings.corner_radius, 0.0..=120.0).text("Radius")).changed() {
                        actions.push(AppAction::RefreshInteractiveOverlay);
                    }
                }
                ui.checkbox(&mut app.tool_settings.create_smart_layers, "Editable Layer");
            }
            ToolId::LineCurve => {
                if ui.add(egui::Slider::new(&mut app.tool_settings.brush_width, 1.0..=100.0).text("Width")).changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                ComboBox::from_id_salt("curve_dash")
                    .selected_text(app.tool_settings.dash_style.name())
                    .show_ui(ui, |ui| {
                        for d in DashStyle::ALL {
                            if ui.selectable_value(&mut app.tool_settings.dash_style, d, d.name()).changed() {
                                actions.push(AppAction::RefreshInteractiveOverlay);
                            }
                        }
                    });
                if ui.checkbox(&mut app.tool_settings.arrow_start, "Start Arrow").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.checkbox(&mut app.tool_settings.arrow_end, "End Arrow").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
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
                if ui.selectable_value(&mut app.tool_settings.text_align, TextAlign::Left, "L").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.text_align, TextAlign::Center, "C").changed() {
                    actions.push(AppAction::RefreshInteractiveOverlay);
                }
                if ui.selectable_value(&mut app.tool_settings.text_align, TextAlign::Right, "R").changed() {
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
            }
            ToolId::Pan | ToolId::MoveSelectedPixels | ToolId::MoveSelection | ToolId::PerspectiveWarp => {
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
