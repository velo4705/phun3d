//! wgpu device/surface/pipelines and frame recording for the 3D scene.

use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::camera::OrbitCamera;
use crate::lines::LineBatch;
use crate::mesh::{MeshData, Vertex};

/// Uniform block shared by all pipelines (group 0).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobalUniform {
    view_proj: [f32; 16],
    camera_pos: [f32; 4],
    light_dir: [f32; 4],
    ambient: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

/// Per-object uniform block (group 1).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjectUniform {
    model: [f32; 16],
    color: [f32; 4],
    params: [f32; 4],
}

/// A GPU mesh (indexed triangle list).
pub struct GpuMesh {
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    index_count: u32,
}

/// Persistent per-object uniform buffer + bind group.
pub struct GpuObject {
    buffer: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl GpuObject {
    /// Update the object's transform/colour/parameters.
    pub fn update(
        &self,
        queue: &wgpu::Queue,
        model: [f32; 16],
        color: [f32; 4],
        emissive: f32,
        outline_width: f32,
    ) {
        let u = ObjectUniform {
            model,
            color,
            params: [emissive, outline_width, 0.0, 0.0],
        };
        queue.write_buffer(&self.buffer, 0, bytemuck::bytes_of(&u));
    }
}

/// A mesh paired with its object uniforms for one draw.
pub struct MeshDraw<'a> {
    pub mesh: &'a GpuMesh,
    pub object: &'a GpuObject,
    pub outline_width: f32,
}

/// Instanced particle data.
pub struct ParticleBatch<'a> {
    pub buffer: &'a wgpu::Buffer,
    pub count: u32,
}

/// The wgpu renderer.
pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    format_srgb: bool,

    depth_texture: wgpu::Texture,
    depth_view: wgpu::TextureView,

    global_buffer: wgpu::Buffer,
    global_bind_group: wgpu::BindGroup,
    object_bind_group_layout: wgpu::BindGroupLayout,

    mesh_pipeline: wgpu::RenderPipeline,
    outline_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    particle_pipeline: wgpu::RenderPipeline,

    unit_sphere: GpuMesh,

    line_buffer: wgpu::Buffer,
    line_capacity_bytes: u64,
}

impl Renderer {
    /// Create a renderer for a native window with its initial pixel size.
    pub fn new<W>(window: Arc<W>, width: u32, height: u32) -> Result<Self, RendererError>
    where
        W: raw_window_handle::HasWindowHandle
            + raw_window_handle::HasDisplayHandle
            + Send
            + Sync
            + 'static,
    {
        pollster::block_on(Self::new_async(window, width, height))
    }

