//! Geometric optics: laser emitters, mirrors, refractive lenses and ray tracing.
//!
//! Rays are traced against optical objects **and** rigid colliders using
//! parry ray-casts. Mirrors reflect exactly; spherical lenses refract with
//! Snell's law across both surfaces (including total internal reflection).

use serde::{Deserialize, Serialize};

use parry3d_f64::query::Ray;
use parry3d_f64::shape::SharedShape;

use crate::body::RigidBody;
use crate::ids::OpticId;
use crate::math::{Iso3, Pt3, Quat, Vec3};

/// Optical surface/element kind.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum OpticKind {
    /// Thin reflective panel with full width/height (local XY plane, thin Z).
    Mirror { width: f64, height: f64 },
    /// Spherical refractive lens of the given radius.
    Lens { radius: f64 },
}

/// A mirror or lens in the scene.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpticObject {
    pub id: OpticId,
    pub name: String,
    pub kind: OpticKind,
    pub position: Vec3,
    pub rotation: Quat,
    /// Index of refraction (lenses; glass ~1.5).
    pub ior: f64,
    pub color: [f32; 3],
}

impl OpticObject {
    pub fn mirror(id: OpticId, position: Vec3, rotation: Quat, width: f64, height: f64) -> Self {
        Self {
            id,
            name: format!("Mirror {}", id.0),
            kind: OpticKind::Mirror { width, height },
            position,
            rotation,
            ior: 1.0,
            color: [0.75, 0.9, 1.0],
        }
    }

    pub fn lens(id: OpticId, position: Vec3, radius: f64, ior: f64) -> Self {
        Self {
            id,
            name: format!("Lens {}", id.0),
            kind: OpticKind::Lens { radius },
            position,
            rotation: Quat::identity(),
            ior,
            color: [0.7, 0.85, 1.0],
        }
    }

    /// Parry shape + world isometry for ray queries.
    fn collider(&self) -> (SharedShape, Iso3) {
        let iso = Iso3::from_parts(crate::math::Translation3::from(self.position), self.rotation);
        let shape = match self.kind {
            OpticKind::Mirror { width, height } => {
                SharedShape::cuboid(width * 0.5, height * 0.5, 0.02)
            }
            OpticKind::Lens { radius } => SharedShape::ball(radius),
        };
        (shape, iso)
    }
}

/// A directional laser source.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LaserEmitter {
    pub id: u64,
    pub name: String,
    pub position: Vec3,
    pub direction: Vec3,
    pub color: [f32; 3],
    pub enabled: bool,
    pub max_bounces: u32,
}

impl LaserEmitter {
    pub fn new(id: u64, position: Vec3, direction: Vec3) -> Self {
        Self {
            id,
            name: format!("Laser {id}"),
            position,
            direction: direction.try_normalize(1e-9).unwrap_or(Vec3::x()),
            color: [1.0, 0.15, 0.2],
            enabled: true,
            max_bounces: 12,
        }
    }
}

/// One rendered line segment of a traced beam.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct LightSegment {
    pub a: Vec3,
    pub b: Vec3,
    pub color: [f32; 3],
}

/// Complete trace for one emitter.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LightTrace {
    pub segments: Vec<LightSegment>,
    /// Final endpoint (where the beam was absorbed or escaped).
    pub endpoint: Option<Vec3>,
}

#[derive(Clone, Copy)]
enum HitKind {
    Body,
    Mirror,
    Lens {
        radius: f64,
        ior: f64,
        center: Vec3,
    },
}

struct Hit {
    point: Vec3,
    normal: Vec3,
    kind: HitKind,
}

const MAX_DISTANCE: f64 = 200.0;
const EPS: f64 = 1e-4;

/// Trace every enabled emitter through the scene.
pub fn trace_scene(
    emitters: &[LaserEmitter],
    optics: &[OpticObject],
    bodies: &[RigidBody],
) -> Vec<LightTrace> {
    emitters
        .iter()
        .filter(|e| e.enabled)
        .map(|e| trace_one(e, optics, bodies))
        .collect()
}

