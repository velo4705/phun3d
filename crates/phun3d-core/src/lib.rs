//! # Phun3D physics core
//!
//! Deterministic, double-precision (`f64`) multiphysics for the Phun3D
//! sandbox. All quantities use strict SI units: metres, kilograms, seconds,
//! with `g = 9.80665 m/s²`.
//!
//! ## Integration model
//!
//! The world is advanced with a fixed `1/240 s` step using a symplectic
//! (semi-implicit) Euler scheme:
//!
//! 1. accumulate forces (gravity, springs, thrusters, attractors),
//! 2. update velocities `v += f/m · dt`,
//! 3. generate contact manifolds (parry narrowphase on a spatial hash),
//! 4. solve contact + joint impulses with Baumgarte stabilisation,
//! 5. integrate positions `x += v · dt` and orientations.
//!
//! Symplectic Euler is a variational integrator for separable Lagrangians:
//! it preserves a *modified* Hamiltonian and therefore does not exhibit the
//! systematic energy drift of explicit Euler, which the telemetry graphs
//! make visible.

pub mod body;
pub mod collision;
pub mod constraint;
pub mod ids;
pub mod math;
pub mod optics;
pub mod particles;
pub mod polygon;
pub mod scene;
pub mod shape;
pub mod solver;
pub mod telemetry;
pub mod templates;
pub mod tools;
pub mod world;

pub use body::RigidBody;
pub use collision::{Contact, ContactPoint};
pub use constraint::{Anchor, Attractor, Constraint, ConstraintKind, Thruster};
pub use ids::{BodyId, ConstraintId, OpticId};
pub use math::{EARTH_GRAVITY, FIXED_DT, MAX_STEPS_PER_FRAME};
pub use optics::{LaserEmitter, LightSegment, LightTrace, OpticKind, OpticObject};
pub use particles::{FluidParticle, FluidSystem};
pub use shape::ShapeKind;
pub use telemetry::{BodySample, TelemetryBook};
pub use scene::{SceneFile, SceneLoadError};
pub use templates::TemplateKind;
pub use tools::SliceAxis;
pub use world::{GrabTether, World, WorldSettings, PALETTE};

pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
