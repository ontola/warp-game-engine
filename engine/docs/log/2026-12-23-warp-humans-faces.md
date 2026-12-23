# Warp Humans: faces as a whole, 23 December 2026

Joep: "Maak de gezichten nog beter. Het is nog niet realistisch." After the
hair, skin and eyes, this looked at whole faces, partly with the skin drawn
grey, which shows faults of shape and light that colour hides. Judged in
`games/human-lab` and the `human_portraits` example on a software GPU
(lavapipe). Not compared with photographs, and not timed on a real GPU.

What made them unreal, and what changed:

- **No shade in hollows.** Eye sockets, nostrils and the lip line got as much
  sky as a forehead. Now measured per vertex and stored in the normal map.
- **Orange skin with red patches.** The squared wrap for light under the skin
  tinted the whole lit side. Replaced by a cosine averaged over the skin's bend.
- **Red under collars and along the hairline.** The sun map cannot tell cloth
  or hair from skin, so both passed for thin skin.
- **Chalk white people.** The tint from the painted face to the person's skin
  was a ratio of sRGB values, applied to linear ones. On the dark painting a
  light skin came out far too light and blue.
- **Orange rings round the eyes** came from the painted tile, now mostly gone.
- **Everyone alike and symmetric.** A face without a requested anatomy had no
  sculpt at all. The seed now draws one, plus differences left to right.
- **Stubble like camouflage.** It was painted noise; it is short strands now.
- **A white line of teeth** between lips at rest: lips are brought together.

Tests: `assets --lib` 65 passed, `render --lib` (humans, strand, wgsl, shader,
limits, bindings) 120 passed.

Open: a pale sheen on the upper lip of dark, unshaven faces; deep lines under
old eyes run too straight; hems of long hair are cut too sharply.
