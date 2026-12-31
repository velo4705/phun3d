//! Starter templates for the quick-launch picker.

use serde::{Deserialize, Serialize};

use crate::math::{Quat, Vec3};
use crate::shape::ShapeKind;
use crate::world::{World, WorldSettings};

/// The five built-in starter scenes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TemplateKind {
    EmptyVoid,
    EarthSandbox,
    OpticsTable,
    MarbleContraption,
    OrbitalTwoBody,
}

impl TemplateKind {
    pub const ALL: [TemplateKind; 5] = [
        TemplateKind::EmptyVoid,
        TemplateKind::EarthSandbox,
        TemplateKind::OpticsTable,
        TemplateKind::MarbleContraption,
        TemplateKind::OrbitalTwoBody,
    ];

    pub fn title(self) -> &'static str {
        match self {
            TemplateKind::EmptyVoid => "Empty Zero-G Void",
            TemplateKind::EarthSandbox => "Earth Gravity Sandbox",
            TemplateKind::OpticsTable => "Optics & Laser Table",
            TemplateKind::MarbleContraption => "Marble Contraption",
            TemplateKind::OrbitalTwoBody => "Orbital Two-Body System",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            TemplateKind::EmptyVoid => {
                "A boundless, weightless space. Spawn shapes and build freely."
            }
            TemplateKind::EarthSandbox => {
                "Ground plane, blocks, spheres and a ramp under 1 g gravity."
            }
            TemplateKind::OpticsTable => {
                "Laser, mirrors and a refractive lens on an optics bench."
            }
            TemplateKind::MarbleContraption => {
                "Ramps, rolling marbles and a domino chain to knock over."
            }
            TemplateKind::OrbitalTwoBody => {
                "Two masses in a stable orbit under mutual Newtonian gravity."
            }
        }
    }

    /// Build a fresh world for this template.
    pub fn build(self) -> World {
        match self {
            TemplateKind::EmptyVoid => empty_void(),
            TemplateKind::EarthSandbox => earth_sandbox(),
            TemplateKind::OpticsTable => optics_table(),
            TemplateKind::MarbleContraption => marble_contraption(),
            TemplateKind::OrbitalTwoBody => orbital_two_body(),
        }
    }
}

fn ground(world: &mut World, color: [f32; 4]) {
    world.spawn_static(
        ShapeKind::Plane {
            normal: Vec3::y(),
        },
        Vec3::zeros(),
        color,
    );
}

fn empty_void() -> World {
    let mut settings = WorldSettings::default();
    settings.gravity = Vec3::zeros();
    settings.background = [0.045, 0.055, 0.10];
    settings.ambient = 0.45;
    settings.grid_color = [0.5, 0.6, 0.9, 0.18];
    let mut w = World::new(settings);

    // A single slow-spinning reference body.
    let id = w.spawn(
        ShapeKind::Box {
            hx: 0.6,
            hy: 0.6,
            hz: 0.6,
        },
        Vec3::new(0.0, 0.5, 0.0),
    );
    if let Some(b) = w.body_mut(id) {
        b.angvel = Vec3::new(0.25, 0.4, 0.1);
        b.linvel = Vec3::new(0.15, 0.0, 0.08);
        b.restitution = 0.8;
    }
    w
}

