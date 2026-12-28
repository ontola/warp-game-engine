# Glasspack engines in Sideways and Collateral Damage

28 December 2026, cloud container (4 cores, no GPU, no speakers), on main at
`133628d`. Joep asked for better engine sound and named
[Glasspack](https://github.com/bandits-sf/glasspack), at `e17fe30c`.

The C++ core is compiled as it is. Rust's side adds what its web player does
around it (idle air, fuel cut, limiter), plus resampling for devices that run
at another rate than 44.1 or 48 kHz. The stored loudness of all 27 engines is
reproduced within 0.1 %, which shows that compiler flags and field order match.

## Measurement

`engine_drive`, 48 kHz, one voice, the same 15 s drive for every car. Loudness
is integrated LUFS (ffmpeg `ebur128`) over 5 s of the pull.

| Car | Engine | Pulse, before (LUFS) | Gas (LUFS) | Pulse cost | Gas cost |
| --- | --- | ---: | ---: | ---: | ---: |
| Toyama Sedan | `boxer-4` | -5.1 | -12.1 | 1.7 % | 8.5 % |
| Comet Sport | `inline-6` | -7.1 | -12.5 | 1.9 % | 10.3 % |
| Harbor Wagon | `inline-5` | -10.4 | -14.2 | 1.8 % | 9.6 % |
| Asti Stradale | `inline-4-cam` | -10.8 | -12.7 | 1.6 % | 8.1 % |
| MV6 | `v6-sport` | -9.7 | -12.5 | 1.7 % | 10.8 % |
| Porter Van | `inline-4` | -18.0 | -17.6 | 1.6 % | 8.2 % |
| Sideways Asti | `inline-4-rally` | -10.8 | -12.5 | 1.1 % | 7.4 % |
| Sideways MV6 | `inline-5-rally` | -7.1 | -12.8 | 1.2 % | 8.3 % |
| Sideways Toyama | `boxer-4` | -7.0 | -12.9 | 1.1 % | 8.1 % |

The old presets differed by up to 13 LU between cars and the loudest ran into
the limiter. The gains now bring all cars but the van within 2 LU of each
other, and the `_far` patches to the same level.

## Rejected

- The gas model for all traffic: ten cars in earshot would take a whole core
  in the audio callback, or in the browser from the game's own worker.
- Glasspack's wind, tyre and gear noise: the games already model tyres on
  their real surface and slip.

Nobody has judged the sound on speakers yet. Phones and the Quest are not
measured.
