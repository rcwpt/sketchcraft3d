//! Camera model shared by the viewport, document scenes and renderer.

use ca_geometry::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct CameraState {
    pub target: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub ortho: bool,
    pub ortho_height: f32,
    pub fov_y: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            target: [0.0, 1.0, 0.0],
            yaw: 0.65,
            pitch: 0.48,
            distance: 16.0,
            ortho: false,
            ortho_height: 14.0,
            fov_y: 45f32.to_radians(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Camera {
    pub state: CameraState,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            state: CameraState::default(),
        }
    }
}

impl Camera {
    pub fn new(state: CameraState) -> Self {
        Self { state }
    }

    pub fn direction(&self) -> Vec3 {
        let cp = self.state.pitch.cos();
        Vec3::new(
            cp * self.state.yaw.sin(),
            self.state.pitch.sin(),
            cp * self.state.yaw.cos(),
        )
    }

    pub fn eye(&self) -> Vec3 {
        Vec3::from_array(self.state.target) + self.direction() * self.state.distance
    }

    pub fn target(&self) -> Vec3 {
        Vec3::from_array(self.state.target)
    }

    pub fn view(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target(), Vec3::Y)
    }

    pub fn projection(&self, aspect: f32) -> Mat4 {
        let aspect = aspect.max(0.01);
        if self.state.ortho {
            let h = self.state.ortho_height.max(0.1) * 0.5;
            let w = h * aspect;
            Mat4::ortho_rh_zo(-w, w, -h, h, 0.05, 500.0)
        } else {
            Mat4::perspective_rh_zo(self.state.fov_y, aspect, 0.05, 500.0)
        }
    }

    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        self.projection(aspect).mul(self.view())
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.state.yaw -= dx * 0.008;
        self.state.pitch = (self.state.pitch + dy * 0.008).clamp(-1.45, 1.45);
    }

    pub fn pan(&mut self, dx: f32, dy: f32, viewport_h: f32) {
        let view = self.view();
        // Camera right / up vectors from the view matrix rows.
        let right = Vec3::new(view.m[0], view.m[4], view.m[8]);
        let up = Vec3::new(view.m[1], view.m[5], view.m[9]);
        let world_per_px = if self.state.ortho {
            self.state.ortho_height / viewport_h.max(1.0)
        } else {
            2.0 * self.state.distance * (self.state.fov_y * 0.5).tan() / viewport_h.max(1.0)
        };
        let delta = right * (-dx * world_per_px) + up * (dy * world_per_px);
        let t = self.target() + delta;
        self.state.target = [t.x, t.y, t.z];
    }

    pub fn zoom(&mut self, wheel_delta: f32) {
        let factor = (1.0f32 - wheel_delta * 0.0014).clamp(0.2, 5.0);
        if self.state.ortho {
            self.state.ortho_height = (self.state.ortho_height * factor).clamp(0.5, 400.0);
        } else {
            self.state.distance = (self.state.distance * factor).clamp(0.6, 400.0);
        }
    }

    pub fn zoom_extents(&mut self, bounds: Option<(Vec3, Vec3)>) {
        if let Some((lo, hi)) = bounds {
            let center = (lo + hi) * 0.5;
            let radius = ((hi - lo).length() * 0.5).max(1.0);
            self.state.target = [center.x, center.y, center.z];
            self.state.distance = (radius * 2.4).max(2.0);
            self.state.ortho_height = (radius * 2.6).max(2.0);
        } else {
            self.state.target = [0.0, 1.0, 0.0];
            self.state.distance = 16.0;
            self.state.ortho_height = 14.0;
        }
    }

    pub fn set_perspective(&mut self, ortho: bool) {
        self.state.ortho = ortho;
    }

    pub fn set_view(&mut self, yaw: f32, pitch: f32, ortho: bool) {
        self.state.yaw = yaw;
        self.state.pitch = pitch;
        self.state.ortho = ortho;
    }

    /// Build a world-space ray through a viewport pixel (top-left origin).
    pub fn ray_from_pixel(&self, px: f32, py: f32, width: f32, height: f32) -> (Vec3, Vec3) {
        let ndc_x = 2.0 * px / width.max(1.0) - 1.0;
        let ndc_y = 1.0 - 2.0 * py / height.max(1.0);
        let inv = self.view_proj(width.max(1.0) / height.max(1.0)).inverse();
        let near = inv.transform_point_w(Vec3::new(ndc_x, ndc_y, 0.0));
        let far = inv.transform_point_w(Vec3::new(ndc_x, ndc_y, 1.0));
        let origin = Vec3::new(near[0] / near[3], near[1] / near[3], near[2] / near[3]);
        let far_p = Vec3::new(far[0] / far[3], far[1] / far[3], far[2] / far[3]);
        let dir = (far_p - origin).normalized();
        if self.state.ortho {
            (origin, dir)
        } else {
            (self.eye(), dir)
        }
    }

    /// Intersect a screen ray with the horizontal plane y = plane_y.
    pub fn ground_hit(&self, px: f32, py: f32, width: f32, height: f32, plane_y: f32) -> Option<Vec3> {
        let (o, d) = self.ray_from_pixel(px, py, width, height);
        if d.y.abs() < 1e-6 {
            return None;
        }
        let t = (plane_y - o.y) / d.y;
        if !(-1000.0..=1000.0).contains(&t) {
            return None;
        }
        let p = o + d * t;
        if p.length() > 2000.0 {
            return None;
        }
        Some(p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_pixel_ray_points_at_target_for_perspective() {
        let cam = Camera::default();
        let (o, d) = cam.ray_from_pixel(400.0, 300.0, 800.0, 600.0);
        let to_target = (cam.target() - o).normalized();
        assert!(d.dot(to_target) > 0.999, "dot {}", d.dot(to_target));
    }

    #[test]
    fn centre_pixel_ray_points_at_target_for_ortho() {
        let mut cam = Camera::default();
        cam.set_perspective(true);
        let (o, d) = cam.ray_from_pixel(400.0, 300.0, 800.0, 600.0);
        let to_target = (cam.target() - o).normalized();
        assert!(d.dot(to_target) > 0.999, "dot {}", d.dot(to_target));
    }

    #[test]
    fn orbit_changes_yaw_and_clamps_pitch() {
        let mut cam = Camera::default();
        let y0 = cam.state.yaw;
        cam.orbit(100.0, 10000.0);
        assert_ne!(cam.state.yaw, y0);
        assert!(cam.state.pitch <= 1.45);
    }

    #[test]
    fn zoom_extents_frames_bounds() {
        let mut cam = Camera::default();
        cam.zoom_extents(Some((Vec3::new(-2.0, 0.0, -2.0), Vec3::new(2.0, 2.0, 2.0))));
        assert_eq!(cam.state.target, [0.0, 1.0, 0.0]);
        assert!(cam.state.distance > 4.0);
    }
}
