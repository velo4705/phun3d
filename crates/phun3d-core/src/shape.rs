//! Serializable shape descriptions and their conversion to parry colliders.
//!
//! Every [`ShapeKind`] is geometry in the body's local frame. The runtime
//! [`crate::body::RigidBody`] owns a matching parry [`SharedShape`] used for
//! collision and ray-casting.

use serde::{Deserialize, Serialize};

use parry3d_f64::shape::SharedShape;

use crate::math::{Pt3, Unit, Vec3};
use crate::polygon::{gear_outline, triangulate};

/// The kind of geometry attached to a body.
///
/// All dimensions are full/half sizes as documented per variant, in metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ShapeKind {
    /// Axis-aligned box with **half** extents (hx, hy, hz).
    Box { hx: f64, hy: f64, hz: f64 },
    /// Sphere of the given radius.
    Sphere { radius: f64 },
    /// Cylinder aligned with local Y, with half-height and radius.
    Cylinder { half_height: f64, radius: f64 },
    /// Infinite plane through the local origin with an outward normal.
    ///
    /// The solid half-space is the side opposite the outward normal, i.e.
    /// `normal · p <= 0` is solid. Position the body at any point on the plane.
    Plane { normal: Vec3 },
    /// Extruded simple polygon in the local XZ plane, centred on the origin,
    /// extruded symmetrically along Y by `height`.
    ExtrudedPolygon {
        polygon: Vec<[f64; 2]>,
        height: f64,
    },
    /// Parametric spur gear, centred on the origin, axis along Y.
    Gear {
        teeth: u32,
        root_radius: f64,
        tip_radius: f64,
        thickness: f64,
    },
    /// Freehand 3D stroke: a chain of capsules with the given radius.
    Brush { points: Vec<Vec3>, radius: f64 },
}

impl ShapeKind {
    /// Convenience constructor for a box from full dimensions (metres).
    pub fn box_full(sx: f64, sy: f64, sz: f64) -> Self {
        Self::Box {
            hx: sx * 0.5,
            hy: sy * 0.5,
            hz: sz * 0.5,
        }
    }

    /// A unit-ish box used as a safe fallback.
    pub fn fallback() -> Self {
        Self::Box {
            hx: 0.5,
            hy: 0.5,
            hz: 0.5,
        }
    }

    /// Human-readable name for UI.
    pub fn name(&self) -> &'static str {
        match self {
            ShapeKind::Box { .. } => "Box",
            ShapeKind::Sphere { .. } => "Sphere",
            ShapeKind::Cylinder { .. } => "Cylinder",
            ShapeKind::Plane { .. } => "Plane",
            ShapeKind::ExtrudedPolygon { .. } => "Polygon",
            ShapeKind::Gear { .. } => "Gear",
            ShapeKind::Brush { .. } => "Brush",
        }
    }

    /// True for infinite planes, which are handled by dedicated broadphase logic.
    pub fn is_plane(&self) -> bool {
        matches!(self, ShapeKind::Plane { .. })
    }

    /// Conservative local-space half extents used by the broadphase.
    pub fn local_half_extents(&self) -> Vec3 {
        match self {
            ShapeKind::Box { hx, hy, hz } => Vec3::new(*hx, *hy, *hz),
            ShapeKind::Sphere { radius } => Vec3::new(*radius, *radius, *radius),
            ShapeKind::Cylinder {
                half_height,
                radius,
            } => Vec3::new(*radius, *half_height, *radius),
            ShapeKind::Plane { .. } => Vec3::new(1.0e6, 1.0e6, 1.0e6),
            ShapeKind::ExtrudedPolygon { polygon, height } => {
                let mut r = 0.01_f64;
                for [x, z] in polygon {
                    r = r.max(x.abs()).max(z.abs());
                }
                Vec3::new(r, height * 0.5, r)
            }
            ShapeKind::Gear {
                tip_radius,
                thickness,
                ..
            } => Vec3::new(*tip_radius, thickness * 0.5, *tip_radius),
            ShapeKind::Brush { points, radius } => {
                let mut mn = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
                let mut mx = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
                for p in points {
                    mn.x = mn.x.min(p.x);
                    mn.y = mn.y.min(p.y);
                    mn.z = mn.z.min(p.z);
                    mx.x = mx.x.max(p.x);
                    mx.y = mx.y.max(p.y);
                    mx.z = mx.z.max(p.z);
                }
                if !mn.x.is_finite() {
                    return Vec3::new(*radius, *radius, *radius);
                }
                let c = (mn + mx) * 0.5;
                let e = (mx - mn) * 0.5 + Vec3::new(*radius, *radius, *radius);
                let _ = c;
                e
            }
        }
    }

    /// Return a copy scaled by per-axis factors (used by the scale gizmo).
    pub fn scaled(&self, sx: f64, sy: f64, sz: f64) -> Self {
        let sx = sx.max(0.02);
        let sy = sy.max(0.02);
        let sz = sz.max(0.02);
        match self {
            ShapeKind::Box { hx, hy, hz } => ShapeKind::Box {
                hx: hx * sx,
                hy: hy * sy,
                hz: hz * sz,
            },
            ShapeKind::Sphere { radius } => {
                let s = (sx + sy + sz) / 3.0;
                ShapeKind::Sphere {
                    radius: radius * s,
                }
            }
            ShapeKind::Cylinder {
                half_height,
                radius,
            } => ShapeKind::Cylinder {
                half_height: half_height * sy,
                radius: radius * (sx + sz) * 0.5,
            },
            ShapeKind::Plane { normal } => ShapeKind::Plane { normal: *normal },
            ShapeKind::ExtrudedPolygon { polygon, height } => ShapeKind::ExtrudedPolygon {
                polygon: polygon.iter().map(|[x, z]| [x * sx, z * sz]).collect(),
                height: height * sy,
            },
            ShapeKind::Gear {
                teeth,
                root_radius,
                tip_radius,
                thickness,
            } => {
                let r = (sx + sz) * 0.5;
                ShapeKind::Gear {
                    teeth: *teeth,
                    root_radius: root_radius * r,
                    tip_radius: tip_radius * r,
                    thickness: thickness * sy,
                }
            }
            ShapeKind::Brush { points, radius } => ShapeKind::Brush {
                points: points
                    .iter()
                    .map(|p| Vec3::new(p.x * sx, p.y * sy, p.z * sz))
                    .collect(),
                radius: radius * (sx + sy + sz) / 3.0,
            },
        }
    }

    /// Build the parry collision shape for this description.
    pub fn build_parry(&self) -> SharedShape {
        match self {
            ShapeKind::Box { hx, hy, hz } => SharedShape::cuboid(*hx, *hy, *hz),
            ShapeKind::Sphere { radius } => SharedShape::ball(*radius),
            ShapeKind::Cylinder {
                half_height,
                radius,
            } => SharedShape::cylinder(*half_height, *radius),
            ShapeKind::Plane { normal } => {
                let n = if normal.norm_squared() < 1e-12 {
                    Vec3::y()
                } else {
                    *normal
                };
                SharedShape::halfspace(Unit::new_normalize(n))
            }
            ShapeKind::ExtrudedPolygon { polygon, height } => {
                extrusion_compound(polygon, *height)
            }
            ShapeKind::Gear {
                teeth,
                root_radius,
                tip_radius,
                thickness,
            } => {
                let outline = gear_outline(*teeth, *root_radius, *tip_radius);
                extrusion_compound(&outline, *thickness)
            }
            ShapeKind::Brush { points, radius } => brush_compound(points, *radius),
        }
    }
}

