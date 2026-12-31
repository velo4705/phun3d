//! The simulation world: bodies, elements, settings and the fixed step.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::body::RigidBody;
use crate::collision;
use crate::constraint::{Anchor, Attractor, Constraint, ConstraintKind, Thruster};
use crate::ids::{BodyId, ConstraintId, OpticId};
use crate::math::{Quat, Vec3};
use crate::optics::{LaserEmitter, OpticObject};
use crate::particles::FluidSystem;
use crate::shape::ShapeKind;
use crate::solver;
use crate::telemetry::{arr3, BodySample, GlobalSample, TelemetryBook};
use crate::EARTH_GRAVITY;

/// A spring-damped virtual tether used by the pointer grab tool.
///
/// The force is mass-normalised (a damped spring with natural frequency
/// `omega`), which keeps the feel consistent across bodies of very different
/// mass and stable at the 240 Hz sub-step.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GrabTether {
    pub body: BodyId,
    /// Anchor point in the body's local frame.
    pub local_anchor: Vec3,
    /// World-space target the anchor is pulled toward.
    pub target: Vec3,
    /// Natural frequency (rad/s).
    pub omega: f64,
    /// Damping ratio (1 = critically damped).
    pub zeta: f64,
}

/// Tunable world-level settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldSettings {
    /// Uniform gravitational acceleration vector (m/s^2).
    pub gravity: Vec3,
    /// Sequential-impulse solver iterations per sub-step.
    pub solver_iterations: u32,
    /// Enable pairwise Newtonian gravity between bodies.
    pub mutual_gravity: bool,
    /// Gravitational constant G used when `mutual_gravity` is on.
    pub gravity_constant: f64,
    /// Background / sky colour (linear-ish RGB, 0..1).
    pub background: [f32; 3],
    /// Ambient light intensity for the renderer.
    pub ambient: f32,
    /// Whether the reference grid is drawn.
    pub grid_enabled: bool,
    /// Grid line colour RGBA.
    pub grid_color: [f32; 4],
    /// Global time scale multiplier (1 = real time).
    pub time_scale: f64,
    /// Whether collisions are solved (useful for pure optics/playback).
    pub collisions_enabled: bool,
}

impl Default for WorldSettings {
    fn default() -> Self {
        Self {
            gravity: Vec3::new(0.0, -EARTH_GRAVITY, 0.0),
            solver_iterations: 10,
            mutual_gravity: false,
            gravity_constant: 6.67430e-11,
            background: [0.53, 0.74, 0.92],
            ambient: 0.55,
            grid_enabled: true,
            grid_color: [1.0, 1.0, 1.0, 0.28],
            time_scale: 1.0,
            collisions_enabled: true,
        }
    }
}

/// The complete serializable simulation state.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub settings: WorldSettings,
    pub bodies: Vec<RigidBody>,
    pub constraints: Vec<Constraint>,
    pub thrusters: Vec<Thruster>,
    pub attractors: Vec<Attractor>,
    pub fluids: Vec<FluidSystem>,
    pub optics: Vec<OpticObject>,
    pub emitters: Vec<LaserEmitter>,

    /// Active pointer grab tether (not serialized).
    #[serde(skip)]
    pub grab: Option<GrabTether>,

    pub time: f64,
    pub step_count: u64,

    /// Deterministic seed counter for one-shot effects such as shakes.
    #[serde(default)]
    pub fx_seed: u64,

    // ID counters.
    next_body: u64,
    next_constraint: u64,
    next_thruster: u64,
    next_attractor: u64,
    next_fluid: u64,
    next_optic: u64,
    next_emitter: u64,

    #[serde(skip)]
    pub telemetry: TelemetryBook,
    #[serde(skip)]
    index: HashMap<u64, usize>,
}

impl Default for World {
    fn default() -> Self {
        Self::new(WorldSettings::default())
    }
}

/// Playful default palette for spawned bodies.
pub const PALETTE: [[f32; 4]; 10] = [
    [0.95, 0.36, 0.32, 1.0], // coral red
    [1.00, 0.66, 0.20, 1.0], // orange
    [0.99, 0.85, 0.25, 1.0], // yellow
    [0.45, 0.82, 0.45, 1.0], // green
    [0.27, 0.78, 0.85, 1.0], // cyan
    [0.30, 0.55, 0.95, 1.0], // blue
    [0.62, 0.42, 0.93, 1.0], // purple
    [0.95, 0.50, 0.78, 1.0], // pink
    [0.62, 0.85, 0.35, 1.0], // lime
    [0.85, 0.75, 0.55, 1.0], // sand
];

