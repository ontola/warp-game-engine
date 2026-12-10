# Native Android host

The Splitscreen Club host on an Android phone, without a browser: the Game
Room and its games in a NativeActivity, drawing with Vulkan through wgpu.
It replaces the browser host in the app's WebView (where Android said
"Splitscreen Club isn't responding" while the page was busy, and the phone
ran slowly) and in Chrome. Cast or mirror the phone to a TV; controllers
paired with the phone play, phones join the cloud room with the QR code.

It is the browser host itself ([browser.md](browser.md),
`lobbies/game-room/host`), compiled for Android:

- `lobbies/game-room/android` is a `cdylib` crate (`libsplitscreen_host.so`)
  that depends on `game-room-host` (lib `browser`) and calls its `page::main` from
  `android_main`.
- On Android, `app::web` is `app::android` (`engine/crates/app/src/android.rs`):
  the same API as the browser shell (`run`, `switch`, `switch_keeping`,
  `resume`, `on_exit`, `on_devices`, `fetch`, `request`, `spawn`, `log`,
  `progress`, `stored`), so the host's code is shared line for line. The
  page's HTML hints (join with A, Back to the room, the empty room) are a
  line over the picture there (`app::android::banner`). The empty room's
  controller card is the lobby's own (`game_room::card`, on every host).
- The loading screen is the browser page's, drawn by the shared
  `game_room::loading` (see "Loading screen" below), not by the shell.
- `warp::web` (Luau games from fetched folders), the vfs (files handed over
  first, then the filesystem) and the built-in Rust games' `web::load`
  (Spellstorm, Space Racer, Growing Guns) compile for Android too. Each
  game crate's own Quest `android_main` sits behind its default feature
  `quest`, which the host turns off; Sideways is still browser-only.

## Threads and lifecycle

The activity's thread only pumps Android's events: it hands window changes,
touches and the phone's Back to the render thread and writes pads into
`app::android_pads` at once, so Android never waits on a frame. The render
thread owns the GPU, the game on screen, the host's state and its tasks: a
busy-polled executor (`app::android::spawn`) runs the host's futures between
frames; HTTPS (`request`, ureq with rustls) runs on helper threads.

The surface follows the window: it goes when the app goes to the
background (the GPU, the room and a paused game stay), and comes back with
the window. Before the first frame the loading screen shows.

## Loading screen

One loading screen for every host (lobbies/game-room/DESIGN.md "Loading
screen"). The browser page draws it in HTML (index.html `#warp-progress`,
it shows before the engine runs); the Android host draws the same screen
with `game_room::loading` (lobbies/game-room/src/loading.rs): the room's
poster and the brand's glows, the icon and wordmark, the progress bar and
step, the controller card (`card::loading`: "Grab a controller", amber
"Press A to join" once Android lists a controller, green "N players ready"
after A; they join as the room opens, `take_early_pad`) and the room's QR
code with its address and code once the cloud room is registered
(`cloud.rs register_early`). Sizes are the page's CSS pixels times the
density (`short_side_dp`), so a phone on its side gets the page's
two-column short layout.

The shell only hands state over: `app::android::loading_screen(painter)`
gets a `LoadingScreen` (draw list, size, density, progress, pads, ready,
the card's nod after a tap); game-room-host registers the painter in
`page::main`. `lobbies/game-room/tests/loading.rs` keeps the two in step:
the page must have every part in `loading::PARTS` and say the card's and the
join line's words, and android.rs may not draw a loading screen of its own.
Preview it headless with
`cargo run -p game-room -- loading-shot --out loading.png --size 2400x1080 --css 2.75 --pads 1 --code K7MQ2X`.

## Input

Pads come from the activity's input events: buttons as key events
(BUTTON_A..., BACK as Select), sticks Z/RZ, triggers LTRIGGER/RTRIGGER or
BRAKE/GAS, d-pad as HAT_X/HAT_Y or d-pad keys. Android uses this order for
every pad it knows (the 8BitDo Ultimate too). A pad is `Device::Pad(id)`
with Android's device id; one Android no longer lists
(`InputDevice.getDeviceIds`, every 2 s) is gone. Pad buttons are consumed,
so B never becomes Android's Back. The phone's own Back: in a game, back
to the room; in the room, twice within 3 s stops hosting. Touches reach the
room as the pointer (its mouse menu).

## Files

What the browser fetches next to its page (`app::android::fetch`):
`games/library.json`, each game's `files.json` and files, covers and
`room-light.bin`. The standalone APK carries it in `assets/web/`
(`build-web.py --warp --assets-only DIR` writes it). The Splitscreen Club
app ships only the library (45 MB of games would double the app), so
there the host downloads the files from https://splitscreen.club/play/
(`bundle=URL` in the query for another server) into `files/bundle/<version>/`,
keyed by that bundle's `version.json`: once per file and release, older
copies removed, the last copy used offline. Games are fetched ahead while
the room shows them (`prefetch`). The process ends when the activity does
(`std::process::exit`), so each start reads its own intent. `localStorage`
is `files/store/` in the app's data. The page's query string is the
launching intent's `query` extra (`cloud=off`, `players=2`, `quality=full`,
`game=neon-siege`, `render=720`); the cloud room is
`https://splitscreen.club` unless `cloud=` says otherwise.

