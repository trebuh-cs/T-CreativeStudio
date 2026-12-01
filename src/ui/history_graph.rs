use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use egui::{
    pos2, vec2, Align2, Color32, ColorImage, Context, CornerRadius, DragValue, FontId, Pos2, Rect,
    RichText, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui,
};

use crate::engine::{Document, HistorySettings};

use super::{draw_checkerboard, TPX_EMERALD, TPX_MINT};

#[derive(Debug, Clone)]
pub enum HistoryGraphAction {
    JumpToNode(u64),
    ForkBranch(Option<String>),
    DeleteBranch(u64),
    PruneNow,
    SettingsChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GraphTab {
    Timelines,
    Settings,
}

/// Pop-out **Alternate History** Window ("Version Control for Drawing"):
/// Displays a visual multi-branch commit graph with colored rails, live node preview thumbnails,
/// branch renaming/forking/deleting, and full pruning/branching settings!
pub struct HistoryGraphWindow {
    pub open: bool,
    tab: GraphTab,
    hovered_node: Option<u64>,
    new_branch_name: String,
    thumb_cache: HashMap<(u64, u64), TextureHandle>, // (doc_id, node_id) -> texture
    cached_doc_id: u64,
}

impl Default for HistoryGraphWindow {
    fn default() -> Self {
        Self {
            open: false,
            tab: GraphTab::Timelines,
            hovered_node: None,
            new_branch_name: String::new(),
            thumb_cache: HashMap::new(),
            cached_doc_id: 0,
        }
    }
}

impl HistoryGraphWindow {
    /// Release all cached GPU node preview textures (called on CloseDoc or window close!).
    pub fn clear_cache(&mut self) {
        self.thumb_cache.clear();
        self.hovered_node = None;
    }

