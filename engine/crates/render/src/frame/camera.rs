use super::{Camera, ViewRect};
use glam::{Mat4, Vec3};

pub(super) fn camera_view(cam: Camera, requested_up: Option<Vec3>) -> Mat4 {
    let direction = (cam.target - cam.pos).try_normalize().unwrap_or(-Vec3::Z);
    let mut up = requested_up
        .filter(|u| u.is_finite())
        .and_then(Vec3::try_normalize)
        .unwrap_or(Vec3::Y);
    if direction.cross(up).length_squared() < 1e-8 {
        up = if direction.y.abs() < 0.9 {
            Vec3::Y
        } else {
            Vec3::Z
        };
    }
    let target = if (cam.target - cam.pos).length_squared() > 1e-12 {
        cam.target
    } else {
        cam.pos + direction
    };
    Mat4::look_at_rh(cam.pos, target, up)
}

/// World-to-view and world-to-clip transforms for the same unjittered camera.
pub(crate) struct ViewMatrices {
    pub view: Mat4,
    pub projection: Mat4,
    pub view_projection: Mat4,
}

impl ViewMatrices {
    pub(super) fn for_view(rect: &ViewRect, up: Option<Vec3>, projection: Option<Mat4>) -> Self {
        let view = camera_view(rect.cam, up);
        let projection = projection.unwrap_or_else(|| {
            let aspect = rect.w as f32 / rect.h as f32;
            Mat4::perspective_infinite_reverse_rh(rect.cam.fov_y, aspect, rect.cam.near)
        });
        Self {
            view,
            projection,
            view_projection: projection * view,
        }
    }
    /// Offset clip space by a subpixel sample at the internal render size.
    pub(super) fn jittered_projection(&self, x: f32, y: f32, width: u32, height: u32) -> Mat4 {
        let mut projection = self.projection;
        projection.z_axis.x += x * 2.0 / width as f32;
        projection.z_axis.y += y * 2.0 / height as f32;
        projection
    }
}

#[cfg(test)]
mod flight_camera_tests {
    use super::*;
    #[test]
    fn view_roll_preserves_position_and_forward_and_handles_poles() {
        let cam = Camera {
            pos: Vec3::new(1.0, 2.0, 3.0),
            target: Vec3::new(1.0, 2.0, 4.0),
            fov_y: 1.0,
            near: 0.1,
        };
        for up in [Vec3::Y, -Vec3::Y, Vec3::X, -Vec3::X] {
            let view = camera_view(cam, Some(up));
            assert!(view.transform_point3(cam.pos).length() < 1e-5);
            assert!((view.transform_point3(cam.target) + Vec3::Z).length() < 1e-5);
            assert!((view.transform_vector3(up) - Vec3::Y).length() < 1e-5);
        }
        for direction in [Vec3::Y, -Vec3::Y, Vec3::ZERO] {
            let view = camera_view(
                Camera {
                    target: cam.pos + direction,
                    ..cam
                },
                Some(Vec3::Y),
            );
            assert!(view.is_finite());
            assert!((view.determinant() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn projections_use_the_viewport_or_the_eyes_own_frustum() {
        let cam = Camera {
            pos: Vec3::X,
            target: Vec3::ZERO,
            fov_y: 1.0,
            near: 0.1,
        };
        let rect = ViewRect {
            cam,
            x: 100,
            y: 0,
            w: 600,
            h: 800,
        };
        let view = Mat4::look_at_rh(cam.pos, cam.target, Vec3::Y);
        let projection = Mat4::perspective_infinite_reverse_rh(cam.fov_y, 0.75, cam.near);
        let default = ViewMatrices::for_view(&rect, None, None);
        assert!(default.view_projection.abs_diff_eq(projection * view, 1e-6));

        let rolled = Mat4::look_at_rh(cam.pos, cam.target, Vec3::Z);
        let mut asymmetric = projection;
        asymmetric.z_axis.x = -0.17;
        let eye = ViewMatrices::for_view(&rect, Some(Vec3::Z), Some(asymmetric));
        assert!(eye.view.abs_diff_eq(rolled, 1e-6));
        let jittered = eye.jittered_projection(0.5, -0.5, 300, 400);
        assert_eq!(jittered.z_axis.x, asymmetric.z_axis.x + 1.0 / 300.0);
        assert_eq!(jittered.z_axis.y, asymmetric.z_axis.y - 1.0 / 400.0);
        assert!(eye.view_projection.abs_diff_eq(asymmetric * rolled, 1e-6));
    }
}
