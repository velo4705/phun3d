//! Minimal floating HUD (Algodoo-style): slim top-left menu pill, compact
//! two-column tool dock, top-right icon dock, centered transport pill,
//! a scale ruler, and contextual popover windows for everything else.

use egui::{Color32, Pos2, Stroke, Vec2};
use egui_plot::{Line, Plot, PlotPoints};

use phun3d_core::math::{Matrix4, Vec3, Vector4};
use phun3d_core::templates::TemplateKind;
use phun3d_core::{ShapeKind, FIXED_DT};

use super::icons::{self, Icon};
use super::{App, RightTab, Tool};

const TOOL_GROUPS: &[&[Tool]] = &[
    &[Tool::Select, Tool::Move, Tool::Rotate, Tool::Scale],
    &[
        Tool::Box,
        Tool::Sphere,
        Tool::Cylinder,
        Tool::Polygon,
        Tool::Gear,
        Tool::Brush,
        Tool::Plane,
    ],
    &[
        Tool::Rope,
        Tool::Chain,
        Tool::Spring,
        Tool::Hinge,
        Tool::Thruster,
    ],
    &[
        Tool::Laser,
        Tool::Mirror,
        Tool::Lens,
        Tool::Fluid,
        Tool::Attractor,
    ],
];

fn tool_icon(t: Tool) -> Icon {
    match t {
        Tool::Select => Icon::Cursor,
        Tool::Move => Icon::Move,
        Tool::Rotate => Icon::Rotate,
        Tool::Scale => Icon::Scale,
        Tool::Box => Icon::Box,
        Tool::Sphere => Icon::Sphere,
        Tool::Cylinder => Icon::Cylinder,
        Tool::Polygon => Icon::Polygon,
        Tool::Gear => Icon::Gear,
        Tool::Brush => Icon::Brush,
        Tool::Plane => Icon::Plane,
        Tool::Rope => Icon::Rope,
        Tool::Chain => Icon::Chain,
        Tool::Spring => Icon::Spring,
        Tool::Hinge => Icon::Hinge,
        Tool::Thruster => Icon::Thruster,
        Tool::Laser => Icon::Laser,
        Tool::Mirror => Icon::Mirror,
        Tool::Lens => Icon::Lens,
        Tool::Fluid => Icon::Fluid,
        Tool::Attractor => Icon::Attractor,
    }
}

impl App {
    pub(super) fn ui(&mut self, ctx: &egui::Context) {
        apply_theme(ctx);

        self.top_left_bar(ctx);
        self.tool_dock(ctx);
        self.top_right_dock(ctx);
        self.transport_bar(ctx);
        self.tool_options_card(ctx);
        self.scale_ruler(ctx);
        self.shape_drag_labels(ctx);

        if self.ui.show_templates {
            self.templates_window(ctx);
        }
        if self.ui.show_world {
            self.world_window(ctx);
        }
        if self.ui.show_inspector {
            self.inspector_window(ctx);
        }
        if self.ui.show_telemetry {
            self.telemetry_window(ctx);
        }
        if self.ui.show_json {
            self.json_window(ctx);
        }
        if self.ui.show_help {
            self.help_window(ctx);
        }
    }

    // ------------------------------------------------------------------
    // Top-left menu pill
    // ------------------------------------------------------------------

