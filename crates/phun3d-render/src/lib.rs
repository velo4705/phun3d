//! Phun3D rendering crate: stylized wgpu renderer, orbit camera, mesh
//! tessellation, line batches and scene synchronisation.

pub mod camera;
pub mod lines;
pub mod mesh;
pub mod renderer;
pub mod scene;

pub use camera::OrbitCamera;
pub use lines::{LineBatch, LineVertex};
pub use mesh::{MeshData, Vertex};
pub use renderer::{
    linearize_color, GpuMesh, GpuObject, MeshDraw, ParticleBatch, ParticleInstance, Renderer,
    RendererError,
};
pub use scene::{PreparedFrame, SceneCache};
