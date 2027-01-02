//! Pointer picking, camera drag, spring grab and transform gizmos.

use phun3d_core::collision::{raycast_bodies, BodyRayHit};
use phun3d_core::math::{Quat, Vec3};
use phun3d_core::shape::ShapeKind;
use phun3d_core::world::GrabTether;
use winit::event::MouseButton;

use super::{App, Tool};

/// Latest pointer state in physical pixels and normalised device coords.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pointer {
    pub x: f32,
    pub y: f32,
    pub nx: f32,
    pub ny: f32,
    pub inside: bool,
}

/// Right/middle mouse camera drag.
#[derive(Clone, Copy, Debug)]
pub struct CameraDrag {
    pub last_x: f32,
    pub last_y: f32,
    pub pan: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GizmoMode {
    Move,
    Rotate,
    Scale,
}

/// Which stage of the two-click Box tool we are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxPhase {
    /// S1: dragging out the 2D length × height rectangle.
    Rect,
    /// S2: rectangle fixed; moving sets the extrusion depth; next click confirms.
    Depth,
}

/// Staged state for the two-click Box tool (S1 rectangle → S2 depth).
#[derive(Clone, Debug)]
pub struct ShapeDrag {
    pub phase: BoxPhase,
    /// First corner / ground anchor.
    pub start: Vec3,
    /// Rectangle plane basis: horizontal camera-right, world up, plane normal.
    pub right: Vec3,
    pub up: Vec3,
    pub normal: Vec3,
    /// Centre of the 2D rectangle on its plane.
    pub rect_center: Vec3,
    /// Rectangle dimensions (metres).
    pub length: f64,
    pub height: f64,
    /// Signed extrusion along `normal` (metres); set during S2.
    pub depth_signed: f64,
    /// Orientation whose local axes are (right, up, normal).
    pub rotation: Quat,
}

/// Active gizmo drag state.
#[derive(Clone, Debug)]
pub struct GizmoDrag {
    pub mode: GizmoMode,
    pub axis: Vec3,
    pub start_axis_coord: f64,
    pub start_angle: f64,
    pub basis_u: Vec3,
    pub basis_v: Vec3,
    pub start_position: Vec3,
    pub start_rotation: Quat,
    pub start_shape: ShapeKind,
}

pub const GIZMO_LEN: f64 = 1.35;
pub const GIZMO_RING: f64 = 1.05;
/// Hard sanity bound for interactively drawn box dimensions (metres).
/// Deliberately very large: the sandbox must not cap users at a few metres.
const MAX_BOX_DIM: f64 = 1.0e4;

pub fn gizmo_axes() -> [(Vec3, [f32; 3]); 3] {
    [
        (Vec3::x(), [0.95, 0.32, 0.30]),
        (Vec3::y(), [0.35, 0.85, 0.40]),
        (Vec3::z(), [0.35, 0.55, 0.98]),
    ]
}

impl App {
    // ---- Ray helpers ------------------------------------------------------

    pub(super) fn pointer_ray(&self) -> Option<(Vec3, Vec3)> {
        let (w, h) = self.physical_size;
        let aspect = w as f32 / h.max(1) as f32;
        Some(self.camera.screen_ray(self.pointer.nx, self.pointer.ny, aspect))
    }

    fn ground_point(origin: Vec3, dir: Vec3) -> Option<Vec3> {
        if dir.y < -1e-6 {
            let t = -origin.y / dir.y;
            if t >= 0.0 && t < 1000.0 {
                return Some(origin + dir * t);
            }
        }
        None
    }

    /// Point on a camera-facing plane through `anchor`.
    fn camera_plane_point(&self, origin: Vec3, dir: Vec3, anchor: Vec3) -> Option<Vec3> {
        let n = (self.camera.target - self.camera.eye()).normalize();
        let denom = dir.dot(&n);
        if denom.abs() < 1e-6 {
            return None;
        }
        let t = (anchor - origin).dot(&n) / denom;
        if t < 0.0 {
            return None;
        }
        Some(origin + dir * t)
    }

