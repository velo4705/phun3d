//! End-to-end physics behaviour tests driven through the public API.

use phun3d_core::math::Vec3;
use phun3d_core::shape::ShapeKind;
use phun3d_core::templates::TemplateKind;
use phun3d_core::{BodyId, World, FIXED_DT};

fn ground(world: &mut World) -> BodyId {
    world.spawn_static(
        ShapeKind::Plane {
            normal: Vec3::y(),
        },
        Vec3::zeros(),
        [0.4; 4],
    )
}

fn run(world: &mut World, seconds: f64) {
    let steps = (seconds / FIXED_DT).round() as u64;
    for _ in 0..steps {
        world.step(FIXED_DT);
    }
}

#[test]
fn ball_lands_and_rests_on_plane() {
    let mut w = World::default();
    ground(&mut w);
    let ball = w.spawn(ShapeKind::Sphere { radius: 0.5 }, Vec3::new(0.0, 3.0, 0.0));
    if let Some(b) = w.body_mut(ball) {
        b.restitution = 0.0;
    }

    run(&mut w, 4.0);

    let b = w.body(ball).expect("ball exists");
    // Centre should settle one radius above the plane (within slop/bias).
    assert!(
        b.position.y > 0.42 && b.position.y < 0.62,
        "ball centre y = {}",
        b.position.y
    );
    assert!(
        b.linvel.norm() < 0.6,
        "ball should be nearly at rest, v = {}",
        b.linvel.norm()
    );
}

#[test]
fn bouncy_ball_rebounds() {
    let mut w = World::default();
    ground(&mut w);
    let ball = w.spawn(ShapeKind::Sphere { radius: 0.4 }, Vec3::new(0.0, 2.0, 0.0));
    if let Some(b) = w.body_mut(ball) {
        b.restitution = 0.95;
        b.friction = 0.2;
    }

    let mut max_after_bounce = 0.0_f64;
    let mut bounced = false;
    let steps = (4.0 / FIXED_DT) as u64;
    for _ in 0..steps {
        w.step(FIXED_DT);
        let y = w.body(ball).unwrap().position.y;
        if y < 0.5 {
            bounced = true;
        }
        if bounced {
            max_after_bounce = max_after_bounce.max(y);
        }
    }
    assert!(bounced, "ball should have hit the plane");
    // Dropped from 2.0 (bottom at 1.6); with e=0.95 it should rebound well
    // above its resting centre height.
    assert!(
        max_after_bounce > 1.1,
        "rebound max height = {max_after_bounce}"
    );
}

#[test]
fn box_stack_does_not_explode_or_fall_through() {
    let mut w = World::default();
    ground(&mut w);
    let half = 0.4_f64;
    let mut ids = Vec::new();
    for i in 0..6 {
        let id = w.spawn(
            ShapeKind::Box {
                hx: half,
                hy: half,
                hz: half,
            },
            Vec3::new(0.0, half + i as f64 * (2.0 * half), 0.0),
        );
        if let Some(b) = w.body_mut(id) {
            b.restitution = 0.0;
            b.friction = 0.8;
        }
        ids.push(id);
    }

    run(&mut w, 6.0);

    for (i, id) in ids.iter().enumerate() {
        let b = w.body(*id).unwrap();
        assert!(
            b.position.y > half - 0.05,
            "box {i} fell through ground: y={}",
            b.position.y
        );
        assert!(
            b.position.y < 6.0,
            "box {i} exploded upward: y={}",
            b.position.y
        );
        assert!(b.position.x.abs() < 2.0 && b.position.z.abs() < 2.0);
    }
    // Top box should still be near the top of the stack.
    let top = w.body(*ids.last().unwrap()).unwrap();
    assert!(top.position.y > 3.6, "top box y = {}", top.position.y);
}

#[test]
fn orbital_template_is_stable_and_energy_bounded() {
    let mut w = TemplateKind::OrbitalTwoBody.build();
    let (ke0, pe0) = w.energies();
    let e0 = ke0 + pe0;
    assert!(e0.is_finite());

    // One orbital period ~ 2*pi*6 / sqrt(G M / 6) ~ 16 s.
    run(&mut w, 17.0);

    let (ke1, pe1) = w.energies();
    let e1 = ke1 + pe1;
    let rel_err = ((e1 - e0) / e0).abs();
    assert!(
        rel_err < 0.05,
        "orbital energy drift {:.3}% (e0={e0:.3}, e1={e1:.3})",
        rel_err * 100.0
    );

    // Companion should still be orbiting near radius 6, not escaped/collided.
    let planet = w.bodies.iter().find(|b| b.name == "Companion").unwrap();
    let r = planet.position.norm();
    assert!((4.5..=8.0).contains(&r), "orbital radius after period = {r}");
}

