<div align="center">

# Phun3D

<!-- ADD YOUR OWN INFO -->
Phun3D is an **open-source multiphysics sandbox** written in Rust + WGPU. Inspired by Algodoo and Phun, we add a **third dimension** to introduce all of the three together: Length, Breadth and Height.
This sandbox takes place in a **3D spatial canvas** (or a "baseplate"). Like Phun, you can tweak physics "**for fun**".

> [!NOTE]
> This is currently in **ALPHA**. The following screenshot will prove how the engine will look if seen, but not how the engine delivers in the correct way. There is no binary available **YET**, but you can try cloning this repository and running `run.sh` to check it out.

<img src="media/alpha-ss.png" width="800" alt="Alpha Screenshot of Phun3D. Many cases need to be applied." />

</div>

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
