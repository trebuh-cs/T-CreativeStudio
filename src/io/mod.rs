pub mod pit_format;

use std::borrow::Cow;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::engine::{BlendMode, ColorRgba, Compositor, Document, Layer, ResampleMethod, Surface};

pub enum LoadedDocument {
    Flat(Surface),
    Layered(u32, u32, Vec<Layer>),
}

/// Export format options for the Smart Export dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Png,
    Jpeg,
    WebP,
    Svg,
    Bmp,
    Tiff,
    Ico,
    Pit,
}

impl ExportFormat {
    pub const ALL: [Self; 8] = [
        Self::Png,
        Self::Jpeg,
        Self::WebP,
        Self::Svg,
        Self::Bmp,
        Self::Tiff,
        Self::Ico,
        Self::Pit,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Png => "PNG (Lossless, Transparency)",
            Self::Jpeg => "JPEG (Small Photos)",
            Self::WebP => "WebP (Modern Web)",
            Self::Svg => "SVG (Scalable Vector Logo)",
            Self::Bmp => "BMP (Uncompressed)",
            Self::Tiff => "TIFF (Print / Archive)",
            Self::Ico => "ICO (Windows Icon)",
            Self::Pit => "T-CreativeStudio Project (.tcs / .pit)",
        }
    }

    pub const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::WebP => "webp",
            Self::Svg => "svg",
            Self::Bmp => "bmp",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
            Self::Pit => "tcs",
        }
    }
}

/// Load any supported image format (PNG, JPEG, WebP, BMP, TIFF, GIF, TGA, ICO),
/// vector **SVG** (rendered crisp at native or target size via `resvg`),
/// Photoshop **PSD** (all layers preserved via `psd` crate!), or native **`.pit`** layered project.
pub fn load_file(path: &Path) -> Result<LoadedDocument, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "pit" | "tcs" => {
            let (w, h, layers) = pit_format::load_pit(path)?;
            Ok(LoadedDocument::Layered(w, h, layers))
        }
        "svg" => load_svg(path, None),
        "psd" => load_psd(path),
        _ => {
            let img = image::open(path).map_err(|e| format!("Failed to open image: {e}"))?;
            Ok(LoadedDocument::Flat(Surface::from_rgba_image(img.to_rgba8())))
        }
    }
}

