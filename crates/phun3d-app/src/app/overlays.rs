//! Builds the per-frame 3D line overlay: grid, vectors, gizmos, rays, trails.

use phun3d_core::math::Vec3;
use phun3d_render::LineBatch;

use super::interaction::{gizmo_axes, BoxPhase, GIZMO_LEN, GIZMO_RING};
use super::{App, Tool};

const C_VEL: [f32; 4] = [0.30, 1.00, 0.45, 1.0];
const C_FORCE: [f32; 4] = [1.00, 0.82, 0.20, 1.0];
const C_MOM: [f32; 4] = [0.35, 0.65, 1.00, 1.0];
const C_X: [f32; 4] = [0.95, 0.32, 0.30, 0.9];
const C_Y: [f32; 4] = [0.35, 0.85, 0.40, 0.9];
const C_Z: [f32; 4] = [0.35, 0.55, 0.98, 0.9];

impl App {
    pub(super) fn build_overlays(&self) -> LineBatch {
        let mut lines = LineBatch::new();

        // ---- Reference grid ----------------------------------------------
        if self.ui.ov_grid && self.world.settings.grid_enabled {
            lines.grid_y(
                self.camera.target,
                28.0,
                1.0,
                self.world.settings.grid_color,
            );
        }

        // ---- Optical rays -------------------------------------------------
        let traces = phun3d_core::optics::trace_scene(
            &self.world.emitters,
            &self.world.optics,
            &self.world.bodies,
        );
        for trace in traces {
            for seg in trace.segments {
                lines.segment(seg.a, seg.b, [seg.color[0], seg.color[1], seg.color[2], 1.0]);
            }
        }

        // ---- Motion trails ------------------------------------------------
        if self.ui.ov_trails {
            for (id, trail) in &self.trails {
                let color = self
                    .world
                    .body(*id)
                    .map(|b| b.color)
                    .unwrap_or([1.0, 1.0, 1.0, 1.0]);
                let pts: Vec<Vec3> = trail.iter().copied().collect();
                if pts.len() >= 2 {
                    lines.polyline(&pts, [color[0], color[1], color[2], 0.7]);
                }
            }
        }

        // ---- Attractors ---------------------------------------------------
        for a in &self.world.attractors {
            if !a.enabled {
                continue;
            }
            let c = a.position;
            let col = [a.color[0], a.color[1], a.color[2], 0.8];
            lines.arc(c, Vec3::x(), Vec3::y(), 0.35, 0.0, std::f64::consts::TAU, col, 40);
            lines.arc(c, Vec3::x(), Vec3::z(), 0.35, 0.0, std::f64::consts::TAU, col, 40);
            lines.arc(c, Vec3::y(), Vec3::z(), 0.35, 0.0, std::f64::consts::TAU, col, 40);
        }

        // ---- Thruster directions -----------------------------------------
        for t in &self.world.thrusters {
            if !t.enabled {
                continue;
            }
            if let Some(b) = self.world.body(t.body) {
                let start = b.position + b.rotation * t.local_position;
                let dir = (b.rotation * t.local_direction).normalize();
                lines.arrow(start, start + dir * 0.8, [1.0, 0.45, 0.2, 1.0], 0.16);
            }
        }

        // ---- Selected body vectors + gizmo -------------------------------
        if let Some(id) = self.selected
            && let Some(body) = self.world.body(id)
        {
            let o = body.position;

            if self.ui.ov_velocity && body.linvel.norm() > 0.02 {
                let len = (body.linvel.norm() * 0.35).clamp(0.15, 3.0);
                let end = o + body.linvel.normalize() * len;
                lines.arrow(o, end, C_VEL, 0.16);
            }
            if self.ui.ov_momentum {
                let p = body.linvel * body.mass;
                if p.norm() > 1e-6 {
                    let len = (p.norm() * 0.002).clamp(0.15, 3.0);
                    lines.arrow(o, o + p.normalize() * len, C_MOM, 0.16);
                }
            }
            if self.ui.ov_force && body.force.norm() > 1e-3 {
                let len = (body.force.norm() * 0.0004).clamp(0.15, 3.0);
                lines.arrow(o, o + body.force.normalize() * len, C_FORCE, 0.16);
            }
            if self.ui.ov_components && body.linvel.norm() > 0.02 {
                let s = 0.35;
                let v = body.linvel * s;
                lines.arrow(o, o + Vec3::new(v.x, 0.0, 0.0), C_X, 0.10);
                lines.arrow(o, o + Vec3::new(0.0, v.y, 0.0), C_Y, 0.10);
                lines.arrow(o, o + Vec3::new(0.0, 0.0, v.z), C_Z, 0.10);
            }
            if self.ui.ov_angles {
                draw_angle_arcs(&mut lines, o, body.linvel);
            }

            if matches!(
                self.ui.tool,
                Tool::Move | Tool::Rotate | Tool::Scale
            ) {
                draw_gizmo(&mut lines, o, self.ui.tool);
            }
        }

        // ---- Two-click Box tool preview (S1 rectangle / S2 extrusion) ------
        if let Some(sd) = &self.shape_drag {
            let preview = [0.55_f32, 1.0, 0.45, 0.95];
            let hx = sd.length * 0.5;
            let hy = sd.height * 0.5;

            if sd.phase == BoxPhase::Rect {
                let c = sd.rect_center;
                let corners = [
                    c - sd.right * hx - sd.up * hy,
                    c + sd.right * hx - sd.up * hy,
                    c + sd.right * hx + sd.up * hy,
                    c - sd.right * hx + sd.up * hy,
                ];
                for i in 0..4 {
                    lines.segment(corners[i], corners[(i + 1) % 4], preview);
                }
            } else {
                let depth = sd.depth_signed;
                let center = sd.rect_center + sd.normal * (depth * 0.5);
                let hz = depth.abs() * 0.5;
                let mut corners = [Vec3::new(0.0, 0.0, 0.0); 8];
                for (i, c) in corners.iter_mut().enumerate() {
                    let sx = if i & 1 == 0 { -1.0 } else { 1.0 };
                    let sy = if i & 2 == 0 { -1.0 } else { 1.0 };
                    let sz = if i & 4 == 0 { -1.0 } else { 1.0 };
                    *c = center
                        + sd.right * (sx * hx)
                        + sd.up * (sy * hy)
                        + sd.normal * (sz * hz);
                }
                for i in 0..8 {
                    for axis in 0..3 {
                        let j = i ^ (1 << axis);
                        if j > i {
                            lines.segment(corners[i], corners[j], preview);
                        }
                    }
                }
            }
        }

        // ---- Polygon sketch preview --------------------------------------
        if !self.sketch.is_empty() {
            let pts: Vec<Vec3> = self
                .sketch
                .iter()
                .map(|[x, z]| Vec3::new(*x, 0.03, *z))
                .collect();
            lines.polyline(&pts, [1.0, 0.9, 0.3, 0.95]);
            for p in &pts {
                draw_cross(&mut lines, *p, 0.12, [1.0, 0.9, 0.3, 1.0]);
            }
            if let Some(h) = self.sketch_hover {
                let last = pts.last().copied().unwrap_or(Vec3::zeros());
                lines.segment(last, Vec3::new(h.x, 0.03, h.z), [1.0, 0.9, 0.3, 0.5]);
            }
        }

        // ---- Brush preview -----------------------------------------------
        if self.brush_points.len() >= 2 {
            lines.polyline(&self.brush_points, [1.0, 0.55, 0.2, 0.95]);
        }

        // ---- Rope / chain drag preview -----------------------------------
        if let (Some(a), Some(b)) = (self.rope_start, self.rope_current) {
            lines.segment(a, b, [1.0, 1.0, 1.0, 0.8]);
            draw_cross(&mut lines, a, 0.1, [1.0, 1.0, 1.0, 0.9]);
        }

        lines
    }
}

