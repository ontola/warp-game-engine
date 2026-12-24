//! cargo run --locked -p warp --example wta_climb -- <frames-directory> [game-directory] [shots]
//! Three street-level shots, one PNG per two simulation ticks (30 fps).
//! `shots` is a comma-separated subset of bench, kiosk, car, the close
//! views of the hands, kiosk-close and car-close, and door, walking through
//! an office's glass doors, and ride, standing on a car's roof as it drives
//! off and brakes (default: the first three).
use app::{Buttons, Controls, Game, Headless};
use std::path::{Path, PathBuf};
use warp::{LuaGame, Overrides};

const SIZE: [u32; 2] = [1280, 720];
const WALK: [f32; 2] = [0., 1.];
const STOP: [f32; 2] = [0.; 2];

fn main() -> Result<(), String> {
    let output = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("Pass a directory for the 30 fps PNG sequence")?;
    std::fs::create_dir_all(&output).map_err(|e| e.to_string())?;
    let path = std::env::args_os()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../games/warp-theft-auto")
        });
    let only: Vec<String> = std::env::args()
        .nth(3)
        .unwrap_or_else(|| "bench,kiosk,car".into())
        .split(',')
        .map(str::to_owned)
        .collect();
    let options = Overrides {
        players: Some(1),
        seed: Some(1948),
        ..Default::default()
    };
    let mut game = LuaGame::load(&path, &options, None)?;
    let gpu = render::Gpu::new()?;
    let mut screen = Headless::new(&gpu, SIZE, game.cfg.tick_rate)?;
    let mut frame = 0;
    for _ in 0..30 {
        game.tick(&[Controls::default()]);
    }

    // Stage only the starting points and cameras. Movement and interactions
    // in the shots use the regular player controls.
    let mut shot = |name: &str,
                    start: &str,
                    camera: &str,
                    actions: &[(usize, [f32; 2], bool)]|
     -> Result<(), String> {
        if !only.iter().any(|s| s == name) {
            return Ok(());
        }
        game.luau(&format!(
            r#"
            local p=state.fleet.players[1]
            local v=vector.create
            local pos,yaw={start}
            world.place(p.body,pos+v(0,.85,0),yaw)
            p.pos,p.yaw,p.view,p.pitch=pos,yaw,yaw,0
            p.walk.yaw,p.walk.vel=yaw,v(0,0,0)
            p.holstered=true
            p.cam:snap()
        "#
        ))?;
        let camera = format!("local v=vector.create; camera.set(1,{{{camera}}})");
        for i in 0..8 {
            game.tick(&[Controls::default()]);
            game.luau(&camera)?;
            if i == 0 {
                game.luau("camera.cut(1)")?;
            }
            screen.render_at(&mut game, 1.)?;
        }
        for &(frames, mv, interact) in actions {
            for tick in 0..frames * 2 {
                let button = Buttons(if interact && tick == 0 {
                    if name.starts_with("car") {
                        Buttons::NORTH
                    } else {
                        Buttons::SOUTH
                    }
                } else {
                    0
                });
                game.tick(&[Controls {
                    mv,
                    pressed: button,
                    held: button,
                    ..Default::default()
                }]);
                if tick % 2 == 0 {
                    continue;
                }
                game.luau(&camera)?;
                let rgba = screen.frame(&mut game)?;
                image::save_buffer(
                    output.join(format!("{frame:04}.png")),
                    &rgba,
                    SIZE[0],
                    SIZE[1],
                    image::ColorType::Rgba8,
                )
                .map_err(|e| e.to_string())?;
                frame += 1;
            }
            let status = game.luau(
                "local p=state.fleet.players[1]; return p.pos,p.climb and p.climb.kind,p.mode",
            )?;
            println!("{name} frame {frame}: {status}");
            if !game.errors().is_empty() {
                return Err(format!("{:?} {:?}", game.errors(), game.logs()));
            }
        }
        Ok(())
    };

    shot(
        "bench",
        "v(10.16,.12,33.23115),math.pi/2",
        "pos=v(6.7,1.71,28.25),target=v(7.7,1.21,33.23),fov=41",
        &[
            (17, WALK, false),
            (8, WALK, true),
            (21, WALK, false),
            (8, STOP, false),
        ],
    )?;
    shot(
        "kiosk",
        "v(17,.12,-6.92),0",
        "pos=v(21.3,2.52,-6.05),target=v(17.16,2.12,-9.36),fov=51",
        &[
            (16, WALK, false),
            (25, STOP, true),
            (20, [0.65, 0.], false),
            (6, STOP, false),
            (6, [0., -1.], false),
            (12, STOP, false),
            (9, WALK, false),
            (25, WALK, true),
            (8, STOP, false),
            (14, STOP, true),
            (32, STOP, false),
        ],
    )?;
    shot(
        "car",
        "v(1.94,.02,23.2),0",
        "pos=v(-1.62,1.85,23.3),target=v(2.84,.93,21.08),fov=39",
        &[
            (13, WALK, false),
            (12, STOP, true),
            (43, STOP, false),
            (12, STOP, true),
            (28, STOP, false),
        ],
    )?;
    shot(
        "kiosk-close",
        "v(17,.12,-6.92),0",
        "pos=v(19.2,2.75,-7.4),target=v(17.0,2.3,-9.4),fov=34",
        &[
            (16, WALK, false),
            (25, STOP, true),
            (20, [0.65, 0.], false),
            (6, STOP, false),
            (6, [0., -1.], false),
            (12, STOP, false),
            (9, WALK, false),
            (25, WALK, true),
            (8, STOP, false),
            (14, STOP, true),
            (32, STOP, false),
        ],
    )?;
    shot(
        "car-close",
        "v(1.94,.02,23.2),0",
        "pos=v(-.1,1.55,22.9),target=v(2.5,1.0,21.4),fov=30",
        &[
            (13, WALK, false),
            (12, STOP, true),
            (43, STOP, false),
            (12, STOP, true),
            (28, STOP, false),
        ],
    )?;
    shot(
        "door",
        "v(28.4,.12,-10.2),0",
        "pos=v(30.9,1.7,-10.9),target=v(28.3,1.15,-13.4),fov=44",
        &[(52, [0., 0.45], false), (10, STOP, false)],
    )?;
    // Vault onto the parked Comet's roof; once the rider stands, the car
    // drives off by itself, then brakes hard and throws them off.
    shot(
        "ride",
        r#"(function()
            local f=state.fleet
            local away=f.vehicles[1]
            vehicles.relocate(away.native,v(2000,0,0),0)
            away.pos,away.prevPos=v(2000,0,0),v(2000,0,0)
            world.set(away.body,{pos=v(2000,.33,0)})
            local car,p=f.vehicles[2],f.players[1]
            local on=0
            car.auto=function(car,dt)
                if not p.deck and on==0 then return {handbrake=1} end
                on+=dt
                if on<1 then return {handbrake=1} elseif on<4 then return {throttle=.55} end
                return {brake=1}
            end
            return v(1.85,.02,21.25),-math.pi/2
        end)()"#,
        "pos=state.fleet.vehicles[2].pos+v(-5.2,2.3,4.2),target=state.fleet.vehicles[2].pos+v(0,1.1,-.8),fov=46",
        &[(4, WALK, false), (6, WALK, true), (205, STOP, false)],
    )?;
    Ok(())
}
