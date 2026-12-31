//! High-level state mutations: spawning, selection, cloning, scene I/O.

use phun3d_core::constraint::{Anchor, Attractor, Thruster};
use phun3d_core::ids::BodyId;
use phun3d_core::math::{Quat, Vec3};
use phun3d_core::optics::{LaserEmitter, OpticObject};
use phun3d_core::particles::FluidSystem;
use phun3d_core::scene::SceneFile;
use phun3d_core::shape::ShapeKind;

use super::{App, Tool};

impl App {
    // ---- Selection --------------------------------------------------------

    pub(super) fn select_body(&mut self, id: BodyId, additive: bool) {
        if additive {
            if self.selected == Some(id) {
                self.selected = None;
            } else {
                if !self.multi.contains(&id) {
                    self.multi.push(id);
                }
                self.selected = Some(id);
            }
        } else {
            self.multi.clear();
            self.selected = Some(id);
        }
        // Reveal the floating inspector when the user picks something.
        self.ui.show_inspector = true;
    }

    pub(super) fn delete_selected(&mut self) {
        let ids: Vec<BodyId> = self
            .multi
            .iter()
            .copied()
            .chain(self.selected)
            .collect();
        if ids.is_empty() {
            return;
        }
        for id in ids {
            self.world.remove_body(id);
        }
        self.selected = None;
        self.multi.clear();
        self.world.grab = None;
        self.set_status("Deleted body.");
    }

    pub(super) fn clone_selected(&mut self) {
        let Some(id) = self.selected else { return };
        let Some(mut body) = self.world.body(id).cloned() else {
            return;
        };
        body.position += Vec3::new(0.6, 0.4, 0.0);
        body.linvel = Vec3::zeros();
        body.angvel = Vec3::zeros();
        let new_id = self.world.insert_body(body);
        self.selected = Some(new_id);
        self.multi.clear();
        self.set_status("Cloned body.");
    }

    pub(super) fn frame_selected(&mut self) {
        if let Some(id) = self.selected
            && let Some(b) = self.world.body(id)
        {
            let radius = b.shape.local_half_extents().max();
            self.camera.target = b.position;
            self.camera.distance = (radius * 5.0).clamp(2.5, 40.0);
        } else {
            self.camera.target = Vec3::new(0.0, 0.6, 0.0);
            self.camera.distance = 9.0;
        }
    }

    // ---- Spawning ---------------------------------------------------------

