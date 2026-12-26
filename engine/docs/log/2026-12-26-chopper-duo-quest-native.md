# Chopper Duo on the Quest itself: triangles, 26 December 2026

Joep asked whether Chopper Duo can run on a Quest 2 without a PC. This is the
first step, on branch `claude/project-thread-0v0fo1`, drawn headless on a
cloud machine with a software GPU. **Nothing here is a frame time**, and no
headset has run it yet.

The low tier draws no procedural terrain, GPU forest or crowd, so the land is
baked into meshes. Triangles for both eyes together, low tier, seed 1:

| Scene | Eye size | As first built | Now |
| --- | --- | ---: | ---: |
| On the pad, engines on | 720 x 720 | 6,340,000 | 831,700 |
| On the pad, engines on | 1832 x 1832 | not measured | 928,762 |
| Over the town, 80 m up | 1832 x 1832 | not measured | 1,549,862 |

What the triangles were:

- **The town, kilometres away.** 28 building meshes of 1,000 to 2,400
  triangles had no coarser level at all: windows, sills and beams are
  separate pieces no simplifier may join. A block lofted through the outline
  (`quest/src/far.rs`, about 10 triangles) from 350 m took most of them away.
- **2,700 parked cars** at 327 triangles in their coarsest level, and 1,936
  street lamps of 96. The cars became blocks as well, the lamps vanish.
- **The cockpit**: 134,000 triangles as made, 84,000 with 2 mm of error. It
  is now the largest single mesh in every view, once per eye.

The scene holds 4,036,481 vertices, against a limit of about 4.19 million in
one 128 MB storage binding. A view needs some 1,400 to 1,600 draws an eye
before the depth prepass doubles them. That, and the processor (6.5 ms a frame
on the Windows PC), are what to look at first on the headset.
