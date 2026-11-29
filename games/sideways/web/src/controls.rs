use super::driving_controls::{AMBER, Guide, LIGHT, PANEL, guide, label, table, table_height};
use app::{Device, key_label};
use render::hud::{HudDrawList, TextAlign};

pub fn can_join(seats: usize, device: Option<Device>) -> bool {
    cfg!(target_arch = "wasm32") && seats == 1 && device.is_none_or(|d| d == Device::Keyboard)
}

const JOIN_HINT: &str = "G  ·  Join as second keyboard driver";

fn menu_guides(opener: usize, devices: &[Option<Device>]) -> Vec<Guide> {
    match devices.get(opener).copied().flatten() {
        Some(Device::KeyHalf(_)) => [Device::KeyHalf(0), Device::KeyHalf(1)]
            .into_iter()
            .filter_map(|half| {
                let seat = devices.iter().position(|d| *d == Some(half))?;
                Some(guide(half, Some(seat)))
            })
            .collect(),
        Some(d) => vec![guide(d, Some(opener))],
        None => vec![guide(Device::Keyboard, None), guide(Device::Pad(0), None)],
    }
}

pub fn menu(
    draw: &mut HudDrawList,
    opener: usize,
    focus: usize,
    devices: &[Option<Device>],
    lobby: bool,
) {
    draw.begin_overlay();
    let [w, h] = draw.size.map(|v| v as f32);
    let items = ["Resume", "New stage", "Back to lobby"];
    let items = &items[..if lobby { 3 } else { 2 }];
    let mut style = app::ui::Style::for_height(h);
    let s = (h / 850.0).max(0.68).min(h / 680.0).min(w / 590.0);
    style.scale = s;
    let list_height = (110.0 + items.len() as f32 * 64.0) * s;
    let join = can_join(devices.len(), devices.first().copied().flatten());
    let guide_height = (table_height() + if join { 38.0 } else { 0.0 }) * s;
    let gap = 10.0 * s;
    let top = (h - list_height - guide_height - gap) * 0.5;
    app::ui::list(
        draw,
        u64::MAX - 22,
        [0.0, top, w, list_height],
        "Sideways",
        items,
        focus,
        &style,
    );

    let x = (w - 560.0 * s) * 0.5;
    let y = top + list_height + gap;
    table(draw, x, y, s, &menu_guides(opener, devices));
    if join {
        let footer = [x, y + table_height() * s, 560.0 * s, 38.0 * s];
        draw.rect(footer, PANEL, [0.0, 0.0, w, h]);
        label(
            draw,
            1050,
            JOIN_HINT,
            footer,
            23.0 * s,
            AMBER,
            TextAlign::Center,
        );
    }
}

pub fn grid_hint(
    draw: &mut HudDrawList,
    rect: [u32; 4],
    seat: usize,
    device: Option<Device>,
    can_join: bool,
) {
    let [x, y, w, h] = rect.map(|v| v as f32);
    let (drive, menu) = match device {
        Some(d) => (
            key_label(d, "move").unwrap_or("Left stick + triggers"),
            key_label(d, "start").unwrap_or("Start"),
        ),
        None => ("WASD or gamepad", "Enter / Start"),
    };
    let first = format!("Drive  {drive}     ·     Controls  {menu}");
    let s = (h / 850.0).clamp(0.60, 2.4).min(w / 480.0);
    let hint_w = 460.0 * s;
    let hint_x = x + (w - hint_w) * 0.5;
    let hint_y = y + h * 0.54;
    let line = 32.0 * s;
    let hint = [
        hint_x,
        hint_y,
        hint_w,
        if can_join { 2.0 * line } else { line } + 8.0 * s,
    ];
    draw.rect(hint, PANEL, [x, y, w, h]);
    let id = 1100 + seat as u64 * 2;
    label(
        draw,
        id,
        first,
        [hint_x, hint_y + 3.0 * s, hint_w, line],
        24.0 * s,
        LIGHT,
        TextAlign::Center,
    );
    if can_join {
        label(
            draw,
            id + 1,
            JOIN_HINT,
            [hint_x, hint_y + 3.0 * s + line, hint_w, line],
            22.0 * s,
            AMBER,
            TextAlign::Center,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_menu_shows_actual_seat_bindings_side_by_side_within_small_displays() {
        let devices = [
            Some(Device::Pad(0)),
            Some(Device::KeyHalf(0)),
            Some(Device::KeyHalf(1)),
        ];
        for size in [[360, 640], [640, 360], [1280, 720], [3840, 2160]] {
            let mut draw = HudDrawList::new(size);
            menu(&mut draw, 2, 0, &devices, true);
            for text in [
                "P2 · Left keys",
                "P3 · Right keys",
                "W / S",
                "Up / Down",
                "Space",
                "R Shift",
                "Q",
                ".",
                "Back to lobby",
            ] {
                assert!(draw.text.iter().any(|t| t.text == text), "{text}");
            }
            for t in draw.text.iter().filter(|t| (1000..1100).contains(&t.id)) {
                let [x, y, w, h] = t.bounds;
                assert!(
                    x >= 0.0
                        && x + w <= size[0] as f32 + 0.01
                        && y >= 0.0
                        && y + h <= size[1] as f32 + 0.01
                );
            }
        }
        let reordered = [
            Some(Device::KeyHalf(1)),
            Some(Device::Pad(0)),
            Some(Device::KeyHalf(0)),
        ];
        let mut swapped = HudDrawList::new([1280, 720]);
        menu(&mut swapped, 0, 0, &reordered, true);
        let headers: Vec<_> = swapped
            .text
            .iter()
            .filter(|t| (1001..=1002).contains(&t.id))
            .map(|t| t.text.as_str())
            .collect();
        assert_eq!(headers, ["P3 · Left keys", "P1 · Right keys"]);

        let mut draw = HudDrawList::new([1280, 720]);
        menu(&mut draw, 0, 0, &devices, true);
        assert!(draw.text.iter().any(|t| t.text == "RT / LT"));
    }
}