fn earth_sandbox() -> World {
    let mut w = World::new(WorldSettings::default());
    ground(&mut w, [0.42, 0.60, 0.36, 1.0]);

    // A static ramp.
    let ramp_rot = Quat::from_euler_angles(0.0, 0.0, 0.28);
    let ramp = w.spawn_ex(
        ShapeKind::Box {
            hx: 2.6,
            hy: 0.12,
            hz: 0.9,
        },
        Vec3::new(-2.6, 0.85, -1.2),
        ramp_rot,
        0.0,
        false,
        [0.72, 0.55, 0.35, 1.0],
    );
    if let Some(b) = w.body_mut(ramp) {
        b.friction = 0.8;
    }

    // Stacked crates.
    let crate_shape = ShapeKind::Box {
        hx: 0.4,
        hy: 0.4,
        hz: 0.4,
    };
    for layer in 0..3 {
        for k in 0..(3 - layer) {
            let x = 1.4 + k as f64 * 0.85 + layer as f64 * 0.42;
            let y = 0.4 + layer as f64 * 0.81;
            let id = w.spawn(crate_shape.clone(), Vec3::new(x, y, 0.6));
            if let Some(b) = w.body_mut(id) {
                b.friction = 0.7;
                b.restitution = 0.1;
            }
        }
    }

    // Loose bouncy balls.
    for (i, (x, z, r)) in [(0.2, -0.6, 0.32), (-0.6, 1.4, 0.26), (2.6, -1.6, 0.4)]
        .into_iter()
        .enumerate()
    {
        let id = w.spawn(
            ShapeKind::Sphere { radius: r },
            Vec3::new(x, 3.0 + i as f64 * 0.7, z),
        );
        if let Some(b) = w.body_mut(id) {
            b.restitution = 0.75;
            b.friction = 0.4;
        }
    }

    // A couple of loose blocks.
    for i in 0..4 {
        let id = w.spawn(
            ShapeKind::Box {
                hx: 0.25,
                hy: 0.25,
                hz: 0.25,
            },
            Vec3::new(-1.0 + i as f64 * 0.7, 2.5 + i as f64 * 0.4, 1.8),
        );
        if let Some(b) = w.body_mut(id) {
            b.rotation = Quat::from_euler_angles(0.2 * i as f64, 0.4 * i as f64, 0.1);
        }
    }

    w
}

fn optics_table() -> World {
    let mut settings = WorldSettings::default();
    settings.background = [0.10, 0.12, 0.18];
    settings.ambient = 0.5;
    settings.grid_enabled = false;
    let mut w = World::new(settings);

    // Floor so anything that leaves the bench does not fall forever.
    w.spawn_static(
        ShapeKind::Plane {
            normal: Vec3::y(),
        },
        Vec3::zeros(),
        [0.16, 0.17, 0.22, 1.0],
    );

    // Table top: 8 x 0.1 x 5.6 m, top surface at y = 0.83.
    let top = w.spawn_static(
        ShapeKind::Box {
            hx: 4.0,
            hy: 0.05,
            hz: 2.8,
        },
        Vec3::new(0.0, 0.78, 0.0),
        [0.55, 0.38, 0.24, 1.0],
    );
    let _ = top;
    // Legs from floor to underside.
    for x in [-3.7, 3.7] {
        for z in [-2.5, 2.5] {
            w.spawn_static(
                ShapeKind::Box {
                    hx: 0.08,
                    hy: 0.39,
                    hz: 0.08,
                },
                Vec3::new(x, 0.39, z),
                [0.4, 0.27, 0.16, 1.0],
            );
        }
    }

    let beam_y = 1.25;

    // Laser emitter at the left end, pointing +X.
    w.add_emitter(crate::optics::LaserEmitter::new(
        1,
        Vec3::new(-3.6, beam_y, 0.0),
        Vec3::x(),
    ));

    // First mirror turns +X into -Z (yaw +45°).
    let yaw45 = Quat::from_euler_angles(0.0, std::f64::consts::FRAC_PI_4, 0.0);
    w.add_optic(crate::optics::OpticObject::mirror(
        crate::ids::OpticId(1),
        Vec3::new(-0.6, beam_y, 0.0),
        yaw45,
        0.9,
        0.9,
    ));
    // Second mirror turns -Z into +X (same yaw).
    w.add_optic(crate::optics::OpticObject::mirror(
        crate::ids::OpticId(2),
        Vec3::new(-0.6, beam_y, -2.2),
        yaw45,
        0.9,
        0.9,
    ));
    // Refractive lens in the final beam path.
    w.add_optic(crate::optics::OpticObject::lens(
        crate::ids::OpticId(3),
        Vec3::new(1.4, beam_y, -2.2),
        0.34,
        1.52,
    ));

    // Target block at the end of the beam, resting on the table.
    let target = w.spawn(
        ShapeKind::Box {
            hx: 0.18,
            hy: 0.4,
            hz: 0.18,
        },
        Vec3::new(3.3, beam_y, -2.2),
    );
    if let Some(b) = w.body_mut(target) {
        b.color = [0.95, 0.3, 0.35, 1.0];
        b.name = "Laser Target".to_string();
    }

    w
}

