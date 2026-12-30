//! Phun3D physics core.
//!
//! All simulation state uses double precision (`f64`) and strict SI units:
//! `1.0` length unit = 1 metre, mass in kilograms, time in seconds.
//!
//! The core is intentionally independent of rendering and UI crates so the
//! simulation can be unit tested headlessly and reused on every platform.

pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
