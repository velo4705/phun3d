//! CPU mesh tessellation from core [`ShapeKind`] descriptions.
//!
//! Meshes are built in the body's local frame and match the parry collider
//! orientation exactly; the renderer places them with the body's shape
//! isometry.

use bytemuck::{Pod, Zeroable};

use phun3d_core::math::Vec3;
use phun3d_core::polygon::{gear_outline, triangulate};
use phun3d_core::shape::ShapeKind;

/// GPU vertex: position + normal (32 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
}

impl Vertex {
    fn new(p: Vec3, n: Vec3) -> Self {
        Self {
            pos: [p.x as f32, p.y as f32, p.z as f32],
            nrm: [n.x as f32, n.y as f32, n.z as f32],
        }
    }
}

/// CPU triangle mesh.
#[derive(Clone, Debug, Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn new() -> Self {
        Self::default()
    }

    fn vertex(&mut self, p: Vec3, n: Vec3) -> u32 {
        let id = self.vertices.len() as u32;
        self.vertices.push(Vertex::new(p, n));
        id
    }

    /// Add a triangle with an explicitly computed flat normal.
    fn tri_flat(&mut self, p0: Vec3, p1: Vec3, p2: Vec3) {
        let n = (p1 - p0).cross(&(p2 - p0));
        let n = n.try_normalize(1e-9).unwrap_or(Vec3::y());
        let i0 = self.vertex(p0, n);
        let i1 = self.vertex(p1, n);
        let i2 = self.vertex(p2, n);
        self.indices.extend_from_slice(&[i0, i1, i2]);
    }

    /// Add a triangle, flipping winding if its normal disagrees with `want`.
    fn tri_facing(&mut self, p0: Vec3, p1: Vec3, p2: Vec3, want: Vec3) {
        let n = (p1 - p0).cross(&(p2 - p0));
        if n.dot(&want) < 0.0 {
            self.tri_flat(p0, p2, p1);
        } else {
            self.tri_flat(p0, p1, p2);
        }
    }

    /// Tessellate any supported shape.
    pub fn from_shape(shape: &ShapeKind) -> Self {
        let mut m = MeshData::new();
        match shape {
            ShapeKind::Box { hx, hy, hz } => m.add_box(*hx, *hy, *hz),
            ShapeKind::Sphere { radius } => m.add_sphere(Vec3::zeros(), *radius, 28, 18),
            ShapeKind::Cylinder {
                half_height,
                radius,
            } => m.add_cylinder(*radius, *half_height, 28),
            ShapeKind::Plane { .. } => m.add_plane(220.0),
            ShapeKind::ExtrudedPolygon { polygon, height } => {
                m.add_prism(polygon, *height);
            }
            ShapeKind::Gear {
                teeth,
                root_radius,
                tip_radius,
                thickness,
            } => {
                let outline = gear_outline(*teeth, *root_radius, *tip_radius);
                m.add_prism(&outline, *thickness);
            }
            ShapeKind::Brush { points, radius } => m.add_brush(points, *radius),
        }
        m
    }

    fn add_box(&mut self, hx: f64, hy: f64, hz: f64) {
        let faces: [(Vec3, Vec3, Vec3, Vec3, Vec3); 6] = [
            // normal, center-ish corners a,b,c,d
            (
                Vec3::x(),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(hx, -hy, hz),
            ),
            (
                -Vec3::x(),
                Vec3::new(-hx, -hy, hz),
                Vec3::new(-hx, hy, hz),
                Vec3::new(-hx, hy, -hz),
                Vec3::new(-hx, -hy, -hz),
            ),
            (
                Vec3::y(),
                Vec3::new(-hx, hy, -hz),
                Vec3::new(-hx, hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(hx, hy, -hz),
            ),
            (
                -Vec3::y(),
                Vec3::new(-hx, -hy, hz),
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, -hy, hz),
            ),
            (
                Vec3::z(),
                Vec3::new(-hx, -hy, hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(-hx, hy, hz),
            ),
            (
                -Vec3::z(),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, hy, -hz),
                Vec3::new(hx, hy, -hz),
            ),
        ];
        for (n, a, b, c, d) in faces {
            let i0 = self.vertex(a, n);
            let i1 = self.vertex(b, n);
            let i2 = self.vertex(c, n);
            let i3 = self.vertex(d, n);
            self.indices.extend_from_slice(&[i0, i1, i2, i0, i2, i3]);
        }
    }

    fn add_sphere(&mut self, center: Vec3, radius: f64, sectors: u32, stacks: u32) {
        let sectors = sectors.max(8);
        let stacks = stacks.max(6);
        let mut grid = Vec::with_capacity(((stacks + 1) * (sectors + 1)) as usize);
        for i in 0..=stacks {
            let v = i as f64 / stacks as f64;
            let phi = v * std::f64::consts::PI; // 0..pi
            let sp = phi.sin();
            let cp = phi.cos();
            let mut row = Vec::with_capacity(sectors as usize + 1);
            for j in 0..=sectors {
                let u = j as f64 / sectors as f64;
                let theta = u * std::f64::consts::TAU;
                let n = Vec3::new(sp * theta.cos(), cp, sp * theta.sin());
                row.push(self.vertex(center + n * radius, n));
            }
            grid.push(row);
        }
        for i in 0..stacks {
            for j in 0..sectors {
                let a = grid[i as usize][j as usize];
                let b = grid[i as usize + 1][j as usize];
                let c = grid[i as usize + 1][j as usize + 1];
                let d = grid[i as usize][j as usize + 1];
                // Winding chosen for outward-facing normals under CCW front face.
                self.indices.extend_from_slice(&[a, c, b, a, d, c]);
            }
        }
    }

    fn add_cylinder(&mut self, radius: f64, half_height: f64, sectors: u32) {
        let sectors = sectors.max(8);
        // Side (smooth).
        let mut bottom = Vec::new();
        let mut top = Vec::new();
        for j in 0..=sectors {
            let a = j as f64 / sectors as f64 * std::f64::consts::TAU;
            let n = Vec3::new(a.cos(), 0.0, a.sin());
            bottom.push(self.vertex(Vec3::new(n.x * radius, -half_height, n.z * radius), n));
            top.push(self.vertex(Vec3::new(n.x * radius, half_height, n.z * radius), n));
        }
        for j in 0..sectors {
            let b0 = bottom[j as usize];
            let b1 = bottom[j as usize + 1];
            let t0 = top[j as usize];
            let t1 = top[j as usize + 1];
            self.indices.extend_from_slice(&[b0, t0, t1, b0, t1, b1]);
        }
        // Caps (flat).
        let top_center = self.vertex(Vec3::new(0.0, half_height, 0.0), Vec3::y());
        let bottom_center = self.vertex(Vec3::new(0.0, -half_height, 0.0), -Vec3::y());
        for j in 0..sectors {
            let a0 = j as f64 / sectors as f64 * std::f64::consts::TAU;
            let a1 = (j + 1) as f64 / sectors as f64 * std::f64::consts::TAU;
            let p0 = Vec3::new(a0.cos() * radius, half_height, a0.sin() * radius);
            let p1 = Vec3::new(a1.cos() * radius, half_height, a1.sin() * radius);
            let i0 = self.vertex(p0, Vec3::y());
            let i1 = self.vertex(p1, Vec3::y());
            self.indices.extend_from_slice(&[top_center, i0, i1]);

            let q0 = Vec3::new(a0.cos() * radius, -half_height, a0.sin() * radius);
            let q1 = Vec3::new(a1.cos() * radius, -half_height, a1.sin() * radius);
            let j0 = self.vertex(q0, -Vec3::y());
            let j1 = self.vertex(q1, -Vec3::y());
            self.indices.extend_from_slice(&[bottom_center, j1, j0]);
        }
    }

    fn add_plane(&mut self, size: f64) {
        let h = size * 0.5;
        let n = Vec3::y();
        let i0 = self.vertex(Vec3::new(-h, 0.0, -h), n);
        let i1 = self.vertex(Vec3::new(h, 0.0, -h), n);
        let i2 = self.vertex(Vec3::new(h, 0.0, h), n);
        let i3 = self.vertex(Vec3::new(-h, 0.0, h), n);
        self.indices.extend_from_slice(&[i0, i2, i1, i0, i3, i2]);
    }

    fn add_prism(&mut self, polygon: &[[f64; 2]], height: f64) {
        let hh = height * 0.5;
        let tris = triangulate(polygon);
        if tris.is_empty() {
            // Degenerate: render a thin box.
            let mut hx: f64 = 0.1;
            let mut hz: f64 = 0.1;
            for [x, z] in polygon {
                hx = hx.max(x.abs());
                hz = hz.max(z.abs());
            }
            self.add_box(hx, hh.max(0.05), hz);
            return;
        }

        // Caps.
        for [i0, i1, i2] in &tris {
            let p = |i: usize, y: f64| {
                let [x, z] = polygon[i];
                Vec3::new(x, y, z)
            };
            // Top faces +Y.
            self.tri_facing(p(*i0, hh), p(*i1, hh), p(*i2, hh), Vec3::y());
            // Bottom faces -Y.
            self.tri_facing(p(*i0, -hh), p(*i1, -hh), p(*i2, -hh), -Vec3::y());
        }

        // Side walls along the polygon boundary (use the original ring).
        let n = polygon.len();
        for i in 0..n {
            let [x0, z0] = polygon[i];
            let [x1, z1] = polygon[(i + 1) % n];
            let dx = x1 - x0;
            let dz = z1 - z0;
            // Outward normal for a CCW (x,z) ring: (dz, 0, -dx).
            let normal = Vec3::new(dz, 0.0, -dx).try_normalize(1e-9).unwrap_or(Vec3::x());
            let bi = Vec3::new(x0, -hh, z0);
            let ti = Vec3::new(x0, hh, z0);
            let tj = Vec3::new(x1, hh, z1);
            let bj = Vec3::new(x1, -hh, z1);
            let a = self.vertex(bi, normal);
            let b = self.vertex(ti, normal);
            let c = self.vertex(tj, normal);
            let d = self.vertex(bj, normal);
            self.indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }

    fn add_brush(&mut self, points: &[Vec3], radius: f64) {
        if points.is_empty() {
            self.add_sphere(Vec3::zeros(), radius, 16, 10);
            return;
        }
        if points.len() == 1 {
            self.add_sphere(points[0], radius, 16, 10);
            return;
        }
        for w in points.windows(2) {
            self.add_capsule(w[0], w[1], radius);
        }
        // Joint balls smooth the seams.
        for p in points {
            self.add_sphere(*p, radius, 12, 8);
        }
    }

    fn add_capsule(&mut self, a: Vec3, b: Vec3, radius: f64) {
        let axis = b - a;
        let len = axis.norm();
        if len < 1e-9 {
            self.add_sphere(a, radius, 12, 8);
            return;
        }
        let dir = axis / len;
        // Build a cylinder oriented along `dir` via a local basis.
        let reference = if dir.y.abs() < 0.9 { Vec3::y() } else { Vec3::x() };
        let u = dir.cross(&reference).normalize();
        let v = dir.cross(&u).normalize();
        let segments = 14;
        let mut ring_a = Vec::new();
        let mut ring_b = Vec::new();
        for j in 0..=segments {
            let ang = j as f64 / segments as f64 * std::f64::consts::TAU;
            let radial = u * ang.cos() + v * ang.sin();
            let n = radial;
            ring_a.push(self.vertex(a + radial * radius, n));
            ring_b.push(self.vertex(b + radial * radius, n));
        }
        for j in 0..segments {
            let a0 = ring_a[j];
            let a1 = ring_a[j + 1];
            let b0 = ring_b[j];
            let b1 = ring_b[j + 1];
            self.indices.extend_from_slice(&[a0, b0, b1, a0, b1, a1]);
        }
        self.add_sphere(a, radius, 12, 8);
        self.add_sphere(b, radius, 12, 8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_produces_mesh() {
        let shapes = [
            ShapeKind::Box { hx: 1.0, hy: 1.0, hz: 1.0 },
            ShapeKind::Sphere { radius: 1.0 },
            ShapeKind::Cylinder { half_height: 1.0, radius: 0.5 },
            ShapeKind::Plane { normal: Vec3::y() },
            ShapeKind::ExtrudedPolygon {
                polygon: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                height: 1.0,
            },
            ShapeKind::Gear { teeth: 12, root_radius: 0.4, tip_radius: 0.55, thickness: 0.2 },
            ShapeKind::Brush {
                points: vec![Vec3::zeros(), Vec3::new(0.3, 0.1, 0.0)],
                radius: 0.05,
            },
        ];
        for s in &shapes {
            let m = MeshData::from_shape(s);
            assert!(!m.vertices.is_empty());
            assert!(!m.indices.is_empty());
            assert!(m.indices.iter().all(|&i| (i as usize) < m.vertices.len()));
        }
    }
}