    fn pick(&self, origin: Vec3, dir: Vec3) -> Option<BodyRayHit> {
        raycast_bodies(&self.world.bodies, origin, dir, 200.0)
    }

    // ---- Mouse ------------------------------------------------------------

    pub(super) fn on_mouse_press(&mut self, button: MouseButton) {
        match button {
            MouseButton::Right => {
                self.camera_drag = Some(CameraDrag {
                    last_x: self.pointer.x,
                    last_y: self.pointer.y,
                    pan: self.modifiers.shift_key(),
                });
            }
            MouseButton::Middle => {
                self.camera_drag = Some(CameraDrag {
                    last_x: self.pointer.x,
                    last_y: self.pointer.y,
                    pan: true,
                });
            }
            MouseButton::Left => self.left_press(),
            _ => {}
        }
    }

    pub(super) fn on_mouse_release(&mut self, button: MouseButton) {
        match button {
            MouseButton::Right | MouseButton::Middle => self.camera_drag = None,
            MouseButton::Left => {
                self.left_orbit = None;
                self.gizmo_drag = None;
                // The Box tool advances on clicks (press), not on release.
                if self.world.grab.is_some() {
                    self.world.grab = None;
                }
                if !self.brush_points.is_empty() {
                    self.finish_brush();
                }
                if self.rope_start.is_some() {
                    let chain = self.ui.tool == Tool::Chain;
                    self.finish_rope(chain);
                }
            }
            _ => {}
        }
    }

    pub(super) fn on_cursor_moved(&mut self) {
        let x = self.pointer.x;
        let y = self.pointer.y;

        // Camera drag has priority.
        if let Some(drag) = self.camera_drag.as_mut() {
            let dx = x - drag.last_x;
            let dy = y - drag.last_y;
            drag.last_x = x;
            drag.last_y = y;
            if drag.pan {
                let h = self.physical_size.1 as f32;
                self.camera.pan(dx, dy, h);
            } else {
                self.camera.orbit(dx, dy);
            }
            return;
        }

        if let Some((lx, ly)) = self.left_orbit.as_mut() {
            let dx = x - *lx;
            let dy = y - *ly;
            *lx = x;
            *ly = y;
            self.camera.orbit(dx, dy);
            return;
        }

        if self.gizmo_drag.is_some() {
            self.update_gizmo();
            return;
        }

        if self.shape_drag.is_some() {
            self.update_shape_drag();
            return;
        }

        // Active spring grab.
        if self.world.grab.is_some()
            && let Some((o, d)) = self.pointer_ray()
        {
            let anchor = self
                .world
                .grab
                .as_ref()
                .map(|g| g.target)
                .unwrap_or_default();
            if let Some(p) = self.camera_plane_point(o, d, anchor)
                && let Some(g) = self.world.grab.as_mut()
            {
                g.target = p;
            }
            return;
        }

        // Brush stroke.
        if !self.brush_points.is_empty()
            && let Some((o, d)) = self.pointer_ray()
        {
            let anchor = self.brush_points[0];
            if let Some(p) = self.camera_plane_point(o, d, anchor) {
                let last = self.brush_points.last().copied().unwrap_or(p);
                if (p - last).norm() > 0.04 {
                    self.brush_points.push(p);
                }
            }
            return;
        }

        // Rope / chain drag.
        if self.rope_start.is_some()
            && let Some((o, d)) = self.pointer_ray()
        {
            let p = Self::ground_point(o, d)
                .or_else(|| self.camera_plane_point(o, d, self.rope_start.unwrap()));
            if let Some(p) = p {
                self.rope_current = Some(p);
            }
            return;
        }

        // Polygon sketch hover preview.
        if self.ui.tool == Tool::Polygon
            && let Some((o, d)) = self.pointer_ray()
        {
            self.sketch_hover = Self::ground_point(o, d);
        }
    }

