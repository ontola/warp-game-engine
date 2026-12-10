# Sideways rally exhaust through an upshift

29 November 2026, Mancave (Windows), engine baseline `d2967451`. Offline render of the shared pulse voice and stereo mixer. The old Sideways presets have SHA-256 `feb9c51da9b5af4daa456dd77a25176f8194d48bb3a1521837a5703d1dff021a`. The accepted presets have SHA-256 `9a3447a2cfdf849ba36c59b3a2b9d27941f3cc5ecdf5e9469216f7374637aeaf` at measurement.

The old race selected the EJ3 reference for every car. The updated Asti, MV6 and Toyama feed the engine's existing expansion-chamber model with their own headers, pipe lengths, bores and lining. An initial trial left synthetic anti-lag enabled. During an upshift, a 21 ms window contained broadband energy above 3 kHz at roughly −7 to −8 dBFS for each car. The shared effect injected a noise burst into the collector. The accepted presets turn that effect off. Ignition cuts continue to interrupt the firing pulses.

## Measurement

Seed 1. Each car received identical telemetry at 120 Hz for 7.2 s. The sequence ran from 1,800 to 6,800 rpm in second, cut ignition for 200 ms while dropping to 4,650 rpm in third, then accelerated and lifted. The normal game selector `Sounds::for_car` supplied the voice. The 48 kHz stereo mixer used centered placement, neutral Doppler, master 0.8 and silent tyres. Spectral comparisons used mono downmix, a 4,096-sample Hann window and 50% overlap. The treble band covers 3 kHz to Nyquist. All six WAVs had zero clipped samples.

| Car | Whole-clip RMS, before → after (dBFS) | Change in treble energy at matched RMS (dB) | Change in treble relative to 100–1,500 Hz at 6,800 rpm (dB) |
| --- | ---: | ---: | ---: |
| Asti | −13.5 → −14.1 | −25.9 | −13.8 |
| MV6 | −13.5 → −12.1 | −25.8 | −18.3 |
| Toyama | −13.5 → −11.2 | −22.5 | −19.7 |

The three original waveforms were identical. All three new waveforms differ. These measurements isolate the engines in the mixer. The live chase camera, tyre sounds and the listener's speakers affect the complete driving mix.

The probe, telemetry, WAVs and full band measurements are in `C:/dev/perf/2026-11-29-sideways-engine-audio/` on Mancave. The game test `shifting_at_full_revs_does_not_emit_a_broadband_bang` checks short windows across the ignition cut. [Audio guide](../audio.md)
