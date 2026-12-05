//! One prompt component (DESIGN.md "Prompt", Joep 2026-12-05): a button
//! with its verb is drawn by `paint::prompt`, a lone button by
//! `paint::glyph`, and nothing else draws controller buttons or keys.

#[test]
fn only_paint_draws_controller_buttons() {
    // What drawing a button by hand looks like.
    let banned = ["pad_color(", "keycap(", "bumper(c", "PAD_A", "PAD_B", "PAD_X", "PAD_Y", "stick(c", "mouse_icon("];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = vec![];
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        // paint.rs holds the component; room.rs defines the colours.
        if !name.ends_with(".rs") || name == "paint.rs" || name == "room.rs" { continue; }
        let text = std::fs::read_to_string(&path).unwrap();
        for (i, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("//") { continue; }
            for b in banned { if line.contains(b) { found.push(format!("{name}:{}: {b}", i + 1)); } }
        }
    }
    assert!(found.is_empty(), "draw buttons with paint::prompt or paint::glyph, not by hand:\n{}", found.join("\n"));
}