    fn left_press(&mut self) {
        let Some((origin, dir)) = self.pointer_ray() else {
            return;
        };
        let tool = self.ui.tool;

        // Transform gizmos take priority in the transform tools.
        if matches!(tool, Tool::Move | Tool::Rotate | Tool::Scale)
            && let Some(center) = self.selected.and_then(|id| self.world.body(id)).map(|b| b.position)
            && let Some(drag) = self.try_gizmo_pick(origin, dir, center, tool)
        {
            self.gizmo_drag = Some(drag);
            return;
        }

        let hit = self.pick(origin, dir);

        match tool {
            Tool::Select | Tool::Move | Tool::Rotate | Tool::Scale => {
                if let Some(hit) = hit {
                    let additive = self.modifiers.control_key() || self.modifiers.shift_key();
                    self.select_body(hit.body, additive);
                    // Spring-damped grab tether at the exact hit point.
                    if let Some(body) = self.world.body(hit.body) {
                        let local_anchor =
                            body.rotation.inverse() * (hit.point - body.position);
                        self.world.grab = Some(GrabTether {
                            body: hit.body,
                            local_anchor,
                            target: hit.point,
                            omega: 22.0,
                            zeta: 1.0,
                        });
                    }
                } else {
                    if !self.modifiers.shift_key() {
                        self.selected = None;
                        self.multi.clear();
                    }
                    // Empty-space left drag orbits the camera.
                    self.left_orbit = Some((self.pointer.x, self.pointer.y));
                }
            }

            Tool::Box => {
                // Click-driven staged box (no click-and-hold):
                //   idle  --click--> Rect (corner A set)
                //   Rect  --click--> Depth (opposite corner B accepted)
                //   Depth --click--> spawn 3D box
                let phase = self.shape_drag.as_ref().map(|s| s.phase);
                match phase {
                    None => self.begin_shape_drag(origin, dir),
                    Some(BoxPhase::Rect) => self.finish_rect_corner(origin, dir),
                    Some(BoxPhase::Depth) => self.confirm_depth(),
                }
            }

            t if t.is_click_spawn() => {
                if let Some(hit) = hit {
                    self.spawn_click(t, hit.point, hit.normal, Some(hit.body));
                } else if let Some(p) = Self::ground_point(origin, dir) {
                    self.spawn_click(t, p, Vec3::y(), None);
                } else {
                    let p = origin + dir * 8.0;
                    self.spawn_click(t, p, -dir, None);
                }
            }

            Tool::Polygon => {
                if let Some(p) = Self::ground_point(origin, dir) {
                    self.sketch.push([p.x, p.z]);
                    self.sketch_hover = Some(p);
                }
            }

            Tool::Brush => {
                let p = Self::ground_point(origin, dir).unwrap_or(origin + dir * 6.0);
                self.brush_points = vec![p];
            }

            Tool::Rope | Tool::Chain => {
                let p = Self::ground_point(origin, dir).unwrap_or(origin + dir * 5.0);
                self.rope_start = Some(p);
                self.rope_current = Some(p);
            }

            Tool::Spring | Tool::Hinge | Tool::Thruster => {
                if let Some(hit) = hit {
                    self.select_body(hit.body, self.modifiers.control_key());
                }
                self.set_status("Use the Elements panel to connect springs, hinges and thrusters.");
            }
            // Click-spawn tools are handled by the guarded arm above.
            _ => {}
        }
    }

    // ---- Gizmos -----------------------------------------------------------