/// Feature #13: Crisp SVG vector rasterization via `resvg` (with optional target max dimension).
pub fn load_svg(path: &Path, target_max_dim: Option<u32>) -> Result<LoadedDocument, String> {
    let data = fs::read(path).map_err(|e| format!("Failed to read SVG: {e}"))?;
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(&data, &opt)
        .map_err(|e| format!("Failed to parse SVG: {e}"))?;
    let sz = tree.size();
    let base_w = sz.width().max(1.0);
    let base_h = sz.height().max(1.0);
    let scale = if let Some(max_d) = target_max_dim {
        max_d as f32 / base_w.max(base_h)
    } else {
        // Default to crisp at least 1024px if tiny SVG, or native if already large
        let max_side = base_w.max(base_h);
        if max_side < 512.0 {
            1024.0 / max_side
        } else {
            1.0
        }
    };
    let w = (base_w * scale).round().clamp(1.0, 8192.0) as u32;
    let h = (base_h * scale).round().clamp(1.0, 8192.0) as u32;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)
        .ok_or_else(|| "Failed to allocate SVG pixmap".to_string())?;
    let transform = resvg::tiny_skia::Transform::from_scale(
        w as f32 / base_w,
        h as f32 / base_h,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    // tiny_skia stores premultiplied RGBA — unpremultiply cleanly into straight RGBA8
    let mut raw = pixmap.take();
    for px in raw.chunks_exact_mut(4) {
        let a = px[3];
        if a > 0 && a < 255 {
            let af = a as f32 / 255.0;
            px[0] = (px[0] as f32 / af).round().clamp(0.0, 255.0) as u8;
            px[1] = (px[1] as f32 / af).round().clamp(0.0, 255.0) as u8;
            px[2] = (px[2] as f32 / af).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok(LoadedDocument::Flat(Surface::from_rgba_vec(w, h, raw)))
}

/// Feature #13: Multi-layer Photoshop `.psd` import preserving layers, names, opacity, and visibility!
pub fn load_psd(path: &Path) -> Result<LoadedDocument, String> {
    let bytes = fs::read(path).map_err(|e| format!("Failed to read PSD: {e}"))?;
    let psd = psd::Psd::from_bytes(&bytes).map_err(|e| format!("Failed to parse PSD: {e:?}"))?;
    let w = psd.width();
    let h = psd.height();

    if psd.layers().is_empty() {
        let rgba = psd.rgba();
        return Ok(LoadedDocument::Flat(Surface::from_rgba_vec(w, h, rgba)));
    }

    let mut layers = Vec::with_capacity(psd.layers().len());
    for pl in psd.layers() {
        let rgba = pl.rgba();
        if rgba.len() == (w as usize) * (h as usize) * 4 {
            let mut layer = Layer::from_surface(pl.name(), Surface::from_rgba_vec(w, h, rgba));
            layer.visible = pl.visible();
            layer.opacity = pl.opacity();
            layer.blend_mode = match format!("{:?}", pl.blend_mode()).as_str() {
                "Multiply" => BlendMode::Multiply,
                "Screen" => BlendMode::Screen,
                "Overlay" => BlendMode::Overlay,
                "Darken" => BlendMode::Darken,
                "Lighten" => BlendMode::Lighten,
                "ColorDodge" => BlendMode::ColorDodge,
                "ColorBurn" => BlendMode::ColorBurn,
                "Difference" => BlendMode::Difference,
                "LinearDodge" => BlendMode::Additive,
                _ => BlendMode::Normal,
            };
            layers.push(layer);
        }
    }

    if layers.is_empty() {
        let rgba = psd.rgba();
        Ok(LoadedDocument::Flat(Surface::from_rgba_vec(w, h, rgba)))
    } else {
        Ok(LoadedDocument::Layered(w, h, layers))
    }
}

/// Encode a flattened surface to bytes in memory (used for both Smart Export file-size preview & saving!).
pub fn encode_surface_to_bytes(
    surf: &Surface,
    format: ExportFormat,
    jpeg_quality: u8,
) -> Result<Vec<u8>, String> {
    let rgba = surf.to_rgba_image();
    let mut buf = Cursor::new(Vec::new());
    match format {
        ExportFormat::Png => {
            rgba.write_to(&mut buf, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
        }
        ExportFormat::Jpeg => {
            let mut rgb = image::RgbImage::new(surf.width, surf.height);
            for (x, y, px) in rgba.enumerate_pixels() {
                let a = px[3] as u32;
                let inv = 255 - a;
                let r = ((px[0] as u32 * a + 255 * inv + 127) / 255) as u8;
                let g = ((px[1] as u32 * a + 255 * inv + 127) / 255) as u8;
                let b = ((px[2] as u32 * a + 255 * inv + 127) / 255) as u8;
                rgb.put_pixel(x, y, image::Rgb([r, g, b]));
            }
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut buf,
                jpeg_quality.clamp(10, 100),
            );
            enc.encode_image(&rgb).map_err(|e| e.to_string())?;
        }
        ExportFormat::WebP => {
            rgba.write_to(&mut buf, image::ImageFormat::WebP)
                .map_err(|e| e.to_string())?;
        }
        ExportFormat::Bmp => {
            rgba.write_to(&mut buf, image::ImageFormat::Bmp)
                .map_err(|e| e.to_string())?;
        }
        ExportFormat::Tiff => {
            rgba.write_to(&mut buf, image::ImageFormat::Tiff)
                .map_err(|e| e.to_string())?;
        }
        ExportFormat::Ico => {
            let resized = if surf.width > 256 || surf.height > 256 {
                image::imageops::resize(&rgba, 256, 256, image::imageops::FilterType::Lanczos3)
            } else {
                rgba
            };
            resized
                .write_to(&mut buf, image::ImageFormat::Ico)
                .map_err(|e| e.to_string())?;
        }
        ExportFormat::Pit | ExportFormat::Svg => {
            return Err("Use export_document for vector/project formats".to_string());
        }
    }
    Ok(buf.into_inner())
}

/// Export a document with optional scale multiplier (`0.5x`, `1x`, `2x`, etc.) and format.
pub fn export_document(
    doc: &Document,
    path: &Path,
    format: ExportFormat,
    jpeg_quality: u8,
    scale: f32,
) -> Result<usize, String> {
    if format == ExportFormat::Pit {
        pit_format::save_pit(path, doc.width, doc.height, &doc.layers)?;
        let len = fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0);
        return Ok(len);
    }
    if format == ExportFormat::Svg {
        let svg = crate::tools::vector_logo::export_layers_to_svg(doc.width, doc.height, &doc.layers);
        fs::write(path, svg.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(svg.len());
    }
    let mut flat = Compositor::flatten(&doc.layers, doc.width, doc.height);
    if (scale - 1.0).abs() > 0.01 {
        let nw = ((flat.width as f32 * scale).round() as u32).clamp(1, 16384);
        let nh = ((flat.height as f32 * scale).round() as u32).clamp(1, 16384);
        flat = flat.resize(nw, nh, ResampleMethod::Lanczos3);
    }
    let bytes = encode_surface_to_bytes(&flat, format, jpeg_quality)?;
    fs::write(path, &bytes).map_err(|e| e.to_string())?;
    Ok(bytes.len())
}

/// Save a document to `.pit` (multi-layer) or standard flattened image formats.
pub fn save_document(doc: &Document, path: &Path, jpeg_quality: u8) -> Result<(), String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();

    if ext == "pit" || ext == "tcs" {
        return pit_format::save_pit(path, doc.width, doc.height, &doc.layers);
    }
    if ext == "svg" {
        let svg = crate::tools::vector_logo::export_layers_to_svg(doc.width, doc.height, &doc.layers);
        return fs::write(path, svg.as_bytes()).map_err(|e| e.to_string());
    }

    let format = match ext.as_str() {
        "jpg" | "jpeg" => ExportFormat::Jpeg,
        "webp" => ExportFormat::WebP,
        "bmp" => ExportFormat::Bmp,
        "tif" | "tiff" => ExportFormat::Tiff,
        "ico" => ExportFormat::Ico,
        "png" => ExportFormat::Png,
        _ => {
            let flat = Compositor::flatten(&doc.layers, doc.width, doc.height);
            return flat.to_rgba_image().save(path).map_err(|e| e.to_string());
        }
    };
    export_document(doc, path, format, jpeg_quality, 1.0).map(|_| ())
}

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

pub fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("Failed to copy text to clipboard: {e}"))
}

