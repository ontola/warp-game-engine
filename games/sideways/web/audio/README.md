# Browser engine loops

These short loops use the native Sideways pulse synthesizer and the game's Asti, MV6 and Toyama presets in `games/sideways/data/sounds.luau`. Each car's simulated RPM controls playback rate, with throttle controlling gain.

For each model, render two seconds with the native game:

```sh
sideways sound engine-asti.wav --car asti --sweep 2800:2800 --seconds 2 --model pulse --throttle .8
```

Use the second second of the 48 kHz stereo PCM output. Average left and right, then average consecutive pairs to downsample to 24 kHz. Keep samples 0–11,999 of this mono signal and replace the first 2,400 samples with a crossfade. At sample `i` of that overlap, linearly interpolate from source sample `12000+i` to sample `i` with weight `i/2400`. Round to signed 16-bit PCM and write an uncompressed mono WAV. Each shipped file holds 0.5 seconds and loops without a sudden level step.
