# Warp Motion

Run `cargo run --locked -p warp -- run games/motion-lab` at the repository root.
Left and right cycle through the spider on rock shelves, survey walker on stairs,
running human and GPU swarm. The green bars indicate planted feet.

* Let the first three subjects move on their own or steer with WASD / left stick.
* Space / A jumps in the human view and switches camera in the other views.
* F / Y changes the camera. R / X resets the current subject to automatic motion.
* In the human view the runner jumps on the outbound pass, hits a padded wall,
  recovers and turns back. The swarm runs continuously.

[Engine guide](../../engine/docs/motion.md)

## Repeatable checks

```sh
cargo test --locked -p warp --test motion_lab
warp script games/motion-lab games/motion-lab/scripts/tour.json --out build/motion
cargo run --locked -p warp --example motion_lab
```

The example reports CPU tick and GPU timestamp medians separately. The GPU
total covers all instrumented passes. The swarm pass only writes transforms.
Pass an output folder after `--` to capture a 30 fps sequence instead of timing.