## Build

```sh
# Rust aarch64-linux-android, cargo-ndk, SDK platform 35 + build-tools 36.0.0, NDK, Java 17+
python3 engine/tools/build-android-host.py            # build/android-host/splitscreen-host.apk
python3 engine/tools/build-android-host.py --install  # and adb install
adb shell am start -n club.splitscreen.host/android.app.NativeActivity --es query "cloud=off&players=1"
adb logcat -s SplitscreenHost
```

The host lives in the Splitscreen Club app (gamepad-party `mobile/android`):
a `android.app.NativeActivity` in its own process `:host`, started by
"Host on this phone" (`HostLauncher.kt`), with `libsplitscreen_host.so` and
`libc++_shared.so` in the app's `jniLibs/arm64-v8a`. The app's CI builds them
with `build-android-host.py --lib-only --skip-assets` from this repository's
main. Phones without arm64 or Vulkan 1.1 get the browser host in Chrome.

The standalone APK `club.splitscreen.host` ("Splitscreen Club Host", local
debug key unless `--keystore`) is only for engine work over adb now:
it carries the bundle, so it needs no deploy of /play/.

## Renderer on phones

Measured on a Galaxy Tab S9+ (Adreno 740) and a Xiaomi 13 class phone
(Adreno 830), 2026-11-23:

- The full `shade` pass cost 67 ms a frame on the 740 at 378 lines; the
  simple one (`KERN_SIMPLE_LIGHTING`) 9.5 ms at 1080 lines. The host turns
  on the compact one (`KERN_COMPACT_SHADE`: simple plus game surfaces and
  sun shadows, which a browser runs too), and the 3D view starts at 1080 lines (adaptive quality lowers it).
- The 830's driver drops indirect draws: only emissive and transparent
  things showed. On Adreno 8xx the host draws with bounded direct draws
  (`KERN_SIMPLE_CULL`, `KERN_BOUNDED_DRAWS`); not on the 740, where they
  likely cost Spellstorm its walls and wizards.
- Texture arrays use the desktop sizes (render feature `phone`); the 512 px
  headset layers cut off and stretched the room's painted screens.
- `upscale=temporal-quality` (or `-balanced`, `-performance`) renders the 3D
  view below the picture with Warp's portable temporal upscaler; the view then
  starts at the screen's own height instead of 1080 lines (tablets).
  `env=KERN_SHADE_PROBE:N` times the compact shade pass stage by stage
  ([renderer switches](renderer-switches.md)).
- `fps=120` asks the display for that rate (ANativeWindow_setFrameRate, API 30+)
  and makes the resolution ladder chase it. Without it the host runs at the
  system's choice, 60 Hz on the Tab S9+.
- `env=NAME:VALUE,NAME:VALUE` in the query sets renderer switches for a test
  run. Frame and GPU pass times are in logcat every 300 frames or 5 s.
- `bench=1` (or `bench=H1,H2`) measures what each game costs on this device
  for the hardware-fit table (gamenight-internal
  docs/strategy/hardware-fit.md, `app::bench`): 10 s warm-up, 20 s at 540
  lines, 20 s at 1080 (capped to the screen), adaptive quality held still,
  then one `BENCH {json}` line in logcat with frame, CPU (the render thread's own CPU time, not wall clock: that includes driver waits for the GPU), swapchain-wait and
  GPU medians per height and a fit of GPU time into a fixed part
  (`gpu_fixed_ms`) and a part per 3D pixel (`gpu_ns_per_px`). Each game
  switch starts it again, so `bench=1&game=spellstorm&players=2&cloud=off`
  measures that game, and the room alone measures the room. About a minute
  per game. `tier=` is copied into the line.

## Open

- Rumble, the refresh rate request (120 Hz panels run at 60 unless asked),
  pausing the sound in the background, keyboard input.
- Game saves stay in memory (as in the browser).
