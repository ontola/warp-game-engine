//! Content options for the browser shelf. The engine selects among these
//! before loading a game and can still scale its resolution during play.
use app::graphics::{
    Level,
    automatic::{Cost, Plan, Profiles},
};

#[cfg(target_arch = "wasm32")]
pub(crate) fn plan(folder: &str, players: usize) -> Plan {
    app::web::plan_game(folder, players, profiles(folder, app::web::mobile()))
}

fn profiles(folder: &str, mobile: bool) -> Profiles {
    use Level::{High, Medium};
    match folder {
        // Growing Guns maps Medium to LOW. Its MINIMUM profile is for headsets.
        // It measures its full scene behind the loading screen.
        "growing-guns" | "spellstorm" => Profiles {
            cost: Cost::Standard,
            floor: Medium,
            ceiling: High,
            trial: folder == "growing-guns",
        },
        "sideways" | "spaceracer" => Profiles {
            cost: Cost::Demanding,
            floor: Medium,
            ceiling: High,
            trial: false,
        },
        // Luau uses game.phone() for content, independently of device_level().
        // Keep that choice fixed when learning from frame times.
        _ => {
            let level = if mobile { Medium } else { High };
            let cost = match folder {
                "neon-siege" | "neon-trails" | "stack-together" | "relay-keepers" => Cost::Light,
                "warp-theft-auto" => Cost::Demanding,
                _ => Cost::Standard,
            };
            Profiles {
                cost,
                floor: level,
                ceiling: level,
                trial: false,
            }
        }
    }
}

/// A new start rung can be applied to an existing renderer. A change to
/// the scene's content, game or seats requires a fresh build.
pub(crate) fn same_scene(prepared: &Plan, next: &Plan) -> bool {
    prepared.game == next.game && prepared.players == next.players && prepared.level == next.level
}

#[cfg(test)]
mod tests {
    use super::*;
    use app::graphics::automatic::{Adapter, Session};

    #[test]
    fn builtins_have_two_auto_profiles() {
        for (folder, cost) in [
            ("growing-guns", Cost::Standard),
            ("spellstorm", Cost::Standard),
            ("spaceracer", Cost::Demanding),
            ("sideways", Cost::Demanding),
        ] {
            let p = profiles(folder, false);
            assert_eq!(
                (p.cost, p.floor, p.ceiling),
                (cost, Level::Medium, Level::High)
            );
        }
    }

    #[test]
    fn luau_keeps_the_host_content_preset() {
        for (folder, cost) in [
            ("neon-trails", Cost::Light),
            ("dead-miles", Cost::Standard),
            ("warp-theft-auto", Cost::Demanding),
        ] {
            for (mobile, level) in [(true, Level::Medium), (false, Level::High)] {
                let p = profiles(folder, mobile);
                assert_eq!((p.cost, p.floor, p.ceiling), (cost, level, level));
            }
        }
    }

    #[test]
    fn only_reuse_a_matching_prepared_scene() {
        let session = Session::default();
        let choose = |folder: &str, players, adapter| {
            session.choose(folder, players, profiles(folder, false), adapter, None)
        };
        let prepared = choose("growing-guns", 2, Adapter::Discrete);
        let mut next = prepared.clone();
        next.start_rung = 3;
        assert!(same_scene(&prepared, &next));
        assert!(!same_scene(
            &prepared,
            &choose("growing-guns", 1, Adapter::Discrete)
        ));
        assert!(!same_scene(
            &prepared,
            &choose("growing-guns", 2, Adapter::Constrained)
        ));
        assert!(!same_scene(
            &prepared,
            &choose("spellstorm", 2, Adapter::Discrete)
        ));
    }
}