fn draw_cross(lines: &mut LineBatch, p: Vec3, r: f64, color: [f32; 4]) {
    lines.segment(p - Vec3::x() * r, p + Vec3::x() * r, color);
    lines.segment(p - Vec3::y() * r, p + Vec3::y() * r, color);
    lines.segment(p - Vec3::z() * r, p + Vec3::z() * r, color);
}

fn draw_angle_arcs(lines: &mut LineBatch, o: Vec3, v: Vec3) {
    let h = Vec3::new(v.x, 0.0, v.z);
    // Elevation arc between velocity and the horizontal plane.
    if h.norm() > 0.05 && v.y.abs() > 0.05 {
        let hu = h.normalize();
        let elev = v.y.atan2(h.norm());
        lines.arc(
            o,
            hu,
            Vec3::y(),
            0.65,
            0.0,
            elev,
            [1.0, 1.0, 1.0, 0.65],
            24,
        );
    }
    // Azimuth arc in the XZ plane from +X to the horizontal heading.
    if h.norm() > 0.05 {
        let az = h.z.atan2(h.x);
        lines.arc(
            o,
            Vec3::x(),
            Vec3::z(),
            0.85,
            0.0,
            az,
            [0.5, 0.85, 1.0, 0.6],
            32,
        );
    }
}

fn draw_gizmo(lines: &mut LineBatch, center: Vec3, tool: Tool) {
    for (axis, col3) in gizmo_axes() {
        let col = [col3[0], col3[1], col3[2], 1.0];
        match tool {
            Tool::Move => {
                lines.arrow(center, center + axis * GIZMO_LEN, col, 0.2);
            }
            Tool::Scale => {
                let end = center + axis * GIZMO_LEN;
                lines.segment(center, end, col);
                // Scale handle cube approximated by a small cross.
                draw_cross(lines, end, 0.13, col);
            }
            Tool::Rotate => {
                let reference = if axis.y.abs() < 0.9 { Vec3::y() } else { Vec3::x() };
                let u = axis.cross(&reference).normalize();
                let v = axis.cross(&u).normalize();
                let mut prev = None;
                for i in 0..=48 {
                    let a = i as f64 / 48.0 * std::f64::consts::TAU;
                    let p = center + (u * a.cos() + v * a.sin()) * GIZMO_RING;
                    if let Some(q) = prev {
                        lines.segment(q, p, col);
                    }
                    prev = Some(p);
                }
            }
            _ => {}
        }
    }
    draw_cross(lines, center, 0.08, [1.0, 1.0, 1.0, 0.9]);
}
