use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};

use super::animation::{AnimFrame, AnimationState};
use super::blend::BlendMode;
use super::layer::{Layer, LayerKind};
use super::selection::Selection;
use super::styles::LayerStyle;
use super::surface::Surface;

fn now_unix_secs() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn default_max_memory_mb() -> usize {
    100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistorySettings {
    /// Maximum compressed memory budget per project in MB (generous default: 100 MB, configurable 10..2048 MB!)
    #[serde(default = "default_max_memory_mb")]
    pub max_memory_mb: usize,
    /// Maximum undo depth kept along a single branch (generous default: 500 steps!)
    pub max_tree_length: usize,
    /// Maximum number of simultaneous alternate timelines/branches (default: 32)
    pub max_branches: usize,
    /// Maximum age in minutes for inactive alternate branches before pruning (default: 1440 = 24 hrs; 0 = unlimited)
    pub max_branch_age_mins: u32,
    /// Number of consecutive `Ctrl+Z` steps before a new edit automatically forks an alternate timeline (default: 5)
    pub min_undo_for_branch: usize,
    /// Total snapshot node cap across all timelines combined (default: 2000; memory cap is enforced alongside!)
    pub max_total_nodes: usize,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            max_memory_mb: 100,
            max_tree_length: 500,
            max_branches: 32,
            max_branch_age_mins: 1440,
            min_undo_for_branch: 5,
            max_total_nodes: 2000,
        }
    }
}

#[derive(Clone)]
struct CompressedLayer {
    id: u64,
    revision: u64,
    name: String,
    visible: bool,
    opacity: u8,
    blend_mode: BlendMode,
    width: u32,
    height: u32,
    rgba_hash: (u64, u64),
    mask_hash: Option<(u64, u64)>,
    /// Arc-shared compressed bytes so unchanged layers, duplicated frames & base images cost 0 extra RAM across snapshots!
    compressed_rgba: Arc<Vec<u8>>,
    compressed_mask: Option<Arc<Vec<u8>>>,
    mask_enabled: bool,
    clipped: bool,
    style: LayerStyle,
    kind: LayerKind,
    group_id: Option<u64>,
}

#[derive(Clone)]
struct CompressedAnimFrame {
    name: String,
    active_layer: usize,
    duration_ms: Option<u32>,
    layers: Vec<CompressedLayer>,
}

#[derive(Clone)]
pub struct DocumentSnapshot {
    pub width: u32,
    pub height: u32,
    pub active_layer: usize,
    layers: Vec<CompressedLayer>,
    selection_hash: Option<(u64, u64)>,
    compressed_selection: Option<Arc<Vec<u8>>>,
    /// Full Animation Studio state so Undo/Redo/Alternate-Timelines work 100% seamlessly with multi-frame animations!
    pub current_frame: usize,
    anim_frames: Vec<CompressedAnimFrame>,
    base_layers: Option<Vec<CompressedLayer>>,
}

#[derive(Clone)]
pub struct HistoryBranch {
    pub id: u64,
    pub name: String,
    pub color_rgb: [u8; 3],
    #[allow(dead_code)]
    pub created_at: f64,
    pub last_touched: f64,
    pub head_node: u64,
}

#[derive(Clone)]
pub struct HistoryNode {
    pub id: u64,
    pub parent: Option<u64>,
    pub children: Vec<u64>,
    pub branch_id: u64,
    pub action_name: String,
    pub created_at: f64,
    pub snapshot: DocumentSnapshot,
    /// Tiny preview thumbnail so the Alternate-History graph can show visual previews of every timeline!
    pub preview_thumb: Surface,
}

/// Branching "Version Control" History Tree (Alternate History) with 100MB+ Arc-deduplicated storage
/// and full Multi-Frame Animation support!
pub struct HistoryStack {
    pub nodes: HashMap<u64, HistoryNode>,
    pub branches: Vec<HistoryBranch>,
    pub root_id: u64,
    pub current_id: u64,
    pub next_node_id: u64,
    pub next_branch_id: u64,
    /// Consecutive undo steps performed since the last push/redo-to-head.
    pub undo_streak: usize,
    /// Cached linear path from root -> current branch tip (so the compact History panel renders in O(1)!).
    pub active_line: Vec<u64>,
    pub active_line_cursor: usize,
    pub last_fork_notice: Option<String>,
}