    fn try_gizmo_pick(
        &self,
        origin: Vec3,
        dir: Vec3,
        center: Vec3,
        tool: Tool,
    ) -> Option<GizmoDrag> {
        let threshold = 0.16 + self.camera.distance * 0.012;
        let mode = match tool {
            Tool::Move => GizmoMode::Move,
            Tool::Rotate => GizmoMode::Rotate,
            Tool::Scale => GizmoMode::Scale,
            _ => return None,
        };
        let body = self.world.body(self.selected?)?;

        match mode {
            GizmoMode::Move | GizmoMode::Scale => {
                for (axis, _color) in gizmo_axes() {
                    let handle = if mode == GizmoMode::Move {
                        center + axis * GIZMO_LEN
                    } else {
                        center + axis * GIZMO_LEN
                    };
                    let dist = ray_point_distance(origin, dir, handle);
                    if dist < threshold * 1.4 {
                        let (_, s) = ray_axis_closest(origin, dir, center, axis);
                        return Some(GizmoDrag {
                            mode,
                            axis,
                            start_axis_coord: s,
                            start_angle: 0.0,
                            basis_u: Vec3::x(),
                            basis_v: Vec3::y(),
                            start_position: body.position,
                            start_rotation: body.rotation,
                            start_shape: body.shape.clone(),
                        });
                    }
                }
                None
            }
            GizmoMode::Rotate => {
                for (axis, _color) in gizmo_axes() {
                    if let Some(t) = ray_plane(origin, dir, center, axis) {
                        let p = origin + dir * t;
                        let radial = p - center;
                        let r = radial.dot(&axis).abs();
                        let ring_r = (radial - axis * radial.dot(&axis)).norm();
                        let _ = r;
                        if (ring_r - GIZMO_RING).abs() < threshold * 1.6 {
                            let (u, v) = ring_basis(axis);
                            let rel = p - center;
                            let angle = rel.dot(&u).atan2(rel.dot(&v));
                            return Some(GizmoDrag {
                                mode,
                                axis,
                                start_axis_coord: 0.0,
                                start_angle: angle,
                                basis_u: u,
                                basis_v: v,
                                start_position: body.position,
                                start_rotation: body.rotation,
                                start_shape: body.shape.clone(),
                            });
                        }
                    }
                }
                None
            }
        }
    }

    fn update_gizmo(&mut self) {
        let Some(drag) = self.gizmo_drag.clone() else {
            return;
        };
        let Some(id) = self.selected else {
            self.gizmo_drag = None;
            return;
        };
        let Some((origin, dir)) = self.pointer_ray() else {
            return;
        };

        match drag.mode {
            GizmoMode::Move => {
                let (_, s) = ray_axis_closest(origin, dir, drag.start_position, drag.axis);
                let delta = s - drag.start_axis_coord;
                if let Some(body) = self.world.body_mut(id) {
                    body.position = drag.start_position + drag.axis * delta;
                    body.linvel = Vec3::zeros();
                    body.angvel = Vec3::zeros();
                }
            }
            GizmoMode::Scale => {
                let (_, s) = ray_axis_closest(origin, dir, drag.start_position, drag.axis);
                let factor = (1.0 + (s - drag.start_axis_coord) * 0.7).clamp(0.2, 5.0);
                let f = |axis: Vec3| {
                    if axis.dot(&drag.axis) > 0.9 {
                        factor
                    } else {
                        1.0
                    }
                };
                let fx = f(Vec3::x());
                let fy = f(Vec3::y());
                let fz = f(Vec3::z());
                let new_shape = drag.start_shape.scaled(fx, fy, fz);
                if let Some(body) = self.world.body_mut(id) {
                    body.set_shape(new_shape);
                    body.linvel = Vec3::zeros();
                    body.angvel = Vec3::zeros();
                }
            }
            GizmoMode::Rotate => {
                if let Some(t) = ray_plane(origin, dir, drag.start_position, drag.axis) {
                    let p = origin + dir * t;
                    let rel = p - drag.start_position;
                    let angle = rel.dot(&drag.basis_u).atan2(rel.dot(&drag.basis_v));
                    let mut delta = angle - drag.start_angle;
                    while delta > std::f64::consts::PI {
                        delta -= std::f64::consts::TAU;
                    }
                    while delta < -std::f64::consts::PI {
                        delta += std::f64::consts::TAU;
                    }
                    let dq = Quat::from_axis_angle(
                        &phun3d_core::math::Unit::new_normalize(drag.axis),
                        delta,
                    );
                    if let Some(body) = self.world.body_mut(id) {
                        body.rotation = dq * drag.start_rotation;
                        body.angvel = Vec3::zeros();
                    }
                }
            }
        }
    }

