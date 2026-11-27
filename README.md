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

### 2. Unlimited-Track Video Timeline & Cubic-Bezier Keyframes (`Alt+2`)
- **Effectively Infinite Stacked Tracks**: Add unlimited `+ Video`, `+ Text`, and `+ Audio` tracks, reorder, mute, hide, or delete tracks with magnetic snapping.
- **Interactive Cubic-Bezier Motion Curves**: Drag Bezier handles to sculpt exact acceleration, overshoot, bounce, and smooth ease curves for clip Position, Scale, Rotation & Opacity!
- **Drag Video onto 3D**: Drag any clip upward off the timeline directly onto a 3D object on the canvas (or in the 3D Outliner) to play live video on its faces!
- **24 Curated Video Effects**, **12 Color Filters**, **14 In/Out Animations**, **Animated Rich Text**, **Chroma Key**, **Detach Audio**, and **Smart OS Drag-and-Drop** (`.mp4`, `.avi`, `.mov`, `.mkv`, `.webm`, `.gif`, `.wav`, `.mp3`, `.ogg`, `.flac`).
- **Unified Export**: Renders your complete 2D + Animation + Video + 3D + Audio composite to **MJPEG-AVI + Stereo PCM**, **Animated GIF**, or **H.264 `.mp4`** (with FFmpeg).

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
