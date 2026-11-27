# PaintIt v0.2.0 (TPX)

A **super-fast, native Windows Paint.NET clone & sketching studio** written in Rust, branded with the **TPX** phoenix logo, featuring multi-threaded pixel processing, GPU-accelerated canvas rendering, smooth micro-animations, and 26+ sketching/painting/erasing brushes.

## Highlights

- **Blazing Fast Native Performance**: Compiled Rust binary with `rayon` multi-threaded compositing and filters, dirty-rectangle partial recompositing, 2-triangle GPU-tiled checkerboard, and smooth animated zoom/pan that sleeps at 0% CPU when idle.
- **26+ Unique Pens, Pencils, Brushes & Erasers (`F9` Brush Library)**:
  - **Pencils (5)**: HB Graphite, 2B Sketch, 6B Charcoal Stick, Mechanical 0.5mm, Colored Wax Pencil
  - **Pens & Ink (6)**: Fineliner, Fountain Pen, Calligraphy Chisel Nib (adjustable angle), Manga G-Pen, Felt-Tip Marker, Highlighter
  - **Brushes & Painting (9)**: Soft Airbrush, Hard Round, Flat Oil Bristle, Watercolor Wet Wash, Gouache Matte, Dry Bristle Brush, Spray Paint / Stipple, Artistic Splatter, Pastel Chalk
  - **Special (2 + Custom)**: Neon Glow Pen, Pixel Dither Brush, plus **Custom PNG Brush Tip Loader**
  - **Erasers (4)**: Hard Vinyl, Soft Kneaded, Sketch Grain, and **Smart Background Eraser**
  - **Sketching Ergonomics**: Live Stroke Stabilizer (smoothing), Velocity Taper / Pressure Dynamics, and **Mirror / Quad / Radial Mandala Symmetry** (3–12 axes)
- **Pro Layer System (`F7`)**:
  - Prominent **Layer Opacity Slider (0%–100%)** + **35% Trace Reference Dim** toggle for tracing/sketching over reference layers
  - **Non-Destructive Layer Masks** (paint Black to hide, White to reveal) & **Clipping Masks**
  - **Non-Destructive Layer Styles (`fx`)**: Drop Shadow, Outer Glow, Stroke, Bevel & Emboss with live preview
  - **Editable Smart Text & Shape Layers** (double-click to edit font/wording/shape anytime, or Rasterize)
  - **Layer Groups / Folders** & **Drag-and-Drop Layer Reordering**
  - All **14 Paint.NET Blend Modes**
- **Pro Retouching, Selection & Transform Tools (26 Total Tools)**:
  - **Healing Brush** & **Content-Aware Object Removal / Inpainting**
  - **Smudge**, **Liquify** (Push / Bloat / Pinch / Twirl), **Dodge & Burn**, **Local Blur / Sharpen Brush**
  - **4-Corner Perspective / Free-Distort Homography Transform** (`V`)
  - **Selection Refinement**: Soft 8-bit Feather, Expand/Contract, Smooth, and Border Ring
  - **One-Click Smart Background Removal** (plus interactive tolerance/softness cutout dialog)
  - **Draggable Ruler Guides**, Smart Snapping to Center/Edges/Guides, and 6-way Layer Alignment
- **Live Split-Screen Before/After Preview** in every Adjustment & Effect dialog (drag the divider directly on the canvas!)
- **Modern Formats & Smart Export**:
  - Open **PNG, JPEG, WebP, BMP, TIFF, GIF, TGA, ICO, SVG (vector rasterization), PSD (Photoshop multi-layer), and `.pit` (PaintIt native multi-layer v2 preserving masks, styles, groups, and smart layers)**
  - **Smart Export Dialog** with live file-size estimate (`KB`/`MB`), scale multiplier (`0.5x–3x`), and format comparison

## Building & Running

```powershell
# Run optimized release build
cargo run --release

# Or launch the compiled standalone executable directly
.\target\release\PaintIt.exe

# Run all automated unit, integration, and 1080p benchmark tests
cargo test --release -- --nocapture
```
