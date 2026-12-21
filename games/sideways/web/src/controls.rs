use super::driving_controls::{AMBER, Guide, LIGHT, PANEL, guide, table, table_height};
// The race HUD (app/src/race_hud.rs) draws the same keys.
pub(crate) use super::driving_controls::Keys;
use app::{Device, key_label};
use render::hud::{FontFace, HudDrawList, TextAlign, TextRun};

pub fn can_join(seats: usize, device: Option<Device>) -> bool {
    cfg!(target_arch = "wasm32") && seats == 1 && device.is_none_or(|d| d == Device::Keyboard)
}

const JOIN_HINT: &str = "Join as second keyboard driver";
const JOIN_KEY: &str = "G";

/// One line of prompts: each a glyph group (as [`Keys::row`] reads it,
/// keycaps when `pad` is false) followed by its verb.
type Prompt<'a> = (&'a str, bool, &'a str);

/// The prompts' width at text `size`, to centre them.
fn prompts_width(prompts: &[Prompt], size: f32) -> f32 {
    let mut scratch = HudDrawList::new([4096, 4096]);
    let mut keys = Keys {
        draw: &mut scratch,
        id: 0,
        clip: [0.0, 0.0, 4096.0, 4096.0],
    };
    prompts
        .iter()
        .enumerate()
        .map(|(i, (cell, pad, verb))| {
            let glyphs = keys.row(cell, *pad, [0.0, 100.0], size, f32::MAX);
            glyphs
                + 0.4 * size
                + render::hud::measure(verb, FontFace::Body, size)[0]
                + if i > 0 { 1.2 * size } else { 0.0 }
        })
        .sum()
}

/// Draw `prompts` centred on `center` (x, middle y); text ids from `id`.
fn prompts(
    draw: &mut HudDrawList,
    id: u64,
    prompts: &[Prompt],
    center: [f32; 2],
    size: f32,
    color: [u8; 4],
    clip: [f32; 4],
) {
    let mut x = center[0] - prompts_width(prompts, size) * 0.5;
    let mut keys = Keys { draw, id, clip };
    for (i, (cell, pad, verb)) in prompts.iter().enumerate() {
        if i > 0 {
            x += 1.2 * size;
        }
        x += keys.row(cell, *pad, [x, center[1]], size, f32::MAX) + 0.4 * size;
        let width = render::hud::measure(verb, FontFace::Body, size)[0];
        let text_id = keys.id;
        keys.id += 1;
        keys.draw.text.push(TextRun {
            id: text_id,
            text: (*verb).into(),
            position: [x, center[1] - 0.62 * size],
            bounds: clip,
            width: width.max(1.0) + 2.0,
            font: FontFace::Body,
            font_size: size,
            color,
            align: TextAlign::Left,
        });
        x += width;
    }
}

