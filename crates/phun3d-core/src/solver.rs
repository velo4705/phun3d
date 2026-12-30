//! Sequential-impulse constraint solver.
//!
//! Contacts use a normal impulse with Baumgarte position stabilisation and a
//! Coulomb friction cone. Rods are bilateral distance constraints; hinges
//! are 3-axis ball-socket constraints with an optional motor. All impulses
//! are applied through [`RigidBody::apply_impulse_at`], so static bodies
//! (inverse mass/inertia zero) naturally act as immovable anchors.

use std::collections::HashMap;

use crate::body::RigidBody;
use crate::collision::Contact;
use crate::constraint::{Constraint, ConstraintKind};
use crate::math::Vec3;

const BAUMGARTE: f64 = 0.18;
const SLOP: f64 = 0.002;
const RESTITUTION_VELOCITY_THRESHOLD: f64 = 0.8;

#[derive(Clone, Copy)]
struct SolverPoint {
    ra: Vec3,
    rb: Vec3,
    bias: f64,
    restitution: f64,
    acc_n: f64,
    acc_t1: f64,
    acc_t2: f64,
}

struct SolverContact {
    ia: usize,
    ib: usize,
    normal: Vec3,
    friction: f64,
    points: Vec<SolverPoint>,
}

/// Solve all contacts and joints for one fixed step.
pub fn solve_world(
    bodies: &mut [RigidBody],
    constraints: &[Constraint],
    index: &HashMap<u64, usize>,
    contacts: &[Contact],
    dt: f64,
    iterations: u32,
) {
    let mut sc = build_contacts(bodies, contacts, index, dt);

    for _ in 0..iterations.max(1) {
        solve_joints(bodies, constraints, index, dt);
        for c in &mut sc {
            solve_contact(bodies, c, dt);
        }
    }
}

fn body_index(index: &HashMap<u64, usize>, id: crate::ids::BodyId) -> Option<usize> {
    index.get(&id.0).copied()
}

fn build_contacts(
    bodies: &[RigidBody],
    contacts: &[Contact],
    index: &HashMap<u64, usize>,
    dt: f64,
) -> Vec<SolverContact> {
    let mut out = Vec::with_capacity(contacts.len());
    for c in contacts {
        let (Some(&ia), Some(&ib)) = (index.get(&c.a.0), index.get(&c.b.0)) else {
            continue;
        };
        let normal = c.normal;
        let mut points = Vec::with_capacity(c.points.len());
        for p in &c.points {
            let va = point_velocity(bodies[ia].linvel, bodies[ia].angvel, p.ra);
            let vb = point_velocity(bodies[ib].linvel, bodies[ib].angvel, p.rb);
            let vn_pre = (vb - va).dot(&normal);
            let restitution = if vn_pre < -RESTITUTION_VELOCITY_THRESHOLD {
                -c.restitution * vn_pre
            } else {
                0.0
            };
            let bias = BAUMGARTE / dt * (p.depth - SLOP).max(0.0);
            points.push(SolverPoint {
                ra: p.ra,
                rb: p.rb,
                bias,
                restitution,
                acc_n: 0.0,
                acc_t1: 0.0,
                acc_t2: 0.0,
            });
        }
        out.push(SolverContact {
            ia,
            ib,
            normal,
            friction: c.friction,
            points,
        });
    }
    out
}

#[inline]
fn point_velocity(v: Vec3, w: Vec3, r: Vec3) -> Vec3 {
    v + w.cross(&r)
}

/// Effective inverse mass along direction `d` at the given lever arms.
fn effective_mass(bodies: &[RigidBody], ia: usize, ib: usize, ra: Vec3, rb: Vec3, d: Vec3) -> f64 {
    let a = &bodies[ia];
    let b = &bodies[ib];
    let mut k = a.inv_mass + b.inv_mass;
    let raxd = ra.cross(&d);
    k += raxd.dot(&(a.world_inv_inertia() * raxd));
    let rbxd = rb.cross(&d);
    k += rbxd.dot(&(b.world_inv_inertia() * rbxd));
    k
}

