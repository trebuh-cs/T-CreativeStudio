use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};

use crate::engine::{BlendMode, Layer, LayerKind, LayerStyle, Surface};

const PIT_MAGIC: &[u8; 8] = b"PAINTIT1";

#[derive(Serialize, Deserialize)]
struct PitHeader {
    version: u32,
    width: u32,
    height: u32,
    layers: Vec<PitLayerMeta>,
}

#[derive(Serialize, Deserialize)]
struct PitLayerMeta {
    #[serde(default)]
    id: u64,
    name: String,
    visible: bool,
    opacity: u8,
    blend_mode: BlendMode,
    compressed_len: u64,
    #[serde(default)]
    compressed_mask_len: u64,
    #[serde(default = "default_true")]
    mask_enabled: bool,
    #[serde(default)]
    clipped: bool,
    #[serde(default)]
    style: LayerStyle,
    #[serde(default)]
    kind: LayerKind,
    #[serde(default)]
    group_id: Option<u64>,
}

fn default_true() -> bool {
    true
}

/// Save a multi-layer PaintIt `.pit` project file (lossless, zlib-compressed, v2 backwards-compatible with v1).
pub fn save_pit(path: &Path, width: u32, height: u32, layers: &[Layer]) -> Result<(), String> {
    let mut compressed_blobs = Vec::with_capacity(layers.len() * 2);
    let mut metas = Vec::with_capacity(layers.len());

    for layer in layers {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&layer.surface.data)
            .map_err(|e| format!("Failed to compress layer '{}': {e}", layer.name))?;
        let blob = enc
            .finish()
            .map_err(|e| format!("Failed to finalize layer '{}': {e}", layer.name))?;

        let mask_blob = if let Some(m) = &layer.mask {
            let mut menc = ZlibEncoder::new(Vec::new(), Compression::default());
            menc.write_all(m).map_err(|e| e.to_string())?;
            Some(menc.finish().map_err(|e| e.to_string())?)
        } else {
            None
        };

        metas.push(PitLayerMeta {
            id: layer.id,
            name: layer.name.clone(),
            visible: layer.visible,
            opacity: layer.opacity,
            blend_mode: layer.blend_mode,
            compressed_len: blob.len() as u64,
            compressed_mask_len: mask_blob.as_ref().map(|b| b.len() as u64).unwrap_or(0),
            mask_enabled: layer.mask_enabled,
            clipped: layer.clipped,
            style: layer.style.clone(),
            kind: layer.kind.clone(),
            group_id: layer.group_id,
        });
        compressed_blobs.push(blob);
        if let Some(mb) = mask_blob {
            compressed_blobs.push(mb);
        }
    }

    let header = PitHeader {
        version: 2,
        width,
        height,
        layers: metas,
    };
    let header_json = serde_json::to_vec(&header).map_err(|e| e.to_string())?;

    let file = File::create(path).map_err(|e| format!("Failed to create file: {e}"))?;
    let mut w = BufWriter::new(file);
    w.write_all(PIT_MAGIC).map_err(|e| e.to_string())?;
    w.write_all(&(header_json.len() as u32).to_le_bytes())
        .map_err(|e| e.to_string())?;
    w.write_all(&header_json).map_err(|e| e.to_string())?;
    for blob in compressed_blobs {
        w.write_all(&blob).map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// Load a multi-layer PaintIt `.pit` project file (v1 & v2).
pub fn load_pit(path: &Path) -> Result<(u32, u32, Vec<Layer>), String> {
    let file = File::open(path).map_err(|e| format!("Failed to open file: {e}"))?;
    let mut r = BufReader::new(file);

    let mut magic = [0u8; 8];
    r.read_exact(&mut magic)
        .map_err(|_| "Not a valid T-CreativeStudio (.tcs / .pit) file".to_string())?;
    if &magic != PIT_MAGIC {
        return Err("Unrecognized T-CreativeStudio project file header".to_string());
    }

    let mut len_buf = [0u8; 4];
    r.read_exact(&mut len_buf).map_err(|e| e.to_string())?;
    let header_len = u32::from_le_bytes(len_buf) as usize;
    let mut header_bytes = vec![0u8; header_len];
    r.read_exact(&mut header_bytes).map_err(|e| e.to_string())?;

    let header: PitHeader =
        serde_json::from_slice(&header_bytes).map_err(|e| format!("Corrupt .pit header: {e}"))?;
    let expected_raw = (header.width as usize) * (header.height as usize) * 4;
    let expected_mask = (header.width as usize) * (header.height as usize);

    let mut layers = Vec::with_capacity(header.layers.len());
    for meta in header.layers {
        let mut blob = vec![0u8; meta.compressed_len as usize];
        r.read_exact(&mut blob)
            .map_err(|e| format!("Truncated layer '{}': {e}", meta.name))?;
        let mut dec = ZlibDecoder::new(&blob[..]);
        let mut raw = Vec::with_capacity(expected_raw);
        dec.read_to_end(&mut raw)
            .map_err(|e| format!("Failed to decompress layer '{}': {e}", meta.name))?;
        let is_group = matches!(meta.kind, LayerKind::Group { .. });
        let surf = if is_group {
            // Group folders hold no pixels — accept both compact 1×1 (4-byte) and legacy full-canvas blobs!
            if raw.len() != 4 && raw.len() != expected_raw {
                return Err(format!("Layer '{}' pixel buffer size mismatch", meta.name));
            }
            Surface::new(1, 1)
        } else {
            if raw.len() != expected_raw {
                return Err(format!("Layer '{}' pixel buffer size mismatch", meta.name));
            }
            Surface::from_rgba_vec(header.width, header.height, raw)
        };

        let mask = if meta.compressed_mask_len > 0 {
            let mut mblob = vec![0u8; meta.compressed_mask_len as usize];
            r.read_exact(&mut mblob)
                .map_err(|e| format!("Truncated mask '{}': {e}", meta.name))?;
            let mut mdec = ZlibDecoder::new(&mblob[..]);
            let mut mraw = Vec::with_capacity(expected_mask);
            mdec.read_to_end(&mut mraw).map_err(|e| e.to_string())?;
            if mraw.len() == expected_mask {
                Some(mraw)
            } else {
                None
            }
        } else {
            None
        };

        let mut layer = Layer::from_surface(meta.name, surf);
        if meta.id != 0 {
            layer.id = meta.id;
        }
        layer.visible = meta.visible;
        layer.opacity = meta.opacity;
        layer.blend_mode = meta.blend_mode;
        layer.mask = mask;
        layer.mask_enabled = meta.mask_enabled;
        layer.clipped = meta.clipped;
        layer.style = meta.style;
        layer.kind = meta.kind;
        layer.group_id = meta.group_id;
        layers.push(layer);
    }

    Ok((header.width, header.height, layers))
}
