# Jungle floor and lianas, 22 December

Follow-up to [A dense, varied jungle](2026-12-22-jungle.md), same branch,
machine and views (Mancave, RTX 5070 Ti, 2560x1440, seed 1, jungle style).

## Why the understory was near black

The camera kept the fixed open-sky exposure (`Lighting::ev100`), while under
a closed canopy only sky light through gaps reaches the floor. The ground
also used the forest-floor darkening every biome has (grass times about 0.3
inside stands). Terrain Fly now turns on automatic exposure for the jungle,
0.4 stops under full adaptation so it still reads as shade. The jungle
ground style tints the moor layer as brown leaf litter, and the jungle
terrain puts it on most ground (`Style::moor` 0.75), with green between.

Tying the litter to the forest stands instead (a share of the stand's floor
in `GroundStyle::reserved.y`) left the near ground green: the grown forest
does not feed the painted far-forest stand field the terrain shader reads.

## Lianas

`Species::vines`: lianas hang from the ends of living limbs in the upper
crown to between 0.2 and 1.7 m above the ground, bellying out and turning a
little as they fall, in pieces of about 1.3 m, 2.5 to 8.5 cm thick, with a
leaf spray on every other piece. Kapok has 10, the canopy tree 6, on trees
over 10 m.

## Cost

Four directions, 480 frames, median of the second half, GPU ms:

| quality | before | after |
|---|---|---|
| high | 18.5 | 19.2 |
| medium | 16.8 | 18.9 |
| low | 14.3 | 15.7 |
| low end | 10.3 | 10.3 |

The litter layer adds a terrain texture sample (`shade terrain` 1.4 ms); the
lianas add raster work on medium (`remaining raster` 2.2 ms).

## Open

- From the air, open ground between stands is now brown too and reads as
  dry clearings. Litter should follow the grown forest's own placement.