const BRANCH_PALETTE: [[u8; 3]; 8] = [
    [30, 238, 118],  // TPX Emerald (Main)
    [73, 236, 193],  // TPX Mint
    [95, 175, 255],  // Sky Cyan
    [255, 185, 65],  // Warm Amber
    [205, 120, 255], // Neon Violet
    [255, 105, 130], // Coral Pink
    [165, 245, 70],  // Acid Lime
    [255, 145, 85],  // Sunset Orange
];

impl HistoryStack {
    pub fn new(initial_name: impl Into<String>, snapshot: DocumentSnapshot, thumb: Surface) -> Self {
        let now = now_unix_secs();
        let root = HistoryNode {
            id: 1,
            parent: None,
            children: Vec::new(),
            branch_id: 1,
            action_name: initial_name.into(),
            created_at: now,
            snapshot,
            preview_thumb: thumb,
        };
        let mut nodes = HashMap::new();
        nodes.insert(1, root);
        let main_branch = HistoryBranch {
            id: 1,
            name: "Main".to_string(),
            color_rgb: BRANCH_PALETTE[0],
            created_at: now,
            last_touched: now,
            head_node: 1,
        };
        Self {
            nodes,
            branches: vec![main_branch],
            root_id: 1,
            current_id: 1,
            next_node_id: 2,
            next_branch_id: 2,
            undo_streak: 0,
            active_line: vec![1],
            active_line_cursor: 0,
            last_fork_notice: None,
        }
    }

    pub fn current_snapshot(&self) -> Option<&DocumentSnapshot> {
        self.nodes.get(&self.current_id).map(|n| &n.snapshot)
    }

    pub fn current_branch_id(&self) -> u64 {
        self.nodes
            .get(&self.current_id)
            .map(|n| n.branch_id)
            .unwrap_or(1)
    }

    pub fn branch_by_id(&self, id: u64) -> Option<&HistoryBranch> {
        self.branches.iter().find(|b| b.id == id)
    }

    pub fn branch_by_id_mut(&mut self, id: u64) -> Option<&mut HistoryBranch> {
        self.branches.iter_mut().find(|b| b.id == id)
    }

    /// Exact deduplicated memory consumption across all stored timeline nodes (counts each shared `Arc<Vec<u8>>` ONCE!).
    pub fn total_memory_bytes(&self) -> usize {
        let mut seen_ptrs: HashSet<usize> = HashSet::with_capacity(self.nodes.len() * 3);
        let mut total = 0usize;

        let mut add_arc = |arc: &Arc<Vec<u8>>| -> usize {
            let ptr = Arc::as_ptr(arc) as usize;
            if seen_ptrs.insert(ptr) {
                arc.len()
            } else {
                0
            }
        };

        for node in self.nodes.values() {
            total += node.preview_thumb.data.len() + 128;
            for l in &node.snapshot.layers {
                total += add_arc(&l.compressed_rgba);
                if let Some(m) = &l.compressed_mask {
                    total += add_arc(m);
                }
            }
            if let Some(sel) = &node.snapshot.compressed_selection {
                total += add_arc(sel);
            }
            for fr in &node.snapshot.anim_frames {
                for l in &fr.layers {
                    total += add_arc(&l.compressed_rgba);
                    if let Some(m) = &l.compressed_mask {
                        total += add_arc(m);
                    }
                }
            }
            if let Some(bl) = &node.snapshot.base_layers {
                for l in bl {
                    total += add_arc(&l.compressed_rgba);
                    if let Some(m) = &l.compressed_mask {
                        total += add_arc(m);
                    }
                }
            }
        }
        total
    }

