//! Phun3D application: winit event loop, frame orchestration and shared state.

mod actions;
mod frame;
mod icons;
mod interaction;
mod overlays;
mod ui;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use egui_wgpu::Renderer as EguiRenderer;
use egui_winit::State as EguiState;
use phun3d_core::ids::BodyId;
use phun3d_core::math::Vec3;
use phun3d_core::templates::TemplateKind;
use phun3d_core::world::World;
use phun3d_render::{OrbitCamera, Renderer, SceneCache};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::window::{Window, WindowId, WindowLevel};

use crate::app::interaction::{CameraDrag, GizmoDrag, Pointer, ShapeDrag};

/// The active creation / manipulation tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Move,
    Rotate,
    Scale,
    Box,
    Sphere,
    Cylinder,
    Polygon,
    Gear,
    Brush,
    Plane,
    Rope,
    Chain,
    Spring,
    Hinge,
    Thruster,
    Laser,
    Mirror,
    Lens,
    Fluid,
    Attractor,
}

impl Tool {
    /// Tools that place an object on a single click.
    pub fn is_click_spawn(self) -> bool {
        matches!(
            self,
            Tool::Box
                | Tool::Sphere
                | Tool::Cylinder
                | Tool::Gear
                | Tool::Plane
                | Tool::Laser
                | Tool::Mirror
                | Tool::Lens
                | Tool::Fluid
                | Tool::Attractor
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select / Grab",
            Tool::Move => "Move Gizmo",
            Tool::Rotate => "Rotate Gizmo",
            Tool::Scale => "Scale Gizmo",
            Tool::Box => "Box",
            Tool::Sphere => "Sphere",
            Tool::Cylinder => "Cylinder",
            Tool::Polygon => "Extruded Polygon",
            Tool::Gear => "Gear",
            Tool::Brush => "Freehand Brush",
            Tool::Plane => "Infinite Plane",
            Tool::Rope => "Rope",
            Tool::Chain => "Chain",
            Tool::Spring => "Spring",
            Tool::Hinge => "Motor Hinge",
            Tool::Thruster => "Thruster",
            Tool::Laser => "Laser",
            Tool::Mirror => "Mirror",
            Tool::Lens => "Lens",
            Tool::Fluid => "SPH Fluid",
            Tool::Attractor => "Attractor",
        }
    }

    fn shortcut(self) -> &'static str {
        match self {
            Tool::Select => "V",
            Tool::Move => "G",
            Tool::Rotate => "R",
            Tool::Scale => "S",
            Tool::Box => "B",
            Tool::Sphere => "O",
            Tool::Cylinder => "C",
            Tool::Polygon => "P",
            Tool::Gear => "E",
            Tool::Brush => "F",
            Tool::Plane => "N",
            Tool::Rope => "Y",
            Tool::Chain => "U",
            Tool::Spring => "K",
            Tool::Hinge => "H",
            Tool::Thruster => "T",
            Tool::Laser => "L",
            Tool::Mirror => "M",
            Tool::Lens => "I",
            Tool::Fluid => "W",
            Tool::Attractor => "A",
        }
    }
}

/// Which tab is active in the right dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RightTab {
    World,
    Body,
    Elements,
    Optics,
}

/// Persistent UI / tool state.
pub struct UiState {
    pub tool: Tool,
    pub playing: bool,
    pub show_templates: bool,
    pub show_json: bool,
    pub show_help: bool,
    pub show_telemetry: bool,
    pub show_world: bool,
    pub show_inspector: bool,
    pub right_tab: RightTab,

    pub spawn_scale: f32,
    pub poly_height: f32,
    pub gear_teeth: u32,
    /// Default extrusion depth (metres) for the Box tool's S2 stage.
    pub box_depth: f32,

    // Vector overlay toggles.
    pub ov_velocity: bool,
    pub ov_force: bool,
    pub ov_momentum: bool,
    pub ov_components: bool,
    pub ov_angles: bool,
    pub ov_grid: bool,
    pub ov_trails: bool,
    pub trail_all: bool,

    // Plot toggles.
    pub plot_energy: bool,
    pub plot_velocity: bool,
    pub plot_position: bool,
    pub plot_momentum: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            tool: Tool::Select,
            playing: true,
            show_templates: true,
            show_json: false,
            show_help: false,
            show_telemetry: false,
            show_world: false,
            show_inspector: false,
            right_tab: RightTab::World,
            spawn_scale: 1.0,
            poly_height: 1.0,
            gear_teeth: 12,
            box_depth: 1.0,
            ov_velocity: true,
            ov_force: false,
            ov_momentum: false,
            ov_components: true,
            ov_angles: true,
            ov_grid: true,
            ov_trails: false,
            trail_all: false,
            plot_energy: true,
            plot_velocity: true,
            plot_position: false,
            plot_momentum: false,
        }
    }
}

