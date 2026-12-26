# A crowd that turned dark when a camera zoomed in, 26 December

Playtest of Chopper Duo: zooming in on the crowd in town made it much darker,
as its shadows appeared all at once. Based on 61623e8e, measured on lavapipe
in the cloud, 1280 x 720, headset switches, `--protest --hot --seed 1`.

The camera looks at the square from a fixed place while it zooms. The number
is the mean linear luminance (x 1000) of the same part of the square, with the
HUD's colours left out.

`city -126 500 270 0 29` (about 550 m):

| Zoom | 0 | 0.4 | 0.8 | 1.2 | 1.6 | Lightest over darkest |
| --- | --- | --- | --- | --- | --- | --- |
| Before | 61.0 | 57.5 | 52.5 | 37.6 | 20.3 | +200 % |
| A whole shadow at every size | 60.9 | 57.2 | 52.4 | 37.5 | 20.3 | +200 % |
| Also over ground 2 pixels too high | 15.5 | 14.7 | 14.8 | 16.4 | 17.0 | +15 % |

`city -126 190 90 0 25` (about 210 m), zoom 0, 0.3, 0.6, 0.9: 15.0, 8.8, 9.2,
9.2 before (+71 %); 9.1, 8.6, 9.0, 9.1 after (+6 %).

- The fade by size was the obvious suspect and hardly mattered here: people
  were 2 to 6 pixels tall. Shadows were missing in whole parts of the square
  with straight edges. They lie 3.5 cm above the ground, and the street far
  away is a coarser mesh that lies higher than that.
- The shadow now moves towards the camera along the line of sight, so it stays
  on the same pixels and only its depth changes.
- `a_crowd_is_as_dark_from_afar_as_from_nearby` renders 3,000 people at 28 and
  under 2 pixels, the latter on ground 0.6 m too high: 21 % lighter without
  the fix, 6 % with it.
- Not timed on a GPU yet.