    async fn new_async<W>(window: Arc<W>, width: u32, height: u32) -> Result<Self, RendererError>
    where
        W: raw_window_handle::HasWindowHandle
            + raw_window_handle::HasDisplayHandle
            + Send
            + Sync
            + 'static,
    {
        // Honor WGPU_BACKEND (e.g. WGPU_BACKEND=gl) when set, otherwise all.
        let backends = wgpu::Backends::from_env().unwrap_or_else(wgpu::Backends::all);
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        let surface = instance.create_surface(window)?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await?;

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("phun3d-device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                ..Default::default()
            })
            .await?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);
        let format_srgb = format.is_srgb();

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width.max(1),
            height: height.max(1),
            present_mode: wgpu::PresentMode::Fifo,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes.first().copied().unwrap_or_default(),
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let (depth_texture, depth_view) = create_depth(&device, config.width, config.height);

        let global_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("global-uniform"),
            size: std::mem::size_of::<GlobalUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let global_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("global-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let global_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("global-bg"),
            layout: &global_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: global_buffer.as_entire_binding(),
            }],
        });

        let object_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("object-bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let mesh_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mesh-shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "../shaders/mesh.wgsl"
            ))),
        });
        let line_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("line-shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "../shaders/lines.wgsl"
            ))),
        });
        let particle_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("particle-shader"),
            source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(include_str!(
                "../shaders/particles.wgsl"
            ))),
        });

        let mesh_vertex_layout = vertex_layout::<Vertex>(&[
            (0, wgpu::VertexFormat::Float32x3, 0),
            (1, wgpu::VertexFormat::Float32x3, 12),
        ]);
        let line_vertex_layout = vertex_layout::<crate::lines::LineVertex>(&[
            (0, wgpu::VertexFormat::Float32x3, 0),
            (1, wgpu::VertexFormat::Float32x4, 12),
        ]);
        let particle_instance_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<ParticleInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                attr(2, wgpu::VertexFormat::Float32x4, 0),
                attr(3, wgpu::VertexFormat::Float32x4, 16),
                attr(4, wgpu::VertexFormat::Float32x4, 32),
                attr(5, wgpu::VertexFormat::Float32x4, 48),
                attr(6, wgpu::VertexFormat::Float32x4, 64),
            ],
        };

        let mesh_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("mesh-layout"),
                bind_group_layouts: &[&global_layout, &object_layout],
                push_constant_ranges: &[],
            });
        let simple_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("simple-layout"),
            bind_group_layouts: &[&global_layout],
            push_constant_ranges: &[],
        });

        let color_target = Some(wgpu::ColorTargetState {
            format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        });
        let depth_state = wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };

        let mesh_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mesh-pipeline"),
            layout: Some(&mesh_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &mesh_module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[mesh_vertex_layout.clone()],
            },
            fragment: Some(wgpu::FragmentState {
                module: &mesh_module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[color_target.clone()],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(depth_state.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let outline_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("outline-pipeline"),
            layout: Some(&mesh_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &mesh_module,
                entry_point: Some("vs_outline"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[mesh_vertex_layout],
            },
            fragment: Some(wgpu::FragmentState {
                module: &mesh_module,
                entry_point: Some("fs_outline"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[color_target.clone()],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Front),
                ..Default::default()
            },
            depth_stencil: Some(depth_state),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("line-pipeline"),
            layout: Some(&simple_layout),
            vertex: wgpu::VertexState {
                module: &line_module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[line_vertex_layout],
            },
            fragment: Some(wgpu::FragmentState {
                module: &line_module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[color_target.clone()],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let particle_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("particle-pipeline"),
            layout: Some(&simple_layout),
            vertex: wgpu::VertexState {
                module: &particle_module,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[
                    vertex_layout::<Vertex>(&[
                        (0, wgpu::VertexFormat::Float32x3, 0),
                        (1, wgpu::VertexFormat::Float32x3, 12),
                    ]),
                    particle_instance_layout,
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &particle_module,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[color_target],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: Some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let unit_sphere = Self::create_mesh_with(&device, &MeshData::from_shape(
            &phun3d_core::shape::ShapeKind::Sphere { radius: 1.0 },
        ));

        let line_capacity_bytes = 4096;
        let line_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("line-buffer"),
            size: line_capacity_bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Ok(Self {
            surface,
            device,
            queue,
            config,
            format_srgb,
            depth_texture,
            depth_view,
            global_buffer,
            global_bind_group,
            object_bind_group_layout: object_layout,
            mesh_pipeline,
            outline_pipeline,
            line_pipeline,
            particle_pipeline,
            unit_sphere,
            line_buffer,
            line_capacity_bytes,
        })
    }

    // ---- Accessors --------------------------------------------------------

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn surface(&self) -> &wgpu::Surface<'static> {
        &self.surface
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn is_srgb(&self) -> bool {
        self.format_srgb
    }

    pub fn depth_view(&self) -> &wgpu::TextureView {
        &self.depth_view
    }

    /// Reconfigure the surface and depth buffer after a resize.
    pub fn resize(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.config.width && height == self.config.height {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        let (tex, view) = create_depth(&self.device, width, height);
        self.depth_texture = tex;
        self.depth_view = view;
    }

    // ---- Resource creation ------------------------------------------------

    pub fn create_mesh(&self, data: &MeshData) -> GpuMesh {
        Self::create_mesh_with(&self.device, data)
    }

    fn create_mesh_with(device: &wgpu::Device, data: &MeshData) -> GpuMesh {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh-vertices"),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh-indices"),
            contents: bytemuck::cast_slice(&data.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        GpuMesh {
            vertex_buffer,
            index_buffer,
            index_count: data.indices.len() as u32,
        }
    }

    pub fn create_object(&self) -> GpuObject {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("object-uniform"),
            size: std::mem::size_of::<ObjectUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("object-bg"),
            layout: &self.object_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buffer.as_entire_binding(),
            }],
        });
        GpuObject { buffer, bind_group }
    }

    /// Create/recreate an instance buffer with the given bytes.
    pub fn create_instance_buffer(&self, bytes: &[u8]) -> wgpu::Buffer {
        self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("particle-instances"),
            contents: bytes,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        })
    }

    // ---- Frame recording --------------------------------------------------

    /// Record the full 3D scene into `encoder` (one render pass).
    #[allow(clippy::too_many_arguments)]
    pub fn render_scene(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        camera: &OrbitCamera,
        width: u32,
        height: u32,
        clear: wgpu::Color,
        meshes: &[MeshDraw<'_>],
        lines: &LineBatch,
        particles: Option<&ParticleBatch<'_>>,
    ) {
        let aspect = width as f32 / height.max(1) as f32;
        let eye = camera.eye_array();
        let global = GlobalUniform {
            view_proj: camera.view_proj_array(aspect),
            camera_pos: [eye[0], eye[1], eye[2], 1.0],
            // Key light direction (toward the light).
            light_dir: [0.45, 0.85, 0.35, 0.0],
            ambient: 0.5,
            _pad0: 0.0,
            _pad1: 0.0,
            _pad2: 0.0,
        };
        self.queue
            .write_buffer(&self.global_buffer, 0, bytemuck::bytes_of(&global));

        // Upload lines (grow the buffer if needed).
        let line_bytes = bytemuck::cast_slice(&lines.vertices);
        if !line_bytes.is_empty() {
            if line_bytes.len() as u64 > self.line_capacity_bytes {
                let new_cap = (line_bytes.len() as u64).next_power_of_two();
                self.line_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("line-buffer"),
                    size: new_cap,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.line_capacity_bytes = new_cap;
            }
            self.queue
                .write_buffer(&self.line_buffer, 0, line_bytes);
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("phun3d-main-pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        // Opaque cartoony bodies (outline hull then filled mesh).
        for draw in meshes {
            if draw.outline_width > 0.0 {
                pass.set_pipeline(&self.outline_pipeline);
                pass.set_bind_group(0, &self.global_bind_group, &[]);
                pass.set_bind_group(1, &draw.object.bind_group, &[]);
                pass.set_vertex_buffer(0, draw.mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(draw.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..draw.mesh.index_count, 0, 0..1);
            }

            pass.set_pipeline(&self.mesh_pipeline);
            pass.set_bind_group(0, &self.global_bind_group, &[]);
            pass.set_bind_group(1, &draw.object.bind_group, &[]);
            pass.set_vertex_buffer(0, draw.mesh.vertex_buffer.slice(..));
            pass.set_index_buffer(draw.mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..draw.mesh.index_count, 0, 0..1);
        }

        // Instanced particles.
        if let Some(batch) = particles
            && batch.count > 0
        {
            pass.set_pipeline(&self.particle_pipeline);
            pass.set_bind_group(0, &self.global_bind_group, &[]);
            pass.set_vertex_buffer(0, self.unit_sphere.vertex_buffer.slice(..));
            pass.set_vertex_buffer(1, batch.buffer.slice(..));
            pass.set_index_buffer(
                self.unit_sphere.index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            pass.draw_indexed(
                0..self.unit_sphere.index_count,
                0,
                0..batch.count,
            );
        }

        // Lines / overlays.
        if !lines.vertices.is_empty() {
            pass.set_pipeline(&self.line_pipeline);
            pass.set_bind_group(0, &self.global_bind_group, &[]);
            pass.set_vertex_buffer(0, self.line_buffer.slice(..));
            pass.draw(0..lines.vertices.len() as u32, 0..1);
        }
    }
}

/// Per-instance particle data uploaded to the GPU.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct ParticleInstance {
    /// Column-major model matrix.
    pub model: [f32; 16],
    pub color: [f32; 4],
}

fn attr(location: u32, format: wgpu::VertexFormat, offset: u64) -> wgpu::VertexAttribute {
    wgpu::VertexAttribute {
        format,
        offset,
        shader_location: location,
    }
}

fn vertex_layout<V: Pod>(attrs: &[(u32, wgpu::VertexFormat, u64)]) -> wgpu::VertexBufferLayout<'_> {
    // Leak-free approach: build attributes as a static-ish vec per call is not
    // possible with references; callers pass small fixed lists. We construct
    // the layout with a leaked Vec? Instead, use a fixed maximum via a local
    // array. Our formats use at most 2 attributes, so handle that explicitly.
    let _ = std::marker::PhantomData::<V>;
    let attributes: Vec<wgpu::VertexAttribute> = attrs
        .iter()
        .map(|(loc, fmt, off)| attr(*loc, *fmt, *off))
        .collect();
    // The layout borrows the attributes Vec; callers only need it during
    // pipeline creation within this function, so return an owned layout that
    // points into a leaked box. Pipeline creation copies the data, so leaking
    // a tiny Vec per pipeline is acceptable (4 calls).
    let attributes: &'static [wgpu::VertexAttribute] = Box::leak(attributes.into_boxed_slice());
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<V>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes,
    }
}

fn create_depth(device: &wgpu::Device, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth-texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// Convert an sRGB colour to linear when the output target is sRGB.
pub fn linearize_color(c: [f32; 4], srgb_target: bool) -> [f32; 4] {
    if !srgb_target {
        return c;
    }
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), c[3]]
}

fn srgb_to_linear(x: f32) -> f32 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

/// Errors creating the renderer.
#[derive(Debug)]
pub enum RendererError {
    Surface(wgpu::CreateSurfaceError),
    Adapter(wgpu::RequestAdapterError),
    Device(wgpu::RequestDeviceError),
}

impl std::fmt::Display for RendererError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RendererError::Surface(e) => write!(f, "surface error: {e}"),
            RendererError::Adapter(e) => write!(f, "adapter error: {e}"),
            RendererError::Device(e) => write!(f, "device error: {e}"),
        }
    }
}

impl std::error::Error for RendererError {}

impl From<wgpu::CreateSurfaceError> for RendererError {
    fn from(e: wgpu::CreateSurfaceError) -> Self {
        RendererError::Surface(e)
    }
}
impl From<wgpu::RequestAdapterError> for RendererError {
    fn from(e: wgpu::RequestAdapterError) -> Self {
        RendererError::Adapter(e)
    }
}
impl From<wgpu::RequestDeviceError> for RendererError {
    fn from(e: wgpu::RequestDeviceError) -> Self {
        RendererError::Device(e)
    }
}