fn trace_one(
    emitter: &LaserEmitter,
    optics: &[OpticObject],
    bodies: &[RigidBody],
) -> LightTrace {
    let mut out = LightTrace::default();
    let mut origin = emitter.position;
    let mut dir = emitter
        .direction
        .try_normalize(1e-9)
        .unwrap_or(Vec3::x());
    let beam_color = emitter.color;

    for _ in 0..=emitter.max_bounces {
        let ray = Ray::new(Pt3::from(origin), dir);
        let mut best: Option<(f64, Hit)> = None;

        // Optical objects.
        for o in optics {
            let (shape, iso) = o.collider();
            if let Some(inter) =
                shape.cast_ray_and_get_normal(&iso, &ray, MAX_DISTANCE, true)
                && inter.time_of_impact > EPS
                && best.as_ref().map_or(true, |(t, _)| inter.time_of_impact < *t)
            {
                let kind = match o.kind {
                    OpticKind::Mirror { .. } => HitKind::Mirror,
                    OpticKind::Lens { radius } => HitKind::Lens {
                        radius,
                        ior: o.ior.max(1.0),
                        center: o.position,
                    },
                };
                best = Some((
                    inter.time_of_impact,
                    Hit {
                        point: origin + dir * inter.time_of_impact,
                        normal: inter.normal.normalize(),
                        kind,
                    },
                ));
            }
        }

        // Rigid bodies absorb the beam.
        for b in bodies {
            let Some(collider) = &b.collider else { continue };
            let iso = b.shape_isometry();
            if let Some(inter) =
                collider.cast_ray_and_get_normal(&iso, &ray, MAX_DISTANCE, true)
                && inter.time_of_impact > EPS
                && best.as_ref().map_or(true, |(t, _)| inter.time_of_impact < *t)
            {
                best = Some((
                    inter.time_of_impact,
                    Hit {
                        point: origin + dir * inter.time_of_impact,
                        normal: inter.normal.normalize(),
                        kind: HitKind::Body,
                    },
                ));
            }
        }

        let Some((_, hit)) = best else {
            // Beam escapes to infinity.
            out.segments.push(LightSegment {
                a: origin,
                b: origin + dir * MAX_DISTANCE,
                color: beam_color,
            });
            out.endpoint = Some(origin + dir * MAX_DISTANCE);
            return out;
        };

        out.segments.push(LightSegment {
            a: origin,
            b: hit.point,
            color: beam_color,
        });

        match hit.kind {
            HitKind::Body => {
                out.endpoint = Some(hit.point);
                return out;
            }
            HitKind::Mirror => {
                // Perfect reflection: r = d - 2(d·n)n.
                dir = dir - 2.0 * dir.dot(&hit.normal) * hit.normal;
                dir = dir.try_normalize(1e-9).unwrap_or(dir);
                origin = hit.point + dir * EPS;
            }
            HitKind::Lens {
                radius,
                ior,
                center,
            } => {
                // Exact two-surface refraction through a sphere.
                // Entry: air -> glass. Parry's normal points outward, against d.
                let n_entry = orient_against(hit.normal, dir);
                let Some(d_inside) = refract(dir, n_entry, 1.0 / ior) else {
                    // Total internal reflection at entry cannot happen air->glass;
                    // reflect defensively.
                    dir = dir - 2.0 * dir.dot(&hit.normal) * hit.normal;
                    origin = hit.point + dir * EPS;
                    continue;
                };
                let entry = hit.point;
                // Find exit point analytically.
                let Some((exit, n_exit_out)) =
                    sphere_exit(center, radius, entry + d_inside * EPS, d_inside)
                else {
                    out.endpoint = Some(hit.point);
                    return out;
                };
                out.segments.push(LightSegment {
                    a: entry,
                    b: exit,
                    color: [0.6, 0.85, 1.0],
                });
                // Exit: glass -> air. Outward normal points with the ray, so
                // orient it against the incident direction for Snell.
                let n_exit = orient_against(n_exit_out, d_inside);
                match refract(d_inside, n_exit, ior / 1.0) {
                    Some(d_out) => {
                        dir = d_out.try_normalize(1e-9).unwrap_or(d_out);
                        origin = exit + dir * EPS;
                    }
                    None => {
                        // Total internal reflection: bounce inside and continue.
                        let reflected =
                            d_inside - 2.0 * d_inside.dot(&n_exit_out) * n_exit_out;
                        if let Some((exit2, n2)) =
                            sphere_exit(center, radius, exit + reflected * EPS, reflected)
                        {
                            out.segments.push(LightSegment {
                                a: exit,
                                b: exit2,
                                color: [0.6, 0.85, 1.0],
                            });
                            let n = orient_against(n2, reflected);
                            if let Some(d_out) = refract(reflected, n, ior / 1.0) {
                                dir = d_out;
                                origin = exit2 + dir * EPS;
                            } else {
                                out.endpoint = Some(exit2);
                                return out;
                            }
                        } else {
                            out.endpoint = Some(exit);
                            return out;
                        }
                    }
                }
            }
        }
    }

    out.endpoint = Some(origin);
    out
}