/// Top-level application state.
pub struct App {
    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    egui_ctx: egui::Context,
    egui_state: Option<EguiState>,
    egui_renderer: Option<EguiRenderer>,
    scene_cache: SceneCache,
    camera: OrbitCamera,

    world: World,
    template: TemplateKind,
    scene_name: String,

    ui: UiState,

    selected: Option<BodyId>,
    multi: Vec<BodyId>,

    pointer: Pointer,
    physical_size: (u32, u32),
    modifiers: ModifiersState,

    camera_drag: Option<CameraDrag>,
    left_orbit: Option<(f32, f32)>,
    gizmo_drag: Option<GizmoDrag>,
    shape_drag: Option<ShapeDrag>,

    // Polygon sketch (XZ ground points).
    sketch: Vec<[f64; 2]>,
    sketch_hover: Option<Vec3>,
    // Freehand brush stroke in world space.
    brush_points: Vec<Vec3>,
    // Rope / chain drag.
    rope_start: Option<Vec3>,
    rope_current: Option<Vec3>,

    trails: HashMap<BodyId, VecDeque<Vec3>>,

    last_instant: web_time::Instant,
    accumulator: f64,
    fps: f32,
    fps_timer: f32,
    fps_frames: u32,

    status: String,
    status_timer: f32,
    json_text: String,
    /// One-shot QA/screenshot auto-selection has run (env-gated).
    qa_select_done: bool,
}

impl App {
    fn new() -> Self {
        let template = TemplateKind::EarthSandbox;
        let world = template.build();
        Self {
            window: None,
            renderer: None,
            egui_ctx: egui::Context::default(),
            egui_state: None,
            egui_renderer: None,
            scene_cache: SceneCache::new(),
            camera: OrbitCamera::default(),
            world,
            template,
            scene_name: template.title().to_string(),
            ui: UiState::default(),
            selected: None,
            multi: Vec::new(),
            pointer: Pointer::default(),
            physical_size: (1280, 800),
            modifiers: ModifiersState::empty(),
            camera_drag: None,
            left_orbit: None,
            gizmo_drag: None,
            shape_drag: None,
            sketch: Vec::new(),
            sketch_hover: None,
            brush_points: Vec::new(),
            rope_start: None,
            rope_current: None,
            trails: HashMap::new(),
            last_instant: web_time::Instant::now(),
            accumulator: 0.0,
            fps: 60.0,
            fps_timer: 0.0,
            fps_frames: 0,
            status: String::from("Welcome to Phun3D — pick a template to begin."),
            status_timer: 6.0,
            json_text: String::new(),
            qa_select_done: false,
        }
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status = msg.into();
        self.status_timer = 4.0;
    }

    fn select_template(&mut self, kind: TemplateKind) {
        eprintln!("[phun3d] selecting template: {}", kind.title());
        self.world = kind.build();
        self.template = kind;
        self.scene_name = kind.title().to_string();
        self.selected = None;
        self.multi.clear();
        self.trails.clear();
        self.sketch.clear();
        self.brush_points.clear();
        self.rope_start = None;
        self.gizmo_drag = None;
        self.camera = camera_for_template(kind);
        self.accumulator = 0.0;
        self.ui.show_templates = false;
        self.set_status(format!("Loaded template: {}", kind.title()));
    }
}

