//! Spellstorm in a browser: the page fetches the game's assets into the
//! vfs and starts it like any other game (`app::web::switch_keeping`).
//!
//! The page serves `games/spellstorm/` with `files.json` (the asset paths
//! below `app/assets`, e.g. `kits/kits.json`) beside those files;
//! `engine/tools/build-web.py` copies them. The mods are built in.

/// Where the kits live in the vfs (kits.rs `default_dir` in a browser);
/// the characters are beside them in `spellstorm/assets/characters`.
pub const KITS: &str = "spellstorm/assets/kits";

/// CPU job for the browser host. The engine's decoder produces mono f32
/// samples at its mixer rate, the same as on desktop.
#[cfg(target_arch = "wasm32")]
pub fn decode_clip(input: &[u8]) -> Result<Vec<u8>, String> {
    let clip = audio::sfx::decode_any(input)?;
    Ok(clip.0.iter().flat_map(|s| s.to_le_bytes()).collect())
}

#[cfg(target_arch = "wasm32")]
pub(crate) async fn load_clip(input: Vec<u8>, worker: &mut bool) -> Result<audio::sfx::Clip, String> {
    use std::{cell::Cell, rc::Rc, task::Poll};
    if *worker {
        let reply = Rc::new(Cell::new(None));
        let wake = Rc::new(Cell::new(None::<std::task::Waker>));
        let (output, ready) = (reply.clone(), wake.clone());
        app::web_jobs::job("spellstorm/clip", input.clone(), move |result| {
            output.set(Some(result));
            if let Some(w) = ready.take() { w.wake(); }
        });
        let result = std::future::poll_fn(|cx| {
            if let Some(result) = reply.take() { return Poll::Ready(result); }
            wake.set(Some(cx.waker().clone()));
            Poll::Pending
        }).await;
        match result {
            Ok(bytes) => {
                let samples = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect::<Vec<_>>();
                return Ok(audio::sfx::Clip(samples.into()));
            }
            Err(e) => {
                app::web::log(&format!("Spellstorm: {e}, decoding sounds on the page"));
                *worker = false;
            }
        }
    }
    // A browser without workers still gets a turn between recordings.
    app::web::yield_to_browser().await;
    audio::sfx::decode_any(&input)
}

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
pub use page::*;

#[cfg(any(target_arch = "wasm32", target_os = "android"))]
mod page {
    use std::path::Path;

    /// The served folder, relative to the page.
    const SERVED: &str = "games/spellstorm";

    /// Fetch the assets into the vfs, once: they stay for a later load.
    pub async fn fetch_assets() -> Result<(), String> {
        let root = Path::new("spellstorm/assets");
        // The kits come before the sounds. An interrupted download must
        // not leave a partial sound bank marked ready on retry.
        if vfs::is_file(root.join(".loaded")) {
            return Ok(());
        }
        let files: Vec<String> = serde_json::from_slice(&app::web::fetch(&format!("{SERVED}/files.json")).await?).map_err(|e| format!("{SERVED}/files.json: {e}"))?;
        let t0 = web_time::Instant::now();
        let mut bytes = 0;
        for (i, rel) in files.iter().enumerate() {
            // The files are the first 60% of the bar: reading the kits and
            // building the arena come after (Joep: it sat at 200/200).
            app::web::progress(Some(0.05 + 0.55 * i as f32 / files.len().max(1) as f32), &format!("Loading Spellstorm ({}/{})", i + 1, files.len()));
            let data = app::web::fetch(&format!("{SERVED}/{rel}")).await?;
            bytes += data.len();
            vfs::insert(root.join(rel), data);
        }
        vfs::insert(root.join(".loaded"), Vec::new());
        app::web::log(&format!("spellstorm: {} files, {} KB in {:.0} ms", files.len(), bytes / 1024, t0.elapsed().as_secs_f32() * 1000.0));
        Ok(())
    }

