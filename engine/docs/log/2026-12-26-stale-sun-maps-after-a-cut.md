# Shadow patches on the hills after changing mission, 26 December

**Seen.** Chopper Duo in the headset (42e56fc4 and later): many odd, square
shadow patches on the mountain ahead at the start of Ridge Watch and Road
Home, gone close by. The missions were changed within one session.

**Cause.** The cached sun clipmap draws only tiles whose casters changed. New
detail in the terrain does not count as a change (`TERRAIN_LOD_DAMAGE`), since
in flight the error is a few texels. Back at the base after a flight the
camera cuts kilometres: the maps are drawn at once, with the ground there as
coarse as it was seen from the last place, tens of metres off. The fine ground
that follows marks nothing, and the old surface shades it until its tiles
scroll away.

**Now.** The terrain knows when a cut's ground is at rest (`Plan::landed`) and
has the maps drawn whole once (`Renderer::redraw_sun_maps`). A cut also no
longer ends on a selection made for the last place; that let 4,500 patches
slide at the start of a mission instead of being there.

**Checked** on lavapipe with the headset's switches, seed 1, 960x540: 45 s of
Road Home, restart, 14 s of flight. Pixels more than 25 levels off a run that
draws every map whole each frame:

| | on the pad | in flight, first hill |
| --- | --- | --- |
| before | 3.0 % | 1.0 % |
| now | 0.001 % | 0.1 % |

In flight nothing changes: 809 tiles redrawn a frame in all levels, before and
after (48 frames, 0.1 s apart). Not timed on a GPU: the extra cost is one
whole redraw of the clipmap, once, when a cut's ground arrives.

**Rejected.** Marking the tiles under each patch that changed detail by how
far its surface moves. At the receivers' own offset (2.5 texels) flight redrew
3,013 tiles a frame, at 20 texels 1,326, and from 60 on none, where it did not
improve on the single redraw.
