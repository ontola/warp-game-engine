# Warp Humans: controls for a face, after MetaHuman's

23 December 2026. Joep: "look at the creative controls that UE MetaHuman
provides". Read Epic's pages on the skin, eye, makeup, teeth and hair tools;
the pages list the controls, not their ranges.

| MetaHuman | Warp Humans |
| --- | --- |
| skin tone, face and body texture index | `skin`; relief from the seed and `age` |
| roughness | `look.shine` |
| freckles: density, strength, saturation, tone | `look.freckles` (density and strength in one) |
| accents: redness, saturation, lightness | `look.redness` |
| iris: two colours, blend, rotation, limbal ring | `look.eyes`, `look.ring`; second colour and fibres seeded |
| pupil dilation | `look.pupil` |
| sclera: tint, vessels | `look.veins`; tint fixed |
| cornea size | fixed, 12 mm |
| hair melanin, redness, dye | `look.hair`, `age` for grey |
| makeup: foundation, eyes, blush, lips | `tailoring.makeup`, on or off |
| teeth and gum colour, plaque | age only |
| peach fuzz | none |
| head: blend three presets, move and sculpt | `anatomy` (eight factors), seed |
| each eye apart | no |

Ring, pupil, vessels, the strength of the second iris colour and the shine of
the skin were the same in everyone; the seed draws them now. The pupil and the
vessels reach `shade.wgsl` through a flat corner of the eye patch in the face
texture (`EYE_NOTE`), one more texture read on pixels of an eye close by.

Compared low, middle and high of every control on one person, on lavapipe.
Not timed on a real GPU.