fn solve_contact(bodies: &mut [RigidBody], c: &mut SolverContact, _dt: f64) {
    let n = c.normal;

    for p in &mut c.points {
        // ---- Normal impulse ----------------------------------------------
        let vn = {
            let va = point_velocity(bodies[c.ia].linvel, bodies[c.ia].angvel, p.ra);
            let vb = point_velocity(bodies[c.ib].linvel, bodies[c.ib].angvel, p.rb);
            (vb - va).dot(&n)
        };
        let kn = effective_mass(bodies, c.ia, c.ib, p.ra, p.rb, n);
        if kn > 1e-12 {
            let target = p.bias + p.restitution;
            let lambda = (target - vn) / kn;
            let new_acc = (p.acc_n + lambda).max(0.0);
            let delta = new_acc - p.acc_n;
            p.acc_n = new_acc;
            if delta.abs() > 0.0 {
                apply_pair_impulse(bodies, c.ia, c.ib, p.ra, p.rb, n * delta);
            }
        }

        // ---- Friction impulses (Coulomb cone) ----------------------------
        let (t1, t2) = tangent_basis(n);
        for (t, acc) in [(t1, &mut p.acc_t1), (t2, &mut p.acc_t2)] {
            let vt = {
                let va = point_velocity(bodies[c.ia].linvel, bodies[c.ia].angvel, p.ra);
                let vb = point_velocity(bodies[c.ib].linvel, bodies[c.ib].angvel, p.rb);
                (vb - va).dot(&t)
            };
            let kt = effective_mass(bodies, c.ia, c.ib, p.ra, p.rb, t);
            if kt > 1e-12 {
                let lambda = -vt / kt;
                let max_friction = c.friction * p.acc_n;
                let new_acc = (*acc + lambda).clamp(-max_friction, max_friction);
                let delta = new_acc - *acc;
                *acc = new_acc;
                if delta.abs() > 0.0 {
                    apply_pair_impulse(bodies, c.ia, c.ib, p.ra, p.rb, t * delta);
                }
            }
        }
    }
}

/// Apply `j` to B and `-j` to A at the contact lever arms.
fn apply_pair_impulse(
    bodies: &mut [RigidBody],
    ia: usize,
    ib: usize,
    ra: Vec3,
    rb: Vec3,
    j: Vec3,
) {
    let pa = bodies[ia].position + ra;
    let pb = bodies[ib].position + rb;
    if ia == ib {
        return;
    }
    if ia < ib {
        let (left, right) = bodies.split_at_mut(ib);
        left[ia].apply_impulse_at(-j, pa);
        right[0].apply_impulse_at(j, pb);
    } else {
        let (left, right) = bodies.split_at_mut(ia);
        right[0].apply_impulse_at(-j, pa);
        left[ib].apply_impulse_at(j, pb);
    }
}

fn tangent_basis(n: Vec3) -> (Vec3, Vec3) {
    let reference = if n.y.abs() < 0.9 { Vec3::y() } else { Vec3::x() };
    let t1 = n.cross(&reference).normalize();
    let t2 = n.cross(&t1).normalize();
    (t1, t2)
}

// ---------------------------------------------------------------------------
// Joints
// ---------------------------------------------------------------------------

fn solve_joints(
    bodies: &mut [RigidBody],
    constraints: &[Constraint],
    index: &HashMap<u64, usize>,
    dt: f64,
) {
    for con in constraints {
        if !con.enabled {
            continue;
        }
        match &con.kind {
            ConstraintKind::Rod {
                body_a,
                local_a,
                anchor_b,
                length,
                beta,
            } => solve_rod(bodies, index, *body_a, *local_a, anchor_b, *length, *beta, dt),
            ConstraintKind::Hinge {
                body_a,
                local_a,
                anchor_b,
                axis_a,
                motor_enabled,
                motor_speed,
                motor_max_torque,
            } => solve_hinge(
                bodies,
                index,
                *body_a,
                *local_a,
                anchor_b,
                *axis_a,
                *motor_enabled,
                *motor_speed,
                *motor_max_torque,
                dt,
            ),
            // Springs are force-based and applied before integration.
            ConstraintKind::Spring { .. } => {}
        }
    }
}