/// The menu's select and back buttons on `device`.
fn select_back(device: Option<Device>) -> [Prompt<'static>; 2] {
    match device {
        Some(Device::Pad(_)) => [("A", true, "Select"), ("B", true, "Back")],
        Some(d @ Device::KeyHalf(_)) => [
            (key_label(d, "a").unwrap_or("Enter"), false, "Select"),
            (key_label(d, "b").unwrap_or("Esc"), false, "Back"),
        ],
        _ => [("Enter", false, "Select"), ("Esc", false, "Back")],
    }
}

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
    let list_height = (150.0 + items.len() as f32 * 64.0) * s;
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
    // Select and back as the opener's own buttons, just under the list.
    let opener_device = devices.get(opener).copied().flatten();
    prompts(
        draw,
        1200,
        &select_back(opener_device),
        [w * 0.5, y - gap - 26.0 * s],
        20.0 * s,
        LIGHT,
        [0.0, 0.0, w, h],
    );
    table(draw, x, y, s, &menu_guides(opener, devices));
    if join {
        let footer = [x, y + table_height() * s, 560.0 * s, 38.0 * s];
        draw.rect(footer, PANEL, [0.0, 0.0, w, h]);
        prompts(
            draw,
            1050,
            &[(JOIN_KEY, false, JOIN_HINT)],
            [w * 0.5, footer[1] + footer[3] * 0.5],
            19.0 * s,
            AMBER,
            [0.0, 0.0, w, h],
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
    let (drive, pad, menu): (&str, bool, &str) = match device {
        Some(Device::Pad(_)) => ("Left stick / RT", true, "Start"),
        Some(Device::KeyHalf(1)) => ("Up / Left / Down / Right", false, "Enter"),
        Some(Device::KeyHalf(_)) => ("W / A / S / D", false, "1"),
        _ => ("W / A / S / D", false, "Enter"),
    };
    let s = (h / 850.0).clamp(0.60, 2.4).min(w / 480.0);
    let size = 20.0 * s;
    let line = 40.0 * s;
    let row: [Prompt; 2] = [(drive, pad, "Drive"), (menu, pad, "Controls")];
    let hint_w = (prompts_width(&row, size) + 40.0 * s).max(if can_join {
        prompts_width(&[(JOIN_KEY, false, JOIN_HINT)], size) + 40.0 * s
    } else {
        0.0
    });
    let hint_x = x + (w - hint_w) * 0.5;
    let hint_y = y + h * 0.54;
    let hint = [
        hint_x,
        hint_y,
        hint_w,
        if can_join { 2.0 * line } else { line } + 8.0 * s,
    ];
    draw.rect(hint, PANEL, [x, y, w, h]);
    let clip = [x, y, w, h];
    let id = 1100 + seat as u64 * 40;
    prompts(
        draw,
        id,
        &row,
        [x + w * 0.5, hint_y + 4.0 * s + line * 0.5],
        size,
        LIGHT,
        clip,
    );
    if can_join {
        prompts(
            draw,
            id + 20,
            &[(JOIN_KEY, false, JOIN_HINT)],
            [x + w * 0.5, hint_y + 4.0 * s + line * 1.5],
            size,
            AMBER,
            clip,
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
                "W",
                "S",
                "C",
                ",",
                "B",
                "/",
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
        for key in ["RT", "LT", "LB", "RB", "A", "Select", "Back"] {
            assert!(draw.text.iter().any(|t| t.text == key), "{key}");
        }
        // Pad buttons are drawn as glyphs, never written as a phrase.
        assert!(
            !draw
                .text
                .iter()
                .any(|t| t.text == "RT / LT" || t.text == "LB / RB")
        );
        let ids: std::collections::HashSet<_> = draw.text.iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), draw.text.len(), "every text run has its own id");
    }

    #[test]
    fn countdown_hint_shows_the_seats_own_keys_as_glyphs() {
        let mut keys = HudDrawList::new([1280, 720]);
        grid_hint(
            &mut keys,
            [0, 0, 1280, 720],
            0,
            Some(Device::Keyboard),
            true,
        );
        for key in ["W", "A", "S", "D", "Enter", "Drive", "Controls", "G"] {
            assert!(keys.text.iter().any(|t| t.text == key), "{key}");
        }
        let mut pad = HudDrawList::new([1280, 720]);
        grid_hint(&mut pad, [0, 0, 1280, 720], 0, Some(Device::Pad(0)), false);
        for key in ["L", "RT", "Start"] {
            assert!(pad.text.iter().any(|t| t.text == key), "{key}");
        }
        assert!(!pad.text.iter().any(|t| t.text == "Enter" || t.text == "W"));
    }
}

/// `SIDEWAYS_GLYPH_PNG=out.png cargo test -p sideways-web glyph_preview -- --ignored`:
/// the start menu and the countdown hint on the GPU, to look at the glyphs.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod preview {
    use super::*;
    #[test]
    #[ignore]
    fn glyph_preview() -> Result<(), String> {
        let out = std::env::var("SIDEWAYS_GLYPH_PNG").unwrap_or("glyphs.png".into());
        let size = [1280u32, 720];
        let gpu = render::Gpu::new()?;
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let target = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyphs"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut hud = render::hud::HudRenderer::new(&gpu, format)?;
        let mut list = HudDrawList::new(size);
        let left = [0, 0, 640, 720];
        let right = [640, 0, 640, 720];
        grid_hint(&mut list, left, 0, Some(Device::Keyboard), true);
        grid_hint(&mut list, right, 1, Some(Device::Pad(0)), false);
        let devices = [std::env::var("SIDEWAYS_GLYPH_PAD")
            .map_or(Some(Device::Keyboard), |_| Some(Device::Pad(0)))];
        menu(&mut list, 0, 1, &devices, true);
        hud.prepare(&gpu, &list)?;
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glyphs"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.18,
                            g: 0.3,
                            b: 0.2,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            hud.render(&mut pass)?;
        }
        gpu.queue.submit([enc.finish()]);
        gpu.wait();
        render::write_png(
            std::path::Path::new(&out),
            size[0],
            size[1],
            &gpu.read_rgba8(&target),
        )
    }
}