fn marble_contraption() -> World {
    let mut w = World::new(WorldSettings::default());
    ground(&mut w, [0.45, 0.58, 0.42, 1.0]);

    // Ramp slopes down toward +X (negative Z rotation lowers the +X end).
    let angle = -0.32_f64;
    let ramp_rot = Quat::from_euler_angles(0.0, 0.0, angle);
    let center = Vec3::new(-1.4, 0.95, 0.0);
    let ramp = w.spawn_static(
        ShapeKind::Box {
            hx: 2.2,
            hy: 0.1,
            hz: 0.8,
        },
        center,
        [0.78, 0.6, 0.32, 1.0],
    );
    if let Some(b) = w.body_mut(ramp) {
        b.rotation = ramp_rot;
        b.friction = 0.35;
    }

    // Marbles resting near the high (-X) end of the ramp.
    for i in 0..6 {
        let local = Vec3::new(
            -1.5 + i as f64 * 0.34,
            0.1 + 0.17,
            (i as f64 - 2.5) * 0.22,
        );
        let pos = center + ramp_rot * local;
        let id = w.spawn(ShapeKind::Sphere { radius: 0.17 }, pos);
        if let Some(b) = w.body_mut(id) {
            b.restitution = 0.2;
            b.friction = 0.25;
            // Gentle push down-slope (+X local for this orientation).
            b.linvel = ramp_rot * Vec3::new(0.6, 0.0, 0.0);
        }
    }

    // Domino chain on flat ground just beyond the low (+X) end of the ramp.
    for i in 0..11 {
        let x = 1.35 + i as f64 * 0.42;
        let id = w.spawn(
            ShapeKind::Box {
                hx: 0.06,
                hy: 0.36,
                hz: 0.22,
            },
            Vec3::new(x, 0.36, 0.0),
        );
        if let Some(b) = w.body_mut(id) {
            b.color = crate::world::PALETTE[i % crate::world::PALETTE.len()];
            b.friction = 0.6;
            b.restitution = 0.05;
        }
    }

    // Catch blocks at the end of the chain.
    for i in 0..3 {
        let id = w.spawn(
            ShapeKind::Box {
                hx: 0.3,
                hy: 0.3,
                hz: 0.3,
            },
            Vec3::new(6.1 + i as f64 * 0.7, 0.3, 0.0),
        );
        if let Some(b) = w.body_mut(id) {
            b.color = [0.3, 0.55, 0.95, 1.0];
        }
    }

    w
}

fn orbital_two_body() -> World {
    let mut settings = WorldSettings::default();
    settings.gravity = Vec3::zeros();
    settings.mutual_gravity = true;
    settings.gravity_constant = 6.67430e-11; // real G, SI
    settings.background = [0.015, 0.018, 0.04];
    settings.ambient = 0.35;
    settings.grid_enabled = false;
    let mut w = World::new(settings);

    // Central star/planet: radius 1 m, mass 5e11 kg (chosen so the orbit at
    // r = 6 m has a visible, stable speed under real G).
    let star = w.spawn_ex(
        ShapeKind::Sphere { radius: 1.0 },
        Vec3::zeros(),
        Quat::identity(),
        1000.0,
        true,
        [1.0, 0.78, 0.3, 1.0],
    );
    if let Some(b) = w.body_mut(star) {
        b.set_mass(5.0e11);
        b.name = "Primary".to_string();
        b.restitution = 0.0;
        // Space is drag-free so orbital energy is conserved.
        b.lin_damping = 0.0;
        b.ang_damping = 0.0;
    }

    // Orbiting body at r = 6 m in the XZ plane with circular velocity
    // v = sqrt(G M / r).
    let r = 6.0_f64;
    let gm = 6.67430e-11 * 5.0e11;
    let v_circ = (gm / r).sqrt();
    let planet = w.spawn_ex(
        ShapeKind::Sphere { radius: 0.32 },
        Vec3::new(r, 0.0, 0.0),
        Quat::identity(),
        1000.0,
        true,
        [0.35, 0.6, 0.95, 1.0],
    );
    if let Some(b) = w.body_mut(planet) {
        b.linvel = Vec3::new(0.0, 0.0, v_circ);
        b.name = "Companion".to_string();
        b.restitution = 0.0;
        b.lin_damping = 0.0;
        b.ang_damping = 0.0;
    }

    w
}
