# PaintIt v0.3.0 (TPX)

A **super-fast, native Windows Paint.NET clone, sketching studio & frame-by-frame animation suite** written in Rust, branded with the **TPX** phoenix logo, featuring multi-threaded pixel processing, GPU-accelerated canvas rendering, smooth micro-animations, Git-style Alternate History branching, and 28 creative tools.

## What's New in v0.3.0

- **Alternate History ("Version Control for Drawing")**:
  - Undoing `>= 5` consecutive `Ctrl+Z` steps (configurable) and making a new edit **automatically forks a new Alternate Timeline** instead of destroying your redo history!
  - Click **`Timelines...`** in the History panel to open the pop-out **Alternate History Graph Window** with colored multi-branch commit rails, live commit snapshot preview thumbnails, branch renaming, manual forking (`+Fork`), branch deletion, and instant jumping to ANY node on ANY timeline.
  - Built-in **Tree Settings** tab to configure `max_tree_length` (default `120`), `max_branches` (default `12`), `min_undo_for_branch` (default `5`), `max_branch_age_mins` (default `180`), and `max_total_nodes` (default `350`).
- **Full Frame-by-Frame Animation Studio (`F11`)**:
  - Dockable bottom **Animation Timeline** with true multi-layer frames, live filmstrip thumbnails, Play/Pause, Loop / Ping-Pong / Once playback modes, `1–60 FPS`, per-frame hold duration overrides (`ms`), Add / Duplicate / Delete / Move / Reverse frames.
  - Customizable **Onion Skinning** (1–3 previous & next ghost frames, adjustable opacity, Blue/Coral tint vs natural colors).
  - Export directly to **Animated GIF**, **Game Sprite Sheet PNG** (configurable columns & padding), and **Numbered PNG Sequences**.
- **14 Stylized & Retro Pro Effects (`Effects -> Stylize & Retro`, `Photo`, `Distort`)**:
  - Chromatic Aberration (radial/linear), Glitch / VHS RGB Split, Comic Halftone Screen, CRT Scanlines & Barrel Curvature, Retro Dithering (Bayer 4×4 & Floyd-Steinberg), Duotone Colorizer, Pixel Sort Glitch, Kuwahara Painterly, Voronoi Stained Glass, ASCII / Matrix Block Art, Kaleidoscope Mirror, Wave / Water Ripple, Cinematic Bloom & Anamorphic Lens Streaks, and Vintage 35mm Film Look — all multi-threaded with live Split-Screen Before/After preview!
- **Non-Destructive Adjustment Layers (`Layers -> Add Adjustment Layer` or `+Adj`)**:
  - Live Brightness/Contrast, Hue/Saturation, Curves, Levels, Color Balance, Shadows/Highlights, Selective Color, Gradient Map, B&W, Invert, and Sepia layers with opacity, blend modes, masks, clipping, `.pit` roundtrip persistence, and double-click re-editing.
- **Pro Color Grading & Color Theory**:
  - **Color Harmony Wheel** (`Complementary`, `Analogous`, `Triadic`, `Split-Comp`, `Tetradic` live dots & clickable swatches), **Dominant Image Palette Extractor**, **Color Balance** (Shadows/Midtones/Highlights), **Shadows & Highlights Recovery**, **Selective Color**, and **Gradient Map**.
- **Vector Pen (`A`) & Smooth Mesh Warp (`Shift+D`)**:
  - Multi-node Cubic Bézier **Vector Pen** with draggable tangent handles — stroke with ANY of the 26+ PaintIt brushes, fill with anti-aliasing, or convert to a selection.
  - Interactive **3×3 / 4×4 Catmull-Rom Mesh Warp** lattice for smooth organic bending and warping.
- **Color Range Selection, Quick Mask Mode (`Shift+Q`), Navigator & Reference Window (`F10`), Seamless 3×3 Tile Mode & Timelapse Speedpaint Player**:
  - Paint selections directly with any brush in **Quick Mask** ruby-red overlay mode, or select soft color ranges by fuzziness.
  - Floating **Navigator Minimap** (draggable viewport rect) & **External Reference Image Viewer** (zoom/pan/flip + direct eyedropper color sampling).
  - **Seamless 3×3 Wrap-Around Tile Mode** for effortless game textures & repeating patterns.
  - Background **Timelapse Recorder**, scrubbable Player, and Speedpaint GIF Exporter.
- **Ultra-Fast Smooth Line/Curve Tool (`O`)**:
  - Re-engineered with tight segment-AABB coverage rendering (sub-millisecond at 1080p!) and **Paint.NET Smooth Spline** mode (curve passes directly through all 4 nubs) + Cubic Bézier toggle.

## Core Studio Highlights

- **26+ Unique Pens, Pencils, Brushes & Erasers (`F9`)**: Graphite, Charcoal, Mechanical, Wax, Fineliner, Fountain, Calligraphy Chisel, Manga G-Pen, Copic Marker, Highlighter, Airbrush, Oil Bristle, Watercolor, Gouache, Dry Brush, Spray, Splatter, Chalk, Neon Glow, Pixel Dither, 4 Erasers, Custom PNG Tip, Stabilizer, Velocity Taper & Mirror/Quad/Radial Mandala Symmetry.
- **Pro Layers (`F7`)**: Opacity slider + 35% Trace toggle, Layer Masks, Clipping Masks, Layer Styles (`fx`: Drop Shadow, Outer Glow, Stroke, Bevel), Editable Smart Text & Shape Layers, Groups, Drag-and-Drop Reorder, 14 Blend Modes.
- **Pro Retouching**: Healing Brush, Content-Aware Remove/Inpaint, Smudge, Liquify, Dodge/Burn, Blur/Sharpen, 4-Corner Perspective Transform, One-Click Background Removal, Ruler Guides & Smart Snapping.
- **Modern Formats**: PNG, JPEG, WebP, BMP, TIFF, GIF, TGA, ICO, SVG, PSD (multi-layer), and `.pit` v2 lossless layered projects.

## Building & Running

```powershell
# Run optimized release build
cargo run --release

# Or launch the compiled standalone executable directly
.\target\release\PaintIt.exe

# Run all 15 automated unit, integration, and 1080p benchmark tests
cargo test --release -- --nocapture
```
