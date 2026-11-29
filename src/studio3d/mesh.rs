use std::f32::consts::PI;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const ONE: Self = Self { x: 1.0, y: 1.0, z: 1.0 };
    pub const UP: Self = Self { x: 0.0, y: 1.0, z: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    #[inline]
    #[allow(dead_code)]
    pub fn mul_comp(self, o: Self) -> Self {
        Self::new(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    #[inline]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    #[inline]
    pub fn len_sq(self) -> f32 {
        self.dot(self)
    }
    #[inline]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
    }
    #[inline]
    pub fn normalized(self) -> Self {
        let l = self.len();
        if l > 1e-6 {
            self.scale(1.0 / l)
        } else {
            Self::UP
        }
    }
    #[inline]
    pub fn lerp(self, o: Self, t: f32) -> Self {
        self.add(o.sub(self).scale(t))
    }
}

/// Column-major 4x4 matrix for fast 3D transforms & perspective projection.
#[derive(Debug, Clone, Copy)]
pub struct Mat4 {
    pub m: [f32; 16],
}

impl Mat4 {
    pub fn identity() -> Self {
        Self {
            m: [
                1.0, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
        }
    }

    pub fn mul(self, rhs: Self) -> Self {
        let mut out = [0.0f32; 16];
        for c in 0..4 {
            for r in 0..4 {
                out[c * 4 + r] = self.m[0 * 4 + r] * rhs.m[c * 4 + 0]
                    + self.m[1 * 4 + r] * rhs.m[c * 4 + 1]
                    + self.m[2 * 4 + r] * rhs.m[c * 4 + 2]
                    + self.m[3 * 4 + r] * rhs.m[c * 4 + 3];
            }
        }
        Self { m: out }
    }

    pub fn translation(t: Vec3) -> Self {
        let mut mat = Self::identity();
        mat.m[12] = t.x;
        mat.m[13] = t.y;
        mat.m[14] = t.z;
        mat
    }

    pub fn scale(s: Vec3) -> Self {
        let mut mat = Self::identity();
        mat.m[0] = s.x;
        mat.m[5] = s.y;
        mat.m[10] = s.z;
        mat
    }

    pub fn rotation_euler_deg(rot_deg: Vec3) -> Self {
        let (sx, cx) = rot_deg.x.to_radians().sin_cos();
        let (sy, cy) = rot_deg.y.to_radians().sin_cos();
        let (sz, cz) = rot_deg.z.to_radians().sin_cos();
        let rx = Self {
            m: [
                1.0, 0.0, 0.0, 0.0,
                0.0, cx, sx, 0.0,
                0.0, -sx, cx, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
        };
        let ry = Self {
            m: [
                cy, 0.0, -sy, 0.0,
                0.0, 1.0, 0.0, 0.0,
                sy, 0.0, cy, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
        };
        let rz = Self {
            m: [
                cz, sz, 0.0, 0.0,
                -sz, cz, 0.0, 0.0,
                0.0, 0.0, 1.0, 0.0,
                0.0, 0.0, 0.0, 1.0,
            ],
        };
        ry.mul(rx).mul(rz)
    }

    pub fn trs(pos: Vec3, rot_deg: Vec3, scale: Vec3) -> Self {
        Self::translation(pos)
            .mul(Self::rotation_euler_deg(rot_deg))
            .mul(Self::scale(scale))
    }

    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let f = target.sub(eye).normalized();
        let s = f.cross(up).normalized();
        let u = s.cross(f);
        Self {
            m: [
                s.x, u.x, -f.x, 0.0,
                s.y, u.y, -f.y, 0.0,
                s.z, u.z, -f.z, 0.0,
                -s.dot(eye), -u.dot(eye), f.dot(eye), 1.0,
            ],
        }
    }

    pub fn perspective(fov_y_deg: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (fov_y_deg.to_radians() * 0.5).tan();
        let nf = 1.0 / (near - far);
        Self {
            m: [
                f / aspect.max(0.01), 0.0, 0.0, 0.0,
                0.0, f, 0.0, 0.0,
                0.0, 0.0, (far + near) * nf, -1.0,
                0.0, 0.0, 2.0 * far * near * nf, 0.0,
            ],
        }
    }

    pub fn ortho(half_w: f32, half_h: f32, near: f32, far: f32) -> Self {
        let nf = 1.0 / (near - far);
        Self {
            m: [
                1.0 / half_w.max(0.01), 0.0, 0.0, 0.0,
                0.0, 1.0 / half_h.max(0.01), 0.0, 0.0,
                0.0, 0.0, 2.0 * nf, 0.0,
                0.0, 0.0, (far + near) * nf, 1.0,
            ],
        }
    }

    #[inline]
    pub fn transform_point(self, p: Vec3) -> Vec3 {
        Vec3::new(
            self.m[0] * p.x + self.m[4] * p.y + self.m[8] * p.z + self.m[12],
            self.m[1] * p.x + self.m[5] * p.y + self.m[9] * p.z + self.m[13],
            self.m[2] * p.x + self.m[6] * p.y + self.m[10] * p.z + self.m[14],
        )
    }

    #[inline]
    pub fn transform_dir(self, d: Vec3) -> Vec3 {
        Vec3::new(
            self.m[0] * d.x + self.m[4] * d.y + self.m[8] * d.z,
            self.m[1] * d.x + self.m[5] * d.y + self.m[9] * d.z,
            self.m[2] * d.x + self.m[6] * d.y + self.m[10] * d.z,
        )
    }

    #[inline]
    pub fn project_clip(self, p: Vec3) -> [f32; 4] {
        [
            self.m[0] * p.x + self.m[4] * p.y + self.m[8] * p.z + self.m[12],
            self.m[1] * p.x + self.m[5] * p.y + self.m[9] * p.z + self.m[13],
            self.m[2] * p.x + self.m[6] * p.y + self.m[10] * p.z + self.m[14],
            self.m[3] * p.x + self.m[7] * p.y + self.m[11] * p.z + self.m[15],
        ]
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Vertex3D {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh3D {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<[usize; 3]>,
}

impl Mesh3D {
    pub fn recompute_normals(&mut self) {
        for v in &mut self.vertices {
            v.normal = Vec3::ZERO;
        }
        for &[i0, i1, i2] in &self.indices {
            if i0 >= self.vertices.len() || i1 >= self.vertices.len() || i2 >= self.vertices.len() {
                continue;
            }
            let a = self.vertices[i0].pos;
            let b = self.vertices[i1].pos;
            let c = self.vertices[i2].pos;
            let n = b.sub(a).cross(c.sub(a));
            self.vertices[i0].normal = self.vertices[i0].normal.add(n);
            self.vertices[i1].normal = self.vertices[i1].normal.add(n);
            self.vertices[i2].normal = self.vertices[i2].normal.add(n);
        }
        for v in &mut self.vertices {
            v.normal = v.normal.normalized();
        }
    }

    pub fn local_bounds(&self) -> (Vec3, Vec3) {
        if self.vertices.is_empty() {
            return (Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5));
        }
        let mut mn = Vec3::new(f32::INFINITY, f32::INFINITY, f32::INFINITY);
        let mut mx = Vec3::new(f32::NEG_INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for v in &self.vertices {
            mn.x = mn.x.min(v.pos.x);
            mn.y = mn.y.min(v.pos.y);
            mn.z = mn.z.min(v.pos.z);
            mx.x = mx.x.max(v.pos.x);
            mx.y = mx.y.max(v.pos.y);
            mx.z = mx.z.max(v.pos.z);
        }
        (mn, mx)
    }

    /// Generate a clean UV-mapped primitive mesh!
    pub fn primitive(kind: Primitive3D) -> Self {
        match kind {
            Primitive3D::Cube => Self::make_cube(),
            Primitive3D::Sphere => Self::make_uv_sphere(32, 22),
            Primitive3D::Cylinder => Self::make_cylinder(32),
            Primitive3D::Cone => Self::make_cone(32),
            Primitive3D::Torus => Self::make_torus(32, 18, 0.65, 0.26),
            Primitive3D::Plane => Self::make_plane(2.0),
            Primitive3D::Pyramid => Self::make_pyramid(),
            Primitive3D::Capsule => Self::make_capsule(28, 12),
            Primitive3D::Icosphere => Self::make_icosphere(),
        }
    }

    fn make_cube() -> Self {
        let mut verts = Vec::with_capacity(24);
        let mut inds = Vec::with_capacity(12);
        let faces: [(Vec3, [Vec3; 4]); 6] = [
            // Front (+Z)
            (Vec3::new(0.0, 0.0, 1.0), [Vec3::new(-0.5, -0.5, 0.5), Vec3::new(0.5, -0.5, 0.5), Vec3::new(0.5, 0.5, 0.5), Vec3::new(-0.5, 0.5, 0.5)]),
            // Back (-Z)
            (Vec3::new(0.0, 0.0, -1.0), [Vec3::new(0.5, -0.5, -0.5), Vec3::new(-0.5, -0.5, -0.5), Vec3::new(-0.5, 0.5, -0.5), Vec3::new(0.5, 0.5, -0.5)]),
            // Right (+X)
            (Vec3::new(1.0, 0.0, 0.0), [Vec3::new(0.5, -0.5, 0.5), Vec3::new(0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, -0.5), Vec3::new(0.5, 0.5, 0.5)]),
            // Left (-X)
            (Vec3::new(-1.0, 0.0, 0.0), [Vec3::new(-0.5, -0.5, -0.5), Vec3::new(-0.5, -0.5, 0.5), Vec3::new(-0.5, 0.5, 0.5), Vec3::new(-0.5, 0.5, -0.5)]),
            // Top (+Y)
            (Vec3::new(0.0, 1.0, 0.0), [Vec3::new(-0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, 0.5), Vec3::new(0.5, 0.5, -0.5), Vec3::new(-0.5, 0.5, -0.5)]),
            // Bottom (-Y)
            (Vec3::new(0.0, -1.0, 0.0), [Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, -0.5, -0.5), Vec3::new(0.5, -0.5, 0.5), Vec3::new(-0.5, -0.5, 0.5)]),
        ];
        let uvs = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
        for (n, corners) in faces {
            let base = verts.len();
            for i in 0..4 {
                verts.push(Vertex3D { pos: corners[i], normal: n, uv: uvs[i] });
            }
            inds.push([base, base + 1, base + 2]);
            inds.push([base, base + 2, base + 3]);
        }
        Self { vertices: verts, indices: inds }
    }

    fn make_plane(size: f32) -> Self {
        let h = size * 0.5;
        let n = Vec3::UP;
        let vertices = vec![
            Vertex3D { pos: Vec3::new(-h, 0.0, h), normal: n, uv: [0.0, 1.0] },
            Vertex3D { pos: Vec3::new(h, 0.0, h), normal: n, uv: [1.0, 1.0] },
            Vertex3D { pos: Vec3::new(h, 0.0, -h), normal: n, uv: [1.0, 0.0] },
            Vertex3D { pos: Vec3::new(-h, 0.0, -h), normal: n, uv: [0.0, 0.0] },
        ];
        Self { vertices, indices: vec![[0, 1, 2], [0, 2, 3]] }
    }

    fn make_uv_sphere(segs: usize, rings: usize) -> Self {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for r in 0..=rings {
            let v = r as f32 / rings as f32;
            let phi = v * PI;
            for s in 0..=segs {
                let u = s as f32 / segs as f32;
                let theta = u * 2.0 * PI;
                let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
                vertices.push(Vertex3D { pos: n.scale(0.6), normal: n, uv: [u, v] });
            }
        }
        let stride = segs + 1;
        for r in 0..rings {
            for s in 0..segs {
                let a = r * stride + s;
                let b = a + 1;
                let c = a + stride;
                let d = c + 1;
                // Outward-facing CCW winding (matches renderer front-face culling)
                indices.push([a, b, c]);
                indices.push([b, d, c]);
            }
        }
        Self { vertices, indices }
    }

    fn make_cylinder(segs: usize) -> Self {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let r = 0.5f32;
        let h = 0.6f32;
        for i in 0..=segs {
            let u = i as f32 / segs as f32;
            let a = u * 2.0 * PI;
            let (sa, ca) = a.sin_cos();
            let n = Vec3::new(ca, 0.0, sa);
            vertices.push(Vertex3D { pos: Vec3::new(ca * r, -h, sa * r), normal: n, uv: [u, 1.0] });
            vertices.push(Vertex3D { pos: Vec3::new(ca * r, h, sa * r), normal: n, uv: [u, 0.0] });
        }
        for i in 0..segs {
            let b = i * 2;
            // Outward-facing CCW winding for cylinder wall
            indices.push([b, b + 1, b + 2]);
            indices.push([b + 1, b + 3, b + 2]);
        }
        // Top & bottom caps
        let top_c = vertices.len();
        vertices.push(Vertex3D { pos: Vec3::new(0.0, h, 0.0), normal: Vec3::UP, uv: [0.5, 0.5] });
        let bot_c = vertices.len();
        vertices.push(Vertex3D { pos: Vec3::new(0.0, -h, 0.0), normal: Vec3::new(0.0, -1.0, 0.0), uv: [0.5, 0.5] });
        for i in 0..segs {
            let a0 = i as f32 / segs as f32 * 2.0 * PI;
            let a1 = (i + 1) as f32 / segs as f32 * 2.0 * PI;
            let t0 = vertices.len();
            vertices.push(Vertex3D { pos: Vec3::new(a0.cos() * r, h, a0.sin() * r), normal: Vec3::UP, uv: [0.5 + a0.cos() * 0.5, 0.5 + a0.sin() * 0.5] });
            let t1 = vertices.len();
            vertices.push(Vertex3D { pos: Vec3::new(a1.cos() * r, h, a1.sin() * r), normal: Vec3::UP, uv: [0.5 + a1.cos() * 0.5, 0.5 + a1.sin() * 0.5] });
            indices.push([top_c, t1, t0]);
            let b0 = vertices.len();
            vertices.push(Vertex3D { pos: Vec3::new(a0.cos() * r, -h, a0.sin() * r), normal: Vec3::new(0.0, -1.0, 0.0), uv: [0.5 + a0.cos() * 0.5, 0.5 + a0.sin() * 0.5] });
            let b1 = vertices.len();
            vertices.push(Vertex3D { pos: Vec3::new(a1.cos() * r, -h, a1.sin() * r), normal: Vec3::new(0.0, -1.0, 0.0), uv: [0.5 + a1.cos() * 0.5, 0.5 + a1.sin() * 0.5] });
            indices.push([bot_c, b0, b1]);
        }
        Self { vertices, indices }
    }

    fn make_cone(segs: usize) -> Self {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let r = 0.55f32;
        let h = 0.65f32;
        let apex = Vec3::new(0.0, h, 0.0);
        for i in 0..segs {
            let u0 = i as f32 / segs as f32;
            let u1 = (i + 1) as f32 / segs as f32;
            let a0 = u0 * 2.0 * PI;
            let a1 = u1 * 2.0 * PI;
            let p0 = Vec3::new(a0.cos() * r, -h, a0.sin() * r);
            let p1 = Vec3::new(a1.cos() * r, -h, a1.sin() * r);
            let n = p1.sub(apex).cross(p0.sub(apex)).normalized();
            let base = vertices.len();
            vertices.push(Vertex3D { pos: apex, normal: n, uv: [(u0 + u1) * 0.5, 0.0] });
            vertices.push(Vertex3D { pos: p1, normal: n, uv: [u1, 1.0] });
            vertices.push(Vertex3D { pos: p0, normal: n, uv: [u0, 1.0] });
            indices.push([base, base + 1, base + 2]);
        }
        let bot_c = vertices.len();
        vertices.push(Vertex3D { pos: Vec3::new(0.0, -h, 0.0), normal: Vec3::new(0.0, -1.0, 0.0), uv: [0.5, 0.5] });
        for i in 0..segs {
            let a0 = i as f32 / segs as f32 * 2.0 * PI;
            let a1 = (i + 1) as f32 / segs as f32 * 2.0 * PI;
            let b0 = vertices.len();
            vertices.push(Vertex3D { pos: Vec3::new(a0.cos() * r, -h, a0.sin() * r), normal: Vec3::new(0.0, -1.0, 0.0), uv: [0.5 + a0.cos() * 0.5, 0.5 + a0.sin() * 0.5] });
            let b1 = vertices.len();
            vertices.push(Vertex3D { pos: Vec3::new(a1.cos() * r, -h, a1.sin() * r), normal: Vec3::new(0.0, -1.0, 0.0), uv: [0.5 + a1.cos() * 0.5, 0.5 + a1.sin() * 0.5] });
            indices.push([bot_c, b0, b1]);
        }
        Self { vertices, indices }
    }

    fn make_torus(major_segs: usize, minor_segs: usize, major_r: f32, minor_r: f32) -> Self {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for i in 0..=major_segs {
            let u = i as f32 / major_segs as f32;
            let theta = u * 2.0 * PI;
            let (st, ct) = theta.sin_cos();
            for j in 0..=minor_segs {
                let v = j as f32 / minor_segs as f32;
                let phi = v * 2.0 * PI;
                let (sp, cp) = phi.sin_cos();
                let rad = major_r + minor_r * cp;
                let pos = Vec3::new(rad * ct, minor_r * sp, rad * st);
                let normal = Vec3::new(cp * ct, sp, cp * st).normalized();
                vertices.push(Vertex3D { pos, normal, uv: [u, v] });
            }
        }
        let stride = minor_segs + 1;
        for i in 0..major_segs {
            for j in 0..minor_segs {
                let a = i * stride + j;
                let b = a + stride;
                // Outward-facing CCW winding
                indices.push([a, a + 1, b]);
                indices.push([a + 1, b + 1, b]);
            }
        }
        Self { vertices, indices }
    }

    fn make_pyramid() -> Self {
        let mut m = Self::make_cone(4);
        for v in &mut m.vertices {
            let x = v.pos.x;
            let z = v.pos.z;
            let c = (PI * 0.25).cos();
            let s = (PI * 0.25).sin();
            v.pos.x = x * c - z * s;
            v.pos.z = x * s + z * c;
        }
        m.recompute_normals();
        m
    }

    fn make_capsule(segs: usize, half_rings: usize) -> Self {
        let mut m = Self::make_uv_sphere(segs, half_rings * 2);
        for v in &mut m.vertices {
            v.pos = v.pos.scale(0.65);
            if v.pos.y >= 0.0 {
                v.pos.y += 0.35;
            } else {
                v.pos.y -= 0.35;
            }
        }
        m.recompute_normals();
        m
    }

    fn make_icosphere() -> Self {
        let phi = (1.0 + 5.0f32.sqrt()) * 0.5;
        let raw = [
            Vec3::new(-1.0, phi, 0.0), Vec3::new(1.0, phi, 0.0), Vec3::new(-1.0, -phi, 0.0), Vec3::new(1.0, -phi, 0.0),
            Vec3::new(0.0, -1.0, phi), Vec3::new(0.0, 1.0, phi), Vec3::new(0.0, -1.0, -phi), Vec3::new(0.0, 1.0, -phi),
            Vec3::new(phi, 0.0, -1.0), Vec3::new(phi, 0.0, 1.0), Vec3::new(-phi, 0.0, -1.0), Vec3::new(-phi, 0.0, 1.0),
        ];
        let vertices: Vec<Vertex3D> = raw
            .iter()
            .map(|p| {
                let n = p.normalized();
                let u = 0.5 + n.z.atan2(n.x) / (2.0 * PI);
                let v = 0.5 - n.y.asin() / PI;
                Vertex3D { pos: n.scale(0.62), normal: n, uv: [u, v] }
            })
            .collect();
        let indices = vec![
            [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
            [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
            [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
            [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
        ];
        let mut m = Self { vertices, indices };
        m.recompute_normals();
        m
    }

    /// Extrude ANY 2D polygon (e.g. straight from our SVG Logo Studio!) into a solid 3D mesh!
    pub fn from_extruded_polygon(pts_2d: &[[f32; 2]], depth: f32) -> Self {
        if pts_2d.len() < 3 {
            return Self::make_cube();
        }
        // Normalize polygon into [-0.7..0.7] centered at origin
        let mut mn_x = f32::INFINITY;
        let mut mx_x = f32::NEG_INFINITY;
        let mut mn_y = f32::INFINITY;
        let mut mx_y = f32::NEG_INFINITY;
        for &[x, y] in pts_2d {
            mn_x = mn_x.min(x);
            mx_x = mx_x.max(x);
            mn_y = mn_y.min(y);
            mx_y = mx_y.max(y);
        }
        let cx = 0.5 * (mn_x + mx_x);
        let cy = 0.5 * (mn_y + mx_y);
        let span = (mx_x - mn_x).max(mx_y - mn_y).max(1.0);
        let half_d = depth.clamp(0.05, 2.0) * 0.5;

        let norm_pts: Vec<[f32; 2]> = pts_2d
            .iter()
            .map(|&[x, y]| [(x - cx) / span * 1.4, -(y - cy) / span * 1.4])
            .collect();

        let n = norm_pts.len();
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Front & Back fan centers
        let f_center = vertices.len();
        vertices.push(Vertex3D { pos: Vec3::new(0.0, 0.0, half_d), normal: Vec3::new(0.0, 0.0, 1.0), uv: [0.5, 0.5] });
        let b_center = vertices.len();
        vertices.push(Vertex3D { pos: Vec3::new(0.0, 0.0, -half_d), normal: Vec3::new(0.0, 0.0, -1.0), uv: [0.5, 0.5] });

        let f_ring = vertices.len();
        for &[x, y] in &norm_pts {
            vertices.push(Vertex3D {
                pos: Vec3::new(x, y, half_d),
                normal: Vec3::new(0.0, 0.0, 1.0),
                uv: [x * 0.6 + 0.5, 0.5 - y * 0.6],
            });
        }
        let b_ring = vertices.len();
        for &[x, y] in &norm_pts {
            vertices.push(Vertex3D {
                pos: Vec3::new(x, y, -half_d),
                normal: Vec3::new(0.0, 0.0, -1.0),
                uv: [x * 0.6 + 0.5, 0.5 - y * 0.6],
            });
        }

        for i in 0..n {
            let j = (i + 1) % n;
            indices.push([f_center, f_ring + i, f_ring + j]);
            indices.push([b_center, b_ring + j, b_ring + i]);
            // Side wall quad
            let p0 = norm_pts[i];
            let p1 = norm_pts[j];
            let edge = Vec3::new(p1[0] - p0[0], p1[1] - p0[1], 0.0);
            let sn = edge.cross(Vec3::new(0.0, 0.0, -1.0)).normalized();
            let sbase = vertices.len();
            let u0 = i as f32 / n as f32;
            let u1 = (i + 1) as f32 / n as f32;
            vertices.push(Vertex3D { pos: Vec3::new(p0[0], p0[1], half_d), normal: sn, uv: [u0, 0.0] });
            vertices.push(Vertex3D { pos: Vec3::new(p1[0], p1[1], half_d), normal: sn, uv: [u1, 0.0] });
            vertices.push(Vertex3D { pos: Vec3::new(p1[0], p1[1], -half_d), normal: sn, uv: [u1, 1.0] });
            vertices.push(Vertex3D { pos: Vec3::new(p0[0], p0[1], -half_d), normal: sn, uv: [u0, 1.0] });
            indices.push([sbase, sbase + 2, sbase + 1]);
            indices.push([sbase, sbase + 3, sbase + 2]);
        }

        Self { vertices, indices }
    }

    /// Apply a stack of Blender-like non-destructive 3D modifiers!
    pub fn apply_modifiers(&self, mods: &[Modifier3D]) -> Self {
        let mut cur = self.clone();
        for m in mods {
            match *m {
                Modifier3D::Subdivide { levels } => {
                    for _ in 0..levels.min(2) {
                        cur = cur.subdivide_once();
                    }
                }
                Modifier3D::Bevel { amount } => {
                    let a = amount.clamp(0.01, 0.45);
                    for v in &mut cur.vertices {
                        let r = v.pos.len().max(1e-4);
                        let target = v.pos.normalized().scale(r * (1.0 - a * 0.28));
                        v.pos = v.pos.lerp(target, a);
                    }
                    cur.recompute_normals();
                }
                Modifier3D::Mirror { axis_x, axis_y, axis_z } => {
                    let axes = [axis_x, axis_y, axis_z];
                    for (ai, &en) in axes.iter().enumerate() {
                        if !en {
                            continue;
                        }
                        let base_v = cur.vertices.len();
                        let mut mirrored_v = cur.vertices.clone();
                        for v in &mut mirrored_v {
                            match ai {
                                0 => { v.pos.x = -v.pos.x; v.normal.x = -v.normal.x; }
                                1 => { v.pos.y = -v.pos.y; v.normal.y = -v.normal.y; }
                                _ => { v.pos.z = -v.pos.z; v.normal.z = -v.normal.z; }
                            }
                        }
                        cur.vertices.extend(mirrored_v);
                        let base_i = cur.indices.clone();
                        for [i0, i1, i2] in base_i {
                            cur.indices.push([base_v + i0, base_v + i2, base_v + i1]);
                        }
                    }
                }
                Modifier3D::Array { count, offset, rot_y_deg } => {
                    let cnt = count.clamp(1, 12);
                    if cnt > 1 {
                        let orig_v = cur.vertices.clone();
                        let orig_i = cur.indices.clone();
                        for k in 1..cnt {
                            let kf = k as f32;
                            let mat = Mat4::translation(offset.scale(kf))
                                .mul(Mat4::rotation_euler_deg(Vec3::new(0.0, rot_y_deg * kf, 0.0)));
                            let base_v = cur.vertices.len();
                            for v in &orig_v {
                                cur.vertices.push(Vertex3D {
                                    pos: mat.transform_point(v.pos),
                                    normal: mat.transform_dir(v.normal).normalized(),
                                    uv: v.uv,
                                });
                            }
                            for &[i0, i1, i2] in &orig_i {
                                cur.indices.push([base_v + i0, base_v + i1, base_v + i2]);
                            }
                        }
                    }
                }
                Modifier3D::Twist { angle_deg } => {
                    if angle_deg.abs() > 0.1 {
                        let (mn, mx) = cur.local_bounds();
                        let h = (mx.y - mn.y).max(1e-4);
                        for v in &mut cur.vertices {
                            let t = (v.pos.y - mn.y) / h - 0.5;
                            let rad = (t * angle_deg).to_radians();
                            let (s, c) = rad.sin_cos();
                            let nx = v.pos.x * c - v.pos.z * s;
                            let nz = v.pos.x * s + v.pos.z * c;
                            v.pos.x = nx;
                            v.pos.z = nz;
                        }
                        cur.recompute_normals();
                    }
                }
                Modifier3D::Bend { angle_deg } => {
                    if angle_deg.abs() > 0.5 {
                        let (mn, mx) = cur.local_bounds();
                        let h = (mx.y - mn.y).max(1e-4);
                        let total_rad = angle_deg.to_radians();
                        let r = h / total_rad;
                        for v in &mut cur.vertices {
                            let t = (v.pos.y - mn.y) / h - 0.5;
                            let theta = t * total_rad;
                            let rad_local = r - v.pos.x;
                            v.pos.x = r - rad_local * theta.cos();
                            v.pos.y = rad_local * theta.sin();
                        }
                        cur.recompute_normals();
                    }
                }
                Modifier3D::Taper { factor } => {
                    let (mn, mx) = cur.local_bounds();
                    let h = (mx.y - mn.y).max(1e-4);
                    for v in &mut cur.vertices {
                        let t = (v.pos.y - mn.y) / h;
                        let s = (1.0 + (factor - 1.0) * t).clamp(0.05, 4.0);
                        v.pos.x *= s;
                        v.pos.z *= s;
                    }
                    cur.recompute_normals();
                }
            }
        }
        cur
    }

    fn subdivide_once(&self) -> Self {
        let mut verts = self.vertices.clone();
        let mut inds = Vec::with_capacity(self.indices.len() * 4);
        for &[i0, i1, i2] in &self.indices {
            let v0 = self.vertices[i0];
            let v1 = self.vertices[i1];
            let v2 = self.vertices[i2];
            let mid = |a: Vertex3D, b: Vertex3D| Vertex3D {
                pos: a.pos.lerp(b.pos, 0.5),
                normal: a.normal.add(b.normal).normalized(),
                uv: [(a.uv[0] + b.uv[0]) * 0.5, (a.uv[1] + b.uv[1]) * 0.5],
            };
            let m01 = verts.len();
            verts.push(mid(v0, v1));
            let m12 = verts.len();
            verts.push(mid(v1, v2));
            let m20 = verts.len();
            verts.push(mid(v2, v0));
            inds.push([i0, m01, m20]);
            inds.push([m01, i1, m12]);
            inds.push([m20, m12, i2]);
            inds.push([m01, m12, m20]);
        }
        let mut out = Self { vertices: verts, indices: inds };
        out.recompute_normals();
        out
    }

    /// Wavefront `.obj` Importer (supports v / vt / vn / f triangles & quads!).
    pub fn import_obj(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| format!("Cannot open OBJ: {e}"))?;
        let reader = BufReader::new(file);
        let mut pos_list: Vec<Vec3> = Vec::new();
        let mut uv_list: Vec<[f32; 2]> = Vec::new();
        let mut norm_list: Vec<Vec3> = Vec::new();
        let mut vertices: Vec<Vertex3D> = Vec::new();
        let mut indices: Vec<[usize; 3]> = Vec::new();

        for line in reader.lines().map_while(Result::ok) {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = t.split_whitespace().collect();
            match parts.first().copied() {
                Some("v") if parts.len() >= 4 => {
                    let x = parts[1].parse().unwrap_or(0.0);
                    let y = parts[2].parse().unwrap_or(0.0);
                    let z = parts[3].parse().unwrap_or(0.0);
                    pos_list.push(Vec3::new(x, y, z));
                }
                Some("vt") if parts.len() >= 3 => {
                    let u = parts[1].parse().unwrap_or(0.0);
                    let v = 1.0 - parts[2].parse::<f32>().unwrap_or(0.0);
                    uv_list.push([u, v]);
                }
                Some("vn") if parts.len() >= 4 => {
                    let x = parts[1].parse().unwrap_or(0.0);
                    let y = parts[2].parse().unwrap_or(1.0);
                    let z = parts[3].parse().unwrap_or(0.0);
                    norm_list.push(Vec3::new(x, y, z).normalized());
                }
                Some("f") if parts.len() >= 4 => {
                    let mut poly = Vec::new();
                    for tok in &parts[1..] {
                        let sub: Vec<&str> = tok.split('/').collect();
                        let pi = sub.first().and_then(|s| s.parse::<isize>().ok()).unwrap_or(1);
                        let p_idx = if pi < 0 { (pos_list.len() as isize + pi) as usize } else { (pi - 1).max(0) as usize };
                        let pos = pos_list.get(p_idx).copied().unwrap_or(Vec3::ZERO);
                        let uv = sub
                            .get(1)
                            .and_then(|s| s.parse::<isize>().ok())
                            .and_then(|ti| {
                                let idx = if ti < 0 { (uv_list.len() as isize + ti) as usize } else { (ti - 1).max(0) as usize };
                                uv_list.get(idx).copied()
                            })
                            .unwrap_or([0.5, 0.5]);
                        let normal = sub
                            .get(2)
                            .and_then(|s| s.parse::<isize>().ok())
                            .and_then(|ni| {
                                let idx = if ni < 0 { (norm_list.len() as isize + ni) as usize } else { (ni - 1).max(0) as usize };
                                norm_list.get(idx).copied()
                            })
                            .unwrap_or(Vec3::UP);
                        let vid = vertices.len();
                        vertices.push(Vertex3D { pos, normal, uv });
                        poly.push(vid);
                    }
                    for k in 1..poly.len().saturating_sub(1) {
                        indices.push([poly[0], poly[k], poly[k + 1]]);
                    }
                }
                _ => {}
            }
        }
        if vertices.is_empty() || indices.is_empty() {
            return Err("OBJ file contained no triangles".into());
        }
        let mut mesh = Self { vertices, indices };
        // Center & fit scale nicely into 1.5 units
        let (mn, mx) = mesh.local_bounds();
        let center = mn.add(mx).scale(0.5);
        let span = (mx.x - mn.x).max(mx.y - mn.y).max(mx.z - mn.z).max(1e-4);
        let s = 1.5 / span;
        for v in &mut mesh.vertices {
            v.pos = v.pos.sub(center).scale(s);
        }
        if norm_list.is_empty() {
            mesh.recompute_normals();
        }
        Ok(mesh)
    }

    /// Wavefront `.obj` Exporter!
    pub fn export_obj(&self, path: &Path) -> Result<usize, String> {
        let mut f = File::create(path).map_err(|e| format!("OBJ create failed: {e}"))?;
        writeln!(f, "# Exported from T-CreativeStudio 3D Studio").map_err(|e| e.to_string())?;
        for v in &self.vertices {
            writeln!(f, "v {:.5} {:.5} {:.5}", v.pos.x, v.pos.y, v.pos.z).map_err(|e| e.to_string())?;
        }
        for v in &self.vertices {
            writeln!(f, "vt {:.5} {:.5}", v.uv[0], 1.0 - v.uv[1]).map_err(|e| e.to_string())?;
        }
        for v in &self.vertices {
            writeln!(f, "vn {:.5} {:.5} {:.5}", v.normal.x, v.normal.y, v.normal.z).map_err(|e| e.to_string())?;
        }
        for &[a, b, c] in &self.indices {
            let (a, b, c) = (a + 1, b + 1, c + 1);
            writeln!(f, "f {a}/{a}/{a} {b}/{b}/{b} {c}/{c}/{c}").map_err(|e| e.to_string())?;
        }
        f.flush().map_err(|e| e.to_string())?;
        Ok(std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Primitive3D {
    Cube,
    Sphere,
    Cylinder,
    Cone,
    Torus,
    Plane,
    Pyramid,
    Capsule,
    Icosphere,
}

impl Primitive3D {
    pub const ALL: [Self; 9] = [
        Self::Cube,
        Self::Sphere,
        Self::Cylinder,
        Self::Cone,
        Self::Torus,
        Self::Plane,
        Self::Pyramid,
        Self::Capsule,
        Self::Icosphere,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Cube => "Cube",
            Self::Sphere => "UV Sphere",
            Self::Cylinder => "Cylinder",
            Self::Cone => "Cone",
            Self::Torus => "Torus",
            Self::Plane => "Plane (Floor)",
            Self::Pyramid => "Pyramid",
            Self::Capsule => "Capsule",
            Self::Icosphere => "Icosphere",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Modifier3D {
    Subdivide { levels: u8 },
    Bevel { amount: f32 },
    Mirror { axis_x: bool, axis_y: bool, axis_z: bool },
    Array { count: u32, offset: Vec3, rot_y_deg: f32 },
    Twist { angle_deg: f32 },
    Bend { angle_deg: f32 },
    Taper { factor: f32 },
}

impl Modifier3D {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Subdivide { .. } => "Subdivision Smooth",
            Self::Bevel { .. } => "Bevel / Chamfer",
            Self::Mirror { .. } => "Mirror Symmetry",
            Self::Array { .. } => "Array Repeat",
            Self::Twist { .. } => "Twist Deform",
            Self::Bend { .. } => "Bend Arc",
            Self::Taper { .. } => "Taper Scale",
        }
    }
}
