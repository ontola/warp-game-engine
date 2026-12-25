# Sideways hangs the graphics card in Chromium, by day only

26 December 2026. Mancave (RTX 5070 Ti, 16 GB, Windows, 3840x2160 at 144 Hz),
Chromium 153.0.8010.12, WebGPU on D3D12. Not solved: this says what is known,
so that the next one does not search in the versions again.

**Symptom.** In the job "GPU checks (Mancave)" the card stops answering just
after Sideways is ready, mostly within 6 s and mostly before its first frame
is reported: `DXGI_ERROR_DEVICE_HUNG`, with
`nvlddmkm` event 153 in Windows. Everything on the screen stands still for a
few seconds, a headset too.

**When.** 26 CI runs reached Sideways between 24 December 06:30 UTC and
25 December 23:14 UTC. 15 hung, all between 12:41 and 16:28 local time on the
24th and between 13:39 and 20:41 on the 25th. The 11 that passed are from the
morning or after midnight, but for one at 13:15. Commit 661270c25 did both, 25
minutes apart.

**Not the version.** After midnight, with nobody at the PC, `ae5394201`,
`80a01e17f`, `12d2e78c7` and `bf8d60149` each passed the solo drive of
`browser_smoke.cjs`. `bf8d60149` had hung in CI five hours before; it also
passed the whole CI sequence (5.6 to 9.1 GB of card memory in use around
Sideways, up to 300 W, 74 C). The last pass before the first hang and that hang
are two commits apart, neither of which touches the renderer or Sideways. A
later change may still make it more or less likely.

**Does not separate hang from pass:** what the page allocates (8 to 11 GB
summed), the number of pipelines, compile time, whether Sideways was prepared
ahead, a hang shortly before. The local language model server was off for the
last seven.

**What Sideways draws in its first frame** (Chromium with SwiftShader in the
cloud, a script round `beginRenderPass` that reads timestamps and the indirect
arguments): no pass is endless. The 4096 sun map gets about 46,000 clusters,
nearly 5 million triangles, every frame; the browser does not use the still sun
map of the native game. SwiftShader offers 16 sampled textures per stage, so
it takes the compact shade: the full lighting an NVIDIA card gets stays
untested there.

**Suspect:** something that only runs while the PC is in use. The job now
records the card once a second (`card.csv` in its artifact) and keeps
`nvidia-smi`'s list of programs in `%LOCALAPPDATA%\warp-gpu-checks` on the PC,
because the repository is public.

**Next, at a moment when it does hang:** the driving test with `?split_shade=0`,
`?split_shade=1` and `?tier=low`, to see whether the lighting passes matter.