    // ---- Drag-to-size box -------------------------------------------------

    // ---- Two-click Box tool: S1 rectangle → S2 depth ----------------------

    /// First click (press): anchor the S1 rectangle plane.
    fn begin_shape_drag(&mut self, origin: Vec3, dir: Vec3) {
        // Anchor on the y=0 ground plane when the ray reaches it, else at range.
        let start = if dir.y < -1e-6 {
            let t = -origin.y / dir.y;
            if (0.0..=1000.0).contains(&t) {
                origin + dir * t
            } else {
                origin + dir * 8.0
            }
        } else {
            origin + dir * 8.0
        };

        let eye = self.camera.eye();
        let fwd = (self.camera.target - eye)
            .try_normalize(1e-9)
            .unwrap_or(Vec3::new(0.0, 0.0, -1.0));
        // Horizontal camera-right keeps the rectangle upright.
        let right = fwd
            .cross(&Vec3::y())
            .try_normalize(1e-9)
            .unwrap_or(Vec3::x());
        let up = Vec3::y();
        // Vertical plane normal (horizontal, points toward the camera).
        let normal = right.cross(&up).normalize();
        let rot = basis_quat(right, up, normal);

        self.shape_drag = Some(ShapeDrag {
            phase: BoxPhase::Rect,
            start,
            right,
            up,
            normal,
            rect_center: start,
            length: 0.0,
            height: 0.0,
            depth_signed: 0.0,
            rotation: rot,
        });
        self.set_status("Move to size the rectangle, then click the opposite corner.");
    }

    /// Mouse move: resize the S1 rectangle, or set S2 extrusion depth.
    fn update_shape_drag(&mut self) {
        let Some((origin, dir)) = self.pointer_ray() else {
            return;
        };
        let phase = self.shape_drag.as_ref().map(|s| s.phase);
        match phase {
            Some(BoxPhase::Rect) => self.update_rect(origin, dir),
            Some(BoxPhase::Depth) => {
                let Some(sd) = self.shape_drag.as_mut() else {
                    return;
                };
                // Measure depth on the ground plane along the (horizontal)
                // box normal. Projecting onto y=0 is stable even though the
                // depth axis points roughly toward the camera, where a raw
                // ray/axis closest-point solve becomes ill-conditioned.
                if dir.y < -1e-6 {
                    let t = -origin.y / dir.y;
                    if t >= 0.0 {
                        let ground = origin + dir * t;
                        let d = (ground - sd.start).dot(&sd.normal);
                        if d.is_finite() {
                            sd.depth_signed = d.clamp(-MAX_BOX_DIM, MAX_BOX_DIM);
                        }
                    }
                }
            }
            None => {}
        }
    }

    /// Project a ray onto the rectangle plane and update its corner size.
    fn update_rect(&mut self, origin: Vec3, dir: Vec3) {
        let Some(sd) = self.shape_drag.as_mut() else {
            return;
        };
        if sd.phase != BoxPhase::Rect {
            return;
        }
        let denom = dir.dot(&sd.normal);
        if denom.abs() < 1e-6 {
            return;
        }
        let t = (sd.start - origin).dot(&sd.normal) / denom;
        if t < 0.0 {
            return;
        }
        let cur = origin + dir * t;
        let delta = cur - sd.start;
        let du = delta.dot(&sd.right);
        let dv = delta.dot(&sd.up);
        let length = du.abs().min(MAX_BOX_DIM);
        let height = dv.abs().min(MAX_BOX_DIM);
        sd.length = length;
        sd.height = height;
        // Grow horizontally with the cursor sign, upward from the anchor.
        sd.rect_center = sd.start + sd.right * (du * 0.5) + sd.up * (height * 0.5);
    }