impl World {
    pub fn new(settings: WorldSettings) -> Self {
        Self {
            settings,
            bodies: Vec::new(),
            constraints: Vec::new(),
            thrusters: Vec::new(),
            attractors: Vec::new(),
            fluids: Vec::new(),
            optics: Vec::new(),
            emitters: Vec::new(),
            grab: None,
            time: 0.0,
            step_count: 0,
            fx_seed: 0x1234_5678_9abc_def0,
            next_body: 1,
            next_constraint: 1,
            next_thruster: 1,
            next_attractor: 1,
            next_fluid: 1,
            next_optic: 1,
            next_emitter: 1,
            telemetry: TelemetryBook::new(),
            index: HashMap::new(),
        }
    }

    /// Rebuild transient caches after deserialization.
    pub fn rebuild_after_load(&mut self) {
        self.index.clear();
        for (i, b) in self.bodies.iter_mut().enumerate() {
            b.rebuild_collider();
            self.index.insert(b.id.0, i);
        }
        self.telemetry = TelemetryBook::new();
    }

    // ---- Body management --------------------------------------------------

    pub fn body(&self, id: BodyId) -> Option<&RigidBody> {
        self.index.get(&id.0).and_then(|&i| self.bodies.get(i))
    }

    pub fn body_mut(&mut self, id: BodyId) -> Option<&mut RigidBody> {
        let i = *self.index.get(&id.0)?;
        self.bodies.get_mut(i)
    }

    /// Spawn a dynamic body with default density and a palette colour.
    pub fn spawn(&mut self, shape: ShapeKind, position: Vec3) -> BodyId {
        let color = PALETTE[(self.next_body as usize) % PALETTE.len()];
        self.spawn_ex(shape, position, Quat::identity(), 1000.0, true, color)
    }

    /// Spawn a static body (infinite mass).
    pub fn spawn_static(&mut self, shape: ShapeKind, position: Vec3, color: [f32; 4]) -> BodyId {
        self.spawn_ex(shape, position, Quat::identity(), 0.0, false, color)
    }

    /// Spawn a body with full control.
    pub fn spawn_ex(
        &mut self,
        shape: ShapeKind,
        position: Vec3,
        rotation: Quat,
        density: f64,
        dynamic: bool,
        color: [f32; 4],
    ) -> BodyId {
        let id = BodyId(self.next_body);
        self.next_body += 1;
        let name = format!("{} {}", shape.name(), id.0);
        let body = RigidBody::new(id, name, shape, position, rotation, density, color, dynamic);
        let idx = self.bodies.len();
        self.bodies.push(body);
        self.index.insert(id.0, idx);
        id
    }

    /// Insert a pre-built body (its id is overwritten with a fresh world id).
    pub fn insert_body(&mut self, mut body: RigidBody) -> BodyId {
        let id = BodyId(self.next_body);
        self.next_body += 1;
        body.id = id;
        body.rebuild_collider();
        let idx = self.bodies.len();
        self.bodies.push(body);
        self.index.insert(id.0, idx);
        id
    }

    /// Remove a body and every element referencing it.
    pub fn remove_body(&mut self, id: BodyId) -> bool {
        let Some(&idx) = self.index.get(&id.0) else {
            return false;
        };
        self.bodies.swap_remove(idx);
        self.index.remove(&id.0);
        // Fix the index of the body swapped into `idx`.
        if let Some(moved) = self.bodies.get(idx) {
            self.index.insert(moved.id.0, idx);
        }
        self.constraints.retain(|c| !constraint_references(c, id));
        self.thrusters.retain(|t| t.body != id);
        self.telemetry.remove(id);
        true
    }

    // ---- Elements ---------------------------------------------------------

    pub fn add_constraint(&mut self, name: impl Into<String>, kind: ConstraintKind) -> ConstraintId {
        let id = ConstraintId(self.next_constraint);
        self.next_constraint += 1;
        self.constraints.push(Constraint::new(id, name, kind));
        id
    }

    pub fn remove_constraint(&mut self, id: ConstraintId) {
        self.constraints.retain(|c| c.id != id);
    }

    pub fn add_thruster(&mut self, t: Thruster) -> u64 {
        let id = self.next_thruster;
        self.next_thruster += 1;
        let mut t = t;
        t.id = id;
        self.thrusters.push(t);
        id
    }

    pub fn add_attractor(&mut self, a: Attractor) -> u64 {
        let id = self.next_attractor;
        self.next_attractor += 1;
        let mut a = a;
        a.id = id;
        self.attractors.push(a);
        id
    }

    pub fn add_fluid(&mut self, f: FluidSystem) -> u64 {
        let id = self.next_fluid;
        self.next_fluid += 1;
        let mut f = f;
        f.id = id;
        self.fluids.push(f);
        id
    }

    pub fn add_optic(&mut self, o: OpticObject) -> OpticId {
        let id = OpticId(self.next_optic);
        self.next_optic += 1;
        let mut o = o;
        o.id = id;
        self.optics.push(o);
        id
    }

