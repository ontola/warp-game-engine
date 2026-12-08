//! One loading screen (Joep, 5 December 2026): the browser page draws it in
//! HTML (host/web/index.html `#warp-progress`, before the engine runs) and
//! every native host with game_room::loading. These tests hold the two to
//! the same parts and the same words, and keep the Android shell from
//! growing a loading screen of its own again.

use game_room::{card, loading};

fn page() -> &'static str { include_str!("../host/web/index.html") }

/// `html` without tags and with single spaces: what a reader sees.
fn words(html: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for ch in html.chars() {
        match ch { '<' => tag = true, '>' if tag => tag = false, _ if !tag => out.push(ch), _ => {} }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_page_has_every_part() {
    for part in loading::PARTS {
        assert!(page().contains(part), "host/web/index.html lacks the loading screen's {part} (game_room::loading::PARTS): add it to both or neither");
    }
}

#[test]
fn the_page_card_says_what_the_shared_card_says() {
    // The page's card takes the keyboard (Enter); its script builds the
    // same three states as card::loading.
    let page = words(page());
    for (pads, ready) in [(0, 0), (1, 0), (2, 0), (0, 1), (1, 2)] {
        let c = card::loading(pads, ready, true);
        for text in [c.kicker.as_str(), &c.line] {
            assert!(page.contains(text), "index.html's #pad-hint lacks {text:?} (card::loading({pads}, {ready}))");
        }
        let title = if ready > 1 { " players ready".to_string() } else { c.title.clone() };
        assert!(page.contains(&title), "index.html's #pad-hint lacks {title:?} (card::loading({pads}, {ready}))");
    }
}

#[test]
fn the_page_joins_with_the_same_words() {
    let page = words(page());
    assert!(page.contains(loading::JOIN_TITLE), "index.html #warp-join lacks {:?}", loading::JOIN_TITLE);
    let line = format!("{} {}", loading::JOIN_LINE[0], loading::JOIN_LINE[1]);
    assert!(page.contains(&line), "index.html #warp-join lacks {line:?} (around the host and code)");
}

#[test]
fn the_way_back_says_the_same_everywhere() {
    // The room's card while a game loads (every host), the browser's
    // first-game hint (#back-hint) and its loading curtain.
    let page = page();
    for id in ["back-hint", "curtain-back"] {
        let at = page.find(&format!("id=\"{id}\"")).unwrap_or_else(|| panic!("index.html lacks #{id}"));
        let end = page[at..].find("</div></div>").or_else(|| page[at..].find("</div>")).unwrap() + at;
        assert!(words(&page[at..end + 12]).contains(card::BACK_HINT), "index.html #{id} lacks {:?}", card::BACK_HINT);
    }
}

#[test]
fn the_android_shell_has_no_loading_screen_of_its_own() {
    // It draws what the host hands it (app::android::loading_screen).
    let shell = include_str!("../../../engine/crates/app/src/android.rs");
    for drawn_by_hand in ["Grab a controller", "Press A to join", "players ready", "Splitscreen\"", "radial-gradient", "splitscreen-club-icon.png"] {
        assert!(!shell.contains(drawn_by_hand), "engine/crates/app/src/android.rs draws {drawn_by_hand:?} itself: the loading screen is game_room::loading");
    }
}
