use std::f32::consts::PI;

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::engine::{ColorRgba, Layer, LayerKind, Surface};

/// Dynamic live Boolean interaction when a Vector Logo shape overlaps shapes beneath it!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BooleanOp {
    #[default]
    Normal,
    Union,
    Subtract,
    Intersect,
    Exclude,
}

impl BooleanOp {
    pub const ALL: [Self; 5] = [
        Self::Normal,
        Self::Union,
        Self::Subtract,
        Self::Intersect,
        Self::Exclude,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Normal => "Normal",
            Self::Union => "Union (+)",
            Self::Subtract => "Subtract (-)",
            Self::Intersect => "Intersect (&)",
            Self::Exclude => "Exclude (XOR)",
        }
    }

    pub const fn short_badge(self) -> &'static str {
        match self {
            Self::Normal => "",
            Self::Union => "UNION",
            Self::Subtract => "SUB",
            Self::Intersect => "INT",
            Self::Exclude => "XOR",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LogoShapeKind {
    Rectangle,
    RoundedRect,
    Ellipse,
    Triangle,
    Diamond,
    Pentagon,
    Hexagon,
    Star5,
    Arrow,
    Ring,
    Shield,
    Heart,
    CustomPath,
}

impl LogoShapeKind {
    pub const ALL: [Self; 12] = [
        Self::Rectangle,
        Self::RoundedRect,
        Self::Ellipse,
        Self::Triangle,
        Self::Diamond,
        Self::Pentagon,
        Self::Hexagon,
        Self::Star5,
        Self::Arrow,
        Self::Ring,
        Self::Shield,
        Self::Heart,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Rectangle => "Rectangle",
            Self::RoundedRect => "Rounded Rect",
            Self::Ellipse => "Circle / Ellipse",
            Self::Triangle => "Triangle",
            Self::Diamond => "Diamond",
            Self::Pentagon => "Pentagon",
            Self::Hexagon => "Hexagon",
            Self::Star5 => "5-Point Star",
            Self::Arrow => "Bendable Arrow",
            Self::Ring => "Ring / Donut",
            Self::Shield => "Shield Badge",
            Self::Heart => "Heart",
            Self::CustomPath => "Custom Vector",
        }
    }
}

/// Interactive edit sub-mode for the Vector Logo Creator tool!
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VectorEditMode {
    #[default]
    Transform,
    /// Freely bend ANY shape along an interactive multi-point spline spine (add/remove points, adjust bend sharpness)!
    SplineBend,
    /// Directly drag, add, remove, and sharpen/smooth individual contour vertices!
    EditNodes,
}

impl VectorEditMode {
    pub const ALL: [Self; 3] = [Self::Transform, Self::SplineBend, Self::EditNodes];
    pub const fn name(self) -> &'static str {
        match self {
            Self::Transform => "Move / Transform",
            Self::SplineBend => "Spline Bend",
            Self::EditNodes => "Edit Nodes",
        }
    }
}

/// An editable contour node with adjustable corner sharpness (`0.0 = smooth spline`, `1.0 = sharp corner`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LogoNode {
    pub pos: [f32; 2],
    pub sharpness: f32,
}

/// A single live parametric / spline-bendable / node-editable Vector Logo shape!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorObject {
    pub id: u64,
    pub name: String,
    pub kind: LogoShapeKind,
    pub visible: bool,
    pub boolean_op: BooleanOp,

    // Exact mathematical transform
    pub center: [f32; 2],
    pub size: [f32; 2],
    pub rotation_deg: f32,
    pub skew_x: f32, // -1.5..1.5
    pub skew_y: f32, // -1.5..1.5
    pub corner_radius: f32,

    // Spline Spine Bending (deforms ANY shape smoothly along a custom multi-point spline!)
    pub bend_enabled: bool,
    /// Control points in canvas coordinates forming the bend spine (add/remove/drag points freely!).
    pub spine: Vec<[f32; 2]>,
    /// `0.0` = silky smooth curved bend, `1.0` = crisp angular corner bend!
    pub bend_sharpness: f32,

    // Direct editable vertex mode (populated when switching to CustomPath / Edit Nodes)
    pub custom_nodes: Vec<LogoNode>,

    // Appearance
    pub fill_enabled: bool,
    pub fill_color: ColorRgba,
    pub stroke_enabled: bool,
    pub stroke_color: ColorRgba,
    pub stroke_width: f32,
    pub opacity: u8,
}

impl VectorObject {
    pub fn new_primitive(
        id: u64,
        kind: LogoShapeKind,
        center: [f32; 2],
        size: [f32; 2],
        fill_color: ColorRgba,
        stroke_color: ColorRgba,
    ) -> Self {
        let w = size[0].max(20.0);
        let h = size[1].max(20.0);
        let spine = vec![
            [center[0] - w * 0.5, center[1]],
            [center[0], center[1]],
            [center[0] + w * 0.5, center[1]],
        ];
        Self {
            id,
            name: format!("{} #{id}", kind.name()),
            kind,
            visible: true,
            boolean_op: BooleanOp::Normal,
            center,
            size: [w, h],
            rotation_deg: 0.0,
            skew_x: 0.0,
            skew_y: 0.0,
            corner_radius: 18.0,
            bend_enabled: kind == LogoShapeKind::Arrow,
            spine,
            bend_sharpness: 0.15,
            custom_nodes: Vec::new(),
            fill_enabled: true,
            fill_color,
            stroke_enabled: false,
            stroke_color,
            stroke_width: 3.0,
            opacity: 255,
        }
    }