    fn top_left_bar(&mut self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("top_left_bar"))
            .anchor(egui::Align2::LEFT_TOP, Vec2::new(10.0, 10.0))
            .movable(false)
            .interactable(true)
            .show(ctx, |ui| {
                panel_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button("File", |ui| {
                            if ui.button("New / Templates…").clicked() {
                                self.ui.show_templates = true;
                                ui.close();
                            }
                            if ui.button("Save scene").clicked() {
                                self.save_scene();
                                ui.close();
                            }
                            if ui.button("Load quicksave").clicked() {
                                self.load_scene();
                                ui.close();
                            }
                            if ui.button("Export / Import JSON…").clicked() {
                                self.export_json();
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Quit").clicked() {
                                std::process::exit(0);
                            }
                        });
                        ui.add_space(2.0);
                        if icons::icon_button(ui, Icon::Palette, self.ui.show_world, "World & appearance").clicked() {
                            self.ui.show_world = !self.ui.show_world;
                        }
                        if icons::icon_button(ui, Icon::Save, false, "Save scene (.phun3d)").clicked() {
                            self.save_scene();
                        }
                        if icons::icon_button(ui, Icon::Folder, false, "Load quicksave").clicked() {
                            self.load_scene();
                        }
                        if icons::icon_button(ui, Icon::Help, self.ui.show_help, "Help & controls").clicked() {
                            self.ui.show_help = !self.ui.show_help;
                        }
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Phun3D")
                                .color(icons::ICON_DIM)
                                .size(13.0)
                                .strong(),
                        );
                    });
                });
            });
    }

    // ------------------------------------------------------------------
    // Top-right icon dock
    // ------------------------------------------------------------------

    fn top_right_dock(&mut self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("top_right_dock"))
            .anchor(egui::Align2::RIGHT_TOP, Vec2::new(-10.0, 10.0))
            .movable(false)
            .show(ctx, |ui| {
                panel_frame().show(ui, |ui| {
                    ui.vertical(|ui| {
                        if icons::icon_button(ui, Icon::Templates, self.ui.show_templates, "Starter templates").clicked() {
                            self.ui.show_templates = !self.ui.show_templates;
                        }
                        if icons::icon_button(ui, Icon::Palette, self.ui.show_world, "World settings").clicked() {
                            self.ui.show_world = !self.ui.show_world;
                        }
                        if icons::icon_button(ui, Icon::Cube, self.ui.show_inspector, "Inspector (Body / Elements / Optics)").clicked() {
                            self.ui.show_inspector = !self.ui.show_inspector;
                        }
                        if icons::icon_button(ui, Icon::Graph, self.ui.show_telemetry, "Telemetry graphs").clicked() {
                            self.ui.show_telemetry = !self.ui.show_telemetry;
                        }
                    });
                });
            });
    }

    // ------------------------------------------------------------------
    // Bottom-left two-column tool dock
    // ------------------------------------------------------------------

    fn tool_dock(&mut self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("tool_dock"))
            .anchor(egui::Align2::LEFT_BOTTOM, Vec2::new(10.0, -12.0))
            .movable(false)
            .show(ctx, |ui| {
                panel_frame().show(ui, |ui| {
                    ui.vertical(|ui| {
                        for (gi, group) in TOOL_GROUPS.iter().enumerate() {
                            if gi > 0 {
                                ui.add_space(3.0);
                                ui.separator();
                                ui.add_space(3.0);
                            }
                            for pair in group.chunks(2) {
                                ui.horizontal(|ui| {
                                    for tool in pair {
                                        let resp = icons::icon_button(
                                            ui,
                                            tool_icon(*tool),
                                            self.ui.tool == *tool,
                                            &format!("{}  [{}]", tool.label(), tool.shortcut()),
                                        );
                                        if resp.clicked() {
                                            self.ui.tool = *tool;
                                            self.shape_drag = None;
                                        }
                                    }
                                });
                            }
                        }
                    });
                });
            });
    }

    // ------------------------------------------------------------------
    // Bottom-center transport pill
    // ------------------------------------------------------------------

    fn transport_bar(&mut self, ctx: &egui::Context) {
        egui::Area::new(egui::Id::new("transport_bar"))
            .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -14.0))
            .movable(false)
            .show(ctx, |ui| {
                panel_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if icons::transport_button(ui, Icon::ZoomOut, "Zoom out", false).clicked() {
                            self.camera.zoom_factor(1.18);
                        }
                        if icons::transport_button(ui, Icon::ZoomIn, "Zoom in", false).clicked() {
                            self.camera.zoom_factor(1.0 / 1.18);
                        }
                        if icons::transport_button(ui, Icon::Frame, "Frame selected (F)", false).clicked() {
                            self.frame_selected();
                        }
                        transport_sep(ui);
                        if icons::transport_button(ui, Icon::Reset, "Reset scene", false).clicked() {
                            let t = self.template;
                            self.select_template(t);
                        }
                        if icons::transport_button(ui, Icon::Step, "Single step", false).clicked() {
                            self.world.step(FIXED_DT);
                        }
                        let play_icon = if self.ui.playing { Icon::Pause } else { Icon::Play };
                        if icons::transport_button(
                            ui,
                            play_icon,
                            if self.ui.playing { "Pause (Space)" } else { "Play (Space)" },
                            true,
                        )
                        .clicked()
                        {
                            self.ui.playing = !self.ui.playing;
                        }
                        transport_sep(ui);
                        if icons::transport_button(ui, Icon::Grid, "Toggle grid", self.ui.ov_grid).clicked() {
                            self.ui.ov_grid = !self.ui.ov_grid;
                        }
                        if icons::transport_button(ui, Icon::Shake, "Shake all bodies", false).clicked() {
                            self.shake_world();
                        }
                        if icons::transport_button(ui, Icon::Graph, "Telemetry", self.ui.show_telemetry).clicked() {
                            self.ui.show_telemetry = !self.ui.show_telemetry;
                        }
                    });
                });
            });
    }

    // ------------------------------------------------------------------
    // Contextual tool-options card (top-left under the menu pill)
    // ------------------------------------------------------------------

    fn tool_options_card(&mut self, ctx: &egui::Context) {
        let tool = self.ui.tool;
        egui::Area::new(egui::Id::new("tool_options"))
            .anchor(egui::Align2::LEFT_TOP, Vec2::new(10.0, 60.0))
            .movable(false)
            .show(ctx, |ui| {
                panel_frame().show(ui, |ui| {
                    ui.set_width(208.0);
                    ui.label(egui::RichText::new(tool.label()).strong().size(13.0));
                    ui.add_space(4.0);
                    self.tool_options_body(ui, tool);
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(format!("?  {}", tool.label()))
                            .size(11.0)
                            .color(icons::ICON_DIM),
                    );
                });
            });
    }

    fn tool_options_body(&mut self, ui: &mut egui::Ui, tool: Tool) {
        match tool {
            Tool::Select | Tool::Move | Tool::Rotate | Tool::Scale => {
                let hint = match tool {
                    Tool::Select => "Drag a body to grab it with a spring tether. Ctrl+click to multi-select.",
                    Tool::Move => "Drag the red/green/blue arrows to translate along an axis.",
                    Tool::Rotate => "Drag a coloured ring to rotate around that axis.",
                    Tool::Scale => "Drag an axis handle to scale the shape.",
                    _ => "",
                };
                ui.label(egui::RichText::new(hint).size(11.5).color(icons::ICON_DIM));
            }
            Tool::Box => {
                ui.add(
                    egui::Slider::new(&mut self.ui.box_depth, 0.05..=1000.0)
                        .logarithmic(true)
                        .text("depth (m)"),
                );
                ui.label(hint("Click a first corner, move (no hold), click the opposite corner for length × height. Then move and click for depth."));
            }
            Tool::Sphere | Tool::Cylinder | Tool::Plane => {
                ui.add(egui::Slider::new(&mut self.ui.spawn_scale, 0.2..=5.0).text("size"));
                ui.label(hint("Click in the world to place."));
            }
            Tool::Gear => {
                ui.add(egui::Slider::new(&mut self.ui.gear_teeth, 3..=48).text("teeth"));
                ui.add(egui::Slider::new(&mut self.ui.spawn_scale, 0.3..=3.0).text("size"));
                ui.label(hint("Click to place a parametric gear."));
            }
            Tool::Polygon => {
                ui.add(egui::Slider::new(&mut self.ui.poly_height, 0.1..=6.0).text("extrude"));
                ui.label(hint("Click ground points, then Enter to extrude · Esc cancels."));
            }
            Tool::Brush => {
                ui.label(hint("Drag a freehand stroke; release to solidify."));
            }
            Tool::Rope | Tool::Chain => {
                ui.label(hint("Drag from the anchor point to the end point."));
            }
            Tool::Spring | Tool::Hinge | Tool::Thruster => {
                ui.label(hint("Select one body (or Ctrl+click two), then add it in the Inspector → Elements."));
                if ui.button("Open Elements").clicked() {
                    self.ui.show_inspector = true;
                    self.ui.right_tab = RightTab::Elements;
                }
            }
            Tool::Laser | Tool::Mirror | Tool::Lens => {
                ui.label(hint("Click in the world to place the optical element."));
            }
            Tool::Fluid => {
                ui.label(hint("Click to spawn a block of 125 SPH particles."));
            }
            Tool::Attractor => {
                ui.label(hint("Click to place a gravity / magnetic attractor."));
            }
        }
    }

    // ------------------------------------------------------------------
    // Scale ruler (foreground, non-interactive)
    // ------------------------------------------------------------------

    fn scale_ruler(&self, ctx: &egui::Context) {
        let rect = ctx.viewport_rect();
        let ppm = self.meters_per_pixel(rect.height());
        if !ppm.is_finite() || ppm <= 0.0 {
            return;
        }
        // Pick a nice round length close to ~120 px.
        let target_m = 120.0 * ppm;
        let pow = 10f64.powf(target_m.log10().floor());
        let n = target_m / pow;
        let nice = if n < 1.5 {
            1.0
        } else if n < 3.5 {
            2.0
        } else if n < 7.5 {
            5.0
        } else {
            10.0
        };
        let bar_m = nice * pow;
        let bar_px = (bar_m / ppm) as f32;

        let painter = ctx.debug_painter();
        let y = rect.bottom() - 30.0;
        let x_right = rect.right() - 40.0;
        let x_left = x_right - bar_px;
        let col = Color32::from_rgba_premultiplied(235, 238, 245, 220);
        painter.line_segment([Pos2::new(x_left, y), Pos2::new(x_right, y)], Stroke::new(1.6_f32, col));
        painter.line_segment([Pos2::new(x_left, y - 5.0), Pos2::new(x_left, y + 5.0)], Stroke::new(1.6_f32, col));
        painter.line_segment([Pos2::new(x_right, y - 5.0), Pos2::new(x_right, y + 5.0)], Stroke::new(1.6_f32, col));
        let label = if bar_m >= 1.0 {
            format!("{bar_m:.0} m")
        } else {
            format!("{:.0} cm", bar_m * 100.0)
        };
        painter.text(
            Pos2::new(x_left + bar_px * 0.5, y - 16.0),
            egui::Align2::CENTER_BOTTOM,
            label,
            egui::FontId::proportional(12.0),
            col,
        );
    }

    fn meters_per_pixel(&self, viewport_height_px: f32) -> f64 {
        let dist = self.camera.distance.max(0.1);
        let visible_h = 2.0 * dist * (self.camera.fov_y * 0.5).tan();
        visible_h / viewport_height_px.max(1.0) as f64
    }

    /// Live length / height / depth readouts for the two-click Box tool.
    fn shape_drag_labels(&self, ctx: &egui::Context) {
        let Some(sd) = &self.shape_drag else {
            return;
        };
        let rect = ctx.viewport_rect();
        let aspect = rect.width() / rect.height().max(1.0);
        let vp = self.camera.view_proj_array(aspect);
        let m = Matrix4::from_column_slice(&vp);

        let project = |p: Vec3| -> Option<Pos2> {
            let v = m * Vector4::new(p.x as f32, p.y as f32, p.z as f32, 1.0);
            if v.w <= 0.0 {
                return None;
            }
            let nx = v.x / v.w;
            let ny = v.y / v.w;
            Some(Pos2::new(
                rect.center().x + nx * rect.width() * 0.5,
                rect.center().y - ny * rect.height() * 0.5,
            ))
        };

        let painter = ctx.debug_painter();
        let hx = sd.length * 0.5;
        let hy = sd.height * 0.5;

        // Length label on the bottom edge, height label on the right edge.
        if sd.length > 0.03 {
            world_label(
                &painter,
                project(sd.rect_center - sd.up * hy),
                &format_len(sd.length),
            );
        }
        if sd.height > 0.03 {
            world_label(
                &painter,
                project(sd.rect_center + sd.right * hx),
                &format_len(sd.height),
            );
        }

        if sd.phase == super::interaction::BoxPhase::Depth && sd.depth_signed.abs() > 0.04 {
            let front = sd.rect_center + sd.normal * sd.depth_signed;
            world_label(&painter, project(front), &format_len(sd.depth_signed.abs()));
        }
    }

    // ------------------------------------------------------------------
    // Templates modal
    // ------------------------------------------------------------------

    fn templates_window(&mut self, ctx: &egui::Context) {
        let mut open = self.ui.show_templates;
        egui::Window::new("Choose a Starter Template")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("Jump into a prebuilt scene, or start from the Earth sandbox and remix it.");
                ui.add_space(6.0);
                for kind in TemplateKind::ALL {
                    egui::Frame::group(ui.style())
                        .corner_radius(egui::CornerRadius::same(8))
                        .show(ui, |ui| {
                        ui.set_width(500.0);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(kind.title()).strong().size(14.0));
                                ui.label(egui::RichText::new(kind.description()).size(11.5).color(icons::ICON_DIM));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Launch").clicked() {
                                    self.select_template(kind);
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        self.ui.show_templates = open;
    }

    // ------------------------------------------------------------------
    // World window
    // ------------------------------------------------------------------

    fn world_window(&mut self, ctx: &egui::Context) {
        let mut open = self.ui.show_world;
        egui::Window::new("World & Appearance")
            .open(&mut open)
            .default_width(320.0)
            .default_height(560.0)
            .resizable(true)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| {
                    self.world_content(ui);
                });
            });
        self.ui.show_world = open;
    }

    fn world_content(&mut self, ui: &mut egui::Ui) {
        ui.heading("Gravity & World");
        let mut g = self.world.settings.gravity;
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("g");
            changed |= ui.add(egui::DragValue::new(&mut g.x).speed(0.1).prefix("x ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut g.y).speed(0.1).prefix("y ")).changed();
            changed |= ui.add(egui::DragValue::new(&mut g.z).speed(0.1).prefix("z ")).changed();
        });
        if changed {
            self.world.settings.gravity = g;
        }
        ui.horizontal(|ui| {
            if ui.button("Earth 9.80665").clicked() {
                self.world.settings.gravity = Vec3::new(0.0, -phun3d_core::EARTH_GRAVITY, 0.0);
            }
            if ui.button("Zero-G").clicked() {
                self.world.settings.gravity = Vec3::zeros();
            }
            if ui.button("Shake!").clicked() {
                self.shake_world();
            }
        });

        ui.add(egui::Slider::new(&mut self.world.settings.time_scale, 0.0..=3.0).text("time scale"));
        ui.add(egui::Slider::new(&mut self.world.settings.solver_iterations, 1..=24).text("solver iterations"));
        ui.checkbox(&mut self.world.settings.collisions_enabled, "Collisions enabled");
        ui.checkbox(&mut self.world.settings.mutual_gravity, "Mutual Newtonian gravity");
        if self.world.settings.mutual_gravity {
            ui.add(egui::DragValue::new(&mut self.world.settings.gravity_constant).speed(1e-12).prefix("G "));
        }

        ui.separator();
        ui.heading("Look");
        let mut bg = self.world.settings.background;
        if ui.color_edit_button_rgb(&mut bg).changed() {
            self.world.settings.background = bg;
        }
        ui.add(egui::Slider::new(&mut self.world.settings.ambient, 0.0..=1.0).text("ambient"));
        ui.checkbox(&mut self.ui.ov_grid, "Show grid");
        let mut gc = self.world.settings.grid_color;
        if ui.color_edit_button_rgba_unmultiplied(&mut gc).changed() {
            self.world.settings.grid_color = gc;
        }

        ui.separator();
        ui.heading("Vector Overlays");
        ui.checkbox(&mut self.ui.ov_velocity, "Velocity");
        ui.checkbox(&mut self.ui.ov_force, "Force");
        ui.checkbox(&mut self.ui.ov_momentum, "Momentum");
        ui.checkbox(&mut self.ui.ov_components, "X / Y / Z components");
        ui.checkbox(&mut self.ui.ov_angles, "Angle arcs");
        ui.checkbox(&mut self.ui.ov_trails, "Motion trails");
        if self.ui.ov_trails {
            ui.checkbox(&mut self.ui.trail_all, "Trail every body");
        }
    }

    // ------------------------------------------------------------------
    // Inspector window (Body / Elements / Optics)
    // ------------------------------------------------------------------

    fn inspector_window(&mut self, ctx: &egui::Context) {
        let mut open = self.ui.show_inspector;
        egui::Window::new("Inspector")
            .open(&mut open)
            .default_width(330.0)
            .default_height(600.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for tab in [RightTab::Body, RightTab::Elements, RightTab::Optics] {
                        let label = match tab {
                            RightTab::Body => "Body",
                            RightTab::Elements => "Elements",
                            RightTab::Optics => "Optics",
                            RightTab::World => "World",
                        };
                        if ui.selectable_label(self.ui.right_tab == tab, label).clicked() {
                            self.ui.right_tab = tab;
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().max_height(520.0).show(ui, |ui| match self.ui.right_tab {
                    RightTab::Body => self.body_content(ui),
                    RightTab::Elements => self.elements_content(ui),
                    RightTab::Optics => self.optics_content(ui),
                    RightTab::World => self.world_content(ui),
                });
            });
        self.ui.show_inspector = open;
    }

    fn body_content(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected else {
            ui.label("No body selected.");
            ui.label("Pick Select and click a body, or spawn one from the left dock.");
            return;
        };

        let (name, shape_name, dynamic, mass, contacts) = {
            let Some(b) = self.world.body(id) else {
                ui.label("Selected body no longer exists.");
                self.selected = None;
                return;
            };
            (
                b.name.clone(),
                b.shape.name().to_string(),
                b.dynamic,
                b.mass,
                b.contact_count,
            )
        };
        ui.label(egui::RichText::new(name).strong().size(14.0));
        ui.label(format!(
            "{shape_name} · id {} · {}",
            id.0,
            if dynamic { "dynamic" } else { "static" }
        ));
        ui.label(format!("mass {mass:.2} kg · contacts {contacts}"));

        ui.horizontal(|ui| {
            if ui.button("Clone").clicked() {
                self.clone_selected();
            }
            if ui.button("Frame").clicked() {
                self.frame_selected();
            }
            if ui.button("Delete").clicked() {
                self.delete_selected();
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Slice X").on_hover_text("Cut with plane normal = local X").clicked() {
                self.slice_selected(phun3d_core::SliceAxis::X);
            }
            if ui.button("Slice Z").on_hover_text("Cut with plane normal = local Z").clicked() {
                self.slice_selected(phun3d_core::SliceAxis::Z);
            }
        });

        ui.separator();
        let Some(body) = self.world.body_mut(id) else {
            return;
        };

        ui.label("Position (m)");
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut body.position.x).speed(0.05));
            ui.add(egui::DragValue::new(&mut body.position.y).speed(0.05));
            ui.add(egui::DragValue::new(&mut body.position.z).speed(0.05));
        });
        ui.label(format!(
            "Velocity {:.2} m/s  (ω {:.2} rad/s)",
            body.linvel.norm(),
            body.angvel.norm()
        ));

        ui.separator();
        ui.heading("Shape Parameters");
        let mut shape = body.shape.clone();
        let mut shape_changed = false;
        match &mut shape {
            ShapeKind::Box { hx, hy, hz } => {
                shape_changed |= ui.add(egui::Slider::new(hx, 0.05..=8.0).text("half X")).changed();
                shape_changed |= ui.add(egui::Slider::new(hy, 0.05..=8.0).text("half Y")).changed();
                shape_changed |= ui.add(egui::Slider::new(hz, 0.05..=8.0).text("half Z")).changed();
            }
            ShapeKind::Sphere { radius } => {
                shape_changed |= ui.add(egui::Slider::new(radius, 0.05..=6.0).text("radius")).changed();
            }
            ShapeKind::Cylinder { half_height, radius } => {
                shape_changed |= ui.add(egui::Slider::new(radius, 0.05..=6.0).text("radius")).changed();
                shape_changed |= ui.add(egui::Slider::new(half_height, 0.05..=6.0).text("half height")).changed();
            }
            ShapeKind::Gear { teeth, root_radius, tip_radius, thickness } => {
                shape_changed |= ui.add(egui::Slider::new(teeth, 3..=64).text("teeth")).changed();
                shape_changed |= ui.add(egui::Slider::new(root_radius, 0.05..=4.0).text("root")).changed();
                shape_changed |= ui.add(egui::Slider::new(tip_radius, 0.06..=4.5).text("tip")).changed();
                shape_changed |= ui.add(egui::Slider::new(thickness, 0.02..=2.0).text("thickness")).changed();
                if tip_radius <= root_radius {
                    *tip_radius = *root_radius + 0.02;
                }
            }
            ShapeKind::ExtrudedPolygon { height, .. } => {
                shape_changed |= ui.add(egui::Slider::new(height, 0.05..=8.0).text("height")).changed();
            }
            ShapeKind::Brush { radius, .. } => {
                shape_changed |= ui.add(egui::Slider::new(radius, 0.01..=0.5).text("radius")).changed();
            }
            ShapeKind::Plane { .. } => {
                ui.label("Infinite plane (rotate with the Rotate gizmo).");
            }
        }
        if shape_changed {
            body.set_shape(shape);
        }

        ui.separator();
        ui.heading("Material");
        let mut density = body.density;
        if ui
            .add(egui::Slider::new(&mut density, 10.0..=20000.0).logarithmic(true).text("density"))
            .changed()
        {
            body.density = density;
            let s = body.shape.clone();
            body.set_shape(s);
        }
        ui.add(egui::Slider::new(&mut body.friction, 0.0..=1.5).text("friction"));
        ui.add(egui::Slider::new(&mut body.restitution, 0.0..=1.0).text("restitution"));
        ui.add(egui::Slider::new(&mut body.gravity_scale, 0.0..=2.0).text("gravity scale"));
        ui.add(egui::Slider::new(&mut body.lin_damping, 0.0..=2.0).text("linear damping"));
        ui.add(egui::Slider::new(&mut body.ang_damping, 0.0..=5.0).text("angular damping"));
        ui.color_edit_button_rgba_unmultiplied(&mut body.color);
    }

    fn elements_content(&mut self, ui: &mut egui::Ui) {
        ui.heading("Constraints & Elements");
        ui.label("Ctrl+click bodies to multi-select, then connect:");
        if ui.button("Add Spring").clicked() {
            self.add_spring_selected();
        }
        if ui.button("Add Motor Hinge").clicked() {
            self.add_hinge_selected();
        }
        if ui.button("Add Thruster").clicked() {
            self.add_thruster_selected();
        }

        ui.separator();
        ui.label(egui::RichText::new("Constraints").strong());
        let mut removed = Vec::new();
        for c in self.world.constraints.iter_mut() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.enabled, "");
                ui.label(&c.name);
                if ui.small_button("x").clicked() {
                    removed.push(c.id);
                }
            });
        }
        for id in removed {
            self.world.remove_constraint(id);
        }

        ui.separator();
        ui.label(egui::RichText::new("Thrusters").strong());
        let mut remove_t = Vec::new();
        for t in self.world.thrusters.iter_mut() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut t.enabled, "");
                ui.label(&t.name);
                if ui.small_button("x").clicked() {
                    remove_t.push(t.id);
                }
            });
            ui.add(egui::Slider::new(&mut t.force, 0.0..=50000.0).text("force (N)"));
        }
        self.world.thrusters.retain(|t| !remove_t.contains(&t.id));

        ui.separator();
        ui.label(egui::RichText::new("Attractors").strong());
        let mut remove_a = Vec::new();
        for a in self.world.attractors.iter_mut() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut a.enabled, "");
                ui.label(&a.name);
                if ui.small_button("x").clicked() {
                    remove_a.push(a.id);
                }
            });
            ui.add(egui::Slider::new(&mut a.strength, 0.0..=500.0).text("strength"));
        }
        self.world.attractors.retain(|a| !remove_a.contains(&a.id));

        ui.separator();
        ui.label(egui::RichText::new("Fluids").strong());
        let mut remove_f = Vec::new();
        for f in &self.world.fluids {
            ui.horizontal(|ui| {
                ui.label(format!("{} ({} particles)", f.name, f.particles.len()));
                if ui.small_button("x").clicked() {
                    remove_f.push(f.id);
                }
            });
        }
        self.world.fluids.retain(|f| !remove_f.contains(&f.id));
    }

    fn optics_content(&mut self, ui: &mut egui::Ui) {
        ui.heading("Optics");
        ui.label("Use Laser / Mirror / Lens in the left dock, then click in the world. Rays trace every frame.");

        ui.separator();
        ui.label(egui::RichText::new("Emitters").strong());
        let mut remove_e = Vec::new();
        for e in self.world.emitters.iter_mut() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut e.enabled, "");
                ui.label(&e.name);
                ui.color_edit_button_rgb(&mut e.color);
                if ui.small_button("x").clicked() {
                    remove_e.push(e.id);
                }
            });
        }
        self.world.emitters.retain(|e| !remove_e.contains(&e.id));

        ui.separator();
        ui.label(egui::RichText::new("Mirrors & Lenses").strong());
        let mut remove_o = Vec::new();
        for o in self.world.optics.iter_mut() {
            ui.horizontal(|ui| {
                let kind = match o.kind {
                    phun3d_core::OpticKind::Mirror { .. } => "Mirror",
                    phun3d_core::OpticKind::Lens { .. } => "Lens",
                };
                ui.label(format!("{kind} {}", o.id.0));
                if ui.small_button("x").clicked() {
                    remove_o.push(o.id);
                }
            });
            if let phun3d_core::OpticKind::Lens { .. } = o.kind {
                ui.add(egui::Slider::new(&mut o.ior, 1.0..=2.5).text("IOR"));
            }
        }
        self.world.optics.retain(|o| !remove_o.contains(&o.id));
    }

    // ------------------------------------------------------------------
    // Telemetry window
    // ------------------------------------------------------------------

    fn telemetry_window(&mut self, ctx: &egui::Context) {
        let mut open = self.ui.show_telemetry;
        egui::Window::new("Telemetry")
            .open(&mut open)
            .default_width(760.0)
            .default_height(280.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.ui.plot_energy, "Energy");
                    ui.checkbox(&mut self.ui.plot_velocity, "Velocity");
                    ui.checkbox(&mut self.ui.plot_position, "Position");
                    ui.checkbox(&mut self.ui.plot_momentum, "Momentum");
                });
                ui.separator();
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if self.ui.plot_energy {
                            self.energy_plot(ui);
                        }
                        if self.ui.plot_velocity {
                            self.velocity_plot(ui);
                        }
                        if self.ui.plot_position {
                            self.position_plot(ui);
                        }
                        if self.ui.plot_momentum {
                            self.momentum_plot(ui);
                        }
                    });
                });
            });
        self.ui.show_telemetry = open;
    }

    fn energy_plot(&mut self, ui: &mut egui::Ui) {
        if let Some(id) = self.selected
            && let Some(tel) = self.world.telemetry.get(id)
        {
            let s: Vec<_> = tel.samples.iter().copied().collect();
            if !s.is_empty() {
                return plot_series(
                    ui,
                    "body_energy",
                    "Body energy (J)",
                    &[
                        ("Kinetic", C_GREEN, s.iter().map(|x| [x.t, x.kinetic]).collect()),
                        ("Potential", C_YELLOW, s.iter().map(|x| [x.t, x.potential]).collect()),
                        ("Total", C_WHITE, s.iter().map(|x| [x.t, x.total]).collect()),
                    ],
                );
            }
        }
        let g: Vec<_> = self.world.telemetry.global.iter().copied().collect();
        plot_series(
            ui,
            "global_energy",
            "World energy (J)",
            &[
                ("Kinetic", C_GREEN, g.iter().map(|x| [x.t, x.kinetic]).collect()),
                ("Potential", C_YELLOW, g.iter().map(|x| [x.t, x.potential]).collect()),
                ("Total", C_WHITE, g.iter().map(|x| [x.t, x.total]).collect()),
            ],
        );
    }

    fn selected_samples(&self) -> Option<Vec<phun3d_core::BodySample>> {
        let id = self.selected?;
        let tel = self.world.telemetry.get(id)?;
        Some(tel.samples.iter().copied().collect())
    }

    fn velocity_plot(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.selected_samples() else {
            plot_hint(ui, "Velocity: select a body");
            return;
        };
        plot_series(
            ui,
            "velocity",
            "Velocity (m/s)",
            &[
                ("vx", C_RED, s.iter().map(|x| [x.t, x.velocity[0]]).collect()),
                ("vy", C_GREEN, s.iter().map(|x| [x.t, x.velocity[1]]).collect()),
                ("vz", C_BLUE, s.iter().map(|x| [x.t, x.velocity[2]]).collect()),
                ("|v|", C_WHITE, s.iter().map(|x| [x.t, x.speed]).collect()),
            ],
        );
    }

    fn position_plot(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.selected_samples() else {
            plot_hint(ui, "Position: select a body");
            return;
        };
        plot_series(
            ui,
            "position",
            "Position (m)",
            &[
                ("x", C_RED, s.iter().map(|x| [x.t, x.position[0]]).collect()),
                ("y", C_GREEN, s.iter().map(|x| [x.t, x.position[1]]).collect()),
                ("z", C_BLUE, s.iter().map(|x| [x.t, x.position[2]]).collect()),
            ],
        );
    }

    fn momentum_plot(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.selected_samples() else {
            plot_hint(ui, "Momentum: select a body");
            return;
        };
        plot_series(
            ui,
            "momentum",
            "Momentum (kg·m/s)",
            &[
                ("px", C_RED, s.iter().map(|x| [x.t, x.momentum[0]]).collect()),
                ("py", C_GREEN, s.iter().map(|x| [x.t, x.momentum[1]]).collect()),
                ("pz", C_BLUE, s.iter().map(|x| [x.t, x.momentum[2]]).collect()),
            ],
        );
    }

    // ------------------------------------------------------------------
    // JSON + Help windows
    // ------------------------------------------------------------------

    fn json_window(&mut self, ctx: &egui::Context) {
        let mut open = self.ui.show_json;
        egui::Window::new("Scene JSON (.phun3d)")
            .open(&mut open)
            .default_width(600.0)
            .default_height(460.0)
            .show(ctx, |ui| {
                ui.label("Human-readable scene data. Copy to share, or paste a scene and Apply.");
                ui.horizontal(|ui| {
                    if ui.button("Export current").clicked() {
                        self.export_json();
                    }
                    if ui.button("Apply / Load").clicked() {
                        self.import_json();
                    }
                    if ui.button("Close").clicked() {
                        self.ui.show_json = false;
                    }
                });
                egui::ScrollArea::both().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut self.json_text)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(540.0)
                            .desired_rows(18),
                    );
                });
            });
        self.ui.show_json = open;
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.ui.show_help;
        egui::Window::new("Help — Phun3D")
            .open(&mut open)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.heading("Camera");
                ui.label("Right-drag or middle-drag: orbit · Shift+right-drag / middle-drag: pan · Wheel: zoom · F: frame selected");
                ui.add_space(4.0);
                ui.heading("Objects");
                ui.label("Select: click a body, drag to grab with a spring tether, Ctrl+click to multi-select.");
                ui.label("Box/Sphere/Cylinder/Gear: click to place. Polygon: click points, Enter to extrude. Brush: drag a stroke. Rope/Chain: drag from anchor to end.");
                ui.label("Move/Rotate/Scale: drag the RGB gizmo handles. Slice X/Z cuts boxes and polygon/gear profiles. Ctrl+D clone · Delete remove · Space pause.");
                ui.add_space(4.0);
                ui.heading("Simulation");
                ui.label("f64 SI units, fixed 1/240 s sub-steps, symplectic Euler + impulse constraints, parry GJK/EPA contacts. Tune gravity, friction, restitution, density and damping in World / Body.");
                ui.label("Enable vector overlays and telemetry graphs to inspect energy and motion.");
                if ui.button("Close").clicked() {
                    self.ui.show_help = false;
                }
            });
        self.ui.show_help = open;
    }
}

