# Warp Humans portraits

Run `cargo run --locked -p warp -- run games/human-portraits`.
The four studies use ordinary adult [profiles](../../engine/docs/warp-humans.md#correlated-adult-profiles).
The next eight actors are consecutive draws from one seeded pool.
All twelve use the same light and camera offsets.

| Action | Keyboard | Gamepad |
| --- | --- | --- |
| Select the previous or next person | Left or right arrow | D-pad left or right |
| Turn | A or D, mouse | Left or right stick |
| Cycle through portrait, full body, group and same-weight comparison | Space | A |
| Reset angle | F | Y |
| Toggle labels | R | X |

Press A or Space three times from the opening view to compare the
third profile on the left with its more muscular variant on the right.
Both use seed 25, height 1.62 m, weight 91 kg and the same clothes and
anatomy settings. The variant pins only `muscle` to 0.95. Turn them
together to inspect the shoulder, waist, sleeves and forearms in profile.
The comparison actor is separate from the twelve portrait choices.

To capture the twelve portraits and a standing lineup without a window,
run `cargo run --locked -p warp --example human_portraits -- build/portraits`.
The first four frames use directed profiles. Frames 05 to 12 show the
unfiltered sample. The first portrait uses seed 118 and body index zero.
The same settings can be used in a different pool with the same seed,
including the local player in Collateral Damage. Keep that pool's count,
reservation, variety and grip settings.
