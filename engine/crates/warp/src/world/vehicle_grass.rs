//! Bring the road solver's chassis footprints into the shared meadow.
//! Each view keeps its nearby cars even when the other players are across town.
use super::{LevelView, World};
use physics::vehicle::fleet::Fleet;
use render::meadow::Footprint;

const BUDGET: usize = 12;

fn nearby(fleet: &Fleet, views: &[LevelView], alpha: f32) -> Vec<Footprint> {
    let mut selected = Vec::with_capacity(BUDGET);
    let mut candidates = Vec::new();
    let per_view = BUDGET / views.len().max(1);
    for view in views {
        candidates.clear();
        for (id, center, forward, half_extent) in fleet.ground_footprints(alpha) {
            let d2 = center.distance_squared(view.pos);
            if d2 < 64.0 * 64.0 {
                candidates.push((d2, Footprint { id, center, forward, half_extent }));
            }
        }
        candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        for &(_, footprint) in candidates.iter().take(per_view) {
            if !selected.iter().any(|p: &Footprint| p.id == footprint.id) {
                selected.push(footprint);
            }
        }
    }
    selected
}

impl World {
    pub(crate) fn vehicle_footprints(&self, views: &[LevelView], alpha: f32) -> Vec<Footprint> {
        self.fleet.as_ref().map(|fleet| nearby(fleet, views, alpha)).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    use physics::vehicle::CarSpec;

    #[test]
    fn distant_seats_keep_their_own_cars_and_shared_views_deduplicate() {
        let mut fleet = Fleet::new(std::iter::empty());
        for i in 0..20 {
            fleet.spawn(CarSpec::compact(), Vec3::X * (i as f32 * 3.), 0.);
        }
        let far = fleet.spawn(CarSpec::compact(), Vec3::Z * 300., 0.);
        let camera = |pos| LevelView { pos, pixels: 500. };
        let views = [camera(Vec3::ZERO), camera(Vec3::ZERO), camera(Vec3::Z * 300.)];
        let visible = nearby(&fleet, &views, 0.5);
        assert_eq!(visible.len(), BUDGET / views.len() + 1);
        assert!(visible.iter().any(|p| p.id == far));
        assert!(!nearby(&fleet, &views[..1], 0.5).iter().any(|p| p.id == far));
    }
}
