# T-CreativeStudio v1.0.0 (TPX)

**T-CreativeStudio** is an ultra-fast, native Rust unified creative suite for Windows combining **2D Painting & Photo Editing**, **SVG Logo Design**, **2D Frame Animation**, **Audacity-Grade Audio Editing**, **CapCut-Style Video Editing**, and **Blender-Lite 3D Modeling & Physics**—all in one lightweight executable branded with the **TPX** emerald phoenix logo.

Every studio stays **100% out of your way with 0% CPU overhead** until you toggle it from the top bar (`2D` | `Audio` | `Video` | `3D` or `Alt+1..4`) or search anything via the fuzzy **Command Palette (`Ctrl+K`)**.

---

## Core Suites

### 1. 2D Painting, Sketching & Photo Studio (`Alt+1`)
- **26+ Natural Brushes, Pencils, Pens & Erasers** (`F9`) with lazy-mouse stabilizer, velocity taper, Mirror/Quad/Radial Symmetry, and Custom PNG Brush Tips.
- **Smart Paint Bucket (`F`)** with **All-Layers Reference Sampling**, **Auto-Close Gaps**, and **+Expand Fill** (zero white halo fringes).
- **Layers, Masks, Clipping Masks, Groups, Layer Styles** (Drop Shadow, Glow, Stroke, Bevel) & **Non-Destructive Adjustment Layers**.
- **Vector Pen (`A`), 3×3/4×4 Mesh Warp, 4-Corner Perspective, Healing Brush, Content-Aware Inpaint, Smudge, Liquify, Quick Mask (`Shift+Q`) & Seamless 3×3 Tile Mode**.
- **14 Stylized Pro Effects** + **8 Procedural Texture Generators** (Perlin Clouds, Voronoi Crystals, Brushed Metal, Wood Grain, Paper/Canvas, Hex Grid, Starfield, Marble).
- **100 MB+ Alternate History Tree ("Git for Drawing")**: Automatic timeline branching on undo + re-edit with content-hashed `Arc` deduplication and full multi-frame Animation sync.

### 2. SVG Logo Studio (`Y` / `F12`)
- 12 parametric vector primitives (Bendable Arrow, Star, Shield, Heart, Ring, Polygons, etc.) + freeform editable nodes.
- **Dynamic Live Overlap Booleans**: `Union`, `Subtract`, `Intersect`, and `Exclude (XOR)` update interactively as you drag shapes.
- **Spline Spine Bending**: Bend any shape along a multi-point spline with live add/remove points and **Bend Sharpness (`0–100%`)**.
- **True `.svg` Vector Export** + **1-Click Extrude to 3D Studio**!

### 3. 2D Animation Studio (`F11`)
- Multi-layer frame timeline with **Fixed Onion Skinning** (`On Top` + smart `Skip BG`), **Base Image Plates** (`+ Base`, `+ Blank`, `Dup`), Animated GIF, Game Sprite Sheet, PNG Sequence & Timelapse GIF export.

### 4. Audacity-Grade Audio Studio (`Alt+2`)
- **Real-Time Low-Latency WASAPI Playback & Live Microphone Recording** with Stereo Peak VU Meter.
- **Multi-Track Waveform & STFT Spectrogram Editor**: Cut, Copy, Paste, Trim, Split at Playhead, Ripple Delete, Mute/Solo/Gain/Pan, Drag clips, Undo/Redo.
- **Audacity-Style 2-Step Dynamic Spectral Noise Reduction**: Select quiet room noise -> *Step 1: Get Noise Profile* -> *Step 2: Apply Dynamic Spectral Gating* (Reduction dB, Sensitivity, Frequency Smoothing + Temporal Attack/Release smoothing).
- **Full DSP Rack**: Amplify, Normalize, Compressor/Limiter, Noise Gate, Auto-Duck under voice, **10-Band Graphic EQ with Presets**, High-Pass / Low-Pass / 50–60Hz Hum Notch, Fades, Studio Reverb, Echo/Delay, Change Speed / WSOLA Tempo / Pitch Shift, Reverse, Invert, and 9 Audio Generators.
- **Formats**: Import WAV, MP3, OGG, FLAC, AAC, M4A, MP4 audio tracks; Export WAV; 1-click **Send Mix to Video Editor**.

### 5. CapCut-Style Integrated Video Editor (`Alt+3`)
- **Deep Creative Integration**: Drop in **Live 2D Canvases**, **2D Animation Studio Sequences**, **Live 3D Studio Scenes (with physics!)**, external Videos/GIFs/Images/Audio, and Animated Text Clips—or click **Paint Frame in 2D** to rotoscope/paint any video frame!
- **Multi-Track Timeline**: Split (`B`), Edge-Trim, Drag Move, Ripple Delete, Duplicate, Freeze Frame, Reverse, Speed (`0.1×–8×`), Keyframe Animation, Clip Masks, and Green/Blue-Screen **Chroma Key**.
- **In / Out Clip Animations** (14 presets + Easing curves) & **Animated Rich Text** (Typewriter, Pop Bounce, Slide Up, Zoom Stamp, Wave, Glitch).
- **24 Curated Video Effects** + **12 Cinematic Color Filters** + Manual Color Grading.
- **Separate Audio from Video (`Detach Audio`)** and send straight to Audio Studio for Noise Reduction & EQ.
- **Export**: Pure-Rust **MJPEG-AVI + 16-bit Stereo PCM Audio** & **Animated GIF** out-of-the-box, plus automatic **H.264 + AAC `.mp4`** export/import when FFmpeg is installed.

### 6. Blender-Lite Integrated 3D Studio (`Alt+4`)
- **9 3D Primitives** + **1-Click Extrude Active SVG Logo to 3D** + **Wavefront `.obj` Import & Export**.
- **Non-Destructive Modifiers**: Subdivision Smooth, Bevel/Chamfer, Mirror Symmetry, Array, Twist, Bend, Taper.
- **Global Hemisphere Environment Lighting + Placeable Sun / Point / Spot Lights** + Lit/Clay/Toon-Cel/Wireframe shading + Transparent Alpha background option.
- **Real-Time 3D Rigid-Body Physics**: Gravity, Static/Dynamic bodies, Mass, Bounciness (Restitution), Friction, Initial Velocity, Play / Pause / Step / Reset!
- **Direct 3D Surface Painting & Live 2D Texture Editing**: Paint directly onto any 3D mesh in the viewport with your active brush color, apply procedural textures, or click **Open Texture in 2D Editor** to paint with all 26+ brushes and auto-sync back onto the 3D model!

---

## Build & Run

```powershell
cargo test --release -- --nocapture
cargo build --release
.\target\release\T-CreativeStudio.exe
```