pub fn paste_text_from_clipboard() -> Result<String, String> {
    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    clipboard
        .get_text()
        .map_err(|e| format!("No text on clipboard: {e}"))
}

/// Monotonic Windows OS clipboard sequence number (increments whenever ANY app modifies the clipboard!).
/// Lets T-CreativeStudio tell instantly whether the user copied a fresh external image vs an internal item.
#[cfg(windows)]
pub fn os_clipboard_seq() -> u32 {
    unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
pub fn os_clipboard_seq() -> u32 {
    0
}

/// Direct Windows key state poll for VK_V (0x56).
/// Workaround for `egui-winit 0.31` silently dropping `Ctrl+V` with ZERO events whenever the OS clipboard
/// holds an image (or non-text data) instead of text!
#[cfg(windows)]
pub fn win_v_key_down() -> bool {
    unsafe {
        let st = windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x56);
        (st as u16 & 0x8000) != 0
    }
}

#[cfg(not(windows))]
pub fn win_v_key_down() -> bool {
    false
}

pub fn pick_open_file() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Open Image / Project — T-CreativeStudio")
        .add_filter(
            "All Supported Formats",
            &[
                "tcs", "pit", "psd", "svg", "png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff",
                "gif", "tga", "ico",
            ],
        )
        .add_filter("T-CreativeStudio Project (*.tcs;*.pit)", &["tcs", "pit"])
        .add_filter("Photoshop (*.psd)", &["psd"])
        .add_filter("SVG Vector (*.svg)", &["svg"])
        .add_filter("PNG (*.png)", &["png"])
        .add_filter("JPEG (*.jpg;*.jpeg)", &["jpg", "jpeg"])
        .add_filter("WebP (*.webp)", &["webp"])
        .pick_file()
}