pub fn run() {
    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("Failed to create event loop: {e}");
            return;
        }
    };
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    // Automation / testing hook: PHUN3D_TEMPLATE=<name> launches a template.
    if let Ok(name) = std::env::var("PHUN3D_TEMPLATE") {
        if let Some(kind) = template_from_name(&name) {
            app.select_template(kind);
        } else {
            eprintln!("[phun3d] unknown PHUN3D_TEMPLATE={name}");
        }
    }
    if let Err(e) = event_loop.run_app(&mut app) {
        eprintln!("Event loop error: {e}");
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let mut attrs = Window::default_attributes()
            .with_title("Phun3D — 3D Multiphysics Sandbox")
            .with_inner_size(winit::dpi::LogicalSize::new(1440.0, 900.0));
        // Test/automation hook: keep the window above other windows.
        if std::env::var("PHUN3D_TOPMOST").is_ok() {
            attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
        }
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                eprintln!("Failed to create window: {e}");
                event_loop.exit();
                return;
            }
        };
        let size = window.inner_size();
        self.physical_size = (size.width.max(1), size.height.max(1));

        match Renderer::new(window.clone(), size.width, size.height) {
            Ok(r) => {
                self.egui_renderer = Some(EguiRenderer::new(
                    r.device(),
                    r.format(),
                    egui_wgpu::RendererOptions::default(),
                ));
                self.renderer = Some(r);
            }
            Err(e) => {
                eprintln!("Failed to initialise wgpu renderer: {e}");
                event_loop.exit();
                return;
            }
        }

        self.egui_state = Some(EguiState::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        ));
        self.window = Some(window);
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };

        // Let egui observe the event first.
        let egui_consumed = if let Some(state) = self.egui_state.as_mut() {
            state.on_window_event(&window, &event).consumed
        } else {
            false
        };

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.physical_size = (size.width.max(1), size.height.max(1));
                if let Some(r) = self.renderer.as_mut() {
                    r.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => {
                self.render_frame(&window);
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.pointer.x = position.x as f32;
                self.pointer.y = position.y as f32;
                self.pointer.inside = true;
                self.update_ndc();
                // Always update drags; press gating prevents UI clicks from
                // starting 3D interactions.
                self.on_cursor_moved();
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer.inside = false;
            }
            WindowEvent::MouseInput { button, state, .. } => {
                if state == ElementState::Pressed {
                    if !egui_consumed {
                        self.on_mouse_press(button);
                    }
                } else {
                    self.on_mouse_release(button);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if !egui_consumed {
                    let lines = match delta {
                        MouseScrollDelta::LineDelta(_, y) => y,
                        MouseScrollDelta::PixelDelta(p) => (p.y / 40.0) as f32,
                    };
                    self.camera.zoom(lines * 12.0);
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if !egui_consumed {
                    self.on_key(&event.logical_key);
                }
            }
            _ => {}
        }
    }
}

impl App {
    fn update_ndc(&mut self) {
        let (w, h) = self.physical_size;
        let w = w.max(1) as f32;
        let h = h.max(1) as f32;
        self.pointer.nx = (self.pointer.x / w) * 2.0 - 1.0;
        self.pointer.ny = 1.0 - (self.pointer.y / h) * 2.0;
    }

    fn on_key(&mut self, key: &Key) {
        // Global shortcuts.
        match key {
            Key::Named(NamedKey::Space) => {
                self.ui.playing = !self.ui.playing;
                return;
            }
            Key::Named(NamedKey::Delete) | Key::Named(NamedKey::Backspace) => {
                self.delete_selected();
                return;
            }
            Key::Character(c) => {
                let k = c.as_str();
                if k.eq_ignore_ascii_case("f") {
                    self.frame_selected();
                    return;
                }
                if self.modifiers.control_key() && k.eq_ignore_ascii_case("d") {
                    self.clone_selected();
                    return;
                }
                if self.modifiers.control_key() && k.eq_ignore_ascii_case("s") {
                    self.save_scene();
                    return;
                }
                if self.modifiers.control_key() && k.eq_ignore_ascii_case("o") {
                    self.load_scene();
                    return;
                }
                if let Some(tool) = tool_for_key(k) {
                    self.ui.tool = tool;
                    self.shape_drag = None;
                }
                if k == "Enter" && !self.sketch.is_empty() {
                    self.finish_polygon_sketch();
                }
                if k == "Escape" {
                    self.cancel_interaction();
                }
            }
            Key::Named(NamedKey::Enter) => {
                if !self.sketch.is_empty() {
                    self.finish_polygon_sketch();
                } else if self.ui.tool == Tool::Box
                    && self
                        .shape_drag
                        .as_ref()
                        .is_some_and(|s| s.phase == crate::app::interaction::BoxPhase::Depth)
                {
                    self.confirm_depth();
                }
            }
            Key::Named(NamedKey::Escape) => self.cancel_interaction(),
            _ => {}
        }
    }

    fn cancel_interaction(&mut self) {
        self.sketch.clear();
        self.brush_points.clear();
        self.rope_start = None;
        self.rope_current = None;
        self.gizmo_drag = None;
        self.shape_drag = None;
        self.camera_drag = None;
        self.left_orbit = None;
        self.world.grab = None;
    }