#[test]
fn fluid_rests_above_plane_without_nan() {
    let mut w = World::default();
    ground(&mut w);
    let fluid = phun3d_core::FluidSystem::block(
        1,
        Vec3::new(0.0, 1.2, 0.0),
        5,
        5,
        5,
        0.12,
        [0.2, 0.5, 0.9, 1.0],
    );
    w.add_fluid(fluid);

    run(&mut w, 2.0);

    let f = &w.fluids[0];
    assert_eq!(f.particles.len(), 125);
    let mut min_y = f64::INFINITY;
    for p in &f.particles {
        assert!(p.position.x.is_finite() && p.position.y.is_finite());
        min_y = min_y.min(p.position.y);
    }
    assert!(min_y > 0.02, "particles leaked through plane: min y={min_y}");
}

#[test]
fn box_slice_creates_two_halves() {
    let mut w = World::default();
    let id = w.spawn(
        ShapeKind::Box {
            hx: 1.0,
            hy: 1.0,
            hz: 1.0,
        },
        Vec3::zeros(),
    );
    let ids = w
        .slice_body(id, phun3d_core::SliceAxis::X)
        .expect("box should slice");
    assert_eq!(w.bodies.len(), 2);

    let a = w.body(ids[0]).unwrap();
    let b = w.body(ids[1]).unwrap();
    assert!((a.position.x + 0.5).abs() < 1e-6, "neg centre {}", a.position.x);
    assert!((b.position.x - 0.5).abs() < 1e-6, "pos centre {}", b.position.x);
    match &a.shape {
        ShapeKind::Box { hx, .. } => assert!((hx - 0.5).abs() < 1e-9),
        other => panic!("expected box half, got {other:?}"),
    }

    // Spheres are not sliceable.
    let s = w.spawn(ShapeKind::Sphere { radius: 1.0 }, Vec3::new(5.0, 0.0, 0.0));
    assert!(w.slice_body(s, phun3d_core::SliceAxis::X).is_none());
}

#[test]
fn polygon_slice_produces_two_extrusions() {
    let mut w = World::default();
    let square = vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let id = w.spawn(
        ShapeKind::ExtrudedPolygon {
            polygon: square,
            height: 1.0,
        },
        Vec3::zeros(),
    );
    let ids = w
        .slice_body(id, phun3d_core::SliceAxis::Z)
        .expect("polygon should slice");
    assert_eq!(w.bodies.len(), 2);
    for i in ids {
        assert!(matches!(
            w.body(i).unwrap().shape,
            ShapeKind::ExtrudedPolygon { .. }
        ));
    }
}

#[test]
fn shake_adds_velocity() {
    let mut w = World::default();
    let id = w.spawn(ShapeKind::Sphere { radius: 0.5 }, Vec3::new(0.0, 2.0, 0.0));
    assert_eq!(w.body(id).unwrap().linvel.norm(), 0.0);
    w.shake(5.0);
    assert!(w.body(id).unwrap().linvel.norm() > 1.0);
}

#[test]
fn spring_connects_and_pulls_bodies() {
    let mut w = World::default();
    let a = w.spawn(ShapeKind::Sphere { radius: 0.3 }, Vec3::new(-2.0, 0.0, 0.0));
    let b = w.spawn(ShapeKind::Sphere { radius: 0.3 }, Vec3::new(2.0, 0.0, 0.0));
    // Zero gravity for a pure spring test.
    w.settings.gravity = Vec3::zeros();
    w.add_constraint(
        "spring",
        phun3d_core::ConstraintKind::Spring {
            body_a: a,
            local_a: Vec3::zeros(),
            anchor_b: phun3d_core::Anchor::Body {
                id: b,
                local: Vec3::zeros(),
            },
            rest_length: 0.5,
            stiffness: 60.0,
            damping: 4.0,
        },
    );

    run(&mut w, 4.0);

    let pa = w.body(a).unwrap().position;
    let pb = w.body(b).unwrap().position;
    let dist = (pb - pa).norm();
    assert!(dist < 1.2, "spring did not contract: distance = {dist}");
}
