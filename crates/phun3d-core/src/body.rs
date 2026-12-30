//! Rigid body state, mass properties and point-wise force/impulse helpers.

use serde::{Deserialize, Serialize};

use parry3d_f64::shape::SharedShape;

use crate::ids::BodyId;
use crate::math::{Iso3, Mat3, Quat, Translation3, Vec3};
use crate::shape::ShapeKind;

/// A rigid body (dynamic or static) in the simulation.
///
/// `position` is the world-space centre of mass, **not** necessarily the
/// shape origin: custom compounds (gears, brushes, extrusions) can have a
/// non-zero local centre of mass, tracked by [`RigidBody::local_com`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RigidBody {
    pub id: BodyId,
    pub name: String,
    pub shape: ShapeKind,

    /// Parry collision shape. Rebuilt after deserialization or shape edits.
    #[serde(skip)]
    pub collider: Option<SharedShape>,

    /// World centre-of-mass position (m).
    pub position: Vec3,
    /// World orientation.
    pub rotation: Quat,
    /// Linear velocity of the COM (m/s).
    pub linvel: Vec3,
    /// Angular velocity in world frame (rad/s).
    pub angvel: Vec3,

    pub mass: f64,
    pub inv_mass: f64,
    /// Centre of mass in shape-local coordinates.
    pub local_com: Vec3,
    /// Local-frame inertia tensor (kg m^2).
    pub inertia_local: Mat3,
    /// Inverse local-frame inertia tensor.
    pub inv_inertia_local: Mat3,

    /// Bounciness in `[0, 1]`.
    pub restitution: f64,
    /// Coulomb friction coefficient.
    pub friction: f64,
    /// Density used to derive mass (kg/m^3).
    pub density: f64,
    /// RGBA colour used by the renderer.
    pub color: [f32; 4],

    /// Static bodies have infinite mass and never integrate.
    pub dynamic: bool,
    /// Multiplier on world gravity (0 = weightless).
    pub gravity_scale: f64,
    /// Exponential linear damping coefficient (1/s).
    pub lin_damping: f64,
    /// Exponential angular damping coefficient (1/s).
    pub ang_damping: f64,

    /// Accumulated world-space force about the COM (N). Cleared each step.
    #[serde(skip)]
    pub force: Vec3,
    /// Accumulated world-space torque about the COM (N m). Cleared each step.
    #[serde(skip)]
    pub torque: Vec3,

    /// Number of contact points in the latest step (for UI/debug).
    #[serde(skip)]
    pub contact_count: u32,
}