    pub fn show(
        &mut self,
        ctx: &Context,
        doc: &mut Document,
        global_settings: &mut HistorySettings,
        dark_mode: bool,
    ) -> Vec<HistoryGraphAction> {
        let mut actions = Vec::new();
        if !self.open {
            if !self.thumb_cache.is_empty() {
                self.thumb_cache.clear();
            }
            return actions;
        }
        if self.cached_doc_id != doc.id {
            self.thumb_cache.clear();
            self.cached_doc_id = doc.id;
            self.hovered_node = None;
        } else if !self.thumb_cache.is_empty() {
            // Prune deleted / pruned history node GPU textures immediately!
            let did = doc.id;
            self.thumb_cache
                .retain(|&(d, nid), _| d == did && doc.history.nodes.contains_key(&nid));
        }

        let mut is_open = self.open;
        egui::Window::new("Alternate History — Timeline Tree")
            .id(egui::Id::new("alternate_history_popout_window"))
            .open(&mut is_open)
            .default_size(vec2(720.0, 500.0))
            .min_size(vec2(560.0, 380.0))
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                // Header bar with tab selector & quick stats
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.tab,
                        GraphTab::Timelines,
                        RichText::new("Timeline Graph").strong(),
                    );
                    ui.selectable_value(
                        &mut self.tab,
                        GraphTab::Settings,
                        RichText::new("Tree Settings").strong(),
                    );
                    ui.separator();
                    let used_mb = doc.history.total_memory_bytes() as f64 / (1024.0 * 1024.0);
                    let max_mb = global_settings.max_memory_mb.max(10) as f64;
                    let mem_col = if used_mb / max_mb > 0.85 {
                        Color32::from_rgb(255, 130, 90)
                    } else {
                        TPX_MINT
                    };
                    ui.label(
                        RichText::new(format!(
                            "{} timelines  |  {} snapshots  |  {:.2} / {:.0} MB  |  Undo: {}/{}",
                            doc.history.branches.len(),
                            doc.history.nodes.len(),
                            used_mb,
                            max_mb,
                            doc.history.undo_streak,
                            global_settings.min_undo_for_branch
                        ))
                        .size(11.5)
                        .color(mem_col),
                    );
                });
                ui.separator();

                match self.tab {
                    GraphTab::Timelines => {
                        self.draw_timelines_tab(ctx, ui, doc, dark_mode, &mut actions);
                    }
                    GraphTab::Settings => {
                        self.draw_settings_tab(ui, doc, global_settings, &mut actions);
                    }
                }
            });
        self.open = is_open;
        actions
    }

    fn ensure_thumb(&mut self, ctx: &Context, doc: &Document, node_id: u64) -> Option<TextureHandle> {
        if let Some(h) = self.thumb_cache.get(&(doc.id, node_id)) {
            return Some(h.clone());
        }
        let node = doc.history.nodes.get(&node_id)?;
        let t = &node.preview_thumb;
        if t.width == 0 || t.height == 0 {
            return None;
        }
        let ci = ColorImage::from_rgba_unmultiplied([t.width as usize, t.height as usize], &t.data);
        let h = ctx.load_texture(
            format!("hist_thumb_{}_{}", doc.id, node_id),
            ci,
            TextureOptions::LINEAR,
        );
        self.thumb_cache.insert((doc.id, node_id), h.clone());
        Some(h)
    }

    fn draw_timelines_tab(
        &mut self,
        ctx: &Context,
        ui: &mut Ui,
        doc: &mut Document,
        dark_mode: bool,
        actions: &mut Vec<HistoryGraphAction>,
    ) {
        let now_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);

        // Build chronological ordered list of all nodes (DFS / sorted by created_at + id)
        let mut all_ids: Vec<u64> = doc.history.nodes.keys().copied().collect();
        all_ids.sort_unstable();

        // Assign each branch_id a lane index (0, 1, 2, ...)
        let mut branch_lane: HashMap<u64, usize> = HashMap::new();
        let mut branch_color: HashMap<u64, Color32> = HashMap::new();
        let mut branch_head: HashMap<u64, (String, Color32)> = HashMap::new();
        for (lane, b) in doc.history.branches.iter().enumerate() {
            let col = Color32::from_rgb(b.color_rgb[0], b.color_rgb[1], b.color_rgb[2]);
            branch_lane.insert(b.id, lane);
            branch_color.insert(b.id, col);
            branch_head.insert(b.head_node, (b.name.clone(), col));
        }

        let num_lanes = doc.history.branches.len().max(1);
        let lane_w = 22.0f32;
        let row_h = 28.0f32;
        let graph_left_pad = 16.0f32;
        let rails_width = graph_left_pad + (num_lanes as f32) * lane_w + 14.0;

        // Split: Left 64% Visual Commit Graph, Right 36% Preview + Branch Manager
        ui.columns(2, |cols| {
            // Left: Interactive Git-Style Commit Graph
            cols[0].label(
                RichText::new("Click any node on any timeline to jump there instantly:")
                    .size(11.0)
                    .weak(),
            );
            ScrollArea::both()
                .id_salt("alt_history_graph_scroll")
                .max_height(400.0)
                .auto_shrink([false, false])
                .show(&mut cols[0], |ui| {
                    let total_h = (all_ids.len() as f32 * row_h + 16.0).max(160.0);
                    let total_w = ui.available_width().max(rails_width + 210.0);
                    let (canvas_rect, _) = ui.allocate_exact_size(vec2(total_w, total_h), Sense::hover());

                    let mut node_pos: HashMap<u64, Pos2> = HashMap::with_capacity(all_ids.len());
                    for (row_idx, &nid) in all_ids.iter().enumerate() {
                        if let Some(n) = doc.history.nodes.get(&nid) {
                            let lane = *branch_lane.get(&n.branch_id).unwrap_or(&0);
                            let x = canvas_rect.min.x + graph_left_pad + lane as f32 * lane_w;
                            let y = canvas_rect.min.y + 16.0 + row_idx as f32 * row_h;
                            node_pos.insert(nid, pos2(x, y));
                        }
                    }

                    let painter = ui.painter_at(canvas_rect);

                    // 1. Draw smooth Bezier connectors from every node to its parent
                    for &nid in &all_ids {
                        let Some(n) = doc.history.nodes.get(&nid) else { continue };
                        let Some(pid) = n.parent else { continue };
                        let (Some(&p_pos), Some(&c_pos)) = (node_pos.get(&pid), node_pos.get(&nid)) else {
                            continue;
                        };
                        let col = *branch_color.get(&n.branch_id).unwrap_or(&TPX_EMERALD);
                        let stroke = Stroke::new(2.2, col);
                        if (p_pos.x - c_pos.x).abs() < 1.0 {
                            painter.line_segment([p_pos, c_pos], stroke);
                        } else {
                            // Smooth S-curve branch fork connector!
                            let mid_y = (p_pos.y + c_pos.y) * 0.5;
                            let mut pts = Vec::with_capacity(13);
                            for step in 0..=12 {
                                let t = step as f32 / 12.0;
                                let u = 1.0 - t;
                                let x = u * u * u * p_pos.x
                                    + 3.0 * u * u * t * p_pos.x
                                    + 3.0 * u * t * t * c_pos.x
                                    + t * t * t * c_pos.x;
                                let y = u * u * u * p_pos.y
                                    + 3.0 * u * u * t * mid_y
                                    + 3.0 * u * t * t * mid_y
                                    + t * t * t * c_pos.y;
                                pts.push(pos2(x, y));
                            }
                            painter.add(Shape::line(pts, stroke));
                        }
                    }

                    // 2. Draw interactive commit rows + glowing nodes
                    let current_id = doc.history.current_id;
                    for (row_idx, &nid) in all_ids.iter().enumerate() {
                        let Some(n) = doc.history.nodes.get(&nid) else { continue };
                        let Some(&pt) = node_pos.get(&nid) else { continue };
                        let is_current = nid == current_id;
                        let col = *branch_color.get(&n.branch_id).unwrap_or(&TPX_EMERALD);

                        let row_rect = Rect::from_min_size(
                            pos2(canvas_rect.min.x + 2.0, canvas_rect.min.y + 2.0 + row_idx as f32 * row_h),
                            vec2(total_w - 4.0, row_h - 2.0),
                        );
                        let resp = ui.interact(
                            row_rect,
                            egui::Id::new(("hist_graph_row", doc.id, nid)),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            self.hovered_node = Some(nid);
                        }

                        if is_current || resp.hovered() {
                            let fill = if is_current {
                                Color32::from_rgba_unmultiplied(30, 238, 118, 38)
                            } else {
                                Color32::from_rgba_unmultiplied(255, 255, 255, 14)
                            };
                            painter.rect(
                                row_rect,
                                CornerRadius::same(5),
                                fill,
                                if is_current {
                                    Stroke::new(1.1, TPX_EMERALD)
                                } else {
                                    Stroke::NONE
                                },
                                StrokeKind::Middle,
                            );
                        }

                        // Commit circle node
                        let r = if is_current { 6.5 } else { 4.8 };
                        if is_current {
                            painter.circle_stroke(pt, r + 3.0, Stroke::new(1.5, TPX_EMERALD));
                        }
                        painter.circle_filled(pt, r, col);
                        painter.circle_stroke(
                            pt,
                            r,
                            Stroke::new(
                                1.2,
                                if dark_mode {
                                    Color32::from_rgb(18, 22, 26)
                                } else {
                                    Color32::WHITE
                                },
                            ),
                        );

                        // Commit label + optional HEAD branch pill + age
                        let text_x = canvas_rect.min.x + rails_width;
                        let mut label = n.action_name.clone();
                        if is_current {
                            label = format!("* {label}");
                        }
                        painter.text(
                            pos2(text_x, pt.y),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(if is_current { 12.0 } else { 11.5 }),
                            if is_current {
                                TPX_EMERALD
                            } else {
                                ui.visuals().text_color()
                            },
                        );

                        // Branch HEAD pill on the right
                        if let Some((bname, bcol)) = branch_head.get(&nid) {
                            let pill_w = (bname.len() as f32 * 6.5 + 12.0).clamp(44.0, 110.0);
                            let pill_rect = Rect::from_min_size(
                                pos2(row_rect.max.x - pill_w - 48.0, pt.y - 8.5),
                                vec2(pill_w, 17.0),
                            );
                            painter.rect(
                                pill_rect,
                                CornerRadius::same(4),
                                Color32::from_rgba_unmultiplied(bcol.r(), bcol.g(), bcol.b(), 40),
                                Stroke::new(1.0, *bcol),
                                StrokeKind::Middle,
                            );
                            painter.text(
                                pill_rect.center(),
                                Align2::CENTER_CENTER,
                                bname,
                                FontId::proportional(10.0),
                                *bcol,
                            );
                        }

                        // Relative timestamp
                        let age_s = (now_secs - n.created_at).max(0.0) as u64;
                        let age_str = if age_s < 60 {
                            format!("{age_s}s")
                        } else if age_s < 3600 {
                            format!("{}m", age_s / 60)
                        } else {
                            format!("{}h", age_s / 3600)
                        };
                        painter.text(
                            pos2(row_rect.max.x - 6.0, pt.y),
                            Align2::RIGHT_CENTER,
                            age_str,
                            FontId::proportional(10.0),
                            Color32::from_gray(135),
                        );

                        if resp.clicked() {
                            actions.push(HistoryGraphAction::JumpToNode(nid));
                        }
                    }
                });

            // Right: Live Snapshot Preview + Timeline/Branch Manager
            let inspect_id = self
                .hovered_node
                .filter(|id| doc.history.nodes.contains_key(id))
                .unwrap_or(doc.history.current_id);

            cols[1].group(|ui| {
                if let Some(node) = doc.history.nodes.get(&inspect_id) {
                    let bname = doc
                        .history
                        .branch_by_id(node.branch_id)
                        .map(|b| b.name.as_str())
                        .unwrap_or("Main");
                    ui.label(
                        RichText::new(format!("Snapshot #{inspect_id}: {}", node.action_name))
                            .strong()
                            .size(12.0),
                    );
                    ui.label(RichText::new(format!("Timeline: {bname}")).size(11.0).color(TPX_MINT));
                }

                let preview_box = vec2(ui.available_width().min(220.0), 124.0);
                let (prect, _) = ui.allocate_exact_size(preview_box, Sense::hover());
                draw_checkerboard(ui.painter(), prect, 8.0);
                if let Some(tex) = self.ensure_thumb(ctx, doc, inspect_id) {
                    let sz = tex.size_vec2();
                    let scale = (prect.width() / sz.x.max(1.0)).min(prect.height() / sz.y.max(1.0));
                    let ir = Rect::from_center_size(prect.center(), sz * scale);
                    ui.painter().image(
                        tex.id(),
                        ir,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                ui.painter().rect_stroke(
                    prect,
                    3.0,
                    Stroke::new(1.0, Color32::from_gray(90)),
                    StrokeKind::Middle,
                );
            });

            cols[1].add_space(6.0);

            // Manual Fork Bar
            cols[1].horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_branch_name)
                        .hint_text("New timeline name...")
                        .desired_width(130.0),
                );
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("+ Fork Here")
                                .strong()
                                .color(Color32::from_rgb(12, 20, 16)),
                        )
                        .fill(TPX_EMERALD),
                    )
                    .clicked()
                {
                    let custom = if self.new_branch_name.trim().is_empty() {
                        None
                    } else {
                        Some(self.new_branch_name.trim().to_string())
                    };
                    self.new_branch_name.clear();
                    actions.push(HistoryGraphAction::ForkBranch(custom));
                }
            });

            cols[1].add_space(6.0);
            cols[1].label(RichText::new("All Timelines").strong().size(12.0));

            let active_bid = doc.history.current_branch_id();
            let branch_count = doc.history.branches.len();
            ScrollArea::vertical()
                .id_salt("alt_history_branches_list")
                .max_height(185.0)
                .show(&mut cols[1], |ui| {
                    for b in &mut doc.history.branches {
                        let col = Color32::from_rgb(b.color_rgb[0], b.color_rgb[1], b.color_rgb[2]);
                        let is_active = b.id == active_bid;
                        ui.horizontal(|ui| {
                            let (dot_r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            ui.painter().circle_filled(dot_r.center(), 4.5, col);

                            ui.add(
                                egui::TextEdit::singleline(&mut b.name)
                                    .desired_width(98.0),
                            );

                            if ui
                                .small_button(if is_active { "Active" } else { "Jump" })
                                .clicked()
                            {
                                actions.push(HistoryGraphAction::JumpToNode(b.head_node));
                            }
                            if !is_active && branch_count > 1 && ui.small_button("Del").clicked() {
                                actions.push(HistoryGraphAction::DeleteBranch(b.id));
                            }
                        });
                    }
                });
        });
    }

    fn draw_settings_tab(
        &mut self,
        ui: &mut Ui,
        doc: &mut Document,
        settings: &mut HistorySettings,
        actions: &mut Vec<HistoryGraphAction>,
    ) {
        ui.label(
            RichText::new("Alternate History Version-Control Settings")
                .strong()
                .size(14.0)
                .color(TPX_EMERALD),
        );
        ui.label(
            RichText::new(
                "When you press Ctrl+Z multiple times and start editing again, T-CreativeStudio automatically \
                 forks a new Alternate Timeline instead of erasing your old redo history!",
            )
            .weak()
            .size(11.5),
        );
        ui.add_space(10.0);

        let mut changed = false;
        let used_mb = doc.history.total_memory_bytes() as f64 / (1024.0 * 1024.0);
        let pct = (used_mb / settings.max_memory_mb.max(1) as f64).clamp(0.0, 1.0) as f32;
        ui.add(
            egui::ProgressBar::new(pct)
                .text(format!(
                    "Project History Memory: {:.2} MB / {} MB ({} snapshots)",
                    used_mb,
                    settings.max_memory_mb,
                    doc.history.nodes.len()
                ))
                .fill(if pct > 0.85 {
                    Color32::from_rgb(220, 90, 65)
                } else {
                    Color32::from_rgb(26, 140, 82)
                }),
        );
        ui.add_space(8.0);

        egui::Grid::new("alt_history_settings_grid")
            .num_columns(3)
            .spacing([14.0, 10.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Max Memory per Project:").strong().color(TPX_EMERALD));
                if ui
                    .add(
                        DragValue::new(&mut settings.max_memory_mb)
                            .range(10..=2048)
                            .speed(5)
                            .suffix(" MB"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(RichText::new("Compressed RAM budget per document (default: 100 MB; unchanged layers & frames share memory!)").weak().size(11.0));
                ui.end_row();

                ui.label(RichText::new("Auto-Fork Undo Threshold:").strong());
                if ui
                    .add(
                        DragValue::new(&mut settings.min_undo_for_branch)
                            .range(1..=20)
                            .suffix(" Ctrl+Z"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(RichText::new("Consecutive undos before a new edit forks a timeline (default: 5)").weak().size(11.0));
                ui.end_row();

                ui.label(RichText::new("Max Tree Length (Undo Depth):").strong());
                if ui
                    .add(
                        DragValue::new(&mut settings.max_tree_length)
                            .range(15..=2000)
                            .suffix(" steps"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(RichText::new("Maximum undo steps kept per timeline (default: 500)").weak().size(11.0));
                ui.end_row();

                ui.label(RichText::new("Max Alternate Branches:").strong());
                if ui
                    .add(
                        DragValue::new(&mut settings.max_branches)
                            .range(2..=100)
                            .suffix(" branches"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(RichText::new("Oldest inactive branch is pruned when exceeded (default: 32)").weak().size(11.0));
                ui.end_row();

                ui.label(RichText::new("Max Inactive Branch Age:").strong());
                if ui
                    .add(
                        DragValue::new(&mut settings.max_branch_age_mins)
                            .range(0..=10080)
                            .suffix(" min"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(RichText::new("Auto-expire unused branches after N minutes; 0 = Never (default: 1440 = 24h)").weak().size(11.0));
                ui.end_row();

                ui.label(RichText::new("Max Total Snapshots:").strong());
                if ui
                    .add(
                        DragValue::new(&mut settings.max_total_nodes)
                            .range(50..=5000)
                            .suffix(" nodes"),
                    )
                    .changed()
                {
                    changed = true;
                }
                ui.label(RichText::new("Global snapshot count cap across all timelines (default: 2000)").weak().size(11.0));
                ui.end_row();
            });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Apply & Prune Now").clicked() {
                doc.history_settings = settings.clone();
                actions.push(HistoryGraphAction::PruneNow);
                actions.push(HistoryGraphAction::SettingsChanged);
            }
            if ui.button("Reset to Standard Defaults").clicked() {
                *settings = HistorySettings::default();
                doc.history_settings = settings.clone();
                changed = true;
            }
        });

        if changed {
            doc.history_settings = settings.clone();
            actions.push(HistoryGraphAction::SettingsChanged);
        }
    }
}
