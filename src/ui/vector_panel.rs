use egui::{vec2, Color32, ComboBox, Context, DragValue, RichText, ScrollArea, Stroke, Ui, Window};

use crate::app::{AppAction, PaintItApp};
use crate::engine::LayerKind;
use crate::tools::{BooleanOp, LogoShapeKind, VectorEditMode};

use super::{TPX_EMERALD, TPX_MINT};

/// Floating **SVG Logo Studio Inspector** for live Boolean interactions, Spline Bending,
/// Node Sharpness editing, Exact Mathematical Transforms, and crisp `.svg` Export!
pub fn render_vector_logo_panel(
    ctx: &Context,
    app: &mut PaintItApp,
    actions: &mut Vec<AppAction>,
) {
    if !app.show_vector_logo_panel {
        return;
    }

    let mut open = app.show_vector_logo_panel;
    let mut modified_layer = false;
    let mut commit_history_label: Option<&'static str> = None;

    Window::new("SVG Logo Studio")
        .id(egui::Id::new("tcs_svg_logo_inspector"))
        .open(&mut open)
        .default_size(vec2(288.0, 520.0))
        .default_pos(egui::pos2(286.0, 108.0))
        .resizable(true)
        .show(ctx, |ui| {
            // Quick Add Primitive Strip
            ui.label(RichText::new("Add Vector Logo Shape").strong().size(12.0).color(TPX_EMERALD));
            ui.horizontal(|ui| {
                ComboBox::from_id_salt("logo_add_kind")
                    .width(142.0)
                    .selected_text(app.tool_settings.logo_shape_kind.name())
                    .show_ui(ui, |ui| {
                        for k in LogoShapeKind::ALL {
                            ui.selectable_value(&mut app.tool_settings.logo_shape_kind, k, k.name());
                        }
                    });
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ Add")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    actions.push(AppAction::AddVectorLogoShape(app.tool_settings.logo_shape_kind));
                }
            });

            // Mode selector
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for m in VectorEditMode::ALL {
                    if ui
                        .selectable_label(
                            app.tool_settings.vector_edit_mode == m,
                            RichText::new(m.name()).size(11.0),
                        )
                        .clicked()
                    {
                        app.tool_settings.vector_edit_mode = m;
                        let sel_idx = app.selected_vector_obj;
                        if m == VectorEditMode::SplineBend {
                            if let Some(doc) = app.active_doc_mut() {
                                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                                    if let Some(idx) = sel_idx {
                                        if let Some(obj) = vdata.objects.get_mut(idx) {
                                            obj.bend_enabled = true;
                                            obj.ensure_spine();
                                            modified_layer = true;
                                        }
                                    }
                                }
                            }
                        } else if m == VectorEditMode::EditNodes {
                            if let Some(doc) = app.active_doc_mut() {
                                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                                    if let Some(idx) = sel_idx {
                                        if let Some(obj) = vdata.objects.get_mut(idx) {
                                            obj.convert_to_editable_nodes();
                                            modified_layer = true;
                                            commit_history_label = Some("Convert Shape to Nodes");
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            });

            ui.separator();

            let has_vec = app
                .active_doc()
                .map(|d| d.active_layer_ref().is_vector())
                .unwrap_or(false);

            if !has_vec {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(
                        "Click '+ Add' above or drag on the canvas with the SVG Logo tool (Y) \
                         to create a live Vector Logo Layer!",
                    )
                    .weak()
                    .size(11.5),
                );
                ui.add_space(6.0);
                if ui.button("Export All Vector/Text Layers as .SVG...").clicked() {
                    actions.push(AppAction::ExportSvgVector);
                }
                return;
            }

            // Object Stack inside active Vector Layer
            ui.horizontal(|ui| {
                ui.label(RichText::new("Shapes in Layer (Bottom -> Top)").strong().size(11.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button(RichText::new("Export .SVG").color(TPX_EMERALD))
                        .on_hover_text("Export crisp infinitely-scalable SVG vector file!")
                        .clicked()
                    {
                        actions.push(AppAction::ExportSvgVector);
                    }
                });
            });

            let mut delete_idx = None;
            let mut dup_idx = None;
            let mut move_dir: Option<(usize, isize)> = None;
            let mut sel_obj = app.selected_vector_obj;
            let sel_node = app.selected_vector_node;
            let mut edit_mode = app.tool_settings.vector_edit_mode;

            if let Some(doc) = app.active_doc_mut() {
                if let LayerKind::Vector(vdata) = &mut doc.active_layer_mut().kind {
                    let count = vdata.objects.len();
                    if let Some(sel) = sel_obj {
                        if sel >= count {
                            sel_obj = count.checked_sub(1);
                        }
                    } else if count > 0 {
                        sel_obj = Some(count - 1);
                    }

                    ScrollArea::vertical()
                        .id_salt("vector_obj_stack_scroll")
                        .max_height(115.0)
                        .show(ui, |ui| {
                            for idx in (0..count).rev() {
                                let interacting = vdata.is_actively_interacting(idx);
                                let obj = &mut vdata.objects[idx];
                                let is_sel = sel_obj == Some(idx);
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut obj.visible, "").changed() {
                                        modified_layer = true;
                                        commit_history_label = Some("Toggle Shape Visibility");
                                    }
                                    let badge = obj.boolean_op.short_badge();
                                    if !badge.is_empty() {
                                        let bcol = match obj.boolean_op {
                                            BooleanOp::Subtract => Color32::from_rgb(255, 95, 115),
                                            BooleanOp::Union => TPX_EMERALD,
                                            BooleanOp::Intersect => Color32::from_rgb(95, 185, 255),
                                            BooleanOp::Exclude => Color32::from_rgb(210, 125, 255),
                                            BooleanOp::Normal => Color32::GRAY,
                                        };
                                        ui.label(
                                            RichText::new(if interacting {
                                                format!("[{badge}*]")
                                            } else {
                                                format!("[{badge}]")
                                            })
                                            .strong()
                                            .size(9.5)
                                            .color(bcol),
                                        );
                                    }
                                    if ui
                                        .selectable_label(is_sel, RichText::new(&obj.name).size(11.5))
                                        .clicked()
                                    {
                                        sel_obj = Some(idx);
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.small_button("x").on_hover_text("Delete shape").clicked() {
                                            delete_idx = Some(idx);
                                        }
                                        if ui.small_button("Dup").on_hover_text("Duplicate shape").clicked() {
                                            dup_idx = Some(idx);
                                        }
                                        if idx + 1 < count && ui.small_button("Up").clicked() {
                                            move_dir = Some((idx, 1));
                                        }
                                        if idx > 0 && ui.small_button("Dn").clicked() {
                                            move_dir = Some((idx, -1));
                                        }
                                    });
                                });
                            }
                        });

                    if let Some(i) = delete_idx {
                        vdata.objects.remove(i);
                        sel_obj = vdata.objects.len().checked_sub(1);
                        modified_layer = true;
                        commit_history_label = Some("Delete Vector Shape");
                    } else if let Some(i) = dup_idx {
                        let mut c = vdata.objects[i].clone();
                        c.id = vdata.next_obj_id.max(1);
                        vdata.next_obj_id = c.id + 1;
                        c.name = format!("{} Copy", c.name);
                        c.translate(22.0, 22.0);
                        vdata.objects.insert(i + 1, c);
                        sel_obj = Some(i + 1);
                        modified_layer = true;
                        commit_history_label = Some("Duplicate Vector Shape");
                    } else if let Some((i, dir)) = move_dir {
                        let target = (i as isize + dir) as usize;
                        if target < vdata.objects.len() {
                            vdata.objects.swap(i, target);
                            sel_obj = Some(target);
                            modified_layer = true;
                            commit_history_label = Some("Reorder Vector Shape");
                        }
                    }

                    ui.separator();

                    // Selected Object Inspector (Boolean Op, Spline Bend, Nodes, Math Transform, Colors)
                    if let Some(sel_idx) = sel_obj {
                        if let Some(obj) = vdata.objects.get_mut(sel_idx) {
                            ScrollArea::vertical()
                                .id_salt("vector_obj_props_scroll")
                                .show(ui, |ui| {
                                    // 1. Dynamic Overlap Boolean Interaction
                                    ui.label(RichText::new("Dynamic Overlap Interaction").strong().size(11.5).color(TPX_MINT));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                        for op in BooleanOp::ALL {
                                            if ui
                                                .selectable_label(
                                                    obj.boolean_op == op,
                                                    RichText::new(op.name()).size(10.5),
                                                )
                                                .clicked()
                                            {
                                                obj.boolean_op = op;
                                                modified_layer = true;
                                                commit_history_label = Some("Change Boolean Mode");
                                            }
                                        }
                                    });

                                    ui.add_space(5.0);

                                    // 2. Spline Bend Deformation
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            if ui
                                                .checkbox(
                                                    &mut obj.bend_enabled,
                                                    RichText::new("Spline Bend Spine").strong().color(TPX_EMERALD),
                                                )
                                                .changed()
                                            {
                                                if obj.bend_enabled {
                                                    obj.ensure_spine();
                                                    edit_mode = VectorEditMode::SplineBend;
                                                }
                                                modified_layer = true;
                                                commit_history_label = Some("Toggle Spline Bend");
                                            }
                                            if obj.bend_enabled {
                                                if ui.small_button("+Pt").on_hover_text("Insert midpoint on spline").clicked() {
                                                    if obj.spine.len() >= 2 {
                                                        let last = obj.spine.len() - 1;
                                                        let mid = [
                                                            (obj.spine[last - 1][0] + obj.spine[last][0]) * 0.5,
                                                            (obj.spine[last - 1][1] + obj.spine[last][1]) * 0.5,
                                                        ];
                                                        obj.spine.insert(last, mid);
                                                        modified_layer = true;
                                                        commit_history_label = Some("Add Spine Point");
                                                    }
                                                }
                                                if ui.small_button("Reset").clicked() {
                                                    obj.reset_spine();
                                                    modified_layer = true;
                                                    commit_history_label = Some("Reset Bend Spine");
                                                }
                                            }
                                        });
                                        if obj.bend_enabled {
                                            let r = ui.add(
                                                egui::Slider::new(&mut obj.bend_sharpness, 0.0..=1.0)
                                                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                                                    .text("Bend Sharpness"),
                                            );
                                            if r.changed() {
                                                modified_layer = true;
                                            }
                                            if r.drag_stopped() {
                                                commit_history_label = Some("Adjust Bend Sharpness");
                                            }
                                            ui.label(
                                                RichText::new("Drag green spine dots · Click spine to add · RMB to remove")
                                                    .weak()
                                                    .size(9.5),
                                            );
                                        }
                                    });

                                    // 3. Direct Node Sharpness (when in CustomPath / Edit Nodes)
                                    if obj.kind == LogoShapeKind::CustomPath && !obj.custom_nodes.is_empty() {
                                        ui.group(|ui| {
                                            ui.label(RichText::new(format!("Editable Nodes ({})", obj.custom_nodes.len())).strong().size(11.0));
                                            if let Some(ni) = sel_node {
                                                if let Some(node) = obj.custom_nodes.get_mut(ni) {
                                                    let r = ui.add(
                                                        egui::Slider::new(&mut node.sharpness, 0.0..=1.0)
                                                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                                                            .text(format!("Node #{ni} Sharpness")),
                                                    );
                                                    if r.changed() {
                                                        modified_layer = true;
                                                    }
                                                    if r.drag_stopped() {
                                                        commit_history_label = Some("Edit Node Sharpness");
                                                    }
                                                }
                                            }
                                            ui.label(RichText::new("Double-click node: Sharp <-> Smooth · Click edge: +Node · RMB: Del").weak().size(9.5));
                                        });
                                    } else if ui.small_button("Convert Shape to Freeform Editable Nodes").clicked() {
                                        obj.convert_to_editable_nodes();
                                        edit_mode = VectorEditMode::EditNodes;
                                        modified_layer = true;
                                        commit_history_label = Some("Convert Shape to Nodes");
                                    }

                                    ui.add_space(4.0);

                                    // 4. Exact Mathematical Transform
                                    ui.label(RichText::new("Exact Math Transform").strong().size(11.0));
                                    egui::Grid::new("vec_math_grid")
                                        .num_columns(4)
                                        .spacing([6.0, 4.0])
                                        .show(ui, |ui| {
                                            let old_c = obj.center;
                                            ui.label("X:");
                                            if ui.add(DragValue::new(&mut obj.center[0]).speed(1.0).fixed_decimals(1)).changed() {
                                                let dx = obj.center[0] - old_c[0];
                                                for p in &mut obj.spine { p[0] += dx; }
                                                for n in &mut obj.custom_nodes { n.pos[0] += dx; }
                                                modified_layer = true;
                                            }
                                            ui.label("Y:");
                                            if ui.add(DragValue::new(&mut obj.center[1]).speed(1.0).fixed_decimals(1)).changed() {
                                                let dy = obj.center[1] - old_c[1];
                                                for p in &mut obj.spine { p[1] += dy; }
                                                for n in &mut obj.custom_nodes { n.pos[1] += dy; }
                                                modified_layer = true;
                                            }
                                            ui.end_row();

                                            ui.label("W:");
                                            if ui.add(DragValue::new(&mut obj.size[0]).range(4.0..=8000.0).speed(1.0).fixed_decimals(1)).changed() {
                                                modified_layer = true;
                                            }
                                            ui.label("H:");
                                            if ui.add(DragValue::new(&mut obj.size[1]).range(4.0..=8000.0).speed(1.0).fixed_decimals(1)).changed() {
                                                modified_layer = true;
                                            }
                                            ui.end_row();

                                            ui.label("Rot:");
                                            if ui.add(DragValue::new(&mut obj.rotation_deg).range(-360.0..=360.0).speed(1.0).suffix("°")).changed() {
                                                modified_layer = true;
                                            }
                                            ui.label("Rad:");
                                            if ui.add(DragValue::new(&mut obj.corner_radius).range(0.0..=400.0).speed(0.5)).changed() {
                                                modified_layer = true;
                                            }
                                            ui.end_row();

                                            ui.label("SkewX:");
                                            if ui.add(DragValue::new(&mut obj.skew_x).range(-1.5..=1.5).speed(0.02).fixed_decimals(2)).changed() {
                                                modified_layer = true;
                                            }
                                            ui.label("SkewY:");
                                            if ui.add(DragValue::new(&mut obj.skew_y).range(-1.5..=1.5).speed(0.02).fixed_decimals(2)).changed() {
                                                modified_layer = true;
                                            }
                                            ui.end_row();
                                        });

                                    ui.add_space(4.0);

                                    // 5. Fill, Stroke & Opacity
                                    ui.horizontal(|ui| {
                                        if ui.checkbox(&mut obj.fill_enabled, "Fill").changed() {
                                            modified_layer = true;
                                        }
                                        let mut fc = obj.fill_color.to_egui();
                                        if ui.color_edit_button_srgba(&mut fc).changed() {
                                            obj.fill_color = crate::engine::ColorRgba::new(fc.r(), fc.g(), fc.b(), fc.a());
                                            modified_layer = true;
                                        }
                                        ui.separator();
                                        if ui.checkbox(&mut obj.stroke_enabled, "Stroke").changed() {
                                            modified_layer = true;
                                        }
                                        let mut sc = obj.stroke_color.to_egui();
                                        if ui.color_edit_button_srgba(&mut sc).changed() {
                                            obj.stroke_color = crate::engine::ColorRgba::new(sc.r(), sc.g(), sc.b(), sc.a());
                                            modified_layer = true;
                                        }
                                    });
                                    if obj.stroke_enabled {
                                        if ui.add(egui::Slider::new(&mut obj.stroke_width, 0.5..=40.0).text("Stroke px")).changed() {
                                            modified_layer = true;
                                        }
                                    }
                                    if ui.add(egui::Slider::new(&mut obj.opacity, 0..=255).text("Opacity")).changed() {
                                        modified_layer = true;
                                    }
                                });
                        }
                    }
                }
            }
            app.selected_vector_obj = sel_obj;
            app.tool_settings.vector_edit_mode = edit_mode;
        });

    if modified_layer {
        if let Some(doc) = app.active_doc_mut() {
            doc.active_layer_mut().rerender_smart();
            doc.mark_dirty_all();
            if let Some(lbl) = commit_history_label {
                doc.push_history(lbl);
            }
        }
    }

    app.show_vector_logo_panel = open;
    let _ = Stroke::NONE;
    let _ = Ui::available_width;
}