    /// Enable or reset the interactive Spline Bend spine across the shape's current horizontal axis.
    pub fn ensure_spine(&mut self) {
        if self.spine.len() < 2 {
            let hw = self.size[0].max(40.0) * 0.5;
            let rad = self.rotation_deg.to_radians();
            let (s, c) = rad.sin_cos();
            let p0 = [self.center[0] - hw * c, self.center[1] - hw * s];
            let p1 = self.center;
            let p2 = [self.center[0] + hw * c, self.center[1] + hw * s];
            self.spine = vec![p0, p1, p2];
        }
    }

    pub fn reset_spine(&mut self) {
        self.spine.clear();
        self.ensure_spine();
    }

    /// Translate the entire object cleanly (including its bend spine and custom nodes!).
    pub fn translate(&mut self, dx: f32, dy: f32) {
        self.center[0] += dx;
        self.center[1] += dy;
        for pt in &mut self.spine {
            pt[0] += dx;
            pt[1] += dy;
        }
        for n in &mut self.custom_nodes {
            n.pos[0] += dx;
            n.pos[1] += dy;
        }
    }

    /// Convert the current parametric (or spline-bent!) shape into freely editable `custom_nodes`!
    pub fn convert_to_editable_nodes(&mut self) {
        if self.kind == LogoShapeKind::CustomPath && self.custom_nodes.len() >= 3 {
            return;
        }
        let rings = self.eval_world_polygons();
        if let Some(outer) = rings.into_iter().next() {
            // Downsample dense curves cleanly to 8..24 intuitive control nodes
            let step = (outer.len() / 16).max(1);
            let mut nodes = Vec::new();
            for (i, &p) in outer.iter().enumerate() {
                if i % step == 0 {
                    let sharp = matches!(
                        self.kind,
                        LogoShapeKind::Rectangle
                            | LogoShapeKind::Triangle
                            | LogoShapeKind::Diamond
                            | LogoShapeKind::Pentagon
                            | LogoShapeKind::Hexagon
                            | LogoShapeKind::Star5
                            | LogoShapeKind::Arrow
                    );
                    nodes.push(LogoNode {
                        pos: p,
                        sharpness: if sharp { 1.0 } else { 0.15 },
                    });
                }
            }
            if nodes.len() >= 3 {
                self.custom_nodes = nodes;
                self.kind = LogoShapeKind::CustomPath;
                self.bend_enabled = false;
            }
        }
    }

    /// Evaluate the smooth spline spine polyline (for UI overlay & arc-length lookup).
    pub fn eval_spine_polyline(&self, samples_per_seg: usize) -> Vec<[f32; 2]> {
        eval_open_tension_spline(&self.spine, self.bend_sharpness, samples_per_seg)
    }

    /// Evaluate world-space closed polygon ring(s) representing this shape (multiple rings for Ring/Donut hole!).
    pub fn eval_world_polygons(&self) -> Vec<Vec<[f32; 2]>> {
        if self.kind == LogoShapeKind::CustomPath && self.custom_nodes.len() >= 3 {
            return vec![eval_closed_logo_nodes(&self.custom_nodes, 14)];
        }

        // Normalized local coordinates `u in [0, 1]` (left -> right), `v in [-0.5, 0.5]` (top -> bottom)
        let local_rings = generate_normalized_rings(self.kind, self.size, self.corner_radius);

        if self.bend_enabled && self.spine.len() >= 2 {
            let spine_pts = self.eval_spine_polyline(24);
            let (cum_len, total_len) = compute_arc_lengths(&spine_pts);
            let thickness = self.size[1].max(6.0);
            local_rings
                .into_iter()
                .map(|ring| {
                    ring.into_iter()
                        .map(|[u, v]| {
                            let (pos, normal) =
                                sample_polyline_frame(&spine_pts, &cum_len, total_len, u.clamp(0.0, 1.0));
                            // Apply optional skew in bend space too!
                            let sv = v * thickness;
                            let su_off = v * self.skew_x * thickness * 0.4;
                            let (pos2, _) = sample_polyline_frame(
                                &spine_pts,
                                &cum_len,
                                total_len,
                                (u + su_off / total_len.max(1.0)).clamp(0.0, 1.0),
                            );
                            [pos2[0] + normal[0] * sv + (pos[0] - pos2[0]) * 0.0, pos2[1] + normal[1] * sv]
                        })
                        .collect()
                })
                .collect()
        } else {
            let rad = self.rotation_deg.to_radians();
            let (sin_a, cos_a) = rad.sin_cos();
            let w = self.size[0].max(2.0);
            let h = self.size[1].max(2.0);
            local_rings
                .into_iter()
                .map(|ring| {
                    ring.into_iter()
                        .map(|[u, v]| {
                            let lx = (u - 0.5) * w;
                            let ly = v * h;
                            // Mathematical Skew + Rotation + Translation!
                            let sx = lx + ly * self.skew_x;
                            let sy = ly + lx * self.skew_y;
                            let rx = sx * cos_a - sy * sin_a;
                            let ry = sx * sin_a + sy * cos_a;
                            [self.center[0] + rx, self.center[1] + ry]
                        })
                        .collect()
                })
                .collect()
        }
    }

