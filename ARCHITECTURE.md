# PaintIt Architecture & Extension Guide

PaintIt is structured into cleanly separated modules so adding new tools, filters, blend modes, or AI/custom features later is straightforward and safe.

## Directory Layout

- `build.rs` — Automatically processes `TPX Logo/NoBGSVG.png` into `assets/tpx_logo.png` (256×256 UI/window icon) and `assets/tpx_logo.ico` (multi-size Windows executable icon embedded via `winresource`).
- `src/engine/` — Pure headless raster engine (no UI dependency):
  - `color.rs` — `ColorRgba`, HSV/HSL/Hex conversions, Porter-Duff `over`, tolerance distance.
  - `blend.rs` — All 14 Paint.NET `BlendMode` equations.
  - `surface.rs` — Flat RGBA8 `Surface`, `IntRect`, resampling, rotation, flips, thumbnails, bilinear sampling.
  - `layer.rs` — `Layer` metadata + surface + revision counter.
  - `selection.rs` — Pixel mask, 5 combine modes, contour edge extraction for marching ants.
  - `compositor.rs` — Multi-threaded `rayon` compositor supporting dirty rects & `FloatingOverlay` previews.
  - `history.rs` — Zlib-compressed snapshot history stack (Undo / Redo / Jump-to-state).
  - `document.rs` — Multi-layer `Document`, viewport state, and image/layer mutations.
- `src/tools/` — Modular tool implementations (`raster.rs`, `fill.rs`, `gradient.rs`, `shapes.rs`, `text.rs`).
- `src/effects/` — Multi-threaded adjustments (`adjustments.rs`) and filters (`filters.rs`) unified under `EffectConfig`.
- `src/io/` — Standard image codecs (`mod.rs`), OS clipboard, persistent config, and `.pit` layered project format (`pit_format.rs`).
- `src/ui/` — GPU-accelerated `egui` interface (`menu_bar.rs`, `panels.rs`, `canvas_view.rs`, `dialogs.rs`, `icons.rs`).
- `src/app.rs` — `PaintItApp` state, action dispatcher, shortcut bindings, and GPU texture cache synchronization.

## How to Add Future Features

1. **Add a New Effect / Adjustment**:
   - Implement a pure function `pub fn my_effect(src: &Surface, selection: &Selection, ...) -> Surface` in `src/effects/filters.rs` or `adjustments.rs` (use `rayon::par_chunks_exact_mut` for instant multi-core speed!).
   - Add a variant to `EffectConfig` in `src/effects/mod.rs` and wire its `name()` and `apply()` match arm.
   - Add its parameter sliders in `render_effect_controls()` in `src/ui/dialogs.rs` and add a menu entry in `src/ui/menu_bar.rs`. Live canvas preview, Reset, Undo/Redo history, and Repeat Last Effect (`Ctrl+F`) work automatically!

2. **Add a New Tool**:
   - Add a variant to `ToolId` in `src/tools/mod.rs` (name, shortcut, status hint).
   - Draw its vector icon in `src/ui/icons.rs`.
   - Add contextual toolbar options in `src/ui/menu_bar.rs` and pointer handling in `src/ui/canvas_view.rs`.

3. **Add a New Blend Mode**:
   - Add a variant to `BlendMode` in `src/engine/blend.rs` and implement its `blend_channel` formula. It automatically appears in the Layers panel, Layer Properties dialog, compositor, and `.pit` serializer!
