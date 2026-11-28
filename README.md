# T-CreativeStudio v2.2.0 (TPX)

**T-CreativeStudio** is an ultra-fast, native Rust **Unified Single-Canvas Creative Suite** for Windows combining **2D Painting & Photo Editing**, **SVG Logo Design**, **2D Frame Animation**, **CapCut-Style Unlimited-Track Video Editing**, **Blender-Lite 3D World-Space Editing**, and an **Audacity-Grade Pop-Out Audio Studio**—all sharing **ONE live canvas, ONE unified timeline & true 3D Z-depth compositing**!

Instead of 4 separate apps squashed into tabs, the top-bar triggers (**`2D` | `Video` | `3D` | `Audio`**, or `Alt+1..4`) are **independent ON/OFF overlays**:
- **Instant Streaming MP4/MKV Import (< 75 ms!)**: Drop or import 1-minute+ HD/4K `.mp4`, `.mkv`, `.mov`, `.webm`, or `.wmv` videos instantly via native Windows Media Foundation streaming (ZERO FFmpeg required, 48-frame LRU cache, background worker decode + async audio extraction!).
- **2D Project Scene in 3D World Space**: The default 3D camera faces straight front (`+Z` forward, `-Z` back) with true Z-buffer intersection so 3D objects dynamically pass **in front of, through, and behind** your videos and 2D layers during runtime! Orbit 360° around your 2D screen and customize its **Back-Side Texture** (Solid Color, Mirror Front, Custom Image, Live Video Clip, or Live 2D Layer)!
- **Master Unified Timeline**: No hardcoded `"Video 1 (Main)"` clutter—add unlimited reorderable `Video`, `2D Draw`, `3D Track`, `Text`, and `Audio` tracks in any Z-order, with strict non-overlapping tracks, stretchable 1-frame transparent **Drawing Overlays** on top of video, 3D Object duration stretches, and **Auto-Keyframe** recording!
- **Simultaneous Blender-Accurate Gizmos & Focus Isolation**: Move, Rotate, and Scale (`All M+R+S`) at the exact same time with screen-projected axis vectors & orbital rings. Clicking a 3D object focuses 3D; picking any 2D paint tool or 2D clip strictly isolates 2D so nothing accidentally moves 3D!
- **Shortcuts & Laser-Precise `Del` / `Entf`**: `Left`/`,` (1 frame back), `Right`/`.` (1 frame forward), `Alt+N` (new 2D frame), `Alt+D` (duplicate 2D frame), and pressing `Del`/`Entf` on a selected keyframe deletes **only that keyframe**, never the whole object!

---

## Core Suites (All Overlayable on One Unified Canvas!)

### 1. 2D Painting, Sketching & Photo Tools (`Alt+1`)
- **26+ Natural Brushes, Pencils, Pens & Erasers** (`F9`) with lazy-mouse stabilizer, velocity taper, Mirror/Quad/Radial Symmetry, and Custom PNG Brush Tips.
- **Smart Paint Bucket (`F`)** with **All-Layers Reference Sampling**, **Auto-Close Gaps**, and **+Expand Fill**.
- **Unified Layer Stack**: Combine Raster, Text, Adjustment, SVG Vector, **Live Video (`[VID]`)**, and **Live 3D Scene (`[3D]`)** layers in any order with Blend Modes, Opacity, Masks & Layer Styles!
- **100 MB+ Alternate History Tree ("Git for Drawing")** + **SVG Logo Studio (`Y` / `F12`)** + **2D Animation Studio (`F11`)**.

### 2. Master Unified Timeline (2D Frame Animation + 3D Keyframes + Unlimited Video/Audio)
- **One Timeline for Everything**: Animate **2D frame-by-frame cels** (live GPU thumbnails, Onion Skinning, Base Plates, FPS, Loop/PingPong), **3D Objects & Camera keyframes** (`+KF`, `Spin 360°`, draggable diamonds), and **unlimited stacked Video, Text, and Audio tracks** all on ONE synchronized playhead!
- **Native Zero-FFmpeg MP4 & MKV Import & H.264 Export**: Directly import `.mp4`, `.mkv`, `.mov`, `.m4v`, `.webm`, `.wmv`, `.avi`, and `.gif` using built-in Windows Media Foundation codecs—no manual FFmpeg install required!
- **Interactive Cubic-Bezier Motion Curves**: Toggle the inline **Curves** drawer right in the Unified Timeline (or in the docked Inspector) to sculpt Bezier acceleration/bounce curves for ANY Video or 3D keyframe!
- **Docked-By-Default Integrated UI (Optional Pop-Out)**: Toggling `Video` or `3D` docks their controls cleanly into the integrated side inspector (zero floating windows blocking your canvas!)—and clicking **Pop Out** (or pulling the header out) detaches them into floating windows whenever you want!
- **Drag Video onto 3D**: Drag any video clip straight up off the timeline onto a 3D Cube on the canvas to play live video on its spinning faces!

### 3. Blender-Lite Live 3D Scene Layer (`Alt+3`)
- **Direct On-Canvas 3D Manipulation**: RMB Orbit, Shift+RMB Pan, drag crisp **Move (`G`) / Rotate (`R`) / Scale (`S`) RGB XYZ Gizmos** directly on the live canvas, or paint directly onto 3D surfaces!
- **Smooth Keyframe Animation & Cubic-Bezier Curves**: Keyframe 3D Object Position/Rotation/Scale and Camera Orbit (`Spin 360°`, `Float Bob`, custom Bezier curves) synced to the unified timeline!
- **High-Quality Bilinear Texture Engine**: Map **Live Video Clips**, **Live 2D Canvas Layers**, procedural textures, or linked 2D texture tabs onto high-segment 3D primitives, SVG-extruded logos, or imported `.obj` meshes!
- **Non-Destructive Modifiers** (Subdivide, Bevel, Mirror, Array, Twist, Bend, Taper) & **Global + Placeable Lights**.

### 4. Audacity-Grade Audio Studio Pop-Out (`Alt+4`)
- Floating resizable window with **WASAPI Playback & Microphone Recording**, **2-Step Dynamic Spectral Noise Reduction**, **10-Band EQ**, Compressor, Noise Gate, Auto-Duck, Reverb, Echo, WSOLA Tempo/Pitch Shift, STFT Spectrogram, and 1-click **Apply Changes Back to Timeline Clip**.

---

## Build & Run

```powershell
cargo test --release -- --nocapture
cargo build --release
.\target\release\T-CreativeStudio.exe
```
