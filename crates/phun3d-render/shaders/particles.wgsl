// Instanced particle rendering (SPH fluid spheres).

struct GlobalUniform {
  view_proj: mat4x4<f32>,
  camera_pos: vec4<f32>,
  light_dir: vec4<f32>,
  ambient: f32,
  _pad0: f32,
  _pad1: f32,
  _pad2: f32,
};

@group(0) @binding(0) var<uniform> global: GlobalUniform;

struct VertexInput {
  @location(0) position: vec3<f32>,
  @location(1) normal: vec3<f32>,
};

struct InstanceInput {
  @location(2) m0: vec4<f32>,
  @location(3) m1: vec4<f32>,
  @location(4) m2: vec4<f32>,
  @location(5) m3: vec4<f32>,
  @location(6) color: vec4<f32>,
};

struct VertexOutput {
  @builtin(position) clip_position: vec4<f32>,
  @location(0) normal: vec3<f32>,
  @location(1) world_pos: vec3<f32>,
  @location(2) color: vec4<f32>,
};

@vertex
fn vs_main(in: VertexInput, inst: InstanceInput) -> VertexOutput {
  let model = mat4x4<f32>(inst.m0, inst.m1, inst.m2, inst.m3);
  let world = model * vec4<f32>(in.position, 1.0);
  var out: VertexOutput;
  out.clip_position = global.view_proj * world;
  out.world_pos = world.xyz;
  out.normal = normalize(mat3x3<f32>(
    model[0].xyz, model[1].xyz, model[2].xyz
  ) * in.normal);
  out.color = inst.color;
  return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
  let n = normalize(in.normal);
  let l = normalize(global.light_dir.xyz);
  let ndl = max(dot(n, l), 0.0);
  let band = select(0.5, 0.95, ndl > 0.5);
  let base = in.color.rgb;
  let lit = base * (global.ambient + (1.0 - global.ambient) * band);
  let view_dir = normalize(global.camera_pos.xyz - in.world_pos);
  let rim = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0);
  return vec4(lit + rim * vec3(0.12, 0.16, 0.24), in.color.a);
}
