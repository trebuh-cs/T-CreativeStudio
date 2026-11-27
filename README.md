# T-CreativeStudio v2.0.0 (TPX)

**T-CreativeStudio** is an ultra-fast, native Rust **Unified Single-Canvas Creative Suite** for Windows combining **2D Painting & Photo Editing**, **SVG Logo Design**, **2D Frame Animation**, **CapCut-Style Unlimited-Track Video Editing**, **Blender-Lite Keyframed 3D Modeling**, and an **Audacity-Grade Pop-Out Audio Studio**—all sharing **ONE live canvas & layer stack**!

Instead of 4 separate apps squashed into tabs, the top-bar triggers (**`2D` | `Video` | `3D` | `Audio`**, or `Alt+1..4`) are **independent ON/OFF overlays**:
- Draw a 2D animation -> click **`Video`** -> drop a video right in front of or **between** your 2D layers without hiding a single 2D tool!
- Click **`3D`** -> add a 3D Cube -> **drag a video clip from the timeline directly onto the 3D Cube** so the live video plays on the spinning 3D cube in front of your 2D animation!
- Double-click any audio clip (or click **`Audio`**) to open the **Audacity Pop-Out Window** for Dynamic Spectral Noise Reduction & EQ, then click **Apply Changes Back to Timeline Clip**.
- Press **`Del` / `Entf`** anywhere there's a delete action (2D selections, SVG shapes, Timeline clips/keyframes, 3D objects, Audio ranges).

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
