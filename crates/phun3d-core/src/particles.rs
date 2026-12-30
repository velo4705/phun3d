//! A compact SPH (Smoothed Particle Hydrodynamics) fluid system.
//!
//! This is a deliberately small but real SPH solver:
//! * Poly6 kernel for density,
//! * Spiky gradient for pressure forces,
//! * viscosity Laplacian for the viscosity term,
//! * a spatial hash for neighbour search,
//! * collision against infinite planes, spheres and boxes.
//!
//! It is not a full two-way rigid/fluid coupling; particles collide against
//! rigid bodies but do not yet impart buoyancy forces back onto them.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::body::RigidBody;
use crate::math::{Vec3, clamp_magnitude};

/// One SPH particle.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FluidParticle {
    pub position: Vec3,
    pub velocity: Vec3,
    #[serde(skip)]
    pub density: f64,
    #[serde(skip)]
    pub pressure: f64,
}

/// A self-contained fluid volume.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FluidSystem {
    pub id: u64,
    pub name: String,
    pub particles: Vec<FluidParticle>,
    /// Particle mass (kg).
    pub particle_mass: f64,
    /// Rest density (kg/m^3).
    pub rest_density: f64,
    /// Pressure stiffness k (Pa·m^3/kg-ish tuning coefficient).
    pub stiffness: f64,
    /// Viscosity coefficient μ.
    pub viscosity: f64,
    /// Kernel smoothing radius h (m).
    pub smoothing_radius: f64,
    /// Collision / render radius of a particle (m).
    pub particle_radius: f64,
    /// Gravity multiplier for the fluid.
    pub gravity_scale: f64,
    pub color: [f32; 4],
}

impl FluidSystem {
    /// Create a rectangular block of particles on a regular lattice.
    #[allow(clippy::too_many_arguments)]
    pub fn block(
        id: u64,
        center: Vec3,
        nx: usize,
        ny: usize,
        nz: usize,
        spacing: f64,
        color: [f32; 4],
    ) -> Self {
        let mut particles = Vec::with_capacity(nx * ny * nz);
        for ix in 0..nx {
            for iy in 0..ny {
                for iz in 0..nz {
                    let p = center
                        + Vec3::new(
                            (ix as f64 - (nx - 1) as f64 * 0.5) * spacing,
                            (iy as f64 - (ny - 1) as f64 * 0.5) * spacing,
                            (iz as f64 - (nz - 1) as f64 * 0.5) * spacing,
                        );
                    particles.push(FluidParticle {
                        position: p,
                        velocity: Vec3::zeros(),
                        density: 0.0,
                        pressure: 0.0,
                    });
                }
            }
        }
        let rest_density = 1000.0; // water
        let particle_mass = rest_density * spacing.powi(3);
        Self {
            id,
            name: format!("Fluid {id}"),
            particles,
            particle_mass,
            rest_density,
            stiffness: 3.0,
            viscosity: 0.08,
            smoothing_radius: spacing * 2.0,
            particle_radius: spacing * 0.55,
            gravity_scale: 1.0,
            color,
        }
    }

    /// Advance the fluid by `dt`, colliding with the given rigid bodies.
    pub fn step(&mut self, dt: f64, gravity: Vec3, bodies: &[RigidBody]) {
        let n = self.particles.len();
        if n == 0 || dt <= 0.0 {
            return;
        }
        let h = self.smoothing_radius.max(1e-3);
        let h2 = h * h;
        let mass = self.particle_mass;

        // ---- Spatial hash -------------------------------------------------
        let cell = h;
        let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::with_capacity(n * 2);
        for (i, p) in self.particles.iter().enumerate() {
            let key = cell_key(p.position, cell);
            grid.entry(key).or_default().push(i);
        }

        // ---- Density + pressure ------------------------------------------
        // Poly6: W = 315/(64 pi h^9) (h^2 - r^2)^3
        let poly6_coef = 315.0 / (64.0 * std::f64::consts::PI * h.powi(9));
        let mut density = vec![0.0_f64; n];
        for i in 0..n {
            let pi = self.particles[i].position;
            let mut rho = 0.0;
            for j in neighbour_indices(&grid, pi, cell) {
                let r = (pi - self.particles[j].position).norm();
                if r < h {
                    let t = h2 - r * r;
                    rho += mass * poly6_coef * t * t * t;
                }
            }
            // Self contribution (r=0).
            let t = h2;
            rho += mass * poly6_coef * t * t * t;
            density[i] = rho.max(self.rest_density * 0.2);
            self.particles[i].density = density[i];
            self.particles[i].pressure =
                (self.stiffness * (density[i] - self.rest_density)).max(0.0);
        }

        // ---- Forces -------------------------------------------------------
        // Spiky gradient coefficient: -45/(pi h^6)
        let spiky_grad_coef = -45.0 / (std::f64::consts::PI * h.powi(6));
        // Viscosity laplacian coefficient: 45/(pi h^6)
        let visc_lap_coef = 45.0 / (std::f64::consts::PI * h.powi(6));
        let mut accel = vec![Vec3::zeros(); n];

        for i in 0..n {
            let pi = self.particles[i].position;
            let vi = self.particles[i].velocity;
            let rho_i = density[i];
            let p_i = self.particles[i].pressure;
            let mut a_p = Vec3::zeros();
            let mut a_v = Vec3::zeros();

            for j in neighbour_indices(&grid, pi, cell) {
                if i == j {
                    continue;
                }
                let pj = self.particles[j].position;
                let r_vec = pi - pj;
                let r = r_vec.norm();
                if r >= h || r < 1e-6 {
                    continue;
                }
                let dir = r_vec / r;
                let rho_j = density[j];
                let p_j = self.particles[j].pressure;

                // Pressure acceleration:
                // -sum m_j (p_i/rho_i^2 + p_j/rho_j^2) grad W
                let grad = spiky_grad_coef * (h - r) * (h - r) * dir;
                a_p -= mass * (p_i / (rho_i * rho_i) + p_j / (rho_j * rho_j)) * grad;

                // Viscosity acceleration:
                // mu sum m_j (v_j - v_i)/rho_j * laplacian W / rho_i
                let lap = visc_lap_coef * (h - r);
                let dv = self.particles[j].velocity - vi;
                a_v += self.viscosity * mass * dv / rho_j * lap;
            }
            a_v /= rho_i;

            accel[i] = a_p + a_v + gravity * self.gravity_scale;
            accel[i] = clamp_magnitude(accel[i], 200.0);
        }

        // ---- Integrate + collide -----------------------------------------
        let pr = self.particle_radius;
        for i in 0..n {
            let p = &mut self.particles[i];
            p.velocity += accel[i] * dt;
            p.velocity = clamp_magnitude(p.velocity, 60.0);
            p.position += p.velocity * dt;
            collide_particle(p, pr, bodies);
        }
    }
}