impl RigidBody {
    /// Create a body and derive mass/inertia from its shape and density.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: BodyId,
        name: impl Into<String>,
        shape: ShapeKind,
        position: Vec3,
        rotation: Quat,
        density: f64,
        color: [f32; 4],
        dynamic: bool,
    ) -> Self {
        let collider = shape.build_parry();
        let (mass, inv_mass, local_com, inertia_local, inv_inertia_local) =
            if dynamic && !shape.is_plane() && density > 0.0 {
                let mp = collider.mass_properties(density);
                let inertia = mp.reconstruct_inertia_matrix();
                let inv_inertia = mp.reconstruct_inverse_inertia_matrix();
                (
                    mp.mass(),
                    mp.inv_mass,
                    mp.local_com.coords,
                    inertia,
                    inv_inertia,
                )
            } else {
                (0.0, 0.0, Vec3::zeros(), Mat3::zeros(), Mat3::zeros())
            };

        Self {
            id,
            name: name.into(),
            shape,
            collider: Some(collider),
            position,
            rotation,
            linvel: Vec3::zeros(),
            angvel: Vec3::zeros(),
            mass,
            inv_mass,
            local_com,
            inertia_local,
            inv_inertia_local,
            restitution: 0.25,
            friction: 0.6,
            density,
            color,
            dynamic,
            gravity_scale: 1.0,
            lin_damping: 0.01,
            ang_damping: 0.05,
            force: Vec3::zeros(),
            torque: Vec3::zeros(),
            contact_count: 0,
        }
    }

    /// Rebuild the parry collider from the current [`ShapeKind`].
    pub fn rebuild_collider(&mut self) {
        self.collider = Some(self.shape.build_parry());
    }

    /// Replace the shape and recompute mass properties (same density).
    pub fn set_shape(&mut self, shape: ShapeKind) {
        self.shape = shape;
        self.rebuild_collider();
        if self.dynamic && !self.shape.is_plane() && self.density > 0.0 {
            if let Some(c) = &self.collider {
                let mp = c.mass_properties(self.density);
                self.mass = mp.mass();
                self.inv_mass = mp.inv_mass;
                self.local_com = mp.local_com.coords;
                self.inertia_local = mp.reconstruct_inertia_matrix();
                self.inv_inertia_local = mp.reconstruct_inverse_inertia_matrix();
            }
        }
    }

    /// Override the total mass while preserving the shape-relative inertia
    /// distribution (inertia scales linearly with mass).
    pub fn set_mass(&mut self, new_mass: f64) {
        if !self.dynamic || self.mass <= 0.0 || !new_mass.is_finite() || new_mass <= 0.0 {
            return;
        }
        let ratio = new_mass / self.mass;
        self.inertia_local *= ratio;
        self.inv_inertia_local *= 1.0 / ratio;
        self.mass = new_mass;
        self.inv_mass = 1.0 / new_mass;
    }

    /// World-space inverse inertia tensor: `R I^-1 R^T`.
    pub fn world_inv_inertia(&self) -> Mat3 {
        let rot = self.rotation.to_rotation_matrix();
        let r = rot.matrix();
        r * self.inv_inertia_local * r.transpose()
    }

    /// Isometry placing the shape origin in the world.
    ///
    /// Since `position` is the COM, the shape origin is shifted by
    /// `-R * local_com`.
    pub fn shape_isometry(&self) -> Iso3 {
        let origin = self.position - self.rotation * self.local_com;
        Iso3::from_parts(Translation3::from(origin), self.rotation)
    }

    /// Velocity of a world-space point attached to the body:
    /// `v + ω × (p - x_com)`.
    pub fn point_velocity(&self, world_point: Vec3) -> Vec3 {
        self.linvel + self.angvel.cross(&(world_point - self.position))
    }

    /// Apply an impulse at a world point, updating linear and angular velocity.
    pub fn apply_impulse_at(&mut self, impulse: Vec3, point: Vec3) {
        if !self.dynamic {
            return;
        }
        self.linvel += impulse * self.inv_mass;
        let lever = point - self.position;
        let angular_impulse = lever.cross(&impulse);
        self.angvel += self.world_inv_inertia() * angular_impulse;
    }

    /// Accumulate a force at a world point (force + resulting torque).
    pub fn apply_force_at(&mut self, force: Vec3, point: Vec3) {
        if !self.dynamic {
            return;
        }
        self.force += force;
        self.torque += (point - self.position).cross(&force);
    }

    /// Translational + rotational kinetic energy (J).
    pub fn kinetic_energy(&self) -> f64 {
        if !self.dynamic {
            return 0.0;
        }
        let lin = 0.5 * self.mass * self.linvel.norm_squared();
        let w_local = self.rotation.inverse() * self.angvel;
        let rot = 0.5 * w_local.dot(&(self.inertia_local * w_local));
        lin + rot
    }

    /// Uniform-field gravitational potential energy `U = -m g·x` (J).
    pub fn potential_energy(&self, gravity: Vec3) -> f64 {
        if !self.dynamic {
            return 0.0;
        }
        -self.mass * gravity.dot(&self.position)
    }

    /// Apply a small positional/velocity safety sanitisation.
    pub fn sanitize(&mut self) {
        if !crate::math::finite_v3(self.position) {
            self.position = Vec3::zeros();
            self.linvel = Vec3::zeros();
        }
        if !crate::math::finite_v3(self.linvel) {
            self.linvel = Vec3::zeros();
        }
        if !crate::math::finite_v3(self.angvel) {
            self.angvel = Vec3::zeros();
        }
        self.linvel = crate::math::clamp_magnitude(self.linvel, crate::math::MAX_LINEAR_SPEED);
        self.angvel = crate::math::clamp_magnitude(self.angvel, crate::math::MAX_ANGULAR_SPEED);
    }
}
