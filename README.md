# Phun3D

**An open-source 3D multiphysics sandbox in Rust** — the playful, tactile
toy-box spirit of *Algodoo / Phun*, expanded into a boundless 3D space, backed
by deterministic double-precision (`f64`) variational mechanics and clean
scientific visualisation.

![status](https://img.shields.io/badge/status-MVP-ff8844)
![rust](https://img.shields.io/badge/rust-1.88%2B-orange)
![physics](https://img.shields.io/badge/physics-f64%20SI-blue)
![graphics](https://img.shields.io/badge/graphics-wgpu%2027%20%2B%20egui%200.33-7c5cff)

---

## ✨ What you can do

- **Play immediately** in a colourful, cartoony 3D world with soft cel shading,
  inverted-hull outlines, anti-aliased lines and a customisable sky/grid.
- **Five starter templates**: Empty Zero-G Void, Earth Gravity Sandbox,
  Optics & Laser Table, Marble Contraption and Orbital Two-Body System.
- **Create geometry**: boxes, spheres, cylinders, click-to-extrude polygon
  sketches, parametric gears, freehand brushes, infinite planes, ropes and
  chains.
- **Touch the simulation**: spring-damped click-and-drag tethers, Move / Rotate
  / Scale gizmos, Clone, Delete, plane **Slice** (boxes and polygon/gear
  profiles), and a global **Shake** impulse.
- **Mechanical elements**: damped springs, rigid rods, motorised ball-socket
  hinges, offset thrusters, point gravity/magnetic attractors.
- **Fluids**: an SPH particle fluid (Poly6 density, Spiky pressure, viscosity)
  with spatial-hash neighbours and collision against planes/spheres/boxes.
- **Optics**: lasers, reflective mirrors and refractive spherical lenses with
  exact Snell refraction (including total internal reflection), traced every
  frame against optics and rigid colliders.
- **Scientific mode**: live 3D velocity / force / momentum arrows with X/Y/Z
  component decomposition and angle arcs, plus dockable `egui_plot` charts of
  kinetic / potential / total energy, speed, position and momentum.
- **Save & share** human-readable `.phun3d` JSON scenes (Save/Load files and a
  copy/paste JSON panel).

The physics core is headless and fully unit/integration tested.

---

## 🏗️ Architecture

A clean Cargo workspace keeps simulation, rendering and UI decoupled:

```
phun3d/
├─ Cargo.toml                 # workspace + pinned dependency set
└─ crates/
   ├─ phun3d-core/            # f64 physics, no rendering/UI
   │  ├─ math.rs              # nalgebra aliases, SI constants, deterministic RNG
   │  ├─ ids.rs               # BodyId / ConstraintId / OpticId
   │  ├─ shape.rs             # serializable ShapeKind -> parry SharedShape
   │  ├─ polygon.rs           # ear clipping, gear outline, half-plane clipping
   │  ├─ body.rs              # mass/inertia, point forces & impulses, energy
   │  ├─ collision.rs         # spatial-hash broadphase + parry manifolds/raycast
   │  ├─ solver.rs            # sequential impulses: contacts, rods, hinges, motors
   │  ├─ constraint.rs        # springs, rods, hinges, thrusters, attractors
   │  ├─ particles.rs         # SPH fluid + spatial hash + colliders
   │  ├─ optics.rs            # reflection / Snell refraction ray tracer
   │  ├─ telemetry.rs         # 60 Hz ring buffers for plots
   │  ├─ tools.rs             # plane slicing + global shake
   │  ├─ scene.rs             # versioned .phun3d envelope + JSON IO
   │  ├─ templates.rs         # the five starter scenes
   │  └─ world.rs             # World state + fixed-step integrator
   ├─ phun3d-render/          # wgpu renderer (no egui dependency)
   │  ├─ camera.rs            # f64 orbit camera, [0,1]-depth projection, rays
   │  ├─ mesh.rs              # CPU tessellation of every ShapeKind
   │  ├─ lines.rs             # line/arrow/arc/grid batch
   │  ├─ renderer.rs          # device/surface/pipelines + frame recording
   │  ├─ scene.rs             # World -> GPU meshes/objects/instanced particles
   │  └─ shaders/*.wgsl       # cel mesh + outline, lines, particles
   └─ phun3d-app/             # winit + egui-winit + egui-wgpu application
      └─ src/app/
         ├─ mod.rs            # event loop, state, fixed-step accumulator, keys
         ├─ frame.rs          # physics -> overlays -> 3D pass -> egui pass
         ├─ interaction.rs    # picking, grab tether, camera drag, gizmos
         ├─ actions.rs        # spawn/edit/constraint/scene-file actions
         ├─ overlays.rs       # grid, vectors, arcs, rays, trails, gizmo drawing
         ├─ ui.rs             # top bar, tool dock, inspector, plots, modals
         └─ tests.rs          # headless pointer/interaction tests
```

### Precision & units

- Everything in `phun3d-core` is **`f64`** with **SI units**: metres, kilograms,
  seconds; `g = 9.80665 m/s²`. Values are cast to `f32` only when building GPU
  buffers.
- The fixed sub-step is **`1/240 s`** (`FIXED_DT`). The frame loop uses an
  accumulator clamped to 16 steps/frame to avoid a spiral of death.

### Integrator (variational / symplectic)

For separable Lagrangians the world uses **symplectic (semi-implicit) Euler**,
a variational integrator that preserves a modified Hamiltonian instead of
drifting energy like explicit Euler:

```
# per fixed step h = 1/240
F  = gravity + attractors + mutual gravity + thrusters + spring tethers
v += (F / m) h + I⁻¹ τ h          # kick (forces)
v *= exp(-damping h)
# collision detection (parry contact manifolds on a spatial hash)
# sequential-impulse solve:
#   normal impulses + Baumgarte bias + restitution,
#   Coulomb friction cone, bilateral rods, 3-axis ball joints + motors
x += v h                           # drift (positions)
q += 0.5 * ω_quat * q h            # orientation
```

Contacts use parry3d-f64's GJK/EPA-based manifold generator; the broadphase is a
deterministic spatial hash with infinite planes handled separately. The
telemetry graphs make the bounded energy behaviour directly observable.

---

## 🚀 Build & run

### Prerequisites

- Rust **1.88+** (edition 2024; tested with 1.99).
- A Vulkan, Metal, DX12 or WebGPU-capable GPU/driver. On Linux, `wgpu`/`winit`
  load X11/Wayland/Vulkan libraries at runtime (`libX11`, `libxcb`,
  `libxkbcommon`, `libvulkan`, …); the system packages providing them must be
  present. No `-dev` headers or `pkg-config` are required because the windowing
  and graphics libraries are loaded dynamically.

```bash
cargo run -p phun3d-app --release     # optimised
# or, for fast iteration:
cargo run -p phun3d-app
```

A convenience wrapper is provided for minimal/Nix-managed Linux environments:

```bash
./run.sh
```

> **Linux library path (NixOS / minimal shells / Flatpak):** `winit`/`wgpu`
> `dlopen` X11, xkbcommon, GL and Vulkan libraries. `./run.sh` automatically
> collects them from `/usr/lib/x86_64-linux-gnu` (Flatpak/Debian) **and** from
> the exact versioned SONAMEs under `/nix/store/*/lib` (native NixOS), and
> wires up `/run/opengl-driver` ICD/DRI paths. If you run the binary directly,
> export `LD_LIBRARY_PATH` yourself. If Vulkan surface creation fails, try
> `WGPU_BACKEND=gl ./run.sh` (or `WGPU_BACKEND=vulkan`).

### Tests

```bash
cargo test --workspace
```

The suite currently covers polygon triangulation/clipping, gear outlines,
every collider build, the parry contact normal convention, JSON round-trips,
ball resting/bouncing, box stacking, spring contraction, SPH fluid stability,
orbital energy conservation, body slicing/shake, and headless pointer
spawn/grab/gizmo interactions.

---

## 🎮 Controls

| Input | Action |
| --- | --- |
| **Left drag on body** | Spring-damped grab tether |
| **Left drag empty space** | Orbit camera |
| **Right drag / middle drag** | Orbit |
| **Shift + right drag / middle drag** | Pan |
| **Wheel** | Zoom |
| **Click tool then click world** | Spawn primitive / optic / fluid / attractor |
| **Polygon tool** | Click ground points, **Enter** to extrude, **Esc** cancel |
| **Brush tool** | Drag a freehand stroke, release to solidify |
| **Rope / Chain** | Drag from anchor to end point |
| **Move / Rotate / Scale tools** | Drag the RGB gizmo handles |
| **Ctrl + click** | Add to multi-selection (for springs/hinges) |
| **Space** | Play / pause |
| **Delete / Backspace** | Delete selection |
| **Ctrl + D** | Clone · **Ctrl + S** Save · **Ctrl + O** Load |
| **F** | Frame selection · **Esc** Cancel interaction |

Tool shortcuts are shown in each button's tooltip (`V/G/R/S/B/O/C/P/E/F/N/Y/U/K/H/T/L/M/I/W/A`).

### Connecting mechanical elements

1. Select the first body, then **Ctrl+click** a second body.
2. Open the **Elements** tab and choose **Add Spring** or **Add Motor Hinge**.
   A hinge with only one body anchors that body to the world.
3. Select a body and use **Add Thruster**; tune force in the Elements list.

---

## 💾 Scene files

Scenes are versioned JSON with a small envelope:

```json
{
  "format": "phun3d.scene",
  "format_version": 1,
  "name": "My Scene",
  "world": { "settings": { ... }, "bodies": [ ... ], "constraints": [ ... ] }
}
```

- **Save** writes `scenes/<name>.phun3d` and `scenes/quicksave.phun3d`.
- **Load** restores `scenes/quicksave.phun3d`.
- **JSON** opens a text panel to export/copy or paste/apply a scene — handy for
  sharing without filesystem access.

Colliders, force accumulators and telemetry are transient and rebuilt on load.

---

## 🌍 Platform support

- **Linux (X11)** is developed and verified here (window, wgpu device,
  rendering and screenshots). The same `winit`/`wgpu` stack targets Wayland,
  Windows (DX12) and macOS (Metal) from one codebase.
- **WebAssembly**: `phun3d-core` is platform-neutral and passes
  `cargo check -p phun3d-core --target wasm32-unknown-unknown`; the renderer
  uses portable `wgpu` + WGSL. Shipping the full browser build additionally
  requires async `wgpu` initialisation and a `winit` web canvas /
  `wasm-bindgen` shell (the native entry uses blocking `pollster` init). This
  is the next platform milestone.

---

## 🧭 Roadmap ideas

Interactive CSG plane slicing of arbitrary convex/trimesh shapes (parry's
`query::split` is the intended path), two-way fluid↔rigid coupling,
convex-decomposed concave extrusions, motor/hinge angle limits, in-world text
labels for vector readouts, and the WASM shell.

---

## 📄 License

MIT — see [LICENSE](LICENSE).
