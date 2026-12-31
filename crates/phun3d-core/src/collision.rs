//! Broadphase + narrowphase collision detection.
//!
//! The broadphase is a deterministic spatial hash (with infinite planes
//! handled separately and oversized bodies paired against everything). The
//! narrowphase uses parry3d-f64's persistent contact-manifold generator
//! (GJK/EPA under the hood) so contact points and normals come from parry.

use std::collections::HashMap;

use parry3d_f64::query::{
    ContactManifold, ContactManifoldsWorkspace, DefaultQueryDispatcher, PersistentQueryDispatcher,
    Ray,
};

use crate::body::RigidBody;
use crate::ids::BodyId;
use crate::math::Vec3;

/// A single contact point in world space with lever arms from each COM.
#[derive(Clone, Copy, Debug)]
pub struct ContactPoint {
    pub ra: Vec3,
    pub rb: Vec3,
    pub depth: f64,
}

/// A contact manifold between two bodies.
#[derive(Clone, Debug)]
pub struct Contact {
    pub a: BodyId,
    pub b: BodyId,
    /// World-space unit normal pointing from body A toward body B.
    pub normal: Vec3,
    pub points: Vec<ContactPoint>,
    pub friction: f64,
    pub restitution: f64,
}

const CELL_SIZE: f64 = 1.5;
const MAX_CELLS_PER_BODY: usize = 256;
/// Parry prediction distance (m): generate contacts slightly before touch.
const PREDICTION: f64 = 0.02;

/// Result of a pointer ray-cast against bodies.
#[derive(Clone, Copy, Debug)]
pub struct BodyRayHit {
    pub body: BodyId,
    pub point: Vec3,
    pub normal: Vec3,
    pub distance: f64,
}

/// Cast a ray against every body collider, returning the nearest hit.
pub fn raycast_bodies(
    bodies: &[RigidBody],
    origin: Vec3,
    direction: Vec3,
    max_distance: f64,
) -> Option<BodyRayHit> {
    let dir = direction.try_normalize(1e-12)?;
    let ray = Ray::new(crate::math::Pt3::from(origin), dir);
    let mut best: Option<(f64, BodyRayHit)> = None;
    for b in bodies {
        let Some(collider) = &b.collider else {
            continue;
        };
        let iso = b.shape_isometry();
        if let Some(inter) =
            collider.cast_ray_and_get_normal(&iso, &ray, max_distance, true)
        {
            let toi = inter.time_of_impact;
            if toi <= 1e-5 {
                continue;
            }
            if best.as_ref().map_or(true, |(t, _)| toi < *t) {
                best = Some((
                    toi,
                    BodyRayHit {
                        body: b.id,
                        point: origin + dir * toi,
                        normal: inter.normal.normalize(),
                        distance: toi,
                    },
                ));
            }
        }
    }
    best.map(|(_, hit)| hit)
}

/// Run one collision-detection pass over all bodies.
pub fn detect_contacts(bodies: &[RigidBody]) -> Vec<Contact> {
    let mut contacts = Vec::new();

    let mut plane_indices: Vec<usize> = Vec::new();
    let mut finite_indices: Vec<usize> = Vec::new();
    for (i, b) in bodies.iter().enumerate() {
        if b.collider.is_none() {
            continue;
        }
        if b.shape.is_plane() {
            plane_indices.push(i);
        } else {
            finite_indices.push(i);
        }
    }

    // ---- Broadphase candidate pairs ---------------------------------------
    let mut candidates: Vec<(usize, usize)> = Vec::new();

    // Planes vs every finite body.
    for &pi in &plane_indices {
        for &fi in &finite_indices {
            candidates.push((pi, fi));
        }
    }

    // Spatial hash for finite bodies.
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let mut large: Vec<usize> = Vec::new();

    for &i in &finite_indices {
        let b = &bodies[i];
        let Some(c) = &b.collider else { continue };
        let aabb = c.compute_aabb(&b.shape_isometry());
        let mn = aabb.mins.coords;
        let mx = aabb.maxs.coords;
        let cells = cells_overlapped(mn, mx);
        if cells.len() > MAX_CELLS_PER_BODY {
            large.push(i);
        } else {
            for key in cells {
                grid.entry(key).or_default().push(i);
            }
        }
    }

    for ids in grid.values() {
        for x in 0..ids.len() {
            for y in (x + 1)..ids.len() {
                let (i, j) = (ids[x], ids[y]);
                candidates.push((i.min(j), i.max(j)));
            }
        }
    }
    for &li in &large {
        for &j in &finite_indices {
            if li != j {
                candidates.push((li.min(j), li.max(j)));
            }
        }
    }

    candidates.sort_unstable();
    candidates.dedup();

    // ---- Narrowphase ------------------------------------------------------
    let dispatcher = DefaultQueryDispatcher;
    let mut manifolds: Vec<ContactManifold<(), ()>> = Vec::new();

    for (i, j) in candidates {
        let ba = &bodies[i];
        let bb = &bodies[j];
        if ba.id == bb.id {
            continue;
        }
        // Two static bodies never need a response (but still skip narrowphase).
        if !ba.dynamic && !bb.dynamic {
            continue;
        }
        // Cheap AABB overlap rejection.
        if !aabb_overlap(ba, bb) {
            continue;
        }
        let (Some(ca), Some(cb)) = (&ba.collider, &bb.collider) else {
            continue;
        };

        let iso_a = ba.shape_isometry();
        let iso_b = bb.shape_isometry();
        let pos12 = iso_a.inv_mul(&iso_b);

        manifolds.clear();
        let mut workspace: Option<ContactManifoldsWorkspace> = None;
        if dispatcher
            .contact_manifolds(
                &pos12,
                ca.as_ref(),
                cb.as_ref(),
                PREDICTION,
                &mut manifolds,
                &mut workspace,
            )
            .is_err()
        {
            continue;
        }

        for m in &manifolds {
            if m.points.is_empty() {
                continue;
            }
            // `local_n1` is expressed in shape A's local frame. Parry's
            // manifold normal points from the first shape toward the second;
            // rotate it into world space. The convention is locked by the
            // collision unit tests.
            let normal = iso_a.rotation * m.local_n1;
            if normal.norm_squared() < 1e-12 {
                continue;
            }
            let normal = normal.normalize();

            // First pass: world contact points and depths.
            let mut world_points: Vec<(Vec3, Vec3, f64)> = Vec::with_capacity(m.points.len());
            for cp in &m.points {
                let pa = iso_a * cp.local_p1;
                let pb = iso_b * cp.local_p2;
                // Parry stores the signed distance: negative while overlapping.
                let depth = (-cp.dist).max(0.0);
                if depth <= 0.0 && cp.dist > 0.0 {
                    // Separated but within the prediction band: no impulse.
                    continue;
                }
                world_points.push((pa.coords, pb.coords, depth));
            }
            if world_points.is_empty() {
                continue;
            }

            let mut points = Vec::with_capacity(world_points.len());
            for (pa, pb, depth) in world_points {
                points.push(ContactPoint {
                    ra: pa - ba.position,
                    rb: pb - bb.position,
                    depth,
                });
            }

            contacts.push(Contact {
                a: ba.id,
                b: bb.id,
                normal,
                points,
                friction: (ba.friction * bb.friction).sqrt(),
                restitution: ba.restitution.max(bb.restitution),
            });
        }
    }

    contacts
}

