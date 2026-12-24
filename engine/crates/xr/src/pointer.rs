//! The head-locked HUD quad and the controller as a pointer on it.
//!
//! `android.rs` shows the game's HUD on one quad, `HUD_DISTANCE` ahead of the
//! head and `HUD_METRES` large. While a menu is up a game turns the
//! controller's aim ray into HUD pixels with `hud_point` and draws `cursor`.
use glam::{Quat, Vec3};
use crate::Pose;

/// HUD swapchain size in pixels; games lay their HUD out at this size.
pub const HUD_SIZE: [u32; 2] = [1280, 720];
/// The quad sits this far ahead of the head, metres.
pub const HUD_DISTANCE: f32 = 2.0;
/// The quad's width and height, metres.
pub const HUD_METRES: [f32; 2] = [2.4, 1.35];

/// The HUD's rectangle in the room: the pose of its centre (it faces along
/// +Z) and its size in metres. The whole of the HUD's image fills it.
#[derive(Clone, Copy, Debug)]
pub struct Quad { pub pose: Pose, pub metres: [f32; 2] }

impl Quad {
    /// The head-locked place.
    pub fn locked(head: Pose) -> Self { Self::seen_from(head, Vec3::NEG_Z, HUD_DISTANCE) }

    /// `distance` metres from `eye` along `towards` (in the eye's frame),
    /// facing as the eye does and as large to it as the head-locked quad.
    /// Far away, its marks line up with the world behind them for both eyes.
    pub fn seen_from(eye: Pose, towards: Vec3, distance: f32) -> Self {
        Self { pose: Pose { position: eye.position + eye.orientation * towards * distance, ..eye }, metres: HUD_METRES.map(|m| m * distance / HUD_DISTANCE) }
    }

    /// Where a menu opened now should stand: upright, `HUD_DISTANCE` ahead of
    /// the head at its height, whatever its tilt.
    pub fn ahead(head: Pose) -> Self {
        let f = head.orientation * Vec3::NEG_Z;
        // Looking straight up or down, the head's own up says which way is ahead.
        let f = if f.x.hypot(f.z) > 0.2 { f } else { head.orientation * Vec3::Y * -f.y.signum() };
        Self::seen_from(Pose { orientation: Quat::from_rotation_y((-f.x).atan2(-f.z)), ..head }, Vec3::NEG_Z, HUD_DISTANCE)
    }

    /// Where the line from `from` along `direction` crosses the quad's plane,
    /// in HUD pixels (also outside the quad). `None` if it never does, or
    /// only from behind.
    pub fn cross(&self, from: Vec3, direction: Vec3) -> Option<[f32; 2]> {
        let inverse = self.pose.orientation.inverse();
        let origin = inverse * (from - self.pose.position);
        let direction = inverse * direction;
        if direction.z >= -1e-3 * direction.length() || origin.z <= 0.0 { return None; }
        let hit = origin + direction * (-origin.z / direction.z);
        Some([(hit.x / self.metres[0] + 0.5) * HUD_SIZE[0] as f32, (0.5 - hit.y / self.metres[1]) * HUD_SIZE[1] as f32])
    }

    /// Where a controller points on the quad, in HUD pixels.
    pub fn point(&self, aim: Pose) -> Option<[f32; 2]> {
        self.cross(aim.position, aim.orientation * Vec3::NEG_Z).filter(|p| (0.0..=HUD_SIZE[0] as f32).contains(&p[0]) && (0.0..=HUD_SIZE[1] as f32).contains(&p[1]))
    }
}

/// Where a controller ray meets the head-locked HUD, in HUD pixels.
pub fn hud_point(head: Pose, aim: Pose) -> Option<[f32; 2]> { Quad::locked(head).point(aim) }

/// The pointer dot, drawn over everything else on the HUD.
pub fn cursor(hud: &mut render::hud::HudDrawList, at: [f32; 2]) {
    let clip = [0.0, 0.0, HUD_SIZE[0] as f32, HUD_SIZE[1] as f32];
    hud.begin_overlay();
    hud.circle(at, 7.0, [0.0, 0.0, 0.0, 0.7], clip);
    hud.circle(at, 5.0, [1.0, 0.85, 0.35, 1.0], clip);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pose(position: Vec3, orientation: Quat) -> Pose { Pose { position, orientation } }

    #[test]
    fn the_controller_points_at_hud_pixels() {
        let head = pose(Vec3::new(0.0, 1.6, 0.0), Quat::IDENTITY);
        // Straight ahead from the head: the middle of the HUD.
        let [x, y] = hud_point(head, pose(head.position, Quat::IDENTITY)).unwrap();
        assert!((x - 640.0).abs() < 0.01 && (y - 360.0).abs() < 0.01);
        // A hand to the right and low, pointing ahead, lands right and low.
        let [x, y] = hud_point(head, pose(head.position + Vec3::new(0.6, -0.3, 0.0), Quat::IDENTITY)).unwrap();
        assert!((x - 960.0).abs() < 0.01 && (y - 520.0).abs() < 0.01);
        // The HUD turns with the head.
        let turned = pose(head.position, Quat::from_rotation_y(1.0));
        assert!(hud_point(turned, pose(head.position, Quat::from_rotation_y(1.0))).is_some());
        // Away from it, or past its edge: no pointer.
        assert_eq!(hud_point(head, pose(head.position, Quat::from_rotation_y(3.0))), None);
        assert_eq!(hud_point(head, pose(head.position, Quat::from_rotation_y(1.2))), None);
    }

    #[test]
    fn a_menu_stands_upright_ahead_and_stays_there() {
        let head = pose(Vec3::new(1.0, 1.6, 0.0), Quat::from_rotation_y(0.7) * Quat::from_rotation_x(-0.5) * Quat::from_rotation_z(0.3));
        let quad = Quad::ahead(head);
        assert!((quad.pose.position.y - 1.6).abs() < 1e-5 && (quad.pose.orientation * Vec3::Y - Vec3::Y).length() < 1e-5);
        let to = Pose { position: head.position, orientation: Quat::from_rotation_y(0.7) };
        let [x, y] = quad.point(to).unwrap();
        assert!((x - 640.0).abs() < 0.1 && (y - 360.0).abs() < 0.1);
        // A pointer behind the quad does not reach its face.
        assert_eq!(quad.point(Pose { position: head.position + to.orientation * Vec3::NEG_Z * 3.0, ..to }), None);
        // Bent over the panel, the menu still opens the way the seat faces.
        let down = Quad::ahead(pose(Vec3::ZERO, Quat::from_rotation_x(-1.5)));
        assert!((down.pose.position - Vec3::NEG_Z * HUD_DISTANCE).length() < 1e-4, "{down:?}");
    }

    #[test]
    fn a_far_quad_covers_the_same_view() {
        let eye = pose(Vec3::new(0.2, 1.1, -3.0), Quat::from_rotation_y(0.4));
        let ray = eye.orientation * Vec3::new(0.3, 0.1, -1.0);
        let [near, far] = [2.0, 12.0].map(|d| Quad::seen_from(eye, Vec3::new(0.0, 0.1, -1.0), d).cross(eye.position, ray).unwrap());
        assert!((near[0] - far[0]).abs() < 0.01 && (near[1] - 360.0).abs() < 0.01 && (near[0] - 960.0).abs() < 0.01, "{near:?} {far:?}");
    }
}
