//! tokens.json is the one source of the club's colours and shared copy
//! (DESIGN.md). The lobby HUD, the browser host page and DESIGN.md must say
//! the same; gamenight's launcher splash checks its own copy in its CI.

use game_room::godot::Color;
use game_room::room;
use serde_json::Value;

fn tokens() -> Value { serde_json::from_str(include_str!("../tokens.json")).unwrap() }

fn hex(v: &Value) -> [u8; 3] {
    let s = v.as_str().unwrap().trim_start_matches('#');
    let n = u32::from_str_radix(s, 16).unwrap();
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

fn bytes(c: Color) -> [u8; 3] { [c.r, c.g, c.b].map(|v| (v * 255.0).round() as u8) }

#[test]
fn hud_colours_are_the_tokens() {
    let t = tokens();
    let c = &t["colors"];
    for (name, colour) in [("bg", room::BG), ("text", room::TEXT), ("muted", room::DIM), ("amber", room::AMBER), ("lilac", room::NIGHT_LILAC), ("violet", room::VIOLET), ("violet-deep", room::VIOLET_DEEP), ("green", room::GREEN), ("red", room::RED)] {
        assert_eq!(bytes(colour), hex(&c[name]), "room.rs colour for token {name}");
    }
}

#[test]
fn page_and_design_guide_use_the_tokens() {
    let t = tokens();
    let page = include_str!("../host/web/index.html");
    let design = include_str!("../DESIGN.md");
    for (name, v) in t["colors"].as_object().unwrap() {
        let v = v.as_str().unwrap();
        assert!(page.contains(&format!("--{name}:{v}")), "host/web/index.html :root lacks --{name}:{v}");
        assert!(design.contains(&format!("`{v}`")), "DESIGN.md lacks {name} {v}");
    }
    for key in ["pad_card_kicker", "pad_card_title", "pad_card_line"] {
        let s = t["copy"][key].as_str().unwrap();
        assert!(page.contains(s), "host page lacks {key}: {s}");
        assert!(include_str!("../src/card.rs").contains(s), "card.rs lacks {key}: {s}");
    }
}