    /// Spawn the object associated with a click-spawn tool at a world point.
    pub(super) fn spawn_click(
        &mut self,
        tool: Tool,
        point: Vec3,
        normal: Vec3,
        hit_body: Option<BodyId>,
    ) {
        let s = self.ui.spawn_scale as f64;
        let palette = phun3d_core::PALETTE;
        let color = palette[self.world.bodies.len() % palette.len()];

        match tool {
            Tool::Box => {
                let shape = ShapeKind::box_full(s, s, s);
                let c = point + normal * 0.5 * s;
                let id = self.world.spawn_ex(shape, c, Quat::identity(), 1000.0, true, color);
                self.selected = Some(id);
            }
            Tool::Sphere => {
                let r = 0.5 * s;
                let id = self.world.spawn_ex(
                    ShapeKind::Sphere { radius: r },
                    point + normal * r,
                    Quat::identity(),
                    1000.0,
                    true,
                    color,
                );
                self.selected = Some(id);
            }
            Tool::Cylinder => {
                let hh = 0.5 * s;
                let r = 0.4 * s;
                let id = self.world.spawn_ex(
                    ShapeKind::Cylinder {
                        half_height: hh,
                        radius: r,
                    },
                    point + normal * hh,
                    Quat::identity(),
                    1000.0,
                    true,
                    color,
                );
                self.selected = Some(id);
            }
            Tool::Gear => {
                let shape = ShapeKind::Gear {
                    teeth: self.ui.gear_teeth,
                    root_radius: 0.4 * s,
                    tip_radius: 0.55 * s,
                    thickness: 0.2 * s,
                };
                let id = self.world.spawn_ex(
                    shape,
                    point + normal * 0.12 * s,
                    Quat::identity(),
                    1000.0,
                    true,
                    color,
                );
                self.selected = Some(id);
            }
            Tool::Plane => {
                let n = if normal.norm_squared() > 1e-8 {
                    normal.normalize()
                } else {
                    Vec3::y()
                };
                let id = self.world.spawn_static(
                    ShapeKind::Plane { normal: n },
                    point,
                    [0.55, 0.58, 0.62, 1.0],
                );
                self.selected = Some(id);
            }
            Tool::Fluid => {
                let center = point + Vec3::new(0.0, 0.7, 0.0);
                let fluid = FluidSystem::block(
                    self.world.fluids.len() as u64 + 1,
                    center,
                    5,
                    5,
                    5,
                    0.12,
                    [0.25, 0.55, 0.95, 0.85],
                );
                self.world.add_fluid(fluid);
                self.set_status("Added 125 SPH particles.");
            }
            Tool::Attractor => {
                let mut a = Attractor::new(
                    self.world.attractors.len() as u64 + 1,
                    point + Vec3::new(0.0, 0.8, 0.0),
                    30.0,
                );
                a.inverse_square = true;
                self.world.add_attractor(a);
                self.set_status("Added attractor.");
            }
            Tool::Laser => {
                let pos = if hit_body.is_some() {
                    point + normal * 0.1
                } else {
                    point + Vec3::new(0.0, 1.1, 0.0)
                };
                let dir = self.horizontal_camera_forward();
                self.world
                    .add_emitter(LaserEmitter::new(1, pos, dir));
                self.set_status("Added laser emitter.");
            }
            Tool::Mirror => {
                let pos = if hit_body.is_some() {
                    point + normal * 0.05
                } else {
                    point + Vec3::new(0.0, 1.1, 0.0)
                };
                let yaw = self.camera.yaw;
                let rot = Quat::from_euler_angles(0.0, yaw, 0.0);
                self.world.add_optic(OpticObject::mirror(
                    phun3d_core::ids::OpticId(1),
                    pos,
                    rot,
                    0.9,
                    0.9,
                ));
                self.set_status("Added mirror.");
            }
            Tool::Lens => {
                let pos = if hit_body.is_some() {
                    point + normal * 0.05
                } else {
                    point + Vec3::new(0.0, 1.1, 0.0)
                };
                self.world.add_optic(OpticObject::lens(
                    phun3d_core::ids::OpticId(1),
                    pos,
                    0.34,
                    1.52,
                ));
                self.set_status("Added refractive lens.");
            }
            _ => {}
        }
    }

    /// Horizontal unit vector the camera is looking toward.
    pub(super) fn horizontal_camera_forward(&self) -> Vec3 {
        let eye = self.camera.eye();
        let fwd = self.camera.target - eye;
        let flat = Vec3::new(fwd.x, 0.0, fwd.z);
        flat.try_normalize(1e-6).unwrap_or(Vec3::x())
    }

    // ---- Sketch / brush / rope completion --------------------------------

    pub(super) fn finish_polygon_sketch(&mut self) {
        if self.sketch.len() < 3 {
            self.set_status("A polygon needs at least 3 points.");
            self.sketch.clear();
            return;
        }
        let pts = std::mem::take(&mut self.sketch);
        let c = phun3d_core::polygon::centroid(&pts);
        let centered: Vec<[f64; 2]> = pts.iter().map(|[x, z]| [x - c[0], z - c[1]]).collect();
        let height = self.ui.poly_height.max(0.05) as f64;
        let shape = ShapeKind::ExtrudedPolygon {
            polygon: centered,
            height,
        };
        let id = self.world.spawn_ex(
            shape,
            Vec3::new(c[0], height * 0.5, c[1]),
            Quat::identity(),
            1000.0,
            true,
            phun3d_core::PALETTE[self.world.bodies.len() % 10],
        );
        self.selected = Some(id);
        self.set_status("Extruded polygon created.");
    }

