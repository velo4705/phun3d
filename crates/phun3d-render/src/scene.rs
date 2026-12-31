//! Synchronisation between the physics [`World`] and GPU resources.

use std::collections::{HashMap, HashSet};

use nalgebra::{Matrix4, Vector4};

use phun3d_core::ids::{BodyId, OpticId};
use phun3d_core::shape::ShapeKind;
use phun3d_core::world::World;

use crate::mesh::MeshData;
use crate::renderer::{
    linearize_color, GpuMesh, GpuObject, MeshDraw, ParticleBatch, ParticleInstance, Renderer,
};

struct BodyGpu {
    mesh: GpuMesh,
    object: GpuObject,
    shape: ShapeKind,
}

/// Per-frame prepared draw data, borrowing the cache's GPU resources.
pub struct PreparedFrame<'a> {
    pub draws: Vec<MeshDraw<'a>>,
    pub particles: Option<ParticleBatch<'a>>,
}

/// Owns persistent GPU resources for every body, optic and the particle pool.
#[derive(Default)]
pub struct SceneCache {
    bodies: HashMap<BodyId, BodyGpu>,
    optics: HashMap<OpticId, (GpuMesh, GpuObject)>,
    emitters: HashMap<u64, (GpuMesh, GpuObject)>,
    particle_buffer: Option<wgpu::Buffer>,
    particle_capacity: usize,
}

