use std::sync::atomic::{AtomicU64, Ordering};

use super::blend::BlendMode;
use super::color::ColorRgba;
use super::surface::Surface;

static NEXT_LAYER_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_layer_id() -> u64 {
    NEXT_LAYER_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub opacity: u8,
    pub blend_mode: BlendMode,
    pub surface: Surface,
    /// Monotonic revision bumped whenever pixels change (used to refresh layer thumbnails lazily).
    pub revision: u64,
}

impl Layer {
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Self {
        Self {
            id: next_layer_id(),
            name: name.into(),
            visible: true,
            opacity: 255,
            blend_mode: BlendMode::Normal,
            surface: Surface::new(width, height),
            revision: 1,
        }
    }

    pub fn new_filled(name: impl Into<String>, width: u32, height: u32, color: ColorRgba) -> Self {
        Self {
            id: next_layer_id(),
            name: name.into(),
            visible: true,
            opacity: 255,
            blend_mode: BlendMode::Normal,
            surface: Surface::filled(width, height, color),
            revision: 1,
        }
    }

    pub fn from_surface(name: impl Into<String>, surface: Surface) -> Self {
        Self {
            id: next_layer_id(),
            name: name.into(),
            visible: true,
            opacity: 255,
            blend_mode: BlendMode::Normal,
            surface,
            revision: 1,
        }
    }

    pub fn duplicate(&self) -> Self {
        Self {
            id: next_layer_id(),
            name: format!("{} (Copy)", self.name),
            visible: self.visible,
            opacity: self.opacity,
            blend_mode: self.blend_mode,
            surface: self.surface.clone(),
            revision: 1,
        }
    }

    #[inline]
    pub fn mark_modified(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}