    pub(super) fn finish_brush(&mut self) {
        let pts = std::mem::take(&mut self.brush_points);
        if pts.len() < 2 {
            return;
        }
        let mut center = Vec3::zeros();
        for p in &pts {
            center += *p;
        }
        center /= pts.len() as f64;
        let local: Vec<Vec3> = pts.iter().map(|p| *p - center).collect();
        let shape = ShapeKind::Brush {
            points: local,
            radius: 0.05,
        };
        let id = self.world.spawn_ex(
            shape,
            center,
            Quat::identity(),
            1000.0,
            true,
            phun3d_core::PALETTE[self.world.bodies.len() % 10],
        );
        self.selected = Some(id);
        self.set_status("Brush stroke turned into a rigid body.");
    }

    pub(super) fn finish_rope(&mut self, chain: bool) {
        let (Some(start), Some(end)) = (self.rope_start, self.rope_current) else {
            self.rope_start = None;
            self.rope_current = None;
            return;
        };
        self.rope_start = None;
        self.rope_current = None;

        let links = if chain { 18 } else { 12 };
        let radius = if chain { 0.07 } else { 0.085 };
        let total = (end - start).norm().max(0.2);
        let spacing = total / links as f64;
        let dir = (end - start) / total;

        let mut ids = Vec::new();
        for i in 0..=links {
            let t = i as f64 / links as f64;
            let pos = start + dir * (total * t);
            let id = self.world.spawn_ex(
                ShapeKind::Sphere { radius },
                pos,
                Quat::identity(),
                800.0,
                true,
                if chain {
                    [0.62, 0.66, 0.72, 1.0]
                } else {
                    [0.78, 0.62, 0.38, 1.0]
                },
            );
            ids.push(id);
        }
        // Anchor the first link to the world.
        if let Some(first) = ids.first() {
            self.world.add_constraint(
                "rope-anchor",
                phun3d_core::ConstraintKind::Rod {
                    body_a: *first,
                    local_a: Vec3::zeros(),
                    anchor_b: Anchor::World(start),
                    length: 0.0,
                    beta: 0.2,
                },
            );
        }
        for w in ids.windows(2) {
            self.world.add_constraint(
                if chain { "chain-link" } else { "rope-link" },
                phun3d_core::ConstraintKind::Rod {
                    body_a: w[0],
                    local_a: Vec3::zeros(),
                    anchor_b: Anchor::Body {
                        id: w[1],
                        local: Vec3::zeros(),
                    },
                    length: spacing,
                    beta: 0.2,
                },
            );
        }
        self.set_status(if chain {
            "Chain created."
        } else {
            "Rope created."
        });
    }

    // ---- Mechanical elements from selection ------------------------------

    fn two_selected(&self) -> Option<(BodyId, BodyId)> {
        let a = self.selected?;
        let b = self
            .multi
            .iter()
            .copied()
            .find(|id| *id != a)
            .or_else(|| self.multi.first().copied())?;
        Some((a, b))
    }

    pub(super) fn add_spring_selected(&mut self) {
        let Some((a, b)) = self.two_selected() else {
            self.set_status("Select two bodies with Ctrl+click, then add a spring.");
            return;
        };
        let pa = self.world.body(a).map(|x| x.position).unwrap_or_default();
        let pb = self.world.body(b).map(|x| x.position).unwrap_or_default();
        let rest = (pb - pa).norm().max(0.2);
        self.world.add_constraint(
            "Spring",
            phun3d_core::ConstraintKind::Spring {
                body_a: a,
                local_a: Vec3::zeros(),
                anchor_b: Anchor::Body {
                    id: b,
                    local: Vec3::zeros(),
                },
                rest_length: rest,
                stiffness: 4000.0,
                damping: 60.0,
            },
        );
        self.set_status("Spring added between selected bodies.");
    }