    /// World-space AABB `[min_x, min_y, max_x, max_y]`.
    pub fn world_bounds(&self) -> [f32; 4] {
        let rings = self.eval_world_polygons();
        let mut min_x = f32::MAX;
        let mut min_y = f32::MAX;
        let mut max_x = f32::MIN;
        let mut max_y = f32::MIN;
        for ring in &rings {
            for p in ring {
                min_x = min_x.min(p[0]);
                min_y = min_y.min(p[1]);
                max_x = max_x.max(p[0]);
                max_y = max_y.max(p[1]);
            }
        }
        if min_x > max_x {
            [self.center[0] - 20.0, self.center[1] - 20.0, self.center[0] + 20.0, self.center[1] + 20.0]
        } else {
            [min_x, min_y, max_x, max_y]
        }
    }

    /// Point-in-shape hit test (even-odd rule across rings).
    pub fn hit_test(&self, pt: [f32; 2]) -> bool {
        let rings = self.eval_world_polygons();
        let mut inside = false;
        for ring in &rings {
            if point_in_polygon(pt, ring) {
                inside = !inside;
            }
        }
        inside
    }

    /// Emit clean SVG path `d="..."` string for this shape!
    pub fn to_svg_path_d(&self) -> String {
        let rings = self.eval_world_polygons();
        let mut d = String::with_capacity(256);
        for ring in rings {
            if ring.len() < 3 {
                continue;
            }
            use std::fmt::Write;
            let _ = write!(d, "M {:.2} {:.2} ", ring[0][0], ring[0][1]);
            for p in &ring[1..] {
                let _ = write!(d, "L {:.2} {:.2} ", p[0], p[1]);
            }
            d.push_str("Z ");
        }
        d
    }
}

/// A live Non-Destructive **Vector Logo Layer** holding an ordered stack of interacting vector objects!
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VectorLayerData {
    pub objects: Vec<VectorObject>,
    pub next_obj_id: u64,
}

impl VectorLayerData {
    pub fn new() -> Self {
        Self {
            objects: Vec::new(),
            next_obj_id: 1,
        }
    }

    pub fn add_primitive(
        &mut self,
        kind: LogoShapeKind,
        center: [f32; 2],
        size: [f32; 2],
        fill: ColorRgba,
        stroke: ColorRgba,
    ) -> usize {
        let id = self.next_obj_id.max(1);
        self.next_obj_id = id + 1;
        let obj = VectorObject::new_primitive(id, kind, center, size, fill, stroke);
        self.objects.push(obj);
        self.objects.len() - 1
    }

    /// Returns whether object at `idx` currently overlaps any visible shape beneath it and has an active BooleanOp!
    pub fn is_actively_interacting(&self, idx: usize) -> bool {
        let Some(obj) = self.objects.get(idx) else {
            return false;
        };
        if !obj.visible || obj.boolean_op == BooleanOp::Normal {
            return false;
        }
        let b = obj.world_bounds();
        for other in &self.objects[..idx] {
            if !other.visible {
                continue;
            }
            let ob = other.world_bounds();
            if b[0] <= ob[2] && b[2] >= ob[0] && b[1] <= ob[3] && b[3] >= ob[1] {
                return true;
            }
        }
        false
    }
}

