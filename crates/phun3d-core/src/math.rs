//! Shared math types, SI constants and small deterministic helpers.
//!
//! The physics core is entirely `f64`. Conversion to `f32` happens only in
//! the rendering crate when data is uploaded to GPU buffers.

pub use nalgebra::{
    Isometry3, Matrix3, Matrix4, Point3, Quaternion, Rotation3, Translation3, Unit,
    UnitQuaternion, Vector3, Vector4,
};

/// 3D vector in metres / metres-per-second / newtons depending on context.
pub type Vec3 = Vector3<f64>;
/// 3D point in metres.
pub type Pt3 = Point3<f64>;
/// 3x3 matrix (inertia tensors).
pub type Mat3 = Matrix3<f64>;
/// Unit quaternion orientation.
pub type Quat = UnitQuaternion<f64>;
/// Rigid transform (translation + rotation).
pub type Iso3 = Isometry3<f64>;

/// Standard gravity at Earth's surface, m/s^2 (SI definition).
pub const EARTH_GRAVITY: f64 = 9.80665;

/// Fixed physics sub-step: 240 Hz.
///
/// The simulation is advanced in fixed increments so behaviour is
/// independent of display refresh rate and frame hitches.
pub const FIXED_DT: f64 = 1.0 / 240.0;

/// Maximum number of fixed steps the accumulator may run per rendered frame.
/// Prevents the "spiral of death" after a long stall.
pub const MAX_STEPS_PER_FRAME: u32 = 16;

/// Linear speed clamp used only as a numerical safety net (m/s).
pub const MAX_LINEAR_SPEED: f64 = 500.0;
/// Angular speed clamp used only as a numerical safety net (rad/s).
pub const MAX_ANGULAR_SPEED: f64 = 100.0;

/// Build an isometry from a world position (of the body origin) and orientation.
#[inline]
pub fn isometry_at(position: Vec3, rotation: Quat) -> Iso3 {
    Iso3::from_parts(Translation3::from(position), rotation)
}

/// Rotate `v` by `q`.
#[inline]
pub fn rotate(q: &Quat, v: Vec3) -> Vec3 {
    q * v
}

/// Construct a quaternion from intrinsic XYZ Euler angles (radians).
#[inline]
pub fn euler(rx: f64, ry: f64, rz: f64) -> Quat {
    Quat::from_euler_angles(rx, ry, rz)
}

/// Deterministic, allocation-free pseudo-random generator (splitmix64).
///
/// Used for scene jitter and fluid initialisation so that scenes are fully
/// reproducible without depending on `rand`.
#[derive(Clone, Debug)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed.wrapping_add(0x9E3779B97F4A7C15),
        }
    }

    /// Uniform `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    /// Uniform float in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }

    /// Uniform float in `[lo, hi)`.
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next_f64()
    }
}

/// Return `true` when every component is finite.
#[inline]
pub fn finite_v3(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// Clamp a vector's magnitude to `max_len`.
pub fn clamp_magnitude(v: Vec3, max_len: f64) -> Vec3 {
    let l2 = v.norm_squared();
    if l2 > max_len * max_len && l2 > 0.0 {
        v * (max_len / l2.sqrt())
    } else {
        v
    }
}

/// Smallest angle (radians) between two vectors.
pub fn angle_between(a: Vec3, b: Vec3) -> f64 {
    let na = a.norm();
    let nb = b.norm();
    if na < 1e-12 || nb < 1e-12 {
        return 0.0;
    }
    let c = (a.dot(&b) / (na * nb)).clamp(-1.0, 1.0);
    c.acos()
}