pub fn pick_save_file(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Save Image / Project As — T-CreativeStudio")
        .set_file_name(default_name)
        .add_filter("PNG (*.png)", &["png"])
        .add_filter("T-CreativeStudio Layered Project (*.tcs)", &["tcs"])
        .add_filter("SVG Vector Logo (*.svg)", &["svg"])
        .add_filter("Legacy Layered Project (*.pit)", &["pit"])
        .add_filter("JPEG (*.jpg;*.jpeg)", &["jpg", "jpeg"])
        .add_filter("WebP (*.webp)", &["webp"])
        .add_filter("BMP (*.bmp)", &["bmp"])
        .add_filter("TIFF (*.tiff;*.tif)", &["tiff", "tif"])
        .add_filter("TGA (*.tga)", &["tga"])
        .add_filter("ICO (*.ico)", &["ico"])
        .save_file()
}

pub fn pick_save_svg(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Export SVG Vector Logo — T-CreativeStudio")
        .set_file_name(default_name)
        .add_filter("SVG Vector (*.svg)", &["svg"])
        .save_file()
}

pub fn pick_brush_tip_png() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Load Custom Brush Tip Image — T-CreativeStudio")
        .add_filter("Images (*.png;*.jpg;*.bmp)", &["png", "jpg", "jpeg", "bmp"])
        .pick_file()
}

pub fn pick_reference_image() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Load Reference Image — T-CreativeStudio")
        .add_filter("Images", &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tiff"])
        .pick_file()
}

pub fn pick_save_gif(default_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Export Animated GIF — T-CreativeStudio")
        .set_file_name(default_name)
        .add_filter("Animated GIF (*.gif)", &["gif"])
        .save_file()
}

pub fn pick_save_png(default_name: &str, title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .set_file_name(default_name)
        .add_filter("PNG (*.png)", &["png"])
        .save_file()
}