/// Ensure the normal points against the incident direction (`i·n < 0`).
fn orient_against(n: Vec3, i: Vec3) -> Vec3 {
    if i.dot(&n) > 0.0 {
        -n
    } else {
        n
    }
}

/// Snell refraction. `n` must point against the incident vector.
/// `eta = n_incident / n_transmitted`. Returns `None` on total internal reflection.
fn refract(i: Vec3, n: Vec3, eta: f64) -> Option<Vec3> {
    let cos_i = (-i.dot(&n)).clamp(0.0, 1.0);
    let sin2_t = eta * eta * (1.0 - cos_i * cos_i);
    if sin2_t > 1.0 {
        return None;
    }
    let cos_t = (1.0 - sin2_t).sqrt();
    let t = eta * i + (eta * cos_i - cos_t) * n;
    Some(t)
}

/// Intersect a ray whose origin is inside a sphere, returning the exit point
/// and outward normal.
fn sphere_exit(center: Vec3, radius: f64, inside_origin: Vec3, dir: Vec3) -> Option<(Vec3, Vec3)> {
    let oc = inside_origin - center;
    let b = oc.dot(&dir);
    let c = oc.dot(&oc) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b + disc.sqrt();
    if t <= 0.0 {
        return None;
    }
    let p = inside_origin + dir * t;
    let n = (p - center) / radius;
    Some((p, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refract_straight_through() {
        let i = Vec3::new(0.0, 0.0, -1.0);
        let n = Vec3::new(0.0, 0.0, 1.0); // against i
        let t = refract(i, n, 1.0 / 1.5).unwrap();
        assert!((t.z + 1.0).abs() < 1e-9);
    }

    #[test]
    fn total_internal_reflection_detected() {
        // Glass -> air at grazing angle.
        let i = Vec3::new(0.9, 0.0, -0.4359).normalize();
        let n = Vec3::new(0.0, 0.0, 1.0);
        assert!(refract(i, n, 1.5).is_none());
    }

    #[test]
    fn laser_hits_body() {
        use crate::body::RigidBody;
        use crate::ids::BodyId;
        use crate::shape::ShapeKind;
        let body = RigidBody::new(
            BodyId(1),
            "wall",
            ShapeKind::Box {
                hx: 0.5,
                hy: 2.0,
                hz: 2.0,
            },
            Vec3::new(5.0, 0.0, 0.0),
            Quat::identity(),
            1.0,
            [1.0; 4],
            false,
        );
        let emitter = LaserEmitter::new(1, Vec3::new(0.0, 0.0, 0.0), Vec3::x());
        let traces = trace_scene(&[emitter], &[], &[body]);
        assert_eq!(traces.len(), 1);
        let tr = &traces[0];
        assert!(!tr.segments.is_empty());
        let end = tr.endpoint.unwrap();
        assert!((end.x - 4.5).abs() < 1e-6, "hit at {}", end.x);
    }

    #[test]
    fn mirror_reflects_back() {
        let mirror = OpticObject::mirror(
            OpticId(1),
            Vec3::new(5.0, 0.0, 0.0),
            Quat::identity(),
            4.0,
            4.0,
        );
        let emitter = LaserEmitter::new(1, Vec3::new(0.0, 0.0, 0.0), Vec3::x());
        let traces = trace_scene(&[emitter], &[mirror], &[]);
        // First segment reaches mirror; second travels back toward -X.
        assert!(traces[0].segments.len() >= 2);
        let s2 = traces[0].segments[1];
        assert!(s2.b.x < s2.a.x, "reflected ray should travel -X");
    }
}
