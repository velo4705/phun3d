//! egui interface: top bar, tool dock, inspector, telemetry plots and modals.

use egui::{Color32, RichText};
use egui_plot::{Line, Plot, PlotPoints};

use phun3d_core::math::Vec3;
use phun3d_core::templates::TemplateKind;
use phun3d_core::{ShapeKind, FIXED_DT};

use super::{App, RightTab, Tool};

impl App {
    pub(super) fn ui(&mut self, ctx: &egui::Context) {
        self.top_bar(ctx);
        self.tool_dock(ctx);
        self.inspector(ctx);
        self.telemetry_panel(ctx);
        self.status_bar(ctx);
        // NOTE: there is intentionally no `CentralPanel` here. An empty
        // CentralPanel registers an egui Area over the entire 3D viewport,
        // which makes `Context::wants_pointer_input()` report every click as
        // consumed and blocks the app's own mouse handling. The wgpu pass
        // paints the whole surface, so the centre needs no egui panel.

        if self.ui.show_templates {
            self.template_window(ctx);
        }
        if self.ui.show_json {
            self.json_window(ctx);
        }
        if self.ui.show_help {
            self.help_window(ctx);
        }
    }

    // ---- Top bar ----------------------------------------------------------

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("Phun3D");
                ui.separator();
                if ui.button("Templates").clicked() {
                    self.ui.show_templates = true;
                }
                let play_label = if self.ui.playing { "Pause" } else { "Play" };
                if ui.button(play_label).clicked() {
                    self.ui.playing = !self.ui.playing;
                }
                if ui.button("Step").clicked() {
                    self.world.step(FIXED_DT);
                }
                if ui.button("Reset").clicked() {
                    let t = self.template;
                    self.select_template(t);
                }
                ui.separator();
                ui.label(format!("t = {:.2}s", self.world.time));
                ui.label(format!("{:.0} FPS", self.fps));
                ui.label(format!("{} bodies", self.world.bodies.len()));
                ui.separator();
                if ui.button("Save").clicked() {
                    self.save_scene();
                }
                if ui.button("Load").clicked() {
                    self.load_scene();
                }
                if ui.button("JSON").clicked() {
                    self.export_json();
                }
                if ui.button("Help").clicked() {
                    self.ui.show_help = !self.ui.show_help;
                }
                if ui.button("Plots").clicked() {
                    self.ui.show_telemetry = !self.ui.show_telemetry;
                }
            });
        });
    }

    // ---- Left tool dock ---------------------------------------------------

    fn tool_dock(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("tool_dock")
            .default_width(86.0)
            .resizable(false)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add_space(4.0);
                    let tools: &[(Tool, &str)] = &[
                        (Tool::Select, "Select"),
                        (Tool::Move, "Move"),
                        (Tool::Rotate, "Rotate"),
                        (Tool::Scale, "Scale"),
                    ];
                    for (tool, name) in tools {
                        self.tool_button(ui, *tool, name);
                    }
                    ui.separator();
                    let prims: &[(Tool, &str)] = &[
                        (Tool::Box, "Box"),
                        (Tool::Sphere, "Sphere"),
                        (Tool::Cylinder, "Cylinder"),
                        (Tool::Polygon, "Polygon"),
                        (Tool::Gear, "Gear"),
                        (Tool::Brush, "Brush"),
                        (Tool::Plane, "Plane"),
                    ];
                    for (tool, name) in prims {
                        self.tool_button(ui, *tool, name);
                    }
                    ui.separator();
                    let mech: &[(Tool, &str)] = &[
                        (Tool::Rope, "Rope"),
                        (Tool::Chain, "Chain"),
                        (Tool::Spring, "Spring"),
                        (Tool::Hinge, "Hinge"),
                        (Tool::Thruster, "Thrust"),
                    ];
                    for (tool, name) in mech {
                        self.tool_button(ui, *tool, name);
                    }
                    ui.separator();
                    let optics: &[(Tool, &str)] = &[
                        (Tool::Laser, "Laser"),
                        (Tool::Mirror, "Mirror"),
                        (Tool::Lens, "Lens"),
                        (Tool::Fluid, "Fluid"),
                        (Tool::Attractor, "Attract"),
                    ];
                    for (tool, name) in optics {
                        self.tool_button(ui, *tool, name);
                    }
                    ui.add_space(6.0);
                });
            });
    }

    fn tool_button(&mut self, ui: &mut egui::Ui, tool: Tool, short: &str) {
        let selected = self.ui.tool == tool;
        let button = egui::Button::selectable(
            selected,
            RichText::new(short).size(13.0),
        );
        let resp = ui.add_sized([ui.available_width(), 26.0], button);
        if resp.clicked() {
            self.ui.tool = tool;
        }
        resp.on_hover_text(format!("{}  [{}]", tool.label(), tool.shortcut()));
    }

    // ---- Right inspector --------------------------------------------------

    fn inspector(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("inspector")
            .default_width(310.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for tab in [RightTab::World, RightTab::Body, RightTab::Elements, RightTab::Optics]
                    {
                        let label = match tab {
                            RightTab::World => "World",
                            RightTab::Body => "Body",
                            RightTab::Elements => "Elements",
                            RightTab::Optics => "Optics",
                        };
                        if ui
                            .selectable_label(self.ui.right_tab == tab, label)
                            .clicked()
                        {
                            self.ui.right_tab = tab;
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match self.ui.right_tab {
                    RightTab::World => self.world_tab(ui),
                    RightTab::Body => self.body_tab(ui),
                    RightTab::Elements => self.elements_tab(ui),
                    RightTab::Optics => self.optics_tab(ui),
                });
            });
    }

    fn world_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Gravity & World");
        let mut g = self.world.settings.gravity;
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.label("g");
            changed |= ui
                .add(egui::DragValue::new(&mut g.x).speed(0.1).prefix("x "))
                .changed();
            changed |= ui
                .add(egui::DragValue::new(&mut g.y).speed(0.1).prefix("y "))
                .changed();
            changed |= ui
                .add(egui::DragValue::new(&mut g.z).speed(0.1).prefix("z "))
                .changed();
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
            if ui.button("Shake!").on_hover_text("Apply a random impulse to every body").clicked() {
                self.shake_world();
            }
        });

        ui.add(
            egui::Slider::new(&mut self.world.settings.time_scale, 0.0..=3.0)
                .text("time scale"),
        );
        ui.add(
            egui::Slider::new(&mut self.world.settings.solver_iterations, 1..=24)
                .text("solver iterations"),
        );
        ui.checkbox(
            &mut self.world.settings.collisions_enabled,
            "Collisions enabled",
        );
        ui.checkbox(&mut self.world.settings.mutual_gravity, "Mutual Newtonian gravity");
        if self.world.settings.mutual_gravity {
            ui.add(
                egui::DragValue::new(&mut self.world.settings.gravity_constant)
                    .speed(1e-12)
                    .prefix("G "),
            );
        }

        ui.separator();
        ui.heading("Look");
        let mut bg = self.world.settings.background;
        if ui.color_edit_button_rgb(&mut bg).changed() {
            self.world.settings.background = bg;
        }
        ui.add(egui::Slider::new(&mut self.world.settings.ambient, 0.0..=1.0).text("ambient"));
        ui.checkbox(&mut self.world.settings.grid_enabled, "Show grid");
        let mut gc = self.world.settings.grid_color;
        if ui.color_edit_button_rgba_unmultiplied(&mut gc).changed() {
            self.world.settings.grid_color = gc;
        }

        ui.separator();
        ui.heading("Spawn Defaults");
        ui.add(egui::Slider::new(&mut self.ui.spawn_scale, 0.2..=5.0).text("size"));
        ui.add(egui::Slider::new(&mut self.ui.poly_height, 0.1..=6.0).text("extrude height"));
        ui.add(egui::Slider::new(&mut self.ui.gear_teeth, 3..=48).text("gear teeth"));

        ui.separator();
        ui.heading("Vector Overlays");
        ui.checkbox(&mut self.ui.ov_velocity, "Velocity");
        ui.checkbox(&mut self.ui.ov_force, "Force");
        ui.checkbox(&mut self.ui.ov_momentum, "Momentum");
        ui.checkbox(&mut self.ui.ov_components, "X / Y / Z components");
        ui.checkbox(&mut self.ui.ov_angles, "Angle arcs");
        ui.checkbox(&mut self.ui.ov_grid, "Grid lines");
        ui.checkbox(&mut self.ui.ov_trails, "Motion trails");
        if self.ui.ov_trails {
            ui.checkbox(&mut self.ui.trail_all, "Trail every body");
        }
    }

    fn body_tab(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected else {
            ui.label("No body selected.");
            ui.label("Use Select and click a body, or spawn one from the left dock.");
            return;
        };

        // Read-only summary first.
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
        ui.heading(name);
        ui.label(format!("{shape_name} · id {} · {}", id.0, if dynamic { "dynamic" } else { "static" }));
        ui.label(format!("mass {:.2} kg · contacts {contacts}", mass));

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
            if ui.button("Slice X").on_hover_text("Cut with a plane through the centre, normal = local X").clicked() {
                self.slice_selected(phun3d_core::SliceAxis::X);
            }
            if ui.button("Slice Z").on_hover_text("Cut with a plane through the centre, normal = local Z").clicked() {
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
                shape_changed |= ui.add(egui::Slider::new(root_radius, 0.05..=4.0).text("root radius")).changed();
                shape_changed |= ui.add(egui::Slider::new(tip_radius, 0.06..=4.5).text("tip radius")).changed();
                shape_changed |= ui.add(egui::Slider::new(thickness, 0.02..=2.0).text("thickness")).changed();
                // Keep tip larger than root and both positive.
                if tip_radius <= root_radius {
                    *tip_radius = *root_radius + 0.02;
                }
            }
            ShapeKind::ExtrudedPolygon { height, .. } => {
                shape_changed |= ui.add(egui::Slider::new(height, 0.05..=8.0).text("extrude height")).changed();
                ui.label("Profile points can be re-sketch with the Polygon tool.");
            }
            ShapeKind::Plane { .. } => {
                ui.label("Infinite plane (orientation via Rotate gizmo).");
            }
            ShapeKind::Brush { radius, .. } => {
                shape_changed |= ui.add(egui::Slider::new(radius, 0.01..=0.5).text("stroke radius")).changed();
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
            let shape = body.shape.clone();
            body.set_shape(shape);
        }
        ui.add(egui::Slider::new(&mut body.friction, 0.0..=1.5).text("friction"));
        ui.add(egui::Slider::new(&mut body.restitution, 0.0..=1.0).text("restitution"));
        ui.add(egui::Slider::new(&mut body.gravity_scale, 0.0..=2.0).text("gravity scale"));
        ui.add(egui::Slider::new(&mut body.lin_damping, 0.0..=2.0).text("linear damping"));
        ui.add(egui::Slider::new(&mut body.ang_damping, 0.0..=5.0).text("angular damping"));
        ui.color_edit_button_rgba_unmultiplied(&mut body.color);
    }

    fn elements_tab(&mut self, ui: &mut egui::Ui) {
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
        ui.label(RichText::new("Constraints").strong());
        let mut removed = Vec::new();
        for c in self.world.constraints.iter_mut() {
            ui.horizontal(|ui| {
                ui.checkbox(&mut c.enabled, "");
                ui.label(&c.name);
                if ui.small_button("x").on_hover_text("Remove").clicked() {
                    removed.push(c.id);
                }
            });
        }
        for id in removed {
            self.world.remove_constraint(id);
        }

        ui.separator();
        ui.label(RichText::new("Thrusters").strong());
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
        ui.label(RichText::new("Attractors").strong());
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
        ui.label(RichText::new("Fluids").strong());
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

    fn optics_tab(&mut self, ui: &mut egui::Ui) {
        ui.heading("Optics");
        ui.label("Use Laser / Mirror / Lens in the left dock, then click in the scene.");
        ui.label("Rays are traced every frame, including reflections and refraction.");

        ui.separator();
        ui.label(RichText::new("Emitters").strong());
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
        ui.label(RichText::new("Mirrors & Lenses").strong());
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

    // ---- Telemetry bottom panel ------------------------------------------

    fn telemetry_panel(&mut self, ctx: &egui::Context) {
        if !self.ui.show_telemetry {
            return;
        }
        egui::TopBottomPanel::bottom("telemetry")
            .default_height(230.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Telemetry").strong());
                    ui.checkbox(&mut self.ui.plot_energy, "Energy");
                    ui.checkbox(&mut self.ui.plot_velocity, "Velocity");
                    ui.checkbox(&mut self.ui.plot_position, "Position");
                    ui.checkbox(&mut self.ui.plot_momentum, "Momentum");
                });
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
    }

    fn energy_plot(&mut self, ui: &mut egui::Ui) {
        // Prefer the selected body's energy; otherwise whole-world energy.
        if let Some(id) = self.selected
            && let Some(tel) = self.world.telemetry.get(id)
        {
            let samples: Vec<_> = tel.samples.iter().copied().collect();
            if samples.is_empty() {
                return;
            }
            let ke: PlotPoints = samples.iter().map(|s| [s.t, s.kinetic]).collect();
            let pe: PlotPoints = samples.iter().map(|s| [s.t, s.potential]).collect();
            let tot: PlotPoints = samples.iter().map(|s| [s.t, s.total]).collect();
            Plot::new("body_energy")
                .width(360.0)
                .height(170.0)
                .show(ui, |p| {
                    p.line(Line::new("Kinetic", ke).color(Color32::from_rgb(90, 220, 130)));
                    p.line(Line::new("Potential", pe).color(Color32::from_rgb(240, 200, 90)));
                    p.line(Line::new("Total", tot).color(Color32::from_rgb(235, 235, 245)));
                });
            return;
        }

        let g: Vec<_> = self.world.telemetry.global.iter().copied().collect();
        if g.is_empty() {
            ui.label("Collecting energy samples…");
            return;
        }
        let ke: PlotPoints = g.iter().map(|s| [s.t, s.kinetic]).collect();
        let pe: PlotPoints = g.iter().map(|s| [s.t, s.potential]).collect();
        let tot: PlotPoints = g.iter().map(|s| [s.t, s.total]).collect();
        Plot::new("global_energy")
            .width(360.0)
            .height(170.0)
            .show(ui, |p| {
                p.line(Line::new("Kinetic", ke).color(Color32::from_rgb(90, 220, 130)));
                p.line(Line::new("Potential", pe).color(Color32::from_rgb(240, 200, 90)));
                p.line(Line::new("Total", tot).color(Color32::from_rgb(235, 235, 245)));
            });
    }

    fn selected_samples(&self) -> Option<Vec<phun3d_core::BodySample>> {
        let id = self.selected?;
        let tel = self.world.telemetry.get(id)?;
        Some(tel.samples.iter().copied().collect())
    }

    fn velocity_plot(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.selected_samples() else {
            ui.label("Velocity: select a body");
            return;
        };
        let vx: PlotPoints = s.iter().map(|x| [x.t, x.velocity[0]]).collect();
        let vy: PlotPoints = s.iter().map(|x| [x.t, x.velocity[1]]).collect();
        let vz: PlotPoints = s.iter().map(|x| [x.t, x.velocity[2]]).collect();
        let sp: PlotPoints = s.iter().map(|x| [x.t, x.speed]).collect();
        Plot::new("velocity")
            .width(360.0)
            .height(170.0)
            .show(ui, |p| {
                p.line(Line::new("vx", vx).color(Color32::from_rgb(240, 90, 90)));
                p.line(Line::new("vy", vy).color(Color32::from_rgb(90, 220, 120)));
                p.line(Line::new("vz", vz).color(Color32::from_rgb(90, 140, 240)));
                p.line(Line::new("|v|", sp).color(Color32::from_rgb(240, 240, 240)));
            });
    }

    fn position_plot(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.selected_samples() else {
            ui.label("Position: select a body");
            return;
        };
        let px: PlotPoints = s.iter().map(|x| [x.t, x.position[0]]).collect();
        let py: PlotPoints = s.iter().map(|x| [x.t, x.position[1]]).collect();
        let pz: PlotPoints = s.iter().map(|x| [x.t, x.position[2]]).collect();
        Plot::new("position")
            .width(360.0)
            .height(170.0)
            .show(ui, |p| {
                p.line(Line::new("x", px).color(Color32::from_rgb(240, 90, 90)));
                p.line(Line::new("y", py).color(Color32::from_rgb(90, 220, 120)));
                p.line(Line::new("z", pz).color(Color32::from_rgb(90, 140, 240)));
            });
    }

    fn momentum_plot(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.selected_samples() else {
            ui.label("Momentum: select a body");
            return;
        };
        let mx: PlotPoints = s.iter().map(|x| [x.t, x.momentum[0]]).collect();
        let my: PlotPoints = s.iter().map(|x| [x.t, x.momentum[1]]).collect();
        let mz: PlotPoints = s.iter().map(|x| [x.t, x.momentum[2]]).collect();
        Plot::new("momentum")
            .width(360.0)
            .height(170.0)
            .show(ui, |p| {
                p.line(Line::new("px", mx).color(Color32::from_rgb(240, 90, 90)));
                p.line(Line::new("py", my).color(Color32::from_rgb(90, 220, 120)));
                p.line(Line::new("pz", mz).color(Color32::from_rgb(90, 140, 240)));
            });
    }

    // ---- Status bar + central HUD ----------------------------------------

    fn status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(22.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("● {}", self.ui.tool.label())).size(12.0));
                    ui.separator();
                    ui.label(
                        RichText::new(if self.status_timer > 0.0 {
                            self.status.clone()
                        } else {
                            "Left: use tool · Right-drag: orbit · Middle/Shift+Right: pan · Wheel: zoom"
                                .to_string()
                        })
                        .size(12.0),
                    );
                });
            });
    }

    // ---- Modals -----------------------------------------------------------

    fn template_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("Choose a Starter Template")
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label("Jump into a prebuilt scene, or start from the Earth sandbox and remix it.");
                ui.add_space(6.0);
                for kind in TemplateKind::ALL {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(480.0);
                        ui.horizontal(|ui| {
                            ui.heading(kind.title());
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Launch").clicked() {
                                    self.select_template(kind);
                                }
                            });
                        });
                        ui.label(kind.description());
                    });
                    ui.add_space(4.0);
                }
            });
    }

    fn json_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("Scene JSON (.phun3d)")
            .default_width(560.0)
            .default_height(420.0)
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
                            .desired_width(520.0)
                            .desired_rows(18),
                    );
                });
            });
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        egui::Window::new("Controls & Physics")
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.heading("Camera");
                ui.label("Right-drag or middle-drag: orbit · Shift+right-drag or middle-drag: pan · Wheel: zoom · F: frame selected");
                ui.heading("Objects");
                ui.label("Select tool: click a body to select, drag to grab with a spring tether. Ctrl+click to multi-select.");
                ui.label("Box/Sphere/Cylinder/Gear: click in the world to spawn. Polygon: click ground points, Enter to extrude. Brush: drag a freehand stroke. Rope/Chain: drag from anchor to end.");
                ui.label("Move/Rotate/Scale tools: drag the RGB gizmo handles. Ctrl+D clone · Delete remove · Space play/pause.");
                ui.heading("Physics");
                ui.label("f64 SI units, fixed 1/240 s sub-steps, symplectic Euler + impulse constraints, parry GJK/EPA contacts. Tune gravity, friction, restitution, density and damping in the World/Body tabs.");
                ui.label("Energy, velocity, position and momentum graphs verify behaviour; enable vector overlays to see forces and components.");
                if ui.button("Close").clicked() {
                    self.ui.show_help = false;
                }
            });
    }
}
