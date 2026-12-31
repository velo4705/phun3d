//! Higher-level authoring actions: plane slicing and global shakes.

use serde::{Deserialize, Serialize};

use crate::ids::BodyId;
use crate::math::Vec3;
use crate::polygon::{clip_axis, centroid, gear_outline, SliceAxis2};
use crate::shape::ShapeKind;
use crate::world::World;

/// Vertical slicing plane orientation (plane contains the Y axis).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SliceAxis {
    /// Cut at the body-local X = 0 plane.
    X,
    /// Cut at the body-local Z = 0 plane.
    Z,
}

impl SliceAxis {
    fn local_axis(self) -> Vec3 {
        match self {
            SliceAxis::X => Vec3::x(),
            SliceAxis::Z => Vec3::z(),
        }
    }

    fn polygon_axis(self) -> SliceAxis2 {
        match self {
            SliceAxis::X => SliceAxis2::X,
            SliceAxis::Z => SliceAxis2::Z,
        }
    }
}

/// A freshly created slice piece with its local-frame centre offset.
struct Piece {
    shape: ShapeKind,
    local_offset: Vec3,
}

impl World {
    /// Slice a body into two pieces along a body-local vertical plane through
    /// its centre. Supports boxes and extruded polygon / gear profiles.
    ///
    /// Returns the two new body ids (negative side, positive side), or `None`
    /// when the shape cannot be sliced (the original is left untouched).
    pub fn slice_body(&mut self, id: BodyId, axis: SliceAxis) -> Option<[BodyId; 2]> {
        let src = self.body(id)?;
        let shape = src.shape.clone();
        let position = src.position;
        let rotation = src.rotation;
        let linvel = src.linvel;
        let angvel = src.angvel;
        let density = src.density;
        let color = src.color;
        let friction = src.friction;
        let restitution = src.restitution;
        let lin_damping = src.lin_damping;
        let ang_damping = src.ang_damping;
        let gravity_scale = src.gravity_scale;
        let dynamic = src.dynamic;

        let (negative, positive): (Piece, Piece) = match (&shape, axis) {
            (ShapeKind::Box { hx, hy, hz }, SliceAxis::X) => (
                Piece {
                    shape: ShapeKind::Box {
                        hx: hx * 0.5,
                        hy: *hy,
                        hz: *hz,
                    },
                    local_offset: Vec3::new(-hx * 0.5, 0.0, 0.0),
                },
                Piece {
                    shape: ShapeKind::Box {
                        hx: hx * 0.5,
                        hy: *hy,
                        hz: *hz,
                    },
                    local_offset: Vec3::new(hx * 0.5, 0.0, 0.0),
                },
            ),
            (ShapeKind::Box { hx, hy, hz }, SliceAxis::Z) => (
                Piece {
                    shape: ShapeKind::Box {
                        hx: *hx,
                        hy: *hy,
                        hz: hz * 0.5,
                    },
                    local_offset: Vec3::new(0.0, 0.0, -hz * 0.5),
                },
                Piece {
                    shape: ShapeKind::Box {
                        hx: *hx,
                        hy: *hy,
                        hz: hz * 0.5,
                    },
                    local_offset: Vec3::new(0.0, 0.0, hz * 0.5),
                },
            ),
            (
                ShapeKind::ExtrudedPolygon { polygon, height },
                axis,
            ) => slice_extrusion(polygon, *height, axis)?,
            (
                ShapeKind::Gear {
                    teeth,
                    root_radius,
                    tip_radius,
                    thickness,
                },
                axis,
            ) => {
                let outline = gear_outline(*teeth, *root_radius, *tip_radius);
                slice_extrusion(&outline, *thickness, axis)?
            }
            _ => return None,
        };

        // Remove the original (and any constraints attached to it).
        self.remove_body(id);

        let cut = axis.local_axis();
        let mut spawn_piece = |piece: Piece, side: f64| -> BodyId {
            let center = position + rotation * piece.local_offset;
            let new_id = self.spawn_ex(
                piece.shape,
                center,
                rotation,
                density,
                dynamic,
                color,
            );
            if let Some(b) = self.body_mut(new_id) {
                b.friction = friction;
                b.restitution = restitution;
                b.lin_damping = lin_damping;
                b.ang_damping = ang_damping;
                b.gravity_scale = gravity_scale;
                // Inherit the velocity of the piece centre.
                let lever = center - position;
                let center_velocity = linvel + angvel.cross(&lever);
                b.linvel = center_velocity + rotation * cut * (0.9 * side);
                b.angvel = angvel;
            }
            new_id
        };

        let id_neg = spawn_piece(negative, -1.0);
        let id_pos = spawn_piece(positive, 1.0);
        Some([id_neg, id_pos])
    }

    /// Apply a randomised global impulse ("shake") to every dynamic body.
    pub fn shake(&mut self, strength: f64) {
        self.fx_seed = self.fx_seed.wrapping_add(0x9E3779B97F4A7C15);
        let mut rng = crate::math::Rng::new(self.fx_seed);
        for b in &mut self.bodies {
            if !b.dynamic {
                continue;
            }
            let dir = Vec3::new(
                rng.range(-1.0, 1.0),
                rng.range(-0.1, 1.0),
                rng.range(-1.0, 1.0),
            );
            let dir = dir.try_normalize(1e-6).unwrap_or(Vec3::y());
            b.linvel += dir * strength;
            b.angvel += Vec3::new(
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
                rng.range(-1.0, 1.0),
            ) * strength
                * 0.4;
        }
    }
}

/// Clip an extruded profile into negative/positive halves and recentre each.
fn slice_extrusion(
    polygon: &[[f64; 2]],
    height: f64,
    axis: SliceAxis,
) -> Option<(Piece, Piece)> {
    let pa = axis.polygon_axis();
    let neg = clip_axis(polygon, pa, 0.0, false);
    let pos = clip_axis(polygon, pa, 0.0, true);
    if neg.len() < 3 || pos.len() < 3 {
        return None;
    }
    let cn = centroid(&neg);
    let cp = centroid(&pos);
    let recenter = |poly: Vec<[f64; 2]>, c: [f64; 2]| -> Vec<[f64; 2]> {
        poly.into_iter()
            .map(|[x, z]| [x - c[0], z - c[1]])
            .collect()
    };
    Some((
        Piece {
            shape: ShapeKind::ExtrudedPolygon {
                polygon: recenter(neg, cn),
                height,
            },
            local_offset: Vec3::new(cn[0], 0.0, cn[1]),
        },
        Piece {
            shape: ShapeKind::ExtrudedPolygon {
                polygon: recenter(pos, cp),
                height,
            },
            local_offset: Vec3::new(cp[0], 0.0, cp[1]),
        },
    ))
}
