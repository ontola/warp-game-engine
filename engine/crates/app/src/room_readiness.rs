//! When the current visit to the room can share the page with Up Next.

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

#[derive(Clone, Copy, Default)]
pub(crate) struct RoomReadiness {
    presented: Option<Instant>,
    calm: u32,
}

impl RoomReadiness {
    /// Only the first GPU completion of this room presentation starts the clock.
    pub(crate) fn presented(now: Instant) -> Self {
        Self { presented: Some(now), calm: 0 }
    }

    pub(crate) fn frame(&mut self, ms: f64) {
        self.calm = if self.presented.is_some() && (0.0..50.0).contains(&ms) {
            self.calm.saturating_add(1)
        } else {
            0
        };
    }

    pub(crate) fn elapsed(&self, now: Instant) -> f32 {
        self.presented.map_or(0.0, |t| now.saturating_duration_since(t).as_secs_f32())
    }

    /// Allow a slow device to make progress after ten seconds. An explicit
    /// first-game cover can start earlier, still only after the room drew.
    pub(crate) fn steady(&self, now: Instant, first_cover: bool) -> bool {
        self.presented.is_some() && (first_cover || self.calm >= 60 || self.elapsed(now) > 10.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn back_cannot_inherit_the_first_visits_time_or_frames() {
        let start = Instant::now();
        let mut room = RoomReadiness::presented(start);
        for _ in 0..60 { room.frame(16.0); }
        assert!(room.steady(start + Duration::from_secs(1), false));
        let back = start + Duration::from_secs(600);
        room = RoomReadiness::default();
        for _ in 0..90 { room.frame(16.0); }
        assert!(!room.steady(back, true));
        assert!(!room.steady(back, false));
        room = RoomReadiness::presented(back);
        assert!(room.steady(back, true));
        for _ in 0..59 { room.frame(16.0); }
        assert!(!room.steady(back, false));
        room.frame(120.0);
        for _ in 0..59 { room.frame(16.0); }
        assert!(!room.steady(back, false));
        room.frame(16.0);
        assert!(room.steady(back, false));
    }

    #[test]
    fn slow_room_fallback_starts_at_gpu_completion() {
        let now = Instant::now();
        let mut room = RoomReadiness::presented(now);
        room.frame(f64::NAN);
        assert!(!room.steady(now + Duration::from_secs(9), false));
        assert!(room.steady(now + Duration::from_secs(11), false));
    }
}