fn cells_overlapped(mn: Vec3, mx: Vec3) -> Vec<(i64, i64, i64)> {
    let min = cell_of(mn);
    let max = cell_of(mx);
    let mut out = Vec::new();
    for x in min.0..=max.0 {
        for y in min.1..=max.1 {
            for z in min.2..=max.2 {
                out.push((x, y, z));
            }
        }
    }
    out
}

fn cell_of(p: Vec3) -> (i64, i64, i64) {
    (
        (p.x / CELL_SIZE).floor() as i64,
        (p.y / CELL_SIZE).floor() as i64,
        (p.z / CELL_SIZE).floor() as i64,
    )
}

fn aabb_overlap(a: &RigidBody, b: &RigidBody) -> bool {
    let (Some(ca), Some(cb)) = (&a.collider, &b.collider) else {
        return false;
    };
    let aa = ca.compute_aabb(&a.shape_isometry());
    let ab = cb.compute_aabb(&b.shape_isometry());
    aa.mins.x <= ab.maxs.x
        && aa.maxs.x >= ab.mins.x
        && aa.mins.y <= ab.maxs.y
        && aa.maxs.y >= ab.mins.y
        && aa.mins.z <= ab.maxs.z
        && aa.maxs.z >= ab.mins.z
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::RigidBody;
    use crate::ids::BodyId;
    use crate::math::{Quat, Vec3};
    use crate::shape::ShapeKind;

    fn sphere(id: u64, pos: Vec3, r: f64, dynamic: bool) -> RigidBody {
        RigidBody::new(
            BodyId(id),
            format!("s{id}"),
            ShapeKind::Sphere { radius: r },
            pos,
            Quat::identity(),
            1000.0,
            [1.0; 4],
            dynamic,
        )
    }

    #[test]
    fn overlapping_spheres_generate_contact() {
        let a = sphere(1, Vec3::new(0.0, 0.0, 0.0), 0.5, true);
        let b = sphere(2, Vec3::new(0.8, 0.0, 0.0), 0.5, true);
        let contacts = detect_contacts(&[a, b]);
        assert_eq!(contacts.len(), 1, "expected one manifold");
        let c = &contacts[0];
        // Normal should point from body 1 to body 2 => +X.
        assert!(c.normal.x > 0.9, "normal = {:?}", c.normal);
        assert!(!c.points.is_empty());
        assert!(c.points[0].depth > 0.0, "depth = {}", c.points[0].depth);
    }

    #[test]
    fn sphere_resting_on_plane_generates_contact() {
        let plane = RigidBody::new(
            BodyId(10),
            "ground",
            ShapeKind::Plane {
                normal: Vec3::y(),
            },
            Vec3::new(0.0, 0.0, 0.0),
            Quat::identity(),
            0.0,
            [0.5; 4],
            false,
        );
        let ball = sphere(1, Vec3::new(0.0, 0.45, 0.0), 0.5, true);
        let contacts = detect_contacts(&[plane, ball]);
        assert_eq!(contacts.len(), 1);
        let c = &contacts[0];
        // Pair order is (plane index 0, ball index 1) => A=plane, B=ball,
        // normal from plane toward ball => +Y.
        assert!(c.normal.y > 0.9, "normal = {:?}", c.normal);
        assert!(c.points[0].depth > 0.0);
    }

    #[test]
    fn separated_spheres_no_contact() {
        let a = sphere(1, Vec3::new(0.0, 0.0, 0.0), 0.5, true);
        let b = sphere(2, Vec3::new(5.0, 0.0, 0.0), 0.5, true);
        assert!(detect_contacts(&[a, b]).is_empty());
    }
}