/// Build a compound of triangular prisms extruded along Y.
///
/// Ear-clipping triangulates the (possibly concave) outline; each triangle
/// becomes a convex prism, so the resulting compound collides accurately
/// even for concave sketches and gears.
fn extrusion_compound(polygon: &[[f64; 2]], height: f64) -> SharedShape {
    let hh = height * 0.5;
    let tris = triangulate(polygon);
    let mut parts: Vec<(crate::math::Iso3, SharedShape)> = Vec::with_capacity(tris.len());

    for tri in tris {
        let [i0, i1, i2] = tri;
        let a = polygon[i0];
        let b = polygon[i1];
        let c = polygon[i2];
        let verts = vec![
            Pt3::new(a[0], -hh, a[1]),
            Pt3::new(b[0], -hh, b[1]),
            Pt3::new(c[0], -hh, c[1]),
            Pt3::new(a[0], hh, a[1]),
            Pt3::new(b[0], hh, b[1]),
            Pt3::new(c[0], hh, c[1]),
        ];
        if let Some(shape) = SharedShape::convex_hull(&verts) {
            parts.push((crate::math::Iso3::identity(), shape));
        }
    }

    if parts.is_empty() {
        // Degenerate polygon fallback: a thin box around the points.
        let mut hx = 0.1_f64;
        let mut hz = 0.1_f64;
        for [x, z] in polygon {
            hx = hx.max(x.abs());
            hz = hz.max(z.abs());
        }
        return SharedShape::cuboid(hx, hh.max(0.05), hz);
    }

    if parts.len() == 1 {
        return parts.pop().expect("one part").1;
    }
    SharedShape::compound(parts)
}

/// Build a chain of capsules along a freehand stroke.
fn brush_compound(points: &[Vec3], radius: f64) -> SharedShape {
    let r = radius.max(0.005);
    if points.is_empty() {
        return SharedShape::ball(r);
    }
    if points.len() == 1 {
        return SharedShape::ball(r);
    }
    let mut parts: Vec<(crate::math::Iso3, SharedShape)> = Vec::with_capacity(points.len() - 1);
    for w in points.windows(2) {
        let a = Pt3::from(w[0]);
        let b = Pt3::from(w[1]);
        // Skip coincident samples.
        if (b - a).norm_squared() < 1e-12 {
            continue;
        }
        parts.push((
            crate::math::Iso3::identity(),
            SharedShape::capsule(a, b, r),
        ));
    }
    if parts.is_empty() {
        SharedShape::ball(r)
    } else if parts.len() == 1 {
        parts.pop().expect("one part").1
    } else {
        SharedShape::compound(parts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shape_builds_parry_collider() {
        let shapes = vec![
            ShapeKind::Box {
                hx: 0.5,
                hy: 0.5,
                hz: 0.5,
            },
            ShapeKind::Sphere { radius: 0.5 },
            ShapeKind::Cylinder {
                half_height: 0.5,
                radius: 0.3,
            },
            ShapeKind::Plane {
                normal: Vec3::y(),
            },
            ShapeKind::ExtrudedPolygon {
                polygon: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
                height: 1.0,
            },
            ShapeKind::Gear {
                teeth: 10,
                root_radius: 0.4,
                tip_radius: 0.55,
                thickness: 0.2,
            },
            ShapeKind::Brush {
                points: vec![Vec3::zeros(), Vec3::new(0.2, 0.1, 0.0), Vec3::new(0.4, 0.0, 0.1)],
                radius: 0.05,
            },
        ];
        for s in shapes {
            let _ = s.build_parry();
            let _ = s.local_half_extents();
        }
    }

    #[test]
    fn scaled_preserves_positive_dimensions() {
        let s = ShapeKind::Sphere { radius: 1.0 }.scaled(0.0, -1.0, 2.0);
        if let ShapeKind::Sphere { radius } = s {
            assert!(radius > 0.0);
        } else {
            panic!("wrong variant");
        }
    }
}