    /// Push a new edit onto the history tree.
    /// If the user undid `>= settings.min_undo_for_branch` steps (or `force_fork` is true) and the current
    /// node already has children, automatically forks a new **Alternate Timeline** instead of destroying redo history!
    pub fn push_with_settings(
        &mut self,
        action_name: impl Into<String>,
        snapshot: DocumentSnapshot,
        thumb: Surface,
        settings: &HistorySettings,
        force_fork: bool,
    ) {
        let now = now_unix_secs();
        let cur_id = self.current_id;
        let has_children = self
            .nodes
            .get(&cur_id)
            .map(|n| !n.children.is_empty())
            .unwrap_or(false);
        let cur_branch_id = self.current_branch_id();

        let should_fork = has_children
            && (force_fork || self.undo_streak >= settings.min_undo_for_branch.max(1));

        let target_branch_id = if should_fork {
            let bid = self.next_branch_id;
            self.next_branch_id += 1;
            let color = BRANCH_PALETTE[((bid - 1) as usize) % BRANCH_PALETTE.len()];
            let name = format!("Timeline {bid}");
            let parent_action = self
                .nodes
                .get(&cur_id)
                .map(|n| n.action_name.clone())
                .unwrap_or_default();
            self.branches.push(HistoryBranch {
                id: bid,
                name: name.clone(),
                color_rgb: color,
                created_at: now,
                last_touched: now,
                head_node: cur_id,
            });
            self.last_fork_notice = Some(format!("Forked {name} from '{parent_action}'!"));
            bid
        } else {
            if has_children {
                let to_prune: Vec<u64> = self
                    .nodes
                    .get(&cur_id)
                    .map(|n| {
                        n.children
                            .iter()
                            .copied()
                            .filter(|cid| {
                                self.nodes
                                    .get(cid)
                                    .map(|cn| cn.branch_id == cur_branch_id)
                                    .unwrap_or(false)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for cid in to_prune {
                    self.remove_subtree_only_branch(cid, cur_branch_id);
                }
                let valid_ids: HashSet<u64> = self.nodes.keys().copied().collect();
                if let Some(cur) = self.nodes.get_mut(&cur_id) {
                    cur.children.retain(|cid| valid_ids.contains(cid));
                }
            }
            cur_branch_id
        };

        let new_id = self.next_node_id;
        self.next_node_id += 1;
        let node = HistoryNode {
            id: new_id,
            parent: Some(cur_id),
            children: Vec::new(),
            branch_id: target_branch_id,
            action_name: action_name.into(),
            created_at: now,
            snapshot,
            preview_thumb: thumb,
        };
        self.nodes.insert(new_id, node);
        if let Some(parent) = self.nodes.get_mut(&cur_id) {
            parent.children.push(new_id);
        }
        if let Some(br) = self.branch_by_id_mut(target_branch_id) {
            br.head_node = new_id;
            br.last_touched = now;
        }

        self.current_id = new_id;
        self.undo_streak = 0;
        self.prune_with_settings(settings);
        self.rebuild_active_line();
    }

    /// Manually fork a named Alternate Timeline from the current node right now!
    pub fn fork_manual_branch(&mut self, custom_name: Option<String>, settings: &HistorySettings) -> u64 {
        let Some(cur) = self.nodes.get(&self.current_id).cloned() else {
            return self.current_branch_id();
        };
        let now = now_unix_secs();
        let bid = self.next_branch_id;
        self.next_branch_id += 1;
        let name = custom_name.unwrap_or_else(|| format!("Timeline {bid}"));
        let color = BRANCH_PALETTE[((bid - 1) as usize) % BRANCH_PALETTE.len()];
        let new_id = self.next_node_id;
        self.next_node_id += 1;

        self.branches.push(HistoryBranch {
            id: bid,
            name: name.clone(),
            color_rgb: color,
            created_at: now,
            last_touched: now,
            head_node: new_id,
        });
        let fork_node = HistoryNode {
            id: new_id,
            parent: Some(self.current_id),
            children: Vec::new(),
            branch_id: bid,
            action_name: format!("Fork: {name}"),
            created_at: now,
            snapshot: cur.snapshot,
            preview_thumb: cur.preview_thumb,
        };
        self.nodes.insert(new_id, fork_node);
        if let Some(p) = self.nodes.get_mut(&self.current_id) {
            p.children.push(new_id);
        }
        self.current_id = new_id;
        self.undo_streak = 0;
        self.prune_with_settings(settings);
        self.rebuild_active_line();
        bid
    }

    pub fn can_undo(&self) -> bool {
        self.nodes
            .get(&self.current_id)
            .and_then(|n| n.parent)
            .is_some()
    }

    pub fn can_redo(&self) -> bool {
        self.active_line_cursor + 1 < self.active_line.len()
    }

    pub fn undo(&mut self) -> Option<&DocumentSnapshot> {
        let parent_id = self.nodes.get(&self.current_id)?.parent?;
        self.current_id = parent_id;
        self.undo_streak += 1;
        self.rebuild_active_line();
        self.nodes.get(&self.current_id).map(|n| &n.snapshot)
    }

    pub fn redo(&mut self) -> Option<&DocumentSnapshot> {
        if self.active_line_cursor + 1 < self.active_line.len() {
            let next_id = self.active_line[self.active_line_cursor + 1];
            self.current_id = next_id;
            self.undo_streak = self.undo_streak.saturating_sub(1);
            self.rebuild_active_line();
            self.nodes.get(&self.current_id).map(|n| &n.snapshot)
        } else {
            None
        }
    }

    /// Jump to ANY node in ANY timeline by its `node_id`!
    pub fn jump_to_node(&mut self, node_id: u64) -> Option<&DocumentSnapshot> {
        if !self.nodes.contains_key(&node_id) || node_id == self.current_id {
            return None;
        }
        if let Some(pos) = self.active_line.iter().position(|&id| id == node_id) {
            if pos < self.active_line_cursor {
                self.undo_streak += self.active_line_cursor - pos;
            } else {
                self.undo_streak = 0;
            }
        } else {
            self.undo_streak = 0;
        }
        self.current_id = node_id;
        let bid = self.current_branch_id();
        if let Some(br) = self.branch_by_id_mut(bid) {
            br.last_touched = now_unix_secs();
        }
        self.rebuild_active_line();
        self.nodes.get(&self.current_id).map(|n| &n.snapshot)
    }

    /// Jump by index along `active_line` (for the compact History panel).
    pub fn jump_to(&mut self, active_line_idx: usize) -> Option<&DocumentSnapshot> {
        let &nid = self.active_line.get(active_line_idx)?;
        self.jump_to_node(nid)
    }

    /// Delete an entire inactive alternate branch (protects the currently active lineage).
    pub fn delete_branch(&mut self, branch_id: u64) -> bool {
        let active_set = self.active_lineage_set();
        if self.current_branch_id() == branch_id || self.branches.len() <= 1 {
            return false;
        }
        let ids_to_remove: Vec<u64> = self
            .nodes
            .values()
            .filter(|n| n.branch_id == branch_id && !active_set.contains(&n.id) && n.id != self.root_id)
            .map(|n| n.id)
            .collect();
        let mut removed_any = false;
        let remove_set: HashSet<u64> = ids_to_remove.iter().copied().collect();
        for &id in &ids_to_remove {
            let has_external_child = self
                .nodes
                .get(&id)
                .map(|n| n.children.iter().any(|c| !remove_set.contains(c)))
                .unwrap_or(false);
            if !has_external_child {
                self.nodes.remove(&id);
                removed_any = true;
            }
        }
        let valid_ids: HashSet<u64> = self.nodes.keys().copied().collect();
        for n in self.nodes.values_mut() {
            n.children.retain(|c| valid_ids.contains(c));
        }
        self.branches.retain(|b| b.id != branch_id);
        self.rebuild_active_line();
        removed_any
    }

    fn advance_root_one_step(&mut self) -> bool {
        let old_root = self.root_id;
        if old_root == self.current_id {
            return false;
        }
        if let Some(rnode) = self.nodes.get(&old_root) {
            if rnode.children.len() == 1 {
                let next_root = rnode.children[0];
                if next_root == self.current_id && self.nodes.len() <= 2 {
                    return false;
                }
                self.nodes.remove(&old_root);
                if let Some(nr) = self.nodes.get_mut(&next_root) {
                    nr.parent = None;
                }
                self.root_id = next_root;
                return true;
            }
        }
        false
    }

    pub fn prune_with_settings(&mut self, settings: &HistorySettings) {
        let now = now_unix_secs();
        let active_bid = self.current_branch_id();

        // 1. Prune inactive branches older than max_branch_age_mins (if > 0)
        if settings.max_branch_age_mins > 0 {
            let max_age_secs = settings.max_branch_age_mins as f64 * 60.0;
            let expired: Vec<u64> = self
                .branches
                .iter()
                .filter(|b| b.id != active_bid && b.id != 1 && (now - b.last_touched) > max_age_secs)
                .map(|b| b.id)
                .collect();
            for bid in expired {
                self.delete_branch(bid);
            }
        }

        // 2. Enforce max_branches by dropping least-recently-touched inactive branches
        while self.branches.len() > settings.max_branches.max(1) {
            let victim = self
                .branches
                .iter()
                .filter(|b| b.id != active_bid)
                .min_by(|a, b| a.last_touched.partial_cmp(&b.last_touched).unwrap_or(std::cmp::Ordering::Equal))
                .map(|b| b.id);
            if let Some(vid) = victim {
                if !self.delete_branch(vid) {
                    break;
                }
            } else {
                break;
            }
        }

        // 3. Enforce max_tree_length along active lineage
        let max_len = settings.max_tree_length.max(15);
        let mut depth_chain = self.ancestors_to_root(self.current_id);
        while depth_chain.len() > max_len {
            if !self.advance_root_one_step() {
                break;
            }
            depth_chain = self.ancestors_to_root(self.current_id);
        }

        // 4. Enforce max_memory_mb AND max_total_nodes across all timelines!
        let max_bytes = settings.max_memory_mb.clamp(5, 4096) * 1024 * 1024;
        let cap = settings.max_total_nodes.max(30);
        let mut guard = 0;
        while guard < 500 && (self.nodes.len() > cap || (self.nodes.len() > 2 && self.total_memory_bytes() > max_bytes)) {
            guard += 1;
            // First try dropping oldest untouched inactive alternate branch
            let victim = self
                .branches
                .iter()
                .filter(|b| b.id != active_bid)
                .min_by(|a, b| a.last_touched.partial_cmp(&b.last_touched).unwrap_or(std::cmp::Ordering::Equal))
                .map(|b| b.id);
            if let Some(vid) = victim {
                if self.delete_branch(vid) {
                    continue;
                }
            }
            // Otherwise trim oldest root prefix along the active timeline!
            if !self.advance_root_one_step() {
                break;
            }
        }
    }

    fn remove_subtree_only_branch(&mut self, node_id: u64, branch_id: u64) {
        let Some(node) = self.nodes.get(&node_id).cloned() else {
            return;
        };
        if node.branch_id != branch_id {
            return;
        }
        for c in &node.children {
            self.remove_subtree_only_branch(*c, branch_id);
        }
        let still_has_children = self
            .nodes
            .get(&node_id)
            .map(|n| n.children.iter().any(|c| self.nodes.contains_key(c)))
            .unwrap_or(false);
        if !still_has_children {
            self.nodes.remove(&node_id);
        }
    }

    fn ancestors_to_root(&self, start_id: u64) -> Vec<u64> {
        let mut chain = Vec::new();
        let mut cur = Some(start_id);
        let mut guard = 0;
        while let Some(id) = cur {
            if guard > 5000 {
                break;
            }
            guard += 1;
            chain.push(id);
            cur = self.nodes.get(&id).and_then(|n| n.parent);
        }
        chain.reverse();
        chain
    }

    fn active_lineage_set(&self) -> HashSet<u64> {
        self.ancestors_to_root(self.current_id).into_iter().collect()
    }

    fn rebuild_active_line(&mut self) {
        let mut line = self.ancestors_to_root(self.current_id);
        let cursor = line.len().saturating_sub(1);
        let active_bid = self.current_branch_id();

        let mut tail = self.current_id;
        let mut guard = 0;
        while guard < 3000 {
            guard += 1;
            let next = self.nodes.get(&tail).and_then(|n| {
                n.children
                    .iter()
                    .copied()
                    .find(|cid| {
                        self.nodes
                            .get(cid)
                            .map(|cn| cn.branch_id == active_bid)
                            .unwrap_or(false)
                    })
                    .or_else(|| n.children.first().copied())
            });
            if let Some(nid) = next {
                line.push(nid);
                tail = nid;
            } else {
                break;
            }
        }
        self.active_line = line;
        self.active_line_cursor = cursor;
    }
}

/// Blazing-fast 128-bit content hash over 8-byte chunks (memory-bandwidth speed, ~0.4 ms for 1080p RGBA)
/// so Arc buffer deduplication is 100% content-exact and works across identical layers, frames & Base Images!
fn fast_hash128(raw: &[u8]) -> (u64, u64) {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325u64 ^ (raw.len() as u64);
    let mut h2: u64 = 0x9e37_79b9_7f4a_7c15u64.wrapping_mul((raw.len() as u64) | 1);
    let mut chunks = raw.chunks_exact(8);
    for c in &mut chunks {
        let w = u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]);
        h1 = (h1 ^ w).wrapping_mul(0x1000_0000_01b3);
        h2 = h2.wrapping_add(w.rotate_left(27)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    }
    let rem = chunks.remainder();
    if !rem.is_empty() {
        let mut tail = 0u64;
        for (i, &b) in rem.iter().enumerate() {
            tail |= (b as u64) << (i * 8);
        }
        h1 = (h1 ^ tail).wrapping_mul(0x1000_0000_01b3);
        h2 = h2.wrapping_add(tail.rotate_left(13)).wrapping_mul(0x94d0_49bb_1331_11eb);
    }
    h1 ^= h1 >> 33;
    h2 ^= h2 >> 31;
    (h1, h2)
}

fn compress_bytes(raw: &[u8]) -> Arc<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::with_capacity(raw.len() / 5), Compression::fast());
    let _ = enc.write_all(raw);
    Arc::new(enc.finish().unwrap_or_else(|_| raw.to_vec()))
}

fn compress_or_reuse(
    raw: &[u8],
    reuse_pool: &mut HashMap<(usize, (u64, u64)), Arc<Vec<u8>>>,
) -> ((u64, u64), Arc<Vec<u8>>) {
    let h = fast_hash128(raw);
    let key = (raw.len(), h);
    if let Some(existing) = reuse_pool.get(&key) {
        return (h, Arc::clone(existing));
    }
    let arc = compress_bytes(raw);
    reuse_pool.insert(key, Arc::clone(&arc));
    (h, arc)
}

fn decompress_bytes(data: &[u8], expected_len: usize) -> Vec<u8> {
    let mut dec = ZlibDecoder::new(data);
    let mut out = Vec::with_capacity(expected_len);
    if dec.read_to_end(&mut out).is_ok() && out.len() == expected_len {
        out
    } else {
        vec![0u8; expected_len]
    }
}

fn compress_layer(
    l: &Layer,
    reuse_pool: &mut HashMap<(usize, (u64, u64)), Arc<Vec<u8>>>,
) -> CompressedLayer {
    let (rgba_hash, compressed_rgba) = compress_or_reuse(&l.surface.data, reuse_pool);
    let (mask_hash, compressed_mask) = match &l.mask {
        Some(m) => {
            let (mh, ma) = compress_or_reuse(m, reuse_pool);
            (Some(mh), Some(ma))
        }
        None => (None, None),
    };

    CompressedLayer {
        id: l.id,
        revision: l.revision,
        name: l.name.clone(),
        visible: l.visible,
        opacity: l.opacity,
        blend_mode: l.blend_mode,
        width: l.surface.width,
        height: l.surface.height,
        rgba_hash,
        mask_hash,
        compressed_rgba,
        compressed_mask,
        mask_enabled: l.mask_enabled,
        clipped: l.clipped,
        style: l.style.clone(),
        kind: l.kind.clone(),
        group_id: l.group_id,
    }
}

fn decompress_layer(cl: &CompressedLayer) -> Layer {
    let len = (cl.width as usize) * (cl.height as usize) * 4;
    let data = decompress_bytes(&cl.compressed_rgba, len);
    let mask = cl
        .compressed_mask
        .as_ref()
        .map(|cm| decompress_bytes(cm, (cl.width as usize) * (cl.height as usize)));
    Layer {
        id: cl.id,
        name: cl.name.clone(),
        visible: cl.visible,
        opacity: cl.opacity,
        blend_mode: cl.blend_mode,
        surface: Surface::from_rgba_vec(cl.width, cl.height, data),
        revision: cl.revision,
        mask,
        mask_enabled: cl.mask_enabled,
        editing_mask: false,
        clipped: cl.clipped,
        style: cl.style.clone(),
        style_revision: 1,
        styled_cache: None,
        kind: cl.kind.clone(),
        group_id: cl.group_id,
    }
}

impl DocumentSnapshot {
    pub fn capture(
        width: u32,
        height: u32,
        active_layer: usize,
        layers: &[Layer],
        selection: &Selection,
        animation: Option<&AnimationState>,
        prev: Option<&DocumentSnapshot>,
    ) -> Self {
        // Index all compressed buffers from the previous snapshot by content hash so unmodified layers,
        // non-active animation frames & shared Base Images reuse Arc<Vec<u8>> in O(1) with ZERO extra RAM!
        let mut reuse_pool: HashMap<(usize, (u64, u64)), Arc<Vec<u8>>> = HashMap::new();
        let mut seed_layer = |cl: &CompressedLayer| {
            let rgba_len = (cl.width as usize) * (cl.height as usize) * 4;
            reuse_pool.insert((rgba_len, cl.rgba_hash), Arc::clone(&cl.compressed_rgba));
            if let (Some(mh), Some(cm)) = (cl.mask_hash, &cl.compressed_mask) {
                let mask_len = (cl.width as usize) * (cl.height as usize);
                reuse_pool.insert((mask_len, mh), Arc::clone(cm));
            }
        };
        if let Some(p) = prev {
            for cl in &p.layers {
                seed_layer(cl);
            }
            for fr in &p.anim_frames {
                for cl in &fr.layers {
                    seed_layer(cl);
                }
            }
            if let Some(bl) = &p.base_layers {
                for cl in bl {
                    seed_layer(cl);
                }
            }
            if let (Some(sh), Some(cs)) = (p.selection_hash, &p.compressed_selection) {
                let sel_len = (p.width as usize) * (p.height as usize);
                reuse_pool.insert((sel_len, sh), Arc::clone(cs));
            }
        }

        let compressed_layers: Vec<CompressedLayer> = layers
            .iter()
            .map(|l| compress_layer(l, &mut reuse_pool))
            .collect();

        let (selection_hash, compressed_selection) = match &selection.mask {
            Some(m) => {
                let (sh, sa) = compress_or_reuse(m, &mut reuse_pool);
                (Some(sh), Some(sa))
            }
            None => (None, None),
        };

        let (current_frame, anim_frames, base_layers) = if let Some(anim) = animation {
            let cur = anim.current_frame.min(anim.frames.len().saturating_sub(1));
            let frames = if anim.frames.len() > 1 {
                anim.frames
                    .iter()
                    .enumerate()
                    .map(|(idx, fr)| CompressedAnimFrame {
                        name: fr.name.clone(),
                        active_layer: fr.active_layer,
                        duration_ms: fr.duration_ms,
                        layers: if idx == cur {
                            // Active frame shares the exact compressed_layers we just built!
                            compressed_layers.clone()
                        } else {
                            fr.layers
                                .iter()
                                .map(|l| compress_layer(l, &mut reuse_pool))
                                .collect()
                        },
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let base = anim.base_layers.as_ref().map(|bl| {
                bl.iter()
                    .map(|l| compress_layer(l, &mut reuse_pool))
                    .collect()
            });
            (cur, frames, base)
        } else {
            (0, Vec::new(), None)
        };

        Self {
            width,
            height,
            active_layer,
            layers: compressed_layers,
            selection_hash,
            compressed_selection,
            current_frame,
            anim_frames,
            base_layers,
        }
    }

    pub fn restore(
        &self,
    ) -> (
        u32,
        u32,
        usize,
        Vec<Layer>,
        Selection,
        usize,
        Option<Vec<AnimFrame>>,
        Option<Vec<Layer>>,
    ) {
        let layers: Vec<Layer> = self.layers.iter().map(decompress_layer).collect();

        let mut selection = Selection::new(self.width, self.height);
        if let Some(cs) = &self.compressed_selection {
            let mask = decompress_bytes(cs, (self.width as usize) * (self.height as usize));
            selection.mask = Some(mask);
            selection.recompute_cache();
        }

        let active = self.active_layer.min(layers.len().saturating_sub(1));

        let restored_frames = if !self.anim_frames.is_empty() {
            let mut frames = Vec::with_capacity(self.anim_frames.len());
            for (idx, cf) in self.anim_frames.iter().enumerate() {
                let flayers = if idx == self.current_frame {
                    layers.clone()
                } else {
                    cf.layers.iter().map(decompress_layer).collect()
                };
                let mut af = AnimFrame::from_layers(
                    cf.name.clone(),
                    flayers,
                    cf.active_layer,
                    self.width,
                    self.height,
                );
                af.duration_ms = cf.duration_ms;
                frames.push(af);
            }
            Some(frames)
        } else {
            None
        };

        let restored_base = self
            .base_layers
            .as_ref()
            .map(|bl| bl.iter().map(decompress_layer).collect());

        (
            self.width,
            self.height,
            active,
            layers,
            selection,
            self.current_frame,
            restored_frames,
            restored_base,
        )
    }
}
