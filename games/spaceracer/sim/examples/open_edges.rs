//! Lists track stretches without rails where a ship can fall off, per difficulty.
use spaceracer::generation::Generated;
use std::collections::BTreeMap;
fn main() {
    for difficulty in ["easy", "normal", "hard"] {
        let mut kinds: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for seed in 1..400 {
            let g = Generated::new(seed, difficulty, "city");
            for n in &g.track.nodes {
                if n.rails || n.air_gap || n.geometry.shape_angle >= 3. { continue; }
                let e = kinds.entry(format!("{} / {}", n.feature, n.section)).or_default();
                e.0 += 1;
            }
            let mut seen = std::collections::BTreeSet::new();
            for n in &g.track.nodes { if !n.rails && !n.air_gap && n.geometry.shape_angle < 3. { seen.insert(format!("{} / {}", n.feature, n.section)); } }
            for k in seen { kinds.get_mut(&k).unwrap().1 += 1; }
        }
        println!("{difficulty}:");
        for (k, (nodes, seeds)) in kinds { println!("  {k:<45} nodes {nodes:>6}  in {seeds:>3}/399 seeds"); }
    }
}