// ----------------------------------------------------------------------
// Small helpers
// ----------------------------------------------------------------------

const C_RED: Color32 = Color32::from_rgb(240, 96, 96);
const C_GREEN: Color32 = Color32::from_rgb(96, 220, 130);
const C_BLUE: Color32 = Color32::from_rgb(96, 150, 245);
const C_YELLOW: Color32 = Color32::from_rgb(245, 205, 90);
const C_WHITE: Color32 = Color32::from_rgb(238, 240, 248);

fn hint(text: &str) -> egui::RichText {
    egui::RichText::new(text).size(11.5).color(icons::ICON_DIM)
}

/// Adaptive length readout: mm / cm below a metre, m above (like Algodoo).
fn format_len(metres: f64) -> String {
    let a = metres.abs();
    if a < 0.01 {
        format!("{:.0} mm", metres * 1000.0)
    } else if a < 1.0 {
        format!("{:.0} cm", metres * 100.0)
    } else if a < 100.0 {
        format!("{:.2} m", metres)
    } else if a < 1000.0 {
        format!("{:.1} m", metres)
    } else {
        format!("{:.2} km", metres / 1000.0)
    }
}

/// Draw a centred, dark-backed world-space label at an optional screen point.
fn world_label(painter: &egui::Painter, pos: Option<Pos2>, text: &str) {
    let Some(pos) = pos else {
        return;
    };
    let font = egui::FontId::proportional(13.0);
    let color = Color32::WHITE;
    let galley = painter.layout_no_wrap(text.to_string(), font, color);
    let size = galley.size();
    let min = pos - size * 0.5;
    let rect = egui::Rect::from_min_size(min, size).expand(4.0);
    painter.rect_filled(rect, egui::CornerRadius::same(5), Color32::from_rgba_premultiplied(18, 22, 30, 220));
    painter.galley(min, galley, color);
}

