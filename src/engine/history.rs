use std::io::{Read, Write};

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;

use super::blend::BlendMode;
use super::layer::{Layer, LayerKind};
use super::selection::Selection;
use super::styles::LayerStyle;
use super::surface::Surface;

#[derive(Clone)]
struct CompressedLayer {
    id: u64,
    name: String,
    visible: bool,
    opacity: u8,
    blend_mode: BlendMode,
    width: u32,
    height: u32,
    compressed_rgba: Vec<u8>,
    compressed_mask: Option<Vec<u8>>,
    mask_enabled: bool,
    clipped: bool,
    style: LayerStyle,
    kind: LayerKind,
    group_id: Option<u64>,
}

#[derive(Clone)]
pub struct DocumentSnapshot {
    pub width: u32,
    pub height: u32,
    pub active_layer: usize,
    layers: Vec<CompressedLayer>,
    compressed_selection: Option<Vec<u8>>,
}

#[derive(Clone)]
pub struct HistoryEntry {
    pub action_name: String,
    pub snapshot: DocumentSnapshot,
}

pub struct HistoryStack {
    pub entries: Vec<HistoryEntry>,
    pub current: usize,
    pub max_entries: usize,
}

impl HistoryStack {
    pub fn new(initial_name: impl Into<String>, snapshot: DocumentSnapshot) -> Self {
        Self {
            entries: vec![HistoryEntry {
                action_name: initial_name.into(),
                snapshot,
            }],
            current: 0,
            max_entries: 64,
        }
    }

    pub fn push(&mut self, action_name: impl Into<String>, snapshot: DocumentSnapshot) {
        self.entries.truncate(self.current + 1);
        self.entries.push(HistoryEntry {
            action_name: action_name.into(),
            snapshot,
        });
        if self.entries.len() > self.max_entries {
            let overflow = self.entries.len() - self.max_entries;
            self.entries.drain(0..overflow);
        }
        self.current = self.entries.len() - 1;
    }

    pub fn can_undo(&self) -> bool {
        self.current > 0
    }

    pub fn can_redo(&self) -> bool {
        self.current + 1 < self.entries.len()
    }

    pub fn undo(&mut self) -> Option<&DocumentSnapshot> {
        if self.can_undo() {
            self.current -= 1;
            Some(&self.entries[self.current].snapshot)
        } else {
            None
        }
    }

    pub fn redo(&mut self) -> Option<&DocumentSnapshot> {
        if self.can_redo() {
            self.current += 1;
            Some(&self.entries[self.current].snapshot)
        } else {
            None
        }
    }

    pub fn jump_to(&mut self, index: usize) -> Option<&DocumentSnapshot> {
        if index < self.entries.len() && index != self.current {
            self.current = index;
            Some(&self.entries[self.current].snapshot)
        } else {
            None
        }
    }
}

fn compress_bytes(raw: &[u8]) -> Vec<u8> {
    let mut enc = ZlibEncoder::new(Vec::with_capacity(raw.len() / 4), Compression::fast());
    let _ = enc.write_all(raw);
    enc.finish().unwrap_or_else(|_| raw.to_vec())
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

impl DocumentSnapshot {
    pub fn capture(
        width: u32,
        height: u32,
        active_layer: usize,
        layers: &[Layer],
        selection: &Selection,
    ) -> Self {
        let compressed_layers = layers
            .iter()
            .map(|l| CompressedLayer {
                id: l.id,
                name: l.name.clone(),
                visible: l.visible,
                opacity: l.opacity,
                blend_mode: l.blend_mode,
                width: l.surface.width,
                height: l.surface.height,
                compressed_rgba: compress_bytes(&l.surface.data),
                compressed_mask: l.mask.as_ref().map(|m| compress_bytes(m)),
                mask_enabled: l.mask_enabled,
                clipped: l.clipped,
                style: l.style.clone(),
                kind: l.kind.clone(),
                group_id: l.group_id,
            })
            .collect();

        let compressed_selection = selection.mask.as_ref().map(|m| compress_bytes(m));

        Self {
            width,
            height,
            active_layer,
            layers: compressed_layers,
            compressed_selection,
        }
    }

    pub fn restore(&self) -> (u32, u32, usize, Vec<Layer>, Selection) {
        let layers: Vec<Layer> = self
            .layers
            .iter()
            .map(|cl| {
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
                    revision: 1,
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
            })
            .collect();

        let mut selection = Selection::new(self.width, self.height);
        if let Some(cs) = &self.compressed_selection {
            let mask = decompress_bytes(cs, (self.width as usize) * (self.height as usize));
            selection.mask = Some(mask);
            selection.recompute_cache();
        }

        let active = self.active_layer.min(layers.len().saturating_sub(1));
        (self.width, self.height, active, layers, selection)
    }
}