/// Blazing-fast multi-threaded 4x supersampled renderer for a `VectorLayerData` with LIVE dynamic
/// Boolean interactions (`Normal`, `Union`, `Subtract`, `Intersect`, `Exclude / XOR`)!
pub fn render_vector_layer(dst: &mut Surface, data: &VectorLayerData) {
    dst.clear();
    if data.objects.is_empty() {
        return;
    }

    let w = dst.width as usize;
    let h = dst.height as usize;

    // Pre-tessellate all visible objects once
    struct PreparedObj {
        rings: Vec<Vec<[f32; 2]>>,
        bounds: [f32; 4],
        op: BooleanOp,
        fill_enabled: bool,
        fill: [u8; 4],
        stroke_enabled: bool,
        stroke: [u8; 4],
        stroke_w: f32,
        opacity: f32,
    }

    let mut prepared: Vec<PreparedObj> = Vec::with_capacity(data.objects.len());
    let mut global_min_y = h as i32;
    let mut global_max_y = 0i32;

    for obj in &data.objects {
        if !obj.visible || obj.opacity == 0 {
            continue;
        }
        let rings = obj.eval_world_polygons();
        let b = obj.world_bounds();
        let pad = if obj.stroke_enabled { obj.stroke_width + 2.0 } else { 2.0 };
        global_min_y = global_min_y.min((b[1] - pad).floor() as i32);
        global_max_y = global_max_y.max((b[3] + pad).ceil() as i32);
        prepared.push(PreparedObj {
            rings,
            bounds: [b[0] - pad, b[1] - pad, b[2] + pad, b[3] + pad],
            op: obj.boolean_op,
            fill_enabled: obj.fill_enabled,
            fill: obj.fill_color.to_array(),
            stroke_enabled: obj.stroke_enabled && obj.stroke_width > 0.1,
            stroke: obj.stroke_color.to_array(),
            stroke_w: obj.stroke_width,
            opacity: obj.opacity as f32 / 255.0,
        });
    }

    if prepared.is_empty() {
        return;
    }

    let y0 = global_min_y.clamp(0, h as i32) as usize;
    let y1 = global_max_y.clamp(0, h as i32) as usize;
    if y0 >= y1 {
        return;
    }

    // Parallel row rasterization with 4x vertical supersampling + exact per-row Boolean CSG composition!
    let row_bytes = w * 4;
    dst.data[y0 * row_bytes..y1 * row_bytes]
        .par_chunks_exact_mut(row_bytes)
        .enumerate()
        .for_each(|(dy, out_row)| {
            let y = y0 + dy;
            let fy = y as f32;

            // Accumulated RGB + 4-subrow coverage bitmask (or float coverage `[0..1]`) per pixel!
            let mut acc_rgba = vec![[0.0f32; 4]; w];
            let mut acc_cov = vec![0.0f32; w];
            let mut obj_cov = vec![0.0f32; w];
            let mut xs = Vec::with_capacity(32);
            let sub_y = [0.125f32, 0.375, 0.625, 0.875];

            for obj in &prepared {
                if (fy + 1.0) < obj.bounds[1] || fy > obj.bounds[3] {
                    continue;
                }
                let rx0 = (obj.bounds[0].floor() as i32).clamp(0, w as i32) as usize;
                let rx1 = (obj.bounds[2].ceil() as i32).clamp(0, w as i32) as usize;
                if rx0 >= rx1 {
                    continue;
                }

                // 1. Compute 4x supersampled coverage of this object on row `y`
                obj_cov[rx0..rx1].fill(0.0);
                for &sy_off in &sub_y {
                    let sy = fy + sy_off;
                    xs.clear();
                    for ring in &obj.rings {
                        let n = ring.len();
                        if n < 3 {
                            continue;
                        }
                        for i in 0..n {
                            let a = ring[i];
                            let b = ring[(i + 1) % n];
                            if (a[1] <= sy && b[1] > sy) || (b[1] <= sy && a[1] > sy) {
                                let t = (sy - a[1]) / (b[1] - a[1]);
                                xs.push(a[0] + t * (b[0] - a[0]));
                            }
                        }
                    }
                    xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                    for pair in xs.chunks_exact(2) {
                        let x_start = pair[0];
                        let x_end = pair[1];
                        let ix0 = (x_start.floor() as i32).clamp(rx0 as i32, rx1 as i32) as usize;
                        let ix1 = (x_end.ceil() as i32).clamp(rx0 as i32, rx1 as i32) as usize;
                        for x in ix0..ix1 {
                            let px0 = x as f32;
                            let px1 = px0 + 1.0;
                            let overlap = (x_end.min(px1) - x_start.max(px0)).clamp(0.0, 1.0);
                            obj_cov[x] += overlap * 0.25;
                        }
                    }
                }

                let fill_a = (obj.fill[3] as f32 / 255.0) * obj.opacity;
                let fill_rgb = [
                    obj.fill[0] as f32,
                    obj.fill[1] as f32,
                    obj.fill[2] as f32,
                ];

                // 2. Apply Dynamic Boolean Operation on row `y`!
                match obj.op {
                    BooleanOp::Normal => {
                        if obj.fill_enabled && fill_a > 0.001 {
                            for x in rx0..rx1 {
                                let c = obj_cov[x];
                                if c <= 0.001 {
                                    continue;
                                }
                                let sa = c * fill_a;
                                blend_premul(&mut acc_rgba[x], fill_rgb, sa);
                                acc_cov[x] = (acc_cov[x] + c * (1.0 - acc_cov[x])).clamp(0.0, 1.0);
                            }
                        }
                    }
                    BooleanOp::Union => {
                        // Seamless merge: keeps unified silhouette coverage = max(prev, cur)
                        if obj.fill_enabled && fill_a > 0.001 {
                            for x in rx0..rx1 {
                                let c = obj_cov[x];
                                if c <= 0.001 {
                                    continue;
                                }
                                let prev_c = acc_cov[x];
                                let new_c = prev_c.max(c);
                                let sa = c * fill_a;
                                // Blend color cleanly inside union
                                if prev_c <= 0.001 {
                                    acc_rgba[x] = [fill_rgb[0] * sa, fill_rgb[1] * sa, fill_rgb[2] * sa, sa];
                                } else {
                                    blend_premul(&mut acc_rgba[x], fill_rgb, sa);
                                }
                                acc_cov[x] = new_c;
                            }
                        }
                    }
                    BooleanOp::Subtract => {
                        // Carve this shape cleanly OUT of everything accumulated below!
                        for x in rx0..rx1 {
                            let c = obj_cov[x];
                            if c <= 0.001 {
                                continue;
                            }
                            let keep = (1.0 - c * obj.opacity).clamp(0.0, 1.0);
                            acc_rgba[x][0] *= keep;
                            acc_rgba[x][1] *= keep;
                            acc_rgba[x][2] *= keep;
                            acc_rgba[x][3] *= keep;
                            acc_cov[x] *= keep;
                        }
                    }
                    BooleanOp::Intersect => {
                        // Keep ONLY pixels inside BOTH previous shapes AND this shape (so pixels outside rx0..rx1 clear too!)
                        for x in 0..w {
                            let c = if x >= rx0 && x < rx1 { obj_cov[x] } else { 0.0 };
                            let keep = c * obj.opacity;
                            acc_rgba[x][0] *= keep;
                            acc_rgba[x][1] *= keep;
                            acc_rgba[x][2] *= keep;
                            acc_rgba[x][3] *= keep;
                            acc_cov[x] *= keep;
                        }
                    }
                    BooleanOp::Exclude => {
                        // XOR: where both overlap -> punch hole; where only this shape exists -> add its fill!
                        for x in rx0..rx1 {
                            let c = obj_cov[x];
                            if c <= 0.001 {
                                continue;
                            }
                            let prev_c = acc_cov[x];
                            let keep_prev = (1.0 - c).clamp(0.0, 1.0);
                            let add_new = (c * (1.0 - prev_c)).clamp(0.0, 1.0);
                            acc_rgba[x][0] *= keep_prev;
                            acc_rgba[x][1] *= keep_prev;
                            acc_rgba[x][2] *= keep_prev;
                            acc_rgba[x][3] *= keep_prev;
                            if obj.fill_enabled && add_new > 0.001 {
                                let sa = add_new * fill_a;
                                blend_premul(&mut acc_rgba[x], fill_rgb, sa);
                            }
                            acc_cov[x] = (prev_c * keep_prev + add_new).clamp(0.0, 1.0);
                        }
                    }
                }

                // 3. Optional crisp anti-aliased Stroke (for Normal / Union shapes)
                if obj.stroke_enabled && matches!(obj.op, BooleanOp::Normal | BooleanOp::Union) {
                    let half_w = obj.stroke_w * 0.5;
                    let st_a = (obj.stroke[3] as f32 / 255.0) * obj.opacity;
                    let st_rgb = [
                        obj.stroke[0] as f32,
                        obj.stroke[1] as f32,
                        obj.stroke[2] as f32,
                    ];
                    let py = fy + 0.5;
                    for ring in &obj.rings {
                        let n = ring.len();
                        if n < 2 {
                            continue;
                        }
                        for i in 0..n {
                            let a = ring[i];
                            let b = ring[(i + 1) % n];
                            let seg_min_y = a[1].min(b[1]) - half_w - 1.5;
                            let seg_max_y = a[1].max(b[1]) + half_w + 1.5;
                            if py < seg_min_y || py > seg_max_y {
                                continue;
                            }
                            let sx0 = ((a[0].min(b[0]) - half_w - 1.5).floor() as i32).clamp(0, w as i32) as usize;
                            let sx1 = ((a[0].max(b[0]) + half_w + 1.5).ceil() as i32).clamp(0, w as i32) as usize;
                            let vx = b[0] - a[0];
                            let vy = b[1] - a[1];
                            let len2 = (vx * vx + vy * vy).max(1e-6);
                            for x in sx0..sx1 {
                                let px = x as f32 + 0.5;
                                let t = (((px - a[0]) * vx + (py - a[1]) * vy) / len2).clamp(0.0, 1.0);
                                let cx = a[0] + vx * t;
                                let cy = a[1] + vy * t;
                                let dist = (px - cx).hypot(py - cy);
                                let cov = (half_w + 0.6 - dist).clamp(0.0, 1.0);
                                if cov > 0.01 {
                                    blend_premul(&mut acc_rgba[x], st_rgb, cov * st_a);
                                }
                            }
                        }
                    }
                }
            }

            // Unpremultiply straight RGBA8 back into `out_row`
            for x in 0..w {
                let p = acc_rgba[x];
                let a = p[3].clamp(0.0, 1.0);
                if a > 0.002 {
                    let i = x * 4;
                    out_row[i] = (p[0] / a).round().clamp(0.0, 255.0) as u8;
                    out_row[i + 1] = (p[1] / a).round().clamp(0.0, 255.0) as u8;
                    out_row[i + 2] = (p[2] / a).round().clamp(0.0, 255.0) as u8;
                    out_row[i + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
        });
}

#[inline]
fn blend_premul(dst: &mut [f32; 4], src_rgb: [f32; 3], src_a: f32) {
    let inv = 1.0 - src_a;
    dst[0] = src_rgb[0] * src_a + dst[0] * inv;
    dst[1] = src_rgb[1] * src_a + dst[1] * inv;
    dst[2] = src_rgb[2] * src_a + dst[2] * inv;
    dst[3] = src_a + dst[3] * inv;
}

/// Export all visible Vector Logo, Smart Shape, and Smart Text layers into a clean, infinitely scalable **`.svg`** file!
pub fn export_layers_to_svg(width: u32, height: u32, layers: &[Layer]) -> String {
    use std::fmt::Write;
    let mut svg = String::with_capacity(2048);
    let _ = writeln!(
        svg,
        r#"<?xml version="1.0" encoding="UTF-8"?>"#
    );
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#
    );
    let _ = writeln!(svg, "  <!-- Created with T-CreativeStudio (TPX) -->");

    let mut mask_id_counter = 1u32;

    for layer in layers {
        if !layer.visible || layer.opacity == 0 {
            continue;
        }
        let layer_op = layer.opacity as f32 / 255.0;
        match &layer.kind {
            LayerKind::Vector(vdata) => {
                // Build nested SVG `<g>` + `<mask>` elements so Subtract / Intersect / Exclude (XOR) export 100% vector-exact!
                let mut defs = String::new();
                let mut body = String::new();

                for obj in &vdata.objects {
                    if !obj.visible || obj.opacity == 0 {
                        continue;
                    }
                    let d = obj.to_svg_path_d();
                    if d.trim().is_empty() {
                        continue;
                    }
                    let obj_op = (obj.opacity as f32 / 255.0) * layer_op;
                    let fill_attr = if obj.fill_enabled {
                        format!(
                            "#{:02X}{:02X}{:02X}",
                            obj.fill_color.r, obj.fill_color.g, obj.fill_color.b
                        )
                    } else {
                        "none".to_string()
                    };
                    let fill_op = (obj.fill_color.a as f32 / 255.0) * obj_op;
                    let stroke_attr = if obj.stroke_enabled && obj.stroke_width > 0.1 {
                        format!(
                            r##" stroke="#{:02X}{:02X}{:02X}" stroke-width="{:.2}" stroke-linejoin="round""##,
                            obj.stroke_color.r, obj.stroke_color.g, obj.stroke_color.b, obj.stroke_width
                        )
                    } else {
                        String::new()
                    };

                    match obj.boolean_op {
                        BooleanOp::Normal | BooleanOp::Union => {
                            let _ = writeln!(
                                body,
                                r#"    <path d="{d}" fill="{fill_attr}" fill-opacity="{fill_op:.3}" fill-rule="evenodd"{stroke_attr} />"#
                            );
                        }
                        BooleanOp::Subtract => {
                            let mid = format!("tcs_sub_{mask_id_counter}");
                            mask_id_counter += 1;
                            let _ = writeln!(
                                defs,
                                r##"    <mask id="{mid}"><rect width="{width}" height="{height}" fill="#FFFFFF" /><path d="{d}" fill="#000000" fill-rule="evenodd" /></mask>"##
                            );
                            body = format!("    <g mask=\"url(#{mid})\">\n{body}    </g>\n");
                        }
                        BooleanOp::Intersect => {
                            let cid = format!("tcs_int_{mask_id_counter}");
                            mask_id_counter += 1;
                            let _ = writeln!(
                                defs,
                                r#"    <clipPath id="{cid}"><path d="{d}" clip-rule="evenodd" /></clipPath>"#
                            );
                            body = format!("    <g clip-path=\"url(#{cid})\">\n{body}    </g>\n");
                        }
                        BooleanOp::Exclude => {
                            let mid = format!("tcs_xor_{mask_id_counter}");
                            mask_id_counter += 1;
                            let _ = writeln!(
                                defs,
                                r##"    <mask id="{mid}"><rect width="{width}" height="{height}" fill="#FFFFFF" /><path d="{d}" fill="#000000" fill-rule="evenodd" /></mask>"##
                            );
                            let prev_masked = format!("    <g mask=\"url(#{mid})\">\n{body}    </g>\n");
                            let new_path = format!(
                                r#"    <path d="{d}" fill="{fill_attr}" fill-opacity="{fill_op:.3}" fill-rule="evenodd"{stroke_attr} />"#
                            );
                            body = format!("{prev_masked}{new_path}\n");
                        }
                    }
                }

                if !defs.is_empty() {
                    let _ = writeln!(svg, "  <defs>\n{defs}  </defs>");
                }
                let _ = writeln!(svg, "  <g id=\"layer_{}\" opacity=\"{layer_op:.3}\">\n{body}  </g>", layer.id);
            }
            LayerKind::Shape(sd) => {
                // Also export legacy Smart Shape layers cleanly as SVG!
                let x = sd.rect[0].min(sd.rect[2]);
                let y = sd.rect[1].min(sd.rect[3]);
                let rw = (sd.rect[2] - sd.rect[0]).abs();
                let rh = (sd.rect[3] - sd.rect[1]).abs();
                let fill = format!("#{:02X}{:02X}{:02X}", sd.fill_color.r, sd.fill_color.g, sd.fill_color.b);
                let stroke = format!("#{:02X}{:02X}{:02X}", sd.stroke_color.r, sd.stroke_color.g, sd.stroke_color.b);
                let _ = writeln!(
                    svg,
                    r#"  <rect x="{x:.2}" y="{y:.2}" width="{rw:.2}" height="{rh:.2}" rx="{:.2}" fill="{fill}" stroke="{stroke}" stroke-width="{:.2}" opacity="{layer_op:.3}" />"#,
                    sd.corner_radius, sd.stroke_width
                );
            }
            LayerKind::Text(td) => {
                let col = format!("#{:02X}{:02X}{:02X}", td.color.r, td.color.g, td.color.b);
                let weight = if td.bold { "bold" } else { "normal" };
                let style = if td.italic { "italic" } else { "normal" };
                let escaped = td
                    .text
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;");
                let _ = writeln!(
                    svg,
                    r#"  <text x="{:.2}" y="{:.2}" font-family="{}" font-size="{:.1}" font-weight="{weight}" font-style="{style}" fill="{col}" opacity="{layer_op:.3}">{escaped}</text>"#,
                    td.pos[0],
                    td.pos[1] + td.font_size * 0.85,
                    td.font_family,
                    td.font_size
                );
            }
            _ => {}
        }
    }

    svg.push_str("</svg>\n");
    svg
}

// ---------------- Geometry & Spline Math Helpers ----------------

/// Generate normalized contour rings where `u in [0, 1]` (left->right) and `v in [-0.5, 0.5]` (top->bottom).
fn generate_normalized_rings(kind: LogoShapeKind, size: [f32; 2], corner_radius: f32) -> Vec<Vec<[f32; 2]>> {
    match kind {
        LogoShapeKind::Rectangle | LogoShapeKind::CustomPath => {
            // Subdivide top & bottom edges finely so Spline Bending bends rectangles into silky smooth curves!
            let mut pts = Vec::with_capacity(44);
            let segs = 20;
            for i in 0..=segs {
                pts.push([i as f32 / segs as f32, -0.5]);
            }
            for i in (0..=segs).rev() {
                pts.push([i as f32 / segs as f32, 0.5]);
            }
            vec![pts]
        }
        LogoShapeKind::RoundedRect => {
            let w = size[0].max(2.0);
            let h = size[1].max(2.0);
            let rx = (corner_radius / w).clamp(0.0, 0.48);
            let ry = (corner_radius / h).clamp(0.0, 0.48);
            let mut pts = Vec::with_capacity(64);
            let arc = |pts: &mut Vec<[f32; 2]>, cx: f32, cy: f32, a0: f32, a1: f32| {
                for i in 0..=8 {
                    let a = a0 + (a1 - a0) * (i as f32 / 8.0);
                    pts.push([cx + a.cos() * rx, cy + a.sin() * ry]);
                }
            };
            arc(&mut pts, 1.0 - rx, -0.5 + ry, -PI * 0.5, 0.0);
            arc(&mut pts, 1.0 - rx, 0.5 - ry, 0.0, PI * 0.5);
            arc(&mut pts, rx, 0.5 - ry, PI * 0.5, PI);
            arc(&mut pts, rx, -0.5 + ry, PI, PI * 1.5);
            vec![pts]
        }
        LogoShapeKind::Ellipse => {
            let n = 48;
            let pts: Vec<[f32; 2]> = (0..n)
                .map(|i| {
                    let a = i as f32 * 2.0 * PI / n as f32;
                    [0.5 + a.cos() * 0.5, a.sin() * 0.5]
                })
                .collect();
            vec![pts]
        }
        LogoShapeKind::Ring => {
            let n = 48;
            let outer: Vec<[f32; 2]> = (0..n)
                .map(|i| {
                    let a = i as f32 * 2.0 * PI / n as f32;
                    [0.5 + a.cos() * 0.5, a.sin() * 0.5]
                })
                .collect();
            let inner: Vec<[f32; 2]> = (0..n)
                .map(|i| {
                    let a = i as f32 * 2.0 * PI / n as f32;
                    [0.5 + a.cos() * 0.28, a.sin() * 0.28]
                })
                .collect();
            vec![outer, inner]
        }
        LogoShapeKind::Triangle => {
            vec![subdivide_polygon(&[[0.5, -0.5], [1.0, 0.5], [0.0, 0.5]], 8)]
        }
        LogoShapeKind::Diamond => {
            vec![subdivide_polygon(&[[0.5, -0.5], [1.0, 0.0], [0.5, 0.5], [0.0, 0.0]], 8)]
        }
        LogoShapeKind::Pentagon => vec![regular_poly_norm(5, -PI * 0.5)],
        LogoShapeKind::Hexagon => vec![regular_poly_norm(6, 0.0)],
        LogoShapeKind::Star5 => {
            let mut raw = Vec::with_capacity(10);
            for i in 0..10 {
                let a = -PI * 0.5 + i as f32 * PI / 5.0;
                let r = if i % 2 == 0 { 0.5 } else { 0.21 };
                raw.push([0.5 + a.cos() * r, a.sin() * r]);
            }
            vec![subdivide_polygon(&raw, 4)]
        }
        LogoShapeKind::Arrow => {
            // Finely subdivided shaft + crisp arrowhead so bending an Arrow along ANY spline looks gorgeous!
            let shaft_end = 0.68f32;
            let shaft_half = 0.20f32;
            let mut pts = Vec::with_capacity(48);
            let segs = 18;
            // Top shaft edge from u=0 -> shaft_end
            for i in 0..=segs {
                pts.push([shaft_end * (i as f32 / segs as f32), -shaft_half]);
            }
            // Arrowhead
            pts.push([shaft_end, -0.5]);
            pts.push([1.0, 0.0]);
            pts.push([shaft_end, 0.5]);
            // Bottom shaft edge from u=shaft_end -> 0
            for i in (0..=segs).rev() {
                pts.push([shaft_end * (i as f32 / segs as f32), shaft_half]);
            }
            vec![pts]
        }
        LogoShapeKind::Shield => {
            let mut pts = Vec::with_capacity(32);
            pts.push([0.05, -0.45]);
            pts.push([0.50, -0.50]);
            pts.push([0.95, -0.45]);
            pts.push([0.92, 0.02]);
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                let x = 0.92 * (1.0 - t) + 0.5 * t;
                let y = 0.02 + 0.48 * t.powf(0.8);
                pts.push([x, y]);
            }
            for i in 1..=8 {
                let t = i as f32 / 8.0;
                let x = 0.5 * (1.0 - t) + 0.08 * t;
                let y = 0.50 - 0.48 * t.powf(1.25);
                pts.push([x, y]);
            }
            vec![pts]
        }
        LogoShapeKind::Heart => {
            let n = 48;
            let mut pts = Vec::with_capacity(n);
            for i in 0..n {
                let t = i as f32 * 2.0 * PI / n as f32;
                let x = 16.0 * t.sin().powi(3);
                let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
                pts.push([0.5 + x / 34.0, (y + 1.5) / 32.0]);
            }
            vec![pts]
        }
    }
}

fn regular_poly_norm(sides: usize, start_angle: f32) -> Vec<[f32; 2]> {
    let raw: Vec<[f32; 2]> = (0..sides)
        .map(|i| {
            let a = start_angle + i as f32 * 2.0 * PI / sides as f32;
            [0.5 + a.cos() * 0.5, a.sin() * 0.5]
        })
        .collect();
    subdivide_polygon(&raw, 6)
}

fn subdivide_polygon(verts: &[[f32; 2]], steps_per_edge: usize) -> Vec<[f32; 2]> {
    let n = verts.len();
    let mut out = Vec::with_capacity(n * steps_per_edge);
    for i in 0..n {
        let a = verts[i];
        let b = verts[(i + 1) % n];
        for s in 0..steps_per_edge {
            let t = s as f32 / steps_per_edge as f32;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// Tensioned open Catmull-Rom spline (`sharpness = 0.0` smooth curve, `1.0` sharp angular polyline!).
pub fn eval_open_tension_spline(
    pts: &[[f32; 2]],
    sharpness: f32,
    samples_per_seg: usize,
) -> Vec<[f32; 2]> {
    let n = pts.len();
    if n <= 1 {
        return pts.to_vec();
    }
    let smooth = (1.0 - sharpness.clamp(0.0, 1.0)) * 0.5;
    let steps = samples_per_seg.clamp(4, 32);
    let mut out = Vec::with_capacity((n - 1) * steps + 1);
    out.push(pts[0]);

    for i in 0..(n - 1) {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(n - 1)];

        // Cardinal / tensioned Hermite tangents
        let m1 = [(p2[0] - p0[0]) * smooth, (p2[1] - p0[1]) * smooth];
        let m2 = [(p3[0] - p1[0]) * smooth, (p3[1] - p1[1]) * smooth];

        for s in 1..=steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            out.push([
                h00 * p1[0] + h10 * m1[0] + h01 * p2[0] + h11 * m2[0],
                h00 * p1[1] + h10 * m1[1] + h01 * p2[1] + h11 * m2[1],
            ]);
        }
    }
    out
}

/// Tensioned closed polygon spline with per-node `sharpness` (`0.0 = smooth curve`, `1.0 = sharp corner`).
fn eval_closed_logo_nodes(nodes: &[LogoNode], samples_per_seg: usize) -> Vec<[f32; 2]> {
    let n = nodes.len();
    if n < 3 {
        return nodes.iter().map(|x| x.pos).collect();
    }
    let steps = samples_per_seg.clamp(4, 24);
    let mut out = Vec::with_capacity(n * steps);
    for i in 0..n {
        let p0 = nodes[(i + n - 1) % n].pos;
        let n1 = nodes[i];
        let n2 = nodes[(i + 1) % n];
        let p3 = nodes[(i + 2) % n].pos;

        let s1 = (1.0 - n1.sharpness.clamp(0.0, 1.0)) * 0.5;
        let s2 = (1.0 - n2.sharpness.clamp(0.0, 1.0)) * 0.5;
        let m1 = [(n2.pos[0] - p0[0]) * s1, (n2.pos[1] - p0[1]) * s1];
        let m2 = [(p3[0] - n1.pos[0]) * s2, (p3[1] - n1.pos[1]) * s2];

        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            out.push([
                h00 * n1.pos[0] + h10 * m1[0] + h01 * n2.pos[0] + h11 * m2[0],
                h00 * n1.pos[1] + h10 * m1[1] + h01 * n2.pos[1] + h11 * m2[1],
            ]);
        }
    }
    out
}

fn compute_arc_lengths(pts: &[[f32; 2]]) -> (Vec<f32>, f32) {
    let mut cum = Vec::with_capacity(pts.len());
    let mut acc = 0.0f32;
    cum.push(0.0);
    for w in pts.windows(2) {
        acc += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        cum.push(acc);
    }
    (cum, acc.max(1e-4))
}

fn sample_polyline_frame(
    pts: &[[f32; 2]],
    cum: &[f32],
    total_len: f32,
    u: f32,
) -> ([f32; 2], [f32; 2]) {
    if pts.len() < 2 {
        return (pts.first().copied().unwrap_or([0.0, 0.0]), [0.0, 1.0]);
    }
    let target = u.clamp(0.0, 1.0) * total_len;
    let idx = match cum.binary_search_by(|v| v.partial_cmp(&target).unwrap_or(std::cmp::Ordering::Equal)) {
        Ok(i) => i.min(pts.len() - 2),
        Err(i) => i.saturating_sub(1).min(pts.len() - 2),
    };
    let seg_len = (cum[idx + 1] - cum[idx]).max(1e-5);
    let t = ((target - cum[idx]) / seg_len).clamp(0.0, 1.0);
    let a = pts[idx];
    let b = pts[idx + 1];
    let pos = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let d = dx.hypot(dy).max(1e-5);
    let normal = [-dy / d, dx / d];
    (pos, normal)
}

fn point_in_polygon(pt: [f32; 2], ring: &[[f32; 2]]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        if (a[1] > pt[1]) != (b[1] > pt[1]) {
            let x_int = a[0] + (pt[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if pt[0] < x_int {
                inside = !inside;
            }
        }
    }
    inside
}
