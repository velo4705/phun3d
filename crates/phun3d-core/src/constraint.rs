//! Mechanical constraints and force elements.
//!
//! * [`Spring`] is a force-based Hooke + damping element.
//! * [`Rod`] is a stiff bilateral distance constraint solved with impulses.
//! * [`Hinge`] is a ball-socket anchor with an optional motorised axle.
//! * [`Thruster`] applies a force at an offset point.
//! * [`Attractor`] is a point gravity / magnetic-style force field.

use serde::{Deserialize, Serialize};

use crate::ids::{BodyId, ConstraintId};
use crate::math::Vec3;

/// One end of a constraint: a point on a body, or a fixed world point.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Anchor {
    /// Point in a body's local frame.
    Body { id: BodyId, local: Vec3 },
    /// Fixed point in the world.
    World(Vec3),
}

impl Anchor {
    pub fn world_point(&self, body_pos: Vec3, body_rot: &crate::math::Quat) -> Vec3 {
        match self {
            Anchor::Body { local, .. } => body_pos + body_rot * local,
            Anchor::World(p) => *p,
        }
    }
}

/// Constraint definition.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ConstraintKind {
    /// Damped Hooke spring between two anchors.
    Spring {
        body_a: BodyId,
        local_a: Vec3,
        anchor_b: Anchor,
        rest_length: f64,
        /// Spring stiffness k (N/m).
        stiffness: f64,
        /// Velocity damping c (N·s/m).
        damping: f64,
    },
    /// Rigid distance rod between two anchors.
    Rod {
        body_a: BodyId,
        local_a: Vec3,
        anchor_b: Anchor,
        length: f64,
        /// Baumgarte position-correction fraction.
        beta: f64,
    },
    /// Ball-socket hinge at two coincident anchors, with optional axle motor.
    Hinge {
        body_a: BodyId,
        local_a: Vec3,
        anchor_b: Anchor,
        /// Axle direction in body A local frame.
        axis_a: Vec3,
        motor_enabled: bool,
        /// Target axle angular velocity (rad/s).
        motor_speed: f64,
        /// Maximum motor torque (N m).
        motor_max_torque: f64,
    },
}

/// A named constraint with an identifier and enabled flag.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Constraint {
    pub id: ConstraintId,
    pub name: String,
    pub kind: ConstraintKind,
    pub enabled: bool,
}

impl Constraint {
    pub fn new(id: ConstraintId, name: impl Into<String>, kind: ConstraintKind) -> Self {
        Self {
            id,
            name: name.into(),
            kind,
            enabled: true,
        }
    }
}

/// A thruster mounted at an offset on a body.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Thruster {
    pub id: u64,
    pub name: String,
    pub body: BodyId,
    /// Application point in body-local coordinates.
    pub local_position: Vec3,
    /// Force direction in body-local coordinates.
    pub local_direction: Vec3,
    /// Force magnitude (N).
    pub force: f64,
    pub enabled: bool,
}

impl Thruster {
    pub fn new(id: u64, body: BodyId, local_position: Vec3, local_direction: Vec3, force: f64) -> Self {
        Self {
            id,
            name: format!("Thruster {id}"),
            body,
            local_position,
            local_direction,
            force,
            enabled: true,
        }
    }
}

/// A point attractor producing an inverse-square or constant acceleration.
///
/// This models both gravitational wells and magnetic attraction.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attractor {
    pub id: u64,
    pub name: String,
    pub position: Vec3,
    /// Acceleration coefficient. For inverse-square fields this is `μ`
    /// (m^3/s^2); for constant fields it is an acceleration (m/s^2).
    pub strength: f64,
    pub inverse_square: bool,
    /// Softening length preventing singularities (m).
    pub softening: f64,
    pub enabled: bool,
    /// Optional colour for editor visualisation.
    pub color: [f32; 3],
}

impl Attractor {
    pub fn new(id: u64, position: Vec3, strength: f64) -> Self {
        Self {
            id,
            name: format!("Attractor {id}"),
            position,
            strength,
            inverse_square: true,
            softening: 0.4,
            enabled: true,
            color: [0.7, 0.4, 1.0],
        }
    }

    /// Acceleration at a world point (m/s^2).
    pub fn acceleration_at(&self, point: Vec3) -> Vec3 {
        let to = self.position - point;
        let r2 = to.norm_squared() + self.softening * self.softening;
        if r2 < 1e-12 {
            return Vec3::zeros();
        }
        let r = r2.sqrt();
        let dir = to / r;
        let mag = if self.inverse_square {
            self.strength / r2
        } else {
            self.strength
        };
        dir * mag
    }
}
