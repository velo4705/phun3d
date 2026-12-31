// Phun3D stylized mesh shader: soft cel bands, hemisphere fill and rim.

struct GlobalUniform {
  view_proj: mat4x4<f32>,
  camera_pos: vec4<f32>,
  light_dir: vec4<f32>,
  ambient: f32,
  _pad0: f32,
  _pad1: f32,
  _pad2: f32,
};

struct ObjectUniform {
  model: mat4x4<f32>,
  color: vec4<f32>,
  // x = emissive mix, y = outline width
  params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> global: GlobalUniform;
@group(1) @binding(0) var<uniform> object: ObjectUniform;

struct VertexInput {
  @location(0) position: vec3<f32>,
  @location(1) normal: vec3<f32>,
};

struct VertexOutput {
  @builtin(position) clip_position: vec4<f32>,
  @location(0) normal: vec3<f32>,
  @location(1) world_pos: vec3<f32>,
};

fn model_normal() -> mat3x3<f32> {
  return mat3x3<f32>(
    object.model[0].xyz,
    object.model[1].xyz,
    object.model[2].xyz,
  );
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
  let world = object.model * vec4<f32>(in.position, 1.0);
  var out: VertexOutput;
  out.clip_position = global.view_proj * world;
  out.world_pos = world.xyz;
  out.normal = normalize(model_normal() * in.normal);
  return out;
}

@vertex
fn vs_outline(in: VertexInput) -> VertexOutput {
  let expanded = in.position + in.normal * object.params.y;
  let world = object.model * vec4<f32>(expanded, 1.0);
  var out: VertexOutput;
  out.clip_position = global.view_proj * world;
  out.world_pos = world.xyz;
  out.normal = normalize(model_normal() * in.normal);
  return out;
}

fn shade(in: VertexOutput) -> vec4<f32> {
  let n = normalize(in.normal);
  let l = normalize(global.light_dir.xyz);
  let ndl = max(dot(n, l), 0.0);

  // Four-band cel ramp.
  var band: f32 = 0.42;
  if (ndl > 0.85) {
    band = 1.0;
  } else if (ndl > 0.55) {
    band = 0.82;
  } else if (ndl > 0.25) {
    band = 0.62;
  }

  let base = object.color.rgb;
  let amb = global.ambient;
  var lit = base * (amb + (1.0 - amb) * band);

  // Soft fill from the opposite side.
  let fill_dir = normalize(vec3<f32>(-l.x, 0.35, -l.z));
  lit += base * max(dot(n, fill_dir), 0.0) * 0.14;

  // Cartoon rim light.
  let view_dir = normalize(global.camera_pos.xyz - in.world_pos);
  let rim = pow(1.0 - max(dot(n, view_dir), 0.0), 3.0);
  lit += rim * vec3<f32>(0.10, 0.13, 0.20);

  let emissive = clamp(object.params.x, 0.0, 1.0);
  let color = mix(lit, base, emissive);
  return vec4<f32>(color, object.color.a);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
  return shade(in);
}

@fragment
fn fs_outline(in: VertexOutput) -> @location(0) vec4<f32> {
  return vec4<f32>(0.045, 0.05, 0.085, 1.0);
}