pub fn pick_export_folder(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub show_pixel_grid: bool,
    pub show_rulers: bool,
    pub recent_files: Vec<PathBuf>,
    pub palette: Vec<ColorRgba>,
    #[serde(default)]
    pub history_settings: crate::engine::HistorySettings,
    /// Saved window outer position (logical points) so T-CreativeStudio reopens on your last monitor!
    #[serde(default)]
    pub window_pos: Option<[f32; 2]>,
    /// Saved window inner size (logical points).
    #[serde(default)]
    pub window_size: Option<[f32; 2]>,
    #[serde(default)]
    pub window_maximized: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            dark_mode: true,
            show_pixel_grid: true,
            show_rulers: true,
            recent_files: Vec::new(),
            palette: crate::engine::color::default_palette(),
            history_settings: crate::engine::HistorySettings::default(),
            window_pos: None,
            window_size: None,
            window_maximized: false,
        }
    }
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        let dirs = directories::ProjectDirs::from("com", "TPX", "T-CreativeStudio")?;
        Some(dirs.config_dir().join("config.json"))
    }

    fn legacy_config_path() -> Option<PathBuf> {
        let dirs = directories::ProjectDirs::from("com", "TPX", "PaintIt")?;
        Some(dirs.config_dir().join("config.json"))
    }

    pub fn load() -> Self {
        if let Some(path) = Self::config_path() {
            if let Ok(text) = fs::read_to_string(&path) {
                if let Ok(cfg) = serde_json::from_str::<Self>(&text) {
                    return cfg;
                }
            }
        }
        // Gracefully migrate settings/palette from legacy PaintIt config on first run!
        if let Some(old_path) = Self::legacy_config_path() {
            if let Ok(text) = fs::read_to_string(&old_path) {
                if let Ok(mut cfg) = serde_json::from_str::<Self>(&text) {
                    // Reset window_pos on migration so first launch opens cleanly centered on the Main Monitor!
                    cfg.window_pos = None;
                    cfg.save();
                    return cfg;
                }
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

/// Compute initial window `(position, size, maximized)`:
/// - If a previous position was saved and still lies on a connected monitor, restores that exact monitor & spot.
/// - Otherwise (first launch, or monitor disconnected), centers cleanly on the OS **Main / Primary Monitor**!
pub fn resolve_initial_window_rect(cfg: &AppConfig) -> ([f32; 2], [f32; 2], bool) {
    let default_size = cfg
        .window_size
        .map(|s| [s[0].clamp(900.0, 4096.0), s[1].clamp(600.0, 2400.0)])
        .unwrap_or([1440.0, 900.0]);

    #[cfg(windows)]
    {
        #[repr(C)]
        struct WinRect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct WinPoint {
            x: i32,
            y: i32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(uiAction: u32, uiParam: u32, pvParam: *mut WinRect, fWinIni: u32) -> i32;
            fn MonitorFromPoint(pt: WinPoint, dwFlags: u32) -> isize;
            fn GetDC(hwnd: isize) -> isize;
            fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        }
        #[link(name = "gdi32")]
        extern "system" {
            fn GetDeviceCaps(hdc: isize, index: i32) -> i32;
        }

        const SPI_GETWORKAREA: u32 = 0x0030;
        const MONITOR_DEFAULTTONULL: u32 = 0;
        const LOGPIXELSX: i32 = 88;

        let scale = unsafe {
            let hdc = GetDC(0);
            let dpi = if hdc != 0 {
                let d = GetDeviceCaps(hdc, LOGPIXELSX);
                ReleaseDC(0, hdc);
                d
            } else {
                96
            };
            (dpi as f32 / 96.0).clamp(1.0, 4.0)
        };

        // Check saved position against all connected monitors
        if let Some(pos) = cfg.window_pos {
            let cx_phys = ((pos[0] + default_size[0] * 0.5) * scale).round() as i32;
            let cy_phys = ((pos[1] + 40.0) * scale).round() as i32;
            let hmon = unsafe { MonitorFromPoint(WinPoint { x: cx_phys, y: cy_phys }, MONITOR_DEFAULTTONULL) };
            if hmon != 0 {
                return (pos, default_size, cfg.window_maximized);
            }
        }

        // First launch or disconnected monitor: center on OS Primary / Main Monitor work area!
        let mut wr = WinRect { left: 0, top: 0, right: 1920, bottom: 1080 };
        let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wr, 0) };
        if ok != 0 {
            let work_x = wr.left as f32 / scale;
            let work_y = wr.top as f32 / scale;
            let work_w = ((wr.right - wr.left) as f32 / scale).max(960.0);
            let work_h = ((wr.bottom - wr.top) as f32 / scale).max(640.0);
            let w = default_size[0].min(work_w * 0.94).max(900.0);
            let h = default_size[1].min(work_h * 0.92).max(600.0);
            let px = work_x + (work_w - w) * 0.5;
            let py = work_y + (work_h - h) * 0.5;
            return ([px.round(), py.round()], [w.round(), h.round()], cfg.window_maximized);
        }
    }

    let pos = cfg.window_pos.unwrap_or([80.0, 50.0]);
    (pos, default_size, cfg.window_maximized)
}
