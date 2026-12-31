//! Dynamic line-list batch used for grids, vector arrows, rays and trails.

use bytemuck::{Pod, Zeroable};

use phun3d_core::math::Vec3;

/// A coloured line vertex (position + RGBA).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct LineVertex {
    pub pos: [f32; 3],
    pub color: [f32; 4],
}

/// A batch of independent line segments.
#[derive(Clone, Debug, Default)]
pub struct LineBatch {
    pub vertices: Vec<LineVertex>,
}

impl LineBatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.vertices.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty()
    }

    /// Append one segment.
    pub fn segment(&mut self, a: Vec3, b: Vec3, color: [f32; 4]) {
        self.vertices.push(LineVertex {
            pos: [a.x as f32, a.y as f32, a.z as f32],
            color,
        });
        self.vertices.push(LineVertex {
            pos: [b.x as f32, b.y as f32, b.z as f32],
            color,
        });
    }

    /// Append a connected polyline.
    pub fn polyline(&mut self, points: &[Vec3], color: [f32; 4]) {
        for w in points.windows(2) {
            self.segment(w[0], w[1], color);
        }
    }

    /// Append a 3D arrow: a shaft plus two head strokes.
    pub fn arrow(&mut self, start: Vec3, end: Vec3, color: [f32; 4], head: f64) {
        let dir = end - start;
        let len = dir.norm();
        if len < 1e-6 {
            return;
        }
        let d = dir / len;
        let head_len = head.min(len * 0.4);
        let base = end - d * head_len;
        // Pick a perpendicular basis.
        let reference = if d.y.abs() < 0.9 { Vec3::y() } else { Vec3::x() };
        let u = d.cross(&reference).normalize();
        let v = d.cross(&u).normalize();
        let spread = head_len * 0.45;
        self.segment(start, end, color);
        self.segment(end, base + u * spread, color);
        self.segment(end, base - u * spread, color);
        self.segment(end, base + v * spread, color);
        self.segment(end, base - v * spread, color);
    }

    /// Append an arc lying in the plane spanned by `axis_u`/`axis_v`, centred
    /// at `center`, with the given radius and angle range.
    pub fn arc(
        &mut self,
        center: Vec3,
        axis_u: Vec3,
        axis_v: Vec3,
        radius: f64,
        a0: f64,
        a1: f64,
        color: [f32; 4],
        segments: usize,
    ) {
        let mut prev = None;
        for i in 0..=segments {
            let t = i as f64 / segments.max(1) as f64;
            let a = a0 + (a1 - a0) * t;
            let p = center + (axis_u * a.cos() + axis_v * a.sin()) * radius;
            if let Some(q) = prev {
                self.segment(q, p, color);
            }
            prev = Some(p);
        }
    }

    /// Add an infinite-ish reference grid on the Y plane, centred on `center_xz`.
    pub fn grid_y(&mut self, center_xz: Vec3, half_size: f64, step: f64, color: [f32; 4]) {
        let y = 0.015;
        let cx = (center_xz.x / step).round() * step;
        let cz = (center_xz.z / step).round() * step;
        let n = (half_size / step) as i64;
        for i in -n..=n {
            let x = cx + i as f64 * step;
            let z = cz + i as f64 * step;
            // Lines parallel to Z at each X.
            self.segment(
                Vec3::new(x, y, cz - half_size),
                Vec3::new(x, y, cz + half_size),
                color,
            );
            // Lines parallel to X at each Z.
            self.segment(
                Vec3::new(cx - half_size, y, z),
                Vec3::new(cx + half_size, y, z),
                color,
            );
        }
        // Emphasised axes through the origin.
        let axis_x = [0.95, 0.35, 0.35, 0.55];
        let axis_z = [0.35, 0.55, 0.95, 0.55];
        self.segment(Vec3::new(-half_size, y + 0.002, 0.0), Vec3::new(half_size, y + 0.002, 0.0), axis_x);
        self.segment(Vec3::new(0.0, y + 0.002, -half_size), Vec3::new(0.0, y + 0.002, half_size), axis_z);
    }
}