    /// Fetch the assets ([`fetch_assets`]) and make a run for `players`
    /// local players (keyboard, then pads in the order they wake up).
    pub async fn load(players: usize, seed: u64) -> Result<(app::Config, Box<dyn app::Game>), String> {
        fetch_assets().await?;
        app::web::progress(Some(0.62), "Spellstorm: reading the wizards and monsters");
        app::web::yield_to_browser().await;
        let t1 = web_time::Instant::now();
        let mut game = app::paced(async {
            let kits = crate::kits::Kits::load_slowly(None).await?;
            Ok::<_, String>(crate::play::Spellstorm::slowly(kits, players.max(1), 0, seed, None).await)
        }).await?;
        #[cfg(target_os = "android")]
        game.start_sound();
        app::web::log(&format!("spellstorm: kits loaded in {:.0} ms", t1.elapsed().as_secs_f32() * 1000.0));
        #[cfg(target_arch = "wasm32")]
        if app::web::local_playtest() {
            match crate::sound::prepare_samples().await {
                Ok(bank) => game.pending_sound = Some(bank),
                Err(e) => app::web::log(&format!("Spellstorm sound: {e} (playing silent)")),
            }
        }
        app::web::progress(Some(0.78), "Spellstorm: building the arena");
        app::web::yield_to_browser().await;
        let t2 = web_time::Instant::now();
        // The scene now, not in the first frame, where it froze the screen.
        app::paced(game.prepare_slowly()).await?;
        app::web::log(&format!("spellstorm: arena built in {:.0} ms", t2.elapsed().as_secs_f32() * 1000.0));
        // On a phone the renderer (buffers, texture arrays, mips) is made on a
        // helper thread, so the room's loading card keeps moving; in a
        // browser there is one thread and the first frame makes it.
        #[cfg(target_os = "android")]
        if let Some(gpu) = app::android::gpu() {
            app::web::progress(Some(0.85), "Spellstorm: preparing the graphics");
            let t3 = web_time::Instant::now();
            let (scene, light) = (std::mem::take(&mut game.view.scene), game.view.light.clone());
            // Low priority: in round 32 the room froze for the 11 s this took.
            let (renderer, scene) = app::android::off_thread_low(move || {
                render::startup_profile::force(true);
                let r = render::Renderer::with_generated_streaming(&gpu, &scene, &light, true);
                render::startup_profile::force(false);
                (r, scene)
            }).await;
            app::web::log(&format!("spellstorm: renderer made ahead in {:.0} ms", t3.elapsed().as_secs_f32() * 1000.0));
            // Where those seconds went: the slowest sections and texture arrays.
            if let Some(p) = renderer.startup_profile() {
                let mut s: Vec<_> = p.sections.iter().map(|s| (s.name, s.cpu_ms)).collect();
                s.sort_by(|a, b| b.1.total_cmp(&a.1));
                let top: Vec<String> = s.iter().take(8).map(|(n, ms)| format!("{n} {ms:.0}")).collect();
                let tex: Vec<String> = p.textures.iter().map(|t| format!("{} {}x{} build {:.0} upload {:.0}", t.name, t.size, t.layers.len(), t.build_wall_ms, t.upload_cpu_ms)).collect();
                let cache = p.pipeline_cache.as_ref().map_or("none".to_string(), |c| format!("{} (active {}), read {} KB, saved {}", c.blob_state, c.active, c.loaded_bytes / 1024, c.save_state));
                app::web::log(&format!("spellstorm: renderer sections: {}; textures: {}; pipeline cache: {cache}", top.join(", "), tex.join(", ")));
            }
            game.view.scene = scene;
            game.set_renderer_ahead(renderer);
        }
        let cfg = app::Config { title: "Spellstorm".into(), size: [1920, 1080], tick_hz: 60.0, keyboard: true, pointer: false, ..Default::default() };
        app::web::log(&format!("spellstorm: {} scene{} ({:?} level)", if crate::live::lite() { "lite" } else { "full" }, if crate::live::forward() { ", low tier (forward)" } else { "" }, app::web::device_level()));
        Ok((cfg, Box::new(game)))
    }
}