fn cell_key(p: Vec3, cell: f64) -> (i64, i64, i64) {
    (
        (p.x / cell).floor() as i64,
        (p.y / cell).floor() as i64,
        (p.z / cell).floor() as i64,
    )
}

/// Iterate over particle indices in the 3x3x3 cells around `p`.
fn neighbour_indices<'a>(
    grid: &'a HashMap<(i64, i64, i64), Vec<usize>>,
    p: Vec3,
    cell: f64,
) -> impl Iterator<Item = usize> + 'a {
    let (cx, cy, cz) = cell_key(p, cell);
    let mut out = Vec::new();
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if let Some(v) = grid.get(&(cx + dx, cy + dy, cz + dz)) {
                    out.extend_from_slice(v);
                }
            }
        }
    }
    out.into_iter()
}

/// Resolve a particle against all plane/sphere/box bodies.
fn collide_particle(p: &mut FluidParticle, radius: f64, bodies: &[RigidBody]) {
    for b in bodies {
        if !b.shape.is_plane() && !b.dynamic && b.mass > 0.0 {
            // static finite bodies still collide; fall through to shape match
        }
        match &b.shape {
            crate::shape::ShapeKind::Plane { normal } => {
                let n = if normal.norm_squared() < 1e-12 {
                    Vec3::y()
                } else {
                    normal.normalize()
                };
                // Plane passes through b.position with normal n (solid side -n).
                let s = n.dot(&(p.position - b.position));
                if s < radius {
                    p.position += n * (radius - s);
                    let vn = p.velocity.dot(&n);
                    if vn < 0.0 {
                        p.velocity -= n * vn * 1.1; // reflect + slight bounce
                        p.velocity *= 0.98;
                    }
                }
            }
            crate::shape::ShapeKind::Sphere { radius: br } => {
                let d = p.position - b.position;
                let min_d = br + radius;
                let dist = d.norm();
                if dist < min_d && dist > 1e-8 {
                    let n = d / dist;
                    p.position = b.position + n * min_d;
                    let vn = p.velocity.dot(&n);
                    if vn < 0.0 {
                        p.velocity -= n * vn * 1.2;
                    }
                }
            }
            crate::shape::ShapeKind::Box { hx, hy, hz } => {
                let (hx, hy, hz) = (*hx, *hy, *hz);
                // Oriented-box closest point in local space.
                let inv_rot = b.rotation.inverse();
                let local = inv_rot * (p.position - b.position);
                let q = Vec3::new(
                    local.x.clamp(-hx, hx),
                    local.y.clamp(-hy, hy),
                    local.z.clamp(-hz, hz),
                );
                let delta = local - q;
                let dist = delta.norm();
                if dist < radius {
                    let n_local = if dist > 1e-8 {
                        delta / dist
                    } else {
                        // Particle centre inside the box: push out along min axis.
                        let axes = [
                            (hx - local.x.abs(), Vec3::x()),
                            (hy - local.y.abs(), Vec3::y()),
                            (hz - local.z.abs(), Vec3::z()),
                        ];
                        let (_, axis) = axes
                            .into_iter()
                            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                            .unwrap_or((0.0, Vec3::y()));
                        let sign = if local.dot(&axis) >= 0.0 { 1.0 } else { -1.0 };
                        axis * sign
                    };
                    let n_world = b.rotation * n_local;
                    let push = radius - dist;
                    p.position += n_world * push.max(radius * 0.5);
                    let vn = p.velocity.dot(&n_world);
                    if vn < 0.0 {
                        p.velocity -= n_world * vn * 1.2;
                    }
                }
            }
            _ => {
                // Conservative world-AABB fallback for other shapes.
                let he = b.shape.local_half_extents();
                let q = Vec3::new(
                    p.position.x.clamp(b.position.x - he.x, b.position.x + he.x),
                    p.position.y.clamp(b.position.y - he.y, b.position.y + he.y),
                    p.position.z.clamp(b.position.z - he.z, b.position.z + he.z),
                );
                let d = p.position - q;
                let dist = d.norm();
                if dist < radius && dist > 1e-8 {
                    let n = d / dist;
                    p.position = q + n * radius;
                    let vn = p.velocity.dot(&n);
                    if vn < 0.0 {
                        p.velocity -= n * vn * 1.2;
                    }
                }
            }
        }
    }
}