    /// Click on the opposite corner: finalize the rectangle and enter S2.
    fn finish_rect_corner(&mut self, origin: Vec3, dir: Vec3) {
        self.update_rect(origin, dir);
        let Some(sd) = self.shape_drag.as_mut() else {
            return;
        };
        if sd.phase != BoxPhase::Rect {
            return;
        }
        // A degenerate second click (same spot) yields a sensible 1 m rect.
        if sd.length < 0.06 || sd.height < 0.06 {
            sd.length = 1.0;
            sd.height = 1.0;
            sd.rect_center = sd.start + sd.right * 0.5 + sd.up * 0.5;
        }
        sd.phase = BoxPhase::Depth;
        // Start from the slider depth so S2 previews a real 3D box even
        // before the mouse moves to fine-tune the extrusion.
        sd.depth_signed = self.ui.box_depth as f64;
        self.set_status("Rectangle set — move to point depth, then click to finish.");
    }

    /// Second click (S2): confirm and spawn the full 3D box.
    pub(super) fn confirm_depth(&mut self) {
        let Some(sd) = self.shape_drag.take() else {
            return;
        };
        let depth = if sd.depth_signed.abs() < 0.02 {
            self.ui.box_depth as f64
        } else {
            sd.depth_signed
        }
        .clamp(-MAX_BOX_DIM, MAX_BOX_DIM);

        let center = sd.rect_center + sd.normal * (depth * 0.5);
        let shape = ShapeKind::Box {
            hx: sd.length * 0.5,
            hy: sd.height * 0.5,
            hz: depth.abs() * 0.5,
        };
        let color =
            phun3d_core::PALETTE[self.world.bodies.len() % phun3d_core::PALETTE.len()];
        let id = self
            .world
            .spawn_ex(shape, center, sd.rotation, 1000.0, true, color);
        self.selected = Some(id);
        self.multi.clear();
        self.set_status(format!(
            "Box {:.2} × {:.2} × {:.2} m",
            sd.length,
            sd.height,
            depth.abs()
        ));
    }
}

/// Build a quaternion from an orthonormal local basis (columns = x, y, z).
fn basis_quat(right: Vec3, up: Vec3, normal: Vec3) -> Quat {
    let m = phun3d_core::math::Matrix3::from_columns(&[right, up, normal]);
    let rot = phun3d_core::math::Rotation3::from_matrix_unchecked(m);
    Quat::from_rotation_matrix(&rot)
}

// ---- Pure ray geometry ----------------------------------------------------

/// Distance from a ray to a point.
fn ray_point_distance(origin: Vec3, dir: Vec3, p: Vec3) -> f64 {
    let t = (p - origin).dot(&dir).max(0.0);
    (origin + dir * t - p).norm()
}

/// Intersection distance of a ray with the plane through `point` normal `n`.
fn ray_plane(origin: Vec3, dir: Vec3, point: Vec3, n: Vec3) -> Option<f64> {
    let denom = dir.dot(&n);
    if denom.abs() < 1e-8 {
        return None;
    }
    let t = (point - origin).dot(&n) / denom;
    if t >= 0.0 {
        Some(t)
    } else {
        None
    }
}

/// Closest parameters between a unit ray and an axis line.
/// Returns `(ray_t, axis_s)` where axis point = `axis_origin + axis * s`.
fn ray_axis_closest(
    ray_origin: Vec3,
    ray_dir: Vec3,
    axis_origin: Vec3,
    axis: Vec3,
) -> (f64, f64) {
    let w = ray_origin - axis_origin;
    let b = ray_dir.dot(&axis);
    let wd = w.dot(&ray_dir);
    let wu = w.dot(&axis);
    let denom = 1.0 - b * b;
    if denom.abs() < 1e-6 {
        let s = w.dot(&axis);
        return (0.0, s);
    }
    let t = (b * wu - wd) / denom;
    let s = wu + t * b;
    (t.max(0.0), s)
}

/// Two orthonormal vectors spanning the plane perpendicular to `axis`.
fn ring_basis(axis: Vec3) -> (Vec3, Vec3) {
    let reference = if axis.y.abs() < 0.9 { Vec3::y() } else { Vec3::x() };
    let u = axis.cross(&reference).normalize();
    let v = axis.cross(&u).normalize();
    (u, v)
}
