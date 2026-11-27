# PaintIt (TPX)

A **super-fast, native Windows Paint.NET clone** written in Rust, featuring the **TPX** phoenix logo, multi-threaded pixel processing, GPU-accelerated canvas rendering, and a clean modular architecture built for adding extra features later.

## Highlights

- **Blazing Fast Native Performance**: Compiled Rust binary with `rayon` multi-threaded compositing and filters, dirty-rectangle partial recompositing for lag-free brush strokes, and GPU-accelerated viewport rendering.
- **Classic Paint.NET Workspace & UX**:
  - Multi-document **thumbnail tab strip**
  - Dockable/toggleable **Tools (F5)**, **History (F6)**, **Layers (F7)**, and **Colors (F8)** panels
  - Interactive **HSV Color Wheel** with expandable **More >>** RGB/Hex editor and 32-color Paint.NET + TPX palette
  - Pixel Grid (at ≥ 400% zoom), Rulers with live cursor tracking, animated Marching Ants selection outlines, and TPX Obsidian Dark / Light themes
- **Complete Toolset (19 Tools)**:
  - Rectangle Select, Lasso Select, Ellipse Select, Magic Wand (Contiguous & Global, Tolerance, Replace/Add/Subtract/Intersect/XOR)
  - Move Selected Pixels (move, scale handles, rotate), Move Selection
  - Paintbrush, Eraser, Pencil (1px), Clone Stamp, Recolor, Paint Bucket, Color Picker
  - Gradient (Linear, Reflected, Diamond, Radial, Conical; Color & Transparency modes)
  - Shapes (Rectangle, Rounded Rect, Ellipse, Triangle, Diamond, Pentagon, Hexagon, 5-Point Star, Arrow)
  - Line / Cubic Bézier Curve (4 interactive nubs, dash styles, start/end arrows)
  - Text Tool with real installed **Windows system fonts**, Bold/Italic/Underline, alignment
  - Zoom & Pan (`Space + Drag` or Middle-Mouse anywhere)
- **Full Layer System**:
  - All **14 Paint.NET Blend Modes** (Normal, Multiply, Additive, Color Burn, Color Dodge, Reflect, Glow, Overlay, Difference, Negation, Lighten, Darken, Screen, XOR)
  - Per-layer opacity, visibility, live thumbnails, Add / Delete / Duplicate / Merge Down / Reorder / Flatten / Import Layer
- **Live-Preview Adjustments & Effects**:
  - **Adjustments**: Auto-Level, Black & White, Brightness/Contrast, Curves (interactive spline graph), Hue/Saturation/Lightness, Invert Colors, Levels (with live luminance histogram), Posterize, Sepia, Temperature/Tint
  - **Effects**: Blurs (Gaussian, Box, Motion, Radial, Zoom), Noise (Add Noise, Median), Photo (Sharpen, Glow, Vignette), Stylize (Edge Detect, Emboss, Outline), Distort (Pixelate, Bulge/Pinch, Twist, Frosted Glass), Artistic (Oil Painting, Pencil Sketch), Render (Clouds, Grid)
- **Native File I/O & System Clipboard**:
  - Open & Save **PNG, JPEG (with quality dialog), WebP, BMP, TIFF, GIF, TGA, ICO**
  - Native **`.pit` (PaintIt)** zlib-compressed multi-layer project format preserving all layers, names, opacities, and blend modes
  - Native Windows Clipboard Copy / Copy Merged / Cut / Paste / Paste into New Layer / Paste into New Image
  - Drag-and-drop image opening & command-line file opening (`PaintIt.exe image.png`)

## Building & Running

```powershell
# Run optimized release build
cargo run --release

# Or launch the compiled standalone executable directly
.\target\release\PaintIt.exe

# Run all unit tests + 1080p performance benchmark
cargo test --release -- --nocapture
```

## Architecture & Extending PaintIt

See [ARCHITECTURE.md](ARCHITECTURE.md) for a guide on adding new tools, effects, blend modes, and future plugins cleanly.