    pub(super) fn add_hinge_selected(&mut self) {
        let Some(a) = self.selected else {
            self.set_status("Select a body to attach a motor hinge.");
            return;
        };
        let anchor = self.world.body(a).map(|b| b.position).unwrap_or_default();
        let local_a = {
            let b = self.world.body(a).unwrap();
            b.rotation.inverse() * (anchor - b.position)
        };
        let axis_a = {
            let b = self.world.body(a).unwrap();
            (b.rotation.inverse() * Vec3::x()).normalize()
        };

        let anchor_b = if let Some((_, b)) = self.two_selected() {
            let bb = self.world.body(b).unwrap();
            let local_b = bb.rotation.inverse() * (anchor - bb.position);
            Anchor::Body {
                id: b,
                local: local_b,
            }
        } else {
            Anchor::World(anchor)
        };

        self.world.add_constraint(
            "Motor Hinge",
            phun3d_core::ConstraintKind::Hinge {
                body_a: a,
                local_a,
                anchor_b,
                axis_a,
                motor_enabled: true,
                motor_speed: 3.0,
                motor_max_torque: 4000.0,
            },
        );
        self.set_status("Motorised hinge added.");
    }

    pub(super) fn add_thruster_selected(&mut self) {
        let Some(id) = self.selected else {
            self.set_status("Select a body to attach a thruster.");
            return;
        };
        let force = self
            .world
            .body(id)
            .map(|b| b.mass.max(1.0) * 15.0)
            .unwrap_or(100.0);
        self.world.add_thruster(Thruster::new(
            self.world.thrusters.len() as u64 + 1,
            id,
            Vec3::zeros(),
            Vec3::y(),
            force,
        ));
        self.set_status("Thruster added (15 m/s²).");
    }

    // ---- Slice & shake ----------------------------------------------------

    pub(super) fn slice_selected(&mut self, axis: phun3d_core::SliceAxis) {
        let Some(id) = self.selected else {
            self.set_status("Select a box or extruded profile to slice.");
            return;
        };
        match self.world.slice_body(id, axis) {
            Some([a, b]) => {
                self.selected = Some(b);
                self.multi.clear();
                self.multi.push(a);
                self.set_status("Sliced body into two pieces.");
            }
            None => self.set_status("That shape cannot be sliced (try a box or polygon/gear)."),
        }
    }

    pub(super) fn shake_world(&mut self) {
        self.world.shake(6.0);
        self.set_status("Shake! Applied a random impulse to all dynamic bodies.");
    }

    // ---- Scene file I/O ---------------------------------------------------

    pub(super) fn save_scene(&mut self) {
        let dir = std::path::Path::new("scenes");
        if let Err(e) = std::fs::create_dir_all(dir) {
            self.set_status(format!("Save failed: {e}"));
            return;
        }
        let safe: String = self
            .scene_name
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let path = dir.join(format!("{}.phun3d", safe));
        let file = SceneFile::from_world(self.scene_name.clone(), self.world.clone());
        match file.save(&path) {
            Ok(()) => {
                let _ = file.save(dir.join("quicksave.phun3d"));
                self.set_status(format!("Saved {}", path.display()));
            }
            Err(e) => self.set_status(format!("Save failed: {e}")),
        }
    }

    pub(super) fn load_scene(&mut self) {
        let path = std::path::Path::new("scenes/quicksave.phun3d");
        match SceneFile::load(path) {
            Ok(world) => {
                self.world = world;
                self.after_world_replaced();
                self.set_status("Loaded quicksave.phun3d");
            }
            Err(e) => self.set_status(format!("Load failed (save first): {e}")),
        }
    }

    pub(super) fn export_json(&mut self) {
        match SceneFile::from_world(self.scene_name.clone(), self.world.clone()).to_json() {
            Ok(json) => {
                self.json_text = json;
                self.ui.show_json = true;
            }
            Err(e) => self.set_status(format!("JSON export failed: {e}")),
        }
    }

    pub(super) fn import_json(&mut self) {
        match SceneFile::from_json(&self.json_text) {
            Ok(world) => {
                self.world = world;
                self.after_world_replaced();
                self.ui.show_json = false;
                self.set_status("Scene imported from JSON.");
            }
            Err(e) => self.set_status(format!("Invalid scene JSON: {e}")),
        }
    }

    fn after_world_replaced(&mut self) {
        self.selected = None;
        self.multi.clear();
        self.trails.clear();
        self.sketch.clear();
        self.brush_points.clear();
        self.rope_start = None;
        self.gizmo_drag = None;
        self.world.grab = None;
        self.accumulator = 0.0;
    }
}