/// Resolve an anchor to a world point plus optional body index/local lever.
fn resolve_anchor(
    bodies: &[RigidBody],
    index: &HashMap<u64, usize>,
    anchor: &crate::constraint::Anchor,
) -> Option<(Vec3, Option<(usize, Vec3)>)> {
    match anchor {
        crate::constraint::Anchor::World(p) => Some((*p, None)),
        crate::constraint::Anchor::Body { id, local } => {
            let i = body_index(index, *id)?;
            let b = &bodies[i];
            let world = b.position + b.rotation * local;
            Some((world, Some((i, *local))))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn solve_rod(
    bodies: &mut [RigidBody],
    index: &HashMap<u64, usize>,
    id_a: crate::ids::BodyId,
    local_a: Vec3,
    anchor_b: &crate::constraint::Anchor,
    length: f64,
    beta: f64,
    dt: f64,
) {
    let Some(ia) = body_index(index, id_a) else {
        return;
    };
    let pa = bodies[ia].position + bodies[ia].rotation * local_a;
    let Some((pb, b_ref)) = resolve_anchor(bodies, index, anchor_b) else {
        return;
    };
    let ra = pa - bodies[ia].position;
    let delta = pb - pa;
    let dist = delta.norm();
    if dist < 1e-9 {
        return;
    }
    let n = delta / dist;
    let rb = match b_ref {
        Some((ib, local_b)) => {
            let wb = bodies[ib].position + bodies[ib].rotation * local_b;
            wb - bodies[ib].position
        }
        None => Vec3::zeros(),
    };
    let ib = b_ref.map(|(i, _)| i).unwrap_or(ia);

    let va = point_velocity(bodies[ia].linvel, bodies[ia].angvel, ra);
    let vb = if let Some((j, _)) = b_ref {
        point_velocity(bodies[j].linvel, bodies[j].angvel, rb)
    } else {
        Vec3::zeros()
    };
    let vn = (vb - va).dot(&n);
    let c_error = dist - length;
    let bias = beta / dt * c_error;
    let k = if b_ref.is_some() {
        effective_mass(bodies, ia, ib, ra, rb, n)
    } else {
        let mut k = bodies[ia].inv_mass;
        let raxn = ra.cross(&n);
        k += raxn.dot(&(bodies[ia].world_inv_inertia() * raxn));
        k
    };
    if k <= 1e-12 {
        return;
    }
    let lambda = -(vn + bias) / k;
    if b_ref.is_some() {
        apply_pair_impulse(bodies, ia, ib, ra, rb, n * lambda);
    } else {
        bodies[ia].apply_impulse_at(-n * lambda, pa);
    }
}

#[allow(clippy::too_many_arguments)]
fn solve_hinge(
    bodies: &mut [RigidBody],
    index: &HashMap<u64, usize>,
    id_a: crate::ids::BodyId,
    local_a: Vec3,
    anchor_b: &crate::constraint::Anchor,
    axis_a: Vec3,
    motor_enabled: bool,
    motor_speed: f64,
    motor_max_torque: f64,
    dt: f64,
) {
    let Some(ia) = body_index(index, id_a) else {
        return;
    };
    let pa = bodies[ia].position + bodies[ia].rotation * local_a;
    let Some((pb, b_ref)) = resolve_anchor(bodies, index, anchor_b) else {
        return;
    };
    let ra = pa - bodies[ia].position;
    let rb = match b_ref {
        Some((ib, local_b)) => {
            let wb = bodies[ib].position + bodies[ib].rotation * local_b;
            wb - bodies[ib].position
        }
        None => Vec3::zeros(),
    };

    // Ball-socket: drive the three axis components of anchor velocity error.
    let pos_error = pb - pa;
    for axis in [Vec3::x(), Vec3::y(), Vec3::z()] {
        let va = point_velocity(bodies[ia].linvel, bodies[ia].angvel, ra);
        let vb = if let Some((j, _)) = b_ref {
            point_velocity(bodies[j].linvel, bodies[j].angvel, rb)
        } else {
            Vec3::zeros()
        };
        let vn = (vb - va).dot(&axis);
        let bias = BAUMGARTE / dt * pos_error.dot(&axis);
        let k = if let Some((ib, _)) = b_ref {
            effective_mass(bodies, ia, ib, ra, rb, axis)
        } else {
            let mut k = bodies[ia].inv_mass;
            let rax = ra.cross(&axis);
            k += rax.dot(&(bodies[ia].world_inv_inertia() * rax));
            k
        };
        if k > 1e-12 {
            let lambda = -(vn + bias) / k;
            if let Some((ib, _)) = b_ref {
                apply_pair_impulse(bodies, ia, ib, ra, rb, axis * lambda);
            } else {
                bodies[ia].apply_impulse_at(-axis * lambda, pa);
            }
        }
    }

    // Motor around the hinge axis.
    if motor_enabled && motor_max_torque > 0.0 {
        let axis = (bodies[ia].rotation * axis_a)
            .try_normalize(1e-9)
            .unwrap_or(Vec3::y());
        let inv_ia_axis = {
            let wi = bodies[ia].world_inv_inertia();
            axis.dot(&(wi * axis))
        };
        if let Some((ib, _)) = b_ref {
            let rel = (bodies[ib].angvel - bodies[ia].angvel).dot(&axis);
            let inv_ib_axis = axis.dot(&(bodies[ib].world_inv_inertia() * axis));
            let k = inv_ia_axis + inv_ib_axis;
            if k > 1e-12 {
                let error = motor_speed - rel;
                let max_j = motor_max_torque * dt;
                let j = (error / k).clamp(-max_j, max_j);
                // Equal and opposite angular impulses.
                bodies[ia].angvel -= bodies[ia].world_inv_inertia() * (axis * j);
                bodies[ib].angvel += bodies[ib].world_inv_inertia() * (axis * j);
            }
        } else if inv_ia_axis > 1e-12 {
            let rel = bodies[ia].angvel.dot(&axis);
            let error = motor_speed - rel;
            let max_j = motor_max_torque * dt;
            let j = (error / inv_ia_axis).clamp(-max_j, max_j);
            bodies[ia].angvel += bodies[ia].world_inv_inertia() * (axis * j);
        }
    }
}