fn transport_sep(ui: &mut egui::Ui) {
    ui.add_space(4.0);
    ui.separator();
    ui.add_space(4.0);
}

fn panel_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(icons::PANEL_BG)
        .corner_radius(egui::CornerRadius::same(10))
        .stroke(Stroke::new(1.0_f32, icons::PANEL_STROKE))
        .inner_margin(egui::Margin::same(7))
}

fn apply_theme(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = icons::PANEL_BG;
    v.window_fill = icons::PANEL_BG;
    v.extreme_bg_color = Color32::from_rgb(28, 31, 40);
    v.faint_bg_color = icons::PANEL_BG_SOFT;
    v.code_bg_color = Color32::from_rgb(30, 33, 42);
    v.widgets.noninteractive.bg_fill = Color32::from_rgb(66, 72, 88);
    v.widgets.inactive.bg_fill = Color32::from_rgb(150, 158, 176);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(74, 81, 98);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(238, 241, 248));
    v.widgets.hovered.bg_fill = Color32::from_rgb(176, 184, 202);
    v.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
    v.widgets.active.bg_fill = icons::ACCENT_DARK;
    v.widgets.active.fg_stroke = Stroke::new(1.2_f32, Color32::WHITE);
    v.selection.bg_fill = Color32::from_rgba_premultiplied(126, 214, 96, 110);
    ctx.set_visuals(v);
}

fn plot_hint(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).size(12.0).color(icons::ICON_DIM));
}

fn plot_series(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    series: &[(&str, Color32, Vec<[f64; 2]>)],
) {
    Plot::new(id)
        .width(340.0)
        .height(180.0)
        .show(ui, |p| {
            for (name, color, pts) in series {
                p.line(Line::new(*name, PlotPoints::from(pts.clone())).color(*color));
            }
        });
    let _ = title;
}
