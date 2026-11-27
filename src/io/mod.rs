pub mod pit_format;

use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::engine::{ColorRgba, Document, Surface};

pub enum LoadedDocument {
    Flat(Surface),
    Layered(u32, u32, Vec<crate::engine::Layer>),
}

/// Load any supported image format (PNG, JPEG, WebP, BMP, TIFF, GIF, TGA, ICO) or native `.pit` layered project.
pub fn load_file(path: &Path) -> Result<LoadedDocument, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "pit" {
        let (w, h, layers) = pit_format::load_pit(path)?;
        return Ok(LoadedDocument::Layered(w, h, layers));
    }

    let img = image::open(path).map_err(|e| format!("Failed to open image: {e}"))?;
    let rgba = img.to_rgba8();
    Ok(LoadedDocument::Flat(Surface::from_rgba_image(rgba)))
}

/// Save a document to `.pit` (multi-layer) or standard flattened image formats.
pub fn save_document(doc: &Document, path: &Path, jpeg_quality: u8) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();

    if ext == "pit" {
        return pit_format::save_pit(path, doc.width, doc.height, &doc.layers);
    }

    let flat = crate::engine::Compositor::flatten(&doc.layers, doc.width, doc.height);
    let rgba = flat.to_rgba_image();

    match ext.as_str() {
        "jpg" | "jpeg" => {
            // Composite transparent pixels over white for JPEG
            let mut rgb = image::RgbImage::new(doc.width, doc.height);
            for (x, y, px) in rgba.enumerate_pixels() {
                let a = px[3] as u32;
                let inv = 255 - a;
                let r = ((px[0] as u32 * a + 255 * inv + 127) / 255) as u8;
                let g = ((px[1] as u32 * a + 255 * inv + 127) / 255) as u8;
                let b = ((px[2] as u32 * a + 255 * inv + 127) / 255) as u8;
                rgb.put_pixel(x, y, image::Rgb([r, g, b]));
            }
            let file = fs::File::create(path).map_err(|e| e.to_string())?;
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                file,
                jpeg_quality.clamp(10, 100),
            );
            enc.encode_image(&rgb).map_err(|e| e.to_string())
        }
        "ico" => {
            let resized = if doc.width > 256 || doc.height > 256 {
                image::imageops::resize(&rgba, 256, 256, image::imageops::FilterType::Lanczos3)
            } else {
                rgba
            };
            resized.save(path).map_err(|e| e.to_string())
        }
        _ => rgba.save(path).map_err(|e| e.to_string()),
    }
}

/// Copy a Surface to the native OS clipboard (Windows CF_DIB / image clipboard).
pub fn copy_surface_to_clipboard(surface: &Surface) -> Result<(), String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    let img = arboard::ImageData {
        width: surface.width as usize,
        height: surface.height as usize,
        bytes: Cow::Borrowed(&surface.data),
    };
    clipboard
        .set_image(img)
        .map_err(|e| format!("Failed to copy image to clipboard: {e}"))
}

/// Paste an image from the native OS clipboard into a Surface.
pub fn paste_surface_from_clipboard() -> Result<Surface, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    let img = clipboard
        .get_image()
        .map_err(|e| format!("No image on clipboard: {e}"))?;
    Ok(Surface::from_rgba_vec(
        img.width as u32,
        img.height as u32,
        img.bytes.into_owned(),
    ))
}

/// Native Windows Open File dialog.
pub fn pick_open_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Open Image — PaintIt")
        .add_filter(
            "All Supported Images",
            &["pit", "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "gif", "tga", "ico"],
        )
        .add_filter("PaintIt Project (*.pit)", &["pit"])
        .add_filter("PNG (*.png)", &["png"])
        .add_filter("JPEG (*.jpg;*.jpeg)", &["jpg", "jpeg"])
        .add_filter("WebP (*.webp)", &["webp"])
        .add_filter("BMP (*.bmp)", &["bmp"])
        .pick_file()
}

/// Native Windows Save File dialog.
pub fn pick_save_file(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Save Image As — PaintIt")
        .set_file_name(default_name)
        .add_filter("PNG (*.png)", &["png"])
        .add_filter("PaintIt Layered Project (*.pit)", &["pit"])
        .add_filter("JPEG (*.jpg)", &["jpg", "jpeg"])
        .add_filter("WebP (*.webp)", &["webp"])
        .add_filter("BMP (*.bmp)", &["bmp"])
        .add_filter("TIFF (*.tiff)", &["tiff", "tif"])
        .add_filter("TGA (*.tga)", &["tga"])
        .add_filter("ICO (*.ico)", &["ico"])
        .save_file()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub show_pixel_grid: bool,
    pub show_rulers: bool,
    pub recent_files: Vec<PathBuf>,
    pub palette: Vec<ColorRgba>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark_mode: true,
            show_pixel_grid: true,
            show_rulers: true,
            recent_files: Vec::new(),
            palette: crate::engine::color::default_palette(),
        }
    }
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        let dirs = directories::ProjectDirs::from("com", "TPX", "PaintIt")?;
        Some(dirs.config_dir().join("config.json"))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        if let Ok(text) = fs::read_to_string(path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&text) {
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, text);
        }
    }

    pub fn push_recent(&mut self, path: PathBuf) {
        self.recent_files.retain(|p| p != &path);
        self.recent_files.insert(0, path);
        self.recent_files.truncate(12);
        self.save();
    }
}
