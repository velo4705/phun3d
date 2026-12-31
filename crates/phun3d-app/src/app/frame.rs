//! Per-frame orchestration: step, UI, overlays, 3D pass, egui pass, present.

use std::sync::Arc;

use phun3d_render::linearize_color;
use winit::window::Window;

use super::App;

impl App {
    pub(super) fn render_frame(&mut self, window: &Arc<Window>) {
        let now = web_time::Instant::now();
        let dt = (now - self.last_instant).as_secs_f64().min(0.1);
        self.last_instant = now;
        self.update_fps(dt as f32);

        // Fixed-step physics (independent of frame rate).
        self.step_simulation(dt);
        self.update_trails();
        self.maybe_qa_select();

        // ---- egui layout --------------------------------------------------
        let raw_input = self
            .egui_state
            .as_mut()
            .expect("egui state initialised")
            .take_egui_input(window);
        let egui_ctx = self.egui_ctx.clone();
        let full_output = egui_ctx.run(raw_input, |ctx| self.ui(ctx));
        self.egui_state
            .as_mut()
            .unwrap()
            .handle_platform_output(window, full_output.platform_output);
        let pixels_per_point = full_output.pixels_per_point;
        let clipped = self
            .egui_ctx
            .tessellate(full_output.shapes, pixels_per_point);

        let (width, height) = self.physical_size;
        let lines = self.build_overlays();

        // ---- wgpu frame ---------------------------------------------------
        let renderer = self.renderer.as_mut().expect("renderer initialised");
        let bg = self.world.settings.background;
        let lin = linearize_color([bg[0], bg[1], bg[2], 1.0], renderer.is_srgb());
        let clear = wgpu::Color {
            r: lin[0] as f64,
            g: lin[1] as f64,
            b: lin[2] as f64,
            a: 1.0,
        };

        let output = match renderer.surface().get_current_texture() {
            Ok(o) => o,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                renderer.resize(width, height);
                return;
            }
            Err(wgpu::SurfaceError::Timeout) => return,
            Err(e) => {
                eprintln!("Surface error: {e}");
                return;
            }
        };
        let color_view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = renderer
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("phun3d-frame"),
            });

        {
            let prepared = self
                .scene_cache
                .prepare(renderer, &self.world, self.selected);
            renderer.render_scene(
                &mut encoder,
                &color_view,
                &self.camera,
                width,
                height,
                clear,
                &prepared.draws,
                &lines,
                prepared.particles.as_ref(),
            );
        }

        // ---- egui upload + pass ------------------------------------------
        let egui_renderer = self.egui_renderer.as_mut().unwrap();
        for (id, image) in &full_output.textures_delta.set {
            egui_renderer.update_texture(renderer.device(), renderer.queue(), *id, image);
        }
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point,
        };
        let user_buffers = egui_renderer.update_buffers(
            renderer.device(),
            renderer.queue(),
            &mut encoder,
            &clipped,
            &screen_descriptor,
        );

        {
            let egui_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("egui-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            egui_renderer.render(
                &mut egui_pass.forget_lifetime(),
                &clipped,
                &screen_descriptor,
            );
        }

        let command_buffer = encoder.finish();
        renderer.queue().submit(
            user_buffers
                .into_iter()
                .chain(std::iter::once(command_buffer)),
        );
        output.present();

        for id in &full_output.textures_delta.free {
            egui_renderer.free_texture(id);
        }
    }

    /// Env-gated QA helper: auto-select the fastest body and open the Body tab.
    pub(super) fn maybe_qa_select(&mut self) {
        if self.qa_select_done || std::env::var("PHUN3D_QA_SELECT").is_err() {
            return;
        }
        if self.world.time < 2.0 {
            return;
        }
        self.qa_select_done = true;
        let fastest = self
            .world
            .bodies
            .iter()
            .filter(|b| b.dynamic)
            .max_by(|a, b| {
                a.linvel
                    .norm()
                    .partial_cmp(&b.linvel.norm())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .map(|b| b.id);
        if let Some(id) = fastest {
            self.selected = Some(id);
            self.multi.clear();
            self.ui.right_tab = super::RightTab::Body;
            self.ui.ov_velocity = true;
            self.ui.ov_force = true;
            self.ui.ov_components = true;
            self.ui.ov_angles = true;
        }
    }
}