    /// Advance the fixed-step simulation according to the frame delta.
    fn step_simulation(&mut self, dt: f64) {
        if !self.ui.playing {
            return;
        }
        let scaled = dt * self.world.settings.time_scale.clamp(0.0, 4.0);
        self.accumulator += scaled;
        let mut steps = 0u32;
        while self.accumulator >= phun3d_core::FIXED_DT
            && steps < phun3d_core::MAX_STEPS_PER_FRAME
        {
            self.world.step(phun3d_core::FIXED_DT);
            self.accumulator -= phun3d_core::FIXED_DT;
            steps += 1;
        }
        if steps == phun3d_core::MAX_STEPS_PER_FRAME {
            // Avoid a spiral of death after a long stall.
            self.accumulator = 0.0;
        }
    }

    fn update_fps(&mut self, dt: f32) {
        self.fps_timer += dt;
        self.fps_frames += 1;
        if self.fps_timer >= 0.5 {
            self.fps = self.fps_frames as f32 / self.fps_timer;
            self.fps_timer = 0.0;
            self.fps_frames = 0;
        }
        if self.status_timer > 0.0 {
            self.status_timer -= dt;
        }
    }

    fn update_trails(&mut self) {
        if !self.ui.ov_trails {
            if !self.trails.is_empty() {
                self.trails.clear();
            }
            return;
        }
        let ids: Vec<BodyId> = if self.ui.trail_all {
            self.world.bodies.iter().map(|b| b.id).collect()
        } else if let Some(id) = self.selected {
            vec![id]
        } else {
            Vec::new()
        };
        for id in ids {
            if let Some(b) = self.world.body(id) {
                let trail = self.trails.entry(id).or_default();
                trail.push_back(b.position);
                while trail.len() > 240 {
                    trail.pop_front();
                }
            }
        }
        // Drop trails for removed bodies.
        let alive: std::collections::HashSet<BodyId> =
            self.world.bodies.iter().map(|b| b.id).collect();
        self.trails.retain(|id, _| alive.contains(id));
    }
}

fn camera_for_template(kind: TemplateKind) -> OrbitCamera {
    let mut c = OrbitCamera::default();
    match kind {
        TemplateKind::EmptyVoid => {
            c.target = Vec3::new(0.0, 0.5, 0.0);
            c.distance = 9.0;
        }
        TemplateKind::EarthSandbox => {
            c.target = Vec3::new(0.4, 0.8, 0.0);
            c.distance = 10.5;
        }
        TemplateKind::OpticsTable => {
            c.target = Vec3::new(0.0, 1.05, -0.7);
            c.distance = 11.5;
            c.yaw = 0.95;
            c.pitch = 0.52;
        }
        TemplateKind::MarbleContraption => {
            c.target = Vec3::new(1.4, 0.7, 0.0);
            c.distance = 14.5;
            c.yaw = 0.85;
            c.pitch = 0.5;
        }
        TemplateKind::OrbitalTwoBody => {
            c.target = Vec3::zeros();
            c.distance = 17.0;
            c.yaw = 0.7;
            c.pitch = 0.55;
        }
    }
    c
}

fn template_from_name(name: &str) -> Option<TemplateKind> {
    let n = name.to_ascii_lowercase();
    Some(if n.contains("empty") || n.contains("void") || n.contains("zero") {
        TemplateKind::EmptyVoid
    } else if n.contains("optic") || n.contains("laser") {
        TemplateKind::OpticsTable
    } else if n.contains("marble") || n.contains("contraption") || n.contains("domino") {
        TemplateKind::MarbleContraption
    } else if n.contains("orbit") || n.contains("two") || n.contains("planet") {
        TemplateKind::OrbitalTwoBody
    } else if n.contains("earth") || n.contains("sandbox") {
        TemplateKind::EarthSandbox
    } else {
        return None;
    })
}

fn tool_for_key(k: &str) -> Option<Tool> {
    Some(match k {
        "v" => Tool::Select,
        "g" => Tool::Move,
        "r" => Tool::Rotate,
        "s" => Tool::Scale,
        "b" => Tool::Box,
        "o" => Tool::Sphere,
        "c" => Tool::Cylinder,
        "p" => Tool::Polygon,
        "e" => Tool::Gear,
        "f" => Tool::Brush,
        "n" => Tool::Plane,
        "y" => Tool::Rope,
        "u" => Tool::Chain,
        "k" => Tool::Spring,
        "h" => Tool::Hinge,
        "t" => Tool::Thruster,
        "l" => Tool::Laser,
        "m" => Tool::Mirror,
        "i" => Tool::Lens,
        "w" => Tool::Fluid,
        "a" => Tool::Attractor,
        _ => return None,
    })
}
