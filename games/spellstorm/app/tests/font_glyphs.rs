//! Every sign Spellstorm writes is in its own fonts. One that is not draws
//! as a box and has the engine scan the installed fonts (Joep, 22 Dec: the
//! game hung at a death, over the cross in the life orb).

const HUD_FONTS: [&[u8]; 2] = [include_bytes!("../assets/fonts/Cinzel.ttf"), include_bytes!("../assets/fonts/Alegreya.ttf")];

/// The signs outside plain ASCII in `path`'s code and strings (no comments).
fn signs(path: &std::path::Path, comment: &str, found: &mut Vec<(char, String)>) {
    let Ok(text) = std::fs::read_to_string(path) else { return };
    for (i, line) in text.lines().enumerate() {
        let code = line.split(comment).next().unwrap();
        found.extend(code.chars().filter(|c| !c.is_ascii()).map(|c| (c, format!("{}:{}", path.display(), i + 1))));
    }
}

#[test]
fn every_sign_on_the_hud_is_in_its_fonts() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = vec![];
    for (dir, ext, comment) in [("app/src", "rs", "//"), ("sim/src", "rs", "//"), ("mods/base", "luau", "--")] {
        let files = std::fs::read_dir(root.join(dir)).unwrap();
        for path in files.map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == ext)) {
            signs(&path, comment, &mut found);
        }
    }
    for font in HUD_FONTS {
        let face = render::hud::register_font(font);
        assert!(render::hud::covers("Abbot 12", face) && !render::hud::covers("\u{271d}", face), "the check itself works");
        for (c, at) in &found {
            assert!(render::hud::covers(&c.to_string(), face), "{at}: no font of the HUD has {c:?} (U+{:04X})", *c as u32);
        }
    }
}
