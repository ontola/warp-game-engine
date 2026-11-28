# Pedestrian impacts and witnesses in Port Meridian

On 28 November 2026 the Warp Theft Auto road scenario ran headless on Mancave with seed 1948, based on `45deb8e9`. Native simulation tests compared the starter Toyama travelling along the same line with a pedestrian to its left, to its right or clear of both corners.

| Contact at approximately 43 km/h | Speed immediately after contact |
| --- | ---: |
| Clear path | 12.098 m/s |
| Left and right bumper strikes | 11.607 and 11.609 m/s |

The two fender contacts produced opposite yaw. At approach speeds of 6 and 12 m/s the measured dent depths were 2.1 and 4.9 cm respectively. Continued contact with a person on the bonnet produced no extra dent. Reproduce with `cargo test --locked -p warp --test theft_auto_impacts a_pedestrian_hit_slows_and_turns_the_car_and_crushes_the_struck_panel_once -- --nocapture`.

A 1024 by 640 single-view run put a resident on the street at (3.85, 0, -18). The headless capture showed one blood mark on the front bumper at local (0.19, 0.18, -2.14) metres. The vehicle damage test stores the mark's position, advances the car and compares both local and world coordinates.

A separate two-player run checked a fitted pedestrian, a distant pedestrian and a seated NPC with sight of a collision. People looking away or behind cover stayed calm. A stationary wagon allowed its own driver to see the impact through the windscreen and blocked the view of a pedestrian standing behind it. The audio test exercises the eight packaged CC0 clips through the game mixer. [Audio credits](../../../games/warp-theft-auto/assets/audio/CREDITS.md)