    pub fn add_emitter(&mut self, e: LaserEmitter) -> u64 {
        let id = self.next_emitter;
        self.next_emitter += 1;
        let mut e = e;
        e.id = id;
        self.emitters.push(e);
        id
    }

    // ---- Simulation -------------------------------------------------------

    /// Advance the simulation by exactly `dt` seconds.
    ///
    /// The application calls this with [`crate::FIXED_DT`] from an
    /// accumulator; tests may call it directly with any small step.
    pub fn step(&mut self, dt: f64) {
        if dt <= 0.0 || !dt.is_finite() {
            return;
        }
        self.time += dt;
        self.step_count += 1;

        for b in &mut self.bodies {
            b.force = Vec3::zeros();
            b.torque = Vec3::zeros();
            b.contact_count = 0;
        }

        self.apply_force_fields();
        self.apply_springs();

        // 1) Integrate velocities (symplectic Euler, first half).
        for b in &mut self.bodies {
            if !b.dynamic {
                continue;
            }
            let lin_acc = b.force * b.inv_mass;
            let ang_acc = b.world_inv_inertia() * b.torque;
            b.linvel += lin_acc * dt;
            b.angvel += ang_acc * dt;
            let ld = (-b.lin_damping * dt).exp();
            let ad = (-b.ang_damping * dt).exp();
            b.linvel *= ld;
            b.angvel *= ad;
        }

        // 2) Collision detection.
        let contacts = if self.settings.collisions_enabled {
            collision::detect_contacts(&self.bodies)
        } else {
            Vec::new()
        };
        for c in &contacts {
            if let Some(b) = self.body_mut(c.a) {
                b.contact_count += c.points.len() as u32;
            }
            if let Some(b) = self.body_mut(c.b) {
                b.contact_count += c.points.len() as u32;
            }
        }

        // 3) Constraint + contact impulses.
        solver::solve_world(
            &mut self.bodies,
            &self.constraints,
            &self.index,
            &contacts,
            dt,
            self.settings.solver_iterations,
        );

        // 4) Integrate positions (second half of symplectic Euler).
        for b in &mut self.bodies {
            if !b.dynamic {
                continue;
            }
            b.position += b.linvel * dt;
            let theta = b.angvel.norm() * dt;
            if theta > 1e-10 {
                let axis = crate::math::Unit::new_normalize(b.angvel);
                let dq = Quat::from_axis_angle(&axis, theta);
                b.rotation = dq * b.rotation;
            }
            b.sanitize();
        }

        // 5) Fluids (collide against the freshly moved bodies).
        let gravity = self.settings.gravity;
        for f in &mut self.fluids {
            f.step(dt, gravity, &self.bodies);
        }

        // 6) Telemetry at 60 Hz.
        self.sample_telemetry(dt);
    }

    /// Total kinetic and potential energy (J) for verification plots/tests.
    pub fn energies(&self) -> (f64, f64) {
        let mut ke = 0.0;
        let mut pe = 0.0;
        for b in &self.bodies {
            ke += b.kinetic_energy();
            pe += b.potential_energy(self.settings.gravity);
        }
        if self.settings.mutual_gravity {
            let g = self.settings.gravity_constant;
            for i in 0..self.bodies.len() {
                for j in (i + 1)..self.bodies.len() {
                    let a = &self.bodies[i];
                    let b = &self.bodies[j];
                    if a.mass > 0.0 && b.mass > 0.0 {
                        let r = (b.position - a.position).norm().max(0.1);
                        pe -= g * a.mass * b.mass / r;
                    }
                }
            }
        }
        (ke, pe)
    }

    fn apply_force_fields(&mut self) {
        let g = self.settings.gravity;
        for b in &mut self.bodies {
            if b.dynamic {
                b.force += g * b.mass * b.gravity_scale;
            }
        }

        for attr in &self.attractors {
            if !attr.enabled {
                continue;
            }
            for b in &mut self.bodies {
                if b.dynamic {
                    let a = attr.acceleration_at(b.position);
                    b.force += a * b.mass;
                }
            }
        }

        if self.settings.mutual_gravity {
            let gconst = self.settings.gravity_constant;
            let n = self.bodies.len();
            for i in 0..n {
                for j in (i + 1)..n {
                    let (mi, mj, pi, pj) = {
                        let a = &self.bodies[i];
                        let b = &self.bodies[j];
                        (a.mass, b.mass, a.position, b.position)
                    };
                    if mi <= 0.0 || mj <= 0.0 {
                        continue;
                    }
                    let delta = pj - pi;
                    let r2 = delta.norm_squared().max(0.01);
                    let r = r2.sqrt();
                    let f = gconst * mi * mj / r2;
                    let n = delta / r;
                    self.bodies[i].force += n * f;
                    self.bodies[j].force -= n * f;
                }
            }
        }

        for t in &self.thrusters {
            if !t.enabled {
                continue;
            }
            let Some(&idx) = self.index.get(&t.body.0) else {
                continue;
            };
            let b = &mut self.bodies[idx];
            if !b.dynamic {
                continue;
            }
            let dir = b.rotation * t.local_direction;
            let point = b.position + b.rotation * t.local_position;
            b.apply_force_at(dir * t.force, point);
        }

        // Pointer grab tether (mass-normalised damped spring).
        if let Some(grab) = self.grab.clone() {
            if let Some(&idx) = self.index.get(&grab.body.0) {
                let b = &mut self.bodies[idx];
                if b.dynamic {
                    let anchor = b.position + b.rotation * grab.local_anchor;
                    let velocity = b.point_velocity(anchor);
                    let omega = grab.omega;
                    let force = b.mass
                        * (omega * omega * (grab.target - anchor)
                            - 2.0 * grab.zeta * omega * velocity);
                    b.apply_force_at(force, anchor);
                }
            }
        }
    }