impl SceneCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Upload the current world state and return draw descriptors.
    pub fn prepare<'a>(
        &'a mut self,
        renderer: &Renderer,
        world: &World,
        selected: Option<BodyId>,
    ) -> PreparedFrame<'a> {
        let srgb = renderer.is_srgb();

        // ---- Rigid bodies --------------------------------------------------
        let mut alive: HashSet<BodyId> = HashSet::with_capacity(world.bodies.len());
        for body in &world.bodies {
            alive.insert(body.id);
            let entry = self.bodies.entry(body.id).or_insert_with(|| BodyGpu {
                mesh: renderer.create_mesh(&MeshData::from_shape(&body.shape)),
                object: renderer.create_object(),
                shape: body.shape.clone(),
            });
            if entry.shape != body.shape {
                entry.mesh = renderer.create_mesh(&MeshData::from_shape(&body.shape));
                entry.shape = body.shape.clone();
            }

            let model = isometry_to_array(&body.shape_isometry());
            let outline = outline_width(&body.shape);
            let emissive = if selected == Some(body.id) { 0.22 } else { 0.0 };
            let color = linearize_color(body.color, srgb);
            entry
                .object
                .update(renderer.queue(), model, color, emissive, outline);
        }
        self.bodies.retain(|id, _| alive.contains(id));

        let mut draws = Vec::with_capacity(world.bodies.len() + world.optics.len() + world.emitters.len());
        for body in &world.bodies {
            if let Some(gpu) = self.bodies.get(&body.id) {
                draws.push(MeshDraw {
                    mesh: &gpu.mesh,
                    object: &gpu.object,
                    outline_width: outline_width(&body.shape),
                });
            }
        }

        // ---- Optical objects (mirrors / lenses): create + update ---------
        let mut optic_alive: HashSet<OpticId> = HashSet::new();
        for optic in &world.optics {
            optic_alive.insert(optic.id);
            let entry = self.optics.entry(optic.id).or_insert_with(|| {
                let shape = match optic.kind {
                    phun3d_core::OpticKind::Mirror { width, height } => ShapeKind::Box {
                        hx: width * 0.5,
                        hy: height * 0.5,
                        hz: 0.02,
                    },
                    phun3d_core::OpticKind::Lens { radius } => ShapeKind::Sphere { radius },
                };
                (
                    renderer.create_mesh(&MeshData::from_shape(&shape)),
                    renderer.create_object(),
                )
            });
            let iso = phun3d_core::math::Iso3::from_parts(
                phun3d_core::math::Translation3::from(optic.position),
                optic.rotation,
            );
            let model = isometry_to_array(&iso);
            let color =
                linearize_color([optic.color[0], optic.color[1], optic.color[2], 1.0], srgb);
            entry.1.update(renderer.queue(), model, color, 0.05, 0.018);
        }
        self.optics.retain(|id, _| optic_alive.contains(id));
        for optic in &world.optics {
            if let Some((mesh, object)) = self.optics.get(&optic.id) {
                draws.push(MeshDraw {
                    mesh,
                    object,
                    outline_width: 0.018,
                });
            }
        }

        // ---- Laser emitters (small glowing spheres): create + update -----
        let mut emitter_alive: HashSet<u64> = HashSet::new();
        for emitter in &world.emitters {
            emitter_alive.insert(emitter.id);
            let entry = self.emitters.entry(emitter.id).or_insert_with(|| {
                let mesh = renderer.create_mesh(&MeshData::from_shape(&ShapeKind::Sphere {
                    radius: 0.14,
                }));
                (mesh, renderer.create_object())
            });
            let iso = phun3d_core::math::Iso3::from_parts(
                phun3d_core::math::Translation3::from(emitter.position),
                phun3d_core::math::Quat::identity(),
            );
            let model = isometry_to_array(&iso);
            let color =
                linearize_color([emitter.color[0], emitter.color[1], emitter.color[2], 1.0], srgb);
            entry.1.update(renderer.queue(), model, color, 0.85, 0.0);
        }
        self.emitters.retain(|id, _| emitter_alive.contains(id));
        for emitter in &world.emitters {
            if let Some((mesh, object)) = self.emitters.get(&emitter.id) {
                draws.push(MeshDraw {
                    mesh,
                    object,
                    outline_width: 0.0,
                });
            }
        }

        // ---- Fluid particles (instanced) ----------------------------------
        let mut instances: Vec<ParticleInstance> = Vec::new();
        for fluid in &world.fluids {
            let color = linearize_color(fluid.color, srgb);
            for p in &fluid.particles {
                let scale = fluid.particle_radius as f32;
                let model = Matrix4::new_translation(&nalgebra::Vector3::new(
                    p.position.x as f32,
                    p.position.y as f32,
                    p.position.z as f32,
                )) * Matrix4::from_diagonal(&Vector4::new(scale, scale, scale, 1.0));
                let mut m = [0.0_f32; 16];
                m.copy_from_slice(model.as_slice());
                instances.push(ParticleInstance { model: m, color });
            }
        }

        let mut particle_batch = None;
        if !instances.is_empty() {
            if self.particle_capacity < instances.len() {
                let cap = instances.len().next_power_of_two();
                let bytes = cap * std::mem::size_of::<ParticleInstance>();
                self.particle_buffer = Some(renderer.create_instance_buffer(&vec![0u8; bytes]));
                self.particle_capacity = cap;
            }
            if let Some(buffer) = &self.particle_buffer {
                renderer
                    .queue()
                    .write_buffer(buffer, 0, bytemuck::cast_slice(&instances));
                particle_batch = Some(ParticleBatch {
                    buffer,
                    count: instances.len() as u32,
                });
            }
        }

        PreparedFrame {
            draws,
            particles: particle_batch,
        }
    }
}

fn outline_width(shape: &ShapeKind) -> f32 {
    if shape.is_plane() {
        return 0.0;
    }
    let he = shape.local_half_extents();
    let r = he.x.max(he.y).max(he.z);
    (r * 0.045).clamp(0.004, 0.06) as f32
}

fn isometry_to_array(iso: &phun3d_core::math::Iso3) -> [f32; 16] {
    let m = iso.to_homogeneous();
    let mf = m.map(|x| x as f32);
    let mut out = [0.0_f32; 16];
    out.copy_from_slice(mf.as_slice());
    out
}
