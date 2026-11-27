# T-CreativeStudio v0.4.0 (TPX)

A **super-fast, native Windows Creative Studio** for **Painting & Sketching, SVG Logo Design, Photo Editing & Frame-by-Frame Animation** written in Rust and branded with the **TPX** phoenix logo — powered by multi-threaded `rayon` rendering, GPU-accelerated canvas display, Git-style Alternate History branching, and 29 tools.

## What's New in v0.4.0

- **Renamed to `T-CreativeStudio`**: Branded throughout the executable, window title, dialogs, menus, `.tcs` project format (with 100% backwards compatibility for `.pit` files!), and migrated settings.
- **Smart Main-Monitor Startup & Last-Monitor Memory**:
  - Launches centered on your OS **Main / Primary Monitor** on first run (never stuck on a side laptop screen!), and remembers the exact monitor, window position, size, and maximized state you last used — automatically falling back to the Main Monitor if an external monitor is unplugged.
- **SVG Logo Studio (`Y` / `F12` Inspector / `SVG Logo` pill)**:
  - **Dynamic Live Boolean Shape Interactions**: Stack shapes (`Rectangle`, `Rounded Rect`, `Ellipse`, `Triangle`, `Diamond`, `Pentagon`, `Hexagon`, `5-Point Star`, `Bendable Arrow`, `Ring`, `Shield`, `Heart`) and set any shape to **`Normal`**, **`Union (+)`**, **`Subtract (-)`**, **`Intersect (&)`**, or **`Exclude (XOR)`** — watch overlapping shapes carve, merge, and intersect live at 144 FPS as you drag!
  - **Freely Bendable Shapes (Spline Spine Mode)**: Bend **any** shape (Arrows, Rectangles, Stars, Triangles, Shields, etc.) smoothly along an interactive multi-point spline! Drag spine points, click anywhere on the spine to add bend points, right-click to remove points, and adjust **Bend Sharpness** (`0% Smooth` <-> `100% Sharp Corner`)!
  - **Freeform Node Editing & Exact Math Controls**: Convert any shape to editable contour vertices (drag, click edge to add, right-click to delete, double-click to toggle Sharp <-> Smooth), plus exact `X / Y / W / H / Rotation / Skew X / Skew Y / Corner Radius`.
  - **True Vector `.svg` Export** (`File -> Export SVG Vector Logo (.svg)...` & Smart Export): Exports crisp, infinitely scalable `.svg` files preserving spline bends, custom nodes, text, and Boolean cutouts!
- **Animation Studio Overhaul (`F11` / `Anim` pill)**:
  - **Bulletproof Onion Skinning**: Fixed onion skinning over opaque backgrounds! Ghosts now render cleanly **On Top** (or Behind for sprites) with automatic **Skip BG** detection (automatically excludes opaque bottom background layers, Base Image plates, and solid backdrops) and a cached ghost overlay for smooth 144 FPS drawing.
  - **Base Image Plates for New Frames**: Set your current frame or active layer as a **Base Image** (`Base Image` menu) and click **`+ Base`** to create new animation frames pre-loaded with your Base Image + a fresh transparent Ink layer on top (or **`+ Blank`** for an empty transparent frame).
  - **Full Geometry & Alternate History Sync**: Resize, Canvas Size, Crop, Flip, and Rotate transform **all** animation frames & Base Image consistently, and every frame add/dup/delete/reorder/edit is unified with Alternate History!
- **100 MB+ Configurable Alternate History ("Version Control for Drawing & Animation")**:
  - `Arc`-deduplicated compressed timeline snapshots so unchanged layers and non-active animation frames consume **zero** duplicate RAM!
  - Generous raised defaults: **100 MB** per-project memory budget (configurable `10–2048 MB` with a live Memory Meter bar!), **500** undo depth, **32** alternate timelines, **24-hour** branch age, and **2000** nodes.

## Core Studio Highlights

- **26+ Unique Pens, Pencils, Brushes & Erasers (`F9`)**: Graphite, Charcoal, Mechanical, Wax, Fineliner, Fountain, Calligraphy Chisel, Manga G-Pen, Copic Marker, Highlighter, Airbrush, Oil Bristle, Watercolor, Gouache, Dry Brush, Spray, Splatter, Chalk, Neon Glow, Pixel Dither, 4 Erasers, Custom PNG Tip, Stabilizer, Velocity Taper & Mirror/Quad/Radial Mandala Symmetry.
- **14 Stylized & Retro Pro Effects + Pro Color Grading**: Chromatic Aberration, Glitch/VHS, Comic Halftone, CRT Scanlines, Bayer/Floyd-Steinberg Dithering, Duotone, Pixel Sort, Kuwahara Painterly, Stained Glass, ASCII/Matrix, Kaleidoscope, Wave Ripple, Cinematic Bloom, Vintage 35mm Film, Color Balance, Shadows/Highlights, Selective Color, Gradient Map, Color Harmony Wheel & Palette Extractor.
- **Pro Layers (`F7`)**: Non-Destructive Adjustment Layers (`+Adj`), SVG Vector Logo Layers (`SVG`), Layer Masks, Clipping Masks, Layer Styles (`fx`), Editable Text & Shape Layers, Groups, Drag-and-Drop Reorder, 14 Blend Modes, 35% Trace toggle.
- **Pro Retouching & Workflow**: Healing Brush, Content-Aware Remove/Inpaint, Smudge, Liquify, Dodge/Burn, Blur/Sharpen, Vector Pen (`A`), 3×3/4×4 Mesh Warp (`Shift+D`), 4-Corner Perspective (`V`), Color Range, Quick Mask (`Shift+Q`), Seamless 3×3 Tile Mode, Navigator/Reference Window (`F10`), and Timelapse Speedpaint Player.

## Building & Running

```powershell
# Run optimized release build
cargo run --release

# Or launch the compiled standalone executable directly
.\target\release\T-CreativeStudio.exe

# Run all automated unit, integration, SVG roundtrip & 1080p benchmark tests
cargo test --release -- --nocapture
```
