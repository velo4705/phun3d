//! Time-series telemetry for live plots and energy verification.
//!
//! The world samples selected quantities at a fixed 60 Hz regardless of the
//! 240 Hz physics step, keeping plot memory bounded.

use std::collections::{HashMap, VecDeque};

use serde::{Deserialize, Serialize};

use crate::ids::BodyId;
use crate::math::Vec3;

/// One sample of a body's state.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct BodySample {
    pub t: f64,
    pub kinetic: f64,
    pub potential: f64,
    pub total: f64,
    pub speed: f64,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub momentum: [f64; 3],
    pub angular_speed: f64,
}

/// One sample of whole-world energy.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub struct GlobalSample {
    pub t: f64,
    pub kinetic: f64,
    pub potential: f64,
    pub total: f64,
}

/// Ring buffer of samples for one body.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BodyTelemetry {
    pub body: BodyId,
    pub samples: VecDeque<BodySample>,
}

impl BodyTelemetry {
    pub fn new(body: BodyId) -> Self {
        Self {
            body,
            samples: VecDeque::with_capacity(MAX_SAMPLES),
        }
    }

    pub fn push(&mut self, s: BodySample) {
        if self.samples.len() >= MAX_SAMPLES {
            self.samples.pop_front();
        }
        self.samples.push_back(s);
    }
}

/// Maximum retained samples (~20 s at 60 Hz).
pub const MAX_SAMPLES: usize = 1200;

/// Telemetry book keyed by body id.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TelemetryBook {
    pub bodies: HashMap<BodyId, BodyTelemetry>,
    pub global: VecDeque<GlobalSample>,
    /// Accumulator for the 60 Hz sampling clock.
    #[serde(skip)]
    pub sample_clock: f64,
}

impl TelemetryBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ensure(&mut self, body: BodyId) -> &mut BodyTelemetry {
        self.bodies
            .entry(body)
            .or_insert_with(|| BodyTelemetry::new(body))
    }

    pub fn get(&self, body: BodyId) -> Option<&BodyTelemetry> {
        self.bodies.get(&body)
    }

    pub fn remove(&mut self, body: BodyId) {
        self.bodies.remove(&body);
    }

    pub fn clear(&mut self) {
        self.bodies.clear();
        self.global.clear();
        self.sample_clock = 0.0;
    }

    pub fn push_global(&mut self, s: GlobalSample) {
        if self.global.len() >= MAX_SAMPLES {
            self.global.pop_front();
        }
        self.global.push_back(s);
    }
}

/// Helper to convert a vector to a plain array for samples.
#[inline]
pub fn arr3(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
