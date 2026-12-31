//! Orbit / pan / zoom camera with double-precision state and an `f32` GPU matrix.

use nalgebra::{Matrix4, Point3, Vector3};

use phun3d_core::math::Vec3;

/// Orbit camera around a target point.
#[derive(Clone, Debug)]
pub struct OrbitCamera {
    pub target: Vec3,
    /// Azimuth around Y (radians).
    pub yaw: f64,
    /// Elevation above the horizon (radians), clamped away from the poles.
    pub pitch: f64,
    /// Distance from the target (metres).
    pub distance: f64,
    /// Vertical field of view in radians.
    pub fov_y: f64,
    pub near: f32,
    pub far: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self {
            target: Vec3::new(0.0, 0.6, 0.0),
            yaw: 0.7,
            pitch: 0.42,
            distance: 9.0,
            fov_y: 55.0_f64.to_radians(),
            near: 0.05,
            far: 400.0,
        }
    }
}

impl OrbitCamera {
    /// Unit direction from the target toward the camera.
    pub fn direction(&self) -> Vec3 {
        let cp = self.pitch.cos();
        Vec3::new(
            cp * self.yaw.sin(),
            self.pitch.sin(),
            cp * self.yaw.cos(),
        )
    }

    pub fn eye(&self) -> Vec3 {
        self.target + self.direction() * self.distance
    }

    /// Orbit by pixel deltas.
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        let sensitivity = 0.005;
        self.yaw -= dx as f64 * sensitivity;
        self.pitch += dy as f64 * sensitivity;
        self.pitch = self.pitch.clamp(-1.45, 1.45);
    }

    /// Pan in the camera plane by pixel deltas at the current viewport size.
    pub fn pan(&mut self, dx: f32, dy: f32, viewport_height: f32) {
        let scale =
            self.distance * (self.fov_y * 0.5).tan() * 2.0 / viewport_height.max(1.0) as f64;
        let forward = (self.target - self.eye()).normalize();
        let right = forward.cross(&Vec3::y()).normalize();
        let up = right.cross(&forward).normalize();
        // Drag right/down moves the target with the cursor.
        self.target += right * (-dx as f64 * scale) + up * (dy as f64 * scale);
    }

    /// Zoom by a scroll delta (positive = zoom in).
    pub fn zoom(&mut self, delta: f32) {
        let factor = (-delta as f64 * 0.0015).exp();
        self.distance = (self.distance * factor).clamp(0.6, 120.0);
    }

    /// Zoom by a multiplicative factor (used by buttons / pinch).
    pub fn zoom_factor(&mut self, factor: f64) {
        self.distance = (self.distance * factor).clamp(0.6, 120.0);
    }

    fn view_matrix(&self) -> Matrix4<f32> {
        let eye = f64_to_f32(self.eye());
        let target = f64_to_f32(self.target);
        Matrix4::look_at_rh(
            &Point3::from(eye),
            &Point3::from(target),
            &Vector3::new(0.0, 1.0, 0.0),
        )
    }

    /// Perspective projection with WebGPU `[0, 1]` depth range.
    fn projection_matrix(&self, aspect: f32) -> Matrix4<f32> {
        let f = 1.0 / (self.fov_y as f32 * 0.5).tan();
        let n = self.near;
        let far = self.far;
        // Column-major matrix for depth in [0, 1].
        Matrix4::from_column_slice(&[
            f / aspect,
            0.0,
            0.0,
            0.0,
            0.0,
            f,
            0.0,
            0.0,
            0.0,
            0.0,
            far / (n - far),
            -1.0,
            0.0,
            0.0,
            (far * n) / (n - far),
            0.0,
        ])
    }

    /// Combined view-projection matrix (column-major bytes ready for a uniform).
    pub fn view_proj_array(&self, aspect: f32) -> [f32; 16] {
        let vp = self.projection_matrix(aspect) * self.view_matrix();
        let mut out = [0.0_f32; 16];
        out.copy_from_slice(vp.as_slice());
        out
    }

    /// Camera position as a uniform-friendly array.
    pub fn eye_array(&self) -> [f32; 3] {
        let e = self.eye();
        [e.x as f32, e.y as f32, e.z as f32]
    }

    /// Build a world-space ray from normalized device coordinates
    /// (`x, y` in `[-1, 1]`, y up).
    pub fn screen_ray(&self, ndc_x: f32, ndc_y: f32, aspect: f32) -> (Vec3, Vec3) {
        let vp = self.projection_matrix(aspect) * self.view_matrix();
        let inv = vp.try_inverse().unwrap_or_else(Matrix4::identity);
        let unproject = |z: f32| -> Vec3 {
            let p = inv.transform_point(&Point3::new(ndc_x, ndc_y, z));
            Vec3::new(p.x as f64, p.y as f64, p.z as f64)
        };
        let near = unproject(0.0);
        let far = unproject(1.0);
        let dir = (far - near).normalize();
        (near, dir)
    }
}

fn f64_to_f32(v: Vec3) -> Vector3<f32> {
    Vector3::new(v.x as f32, v.y as f32, v.z as f32)
}