    fn apply_springs(&mut self) {
        // Collect spring forces first (needs immutable body reads), then apply.
        struct SpringForce {
            ia: usize,
            fa: Vec3,
            pa: Vec3,
            ib: Option<usize>,
            fb: Vec3,
            pb: Vec3,
        }
        let mut forces: Vec<SpringForce> = Vec::new();

        for con in &self.constraints {
            let ConstraintKind::Spring {
                body_a,
                local_a,
                anchor_b,
                rest_length,
                stiffness,
                damping,
            } = &con.kind
            else {
                continue;
            };
            if !con.enabled {
                continue;
            }
            let Some(&ia) = self.index.get(&body_a.0) else {
                continue;
            };
            let a = &self.bodies[ia];
            let pa = a.position + a.rotation * local_a;
            let va = a.point_velocity(pa);

            let (pb, vb, ib) = match anchor_b {
                Anchor::World(p) => (*p, Vec3::zeros(), None),
                Anchor::Body { id, local } => {
                    let Some(&j) = self.index.get(&id.0) else {
                        continue;
                    };
                    let b = &self.bodies[j];
                    let pb = b.position + b.rotation * local;
                    (pb, b.point_velocity(pb), Some(j))
                }
            };

            let delta = pb - pa;
            let dist = delta.norm();
            if dist < 1e-9 {
                continue;
            }
            let n = delta / dist;
            let separating = (vb - va).dot(&n);
            let magnitude = stiffness * (dist - rest_length) + damping * separating;
            let fa = n * magnitude;
            forces.push(SpringForce {
                ia,
                fa,
                pa,
                ib,
                fb: -fa,
                pb,
            });
        }

        for sf in forces {
            self.bodies[sf.ia].apply_force_at(sf.fa, sf.pa);
            if let Some(ib) = sf.ib {
                self.bodies[ib].apply_force_at(sf.fb, sf.pb);
            }
        }
    }

    fn sample_telemetry(&mut self, dt: f64) {
        const SAMPLE_DT: f64 = 1.0 / 60.0;
        self.telemetry.sample_clock += dt;
        let mut guard = 0;
        while self.telemetry.sample_clock >= SAMPLE_DT && guard < 4 {
            self.telemetry.sample_clock -= SAMPLE_DT;
            guard += 1;
            let t = self.time;

            let (ke, pe) = self.energies();
            self.telemetry.push_global(GlobalSample {
                t,
                kinetic: ke,
                potential: pe,
                total: ke + pe,
            });

            let ids: Vec<BodyId> = self.telemetry.bodies.keys().copied().collect();
            let mut samples: Vec<(BodyId, BodySample)> = Vec::with_capacity(ids.len());
            for id in ids {
                let Some(b) = self.body(id) else { continue };
                let ke_b = b.kinetic_energy();
                let pe_b = b.potential_energy(self.settings.gravity);
                samples.push((
                    id,
                    BodySample {
                        t,
                        kinetic: ke_b,
                        potential: pe_b,
                        total: ke_b + pe_b,
                        speed: b.linvel.norm(),
                        position: arr3(b.position),
                        velocity: arr3(b.linvel),
                        momentum: arr3(b.linvel * b.mass),
                        angular_speed: b.angvel.norm(),
                    },
                ));
            }
            for (id, s) in samples {
                self.telemetry.ensure(id).push(s);
            }
        }
    }
}

fn constraint_references(c: &Constraint, id: BodyId) -> bool {
    match &c.kind {
        ConstraintKind::Spring {
            body_a, anchor_b, ..
        }
        | ConstraintKind::Rod {
            body_a, anchor_b, ..
        }
        | ConstraintKind::Hinge {
            body_a, anchor_b, ..
        } => {
            if *body_a == id {
                return true;
            }
            matches!(anchor_b, Anchor::Body { id: bid, .. } if *bid == id)
        }
    }
}
