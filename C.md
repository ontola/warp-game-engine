
## C-warp-theft-auto-1440
```
NVIDIA GeForce RTX 5070 Ti, 2560x1440, rendered at 2560x1440, 1200 plain frames
GPU 6.18 ms a frame (median; p95 6.41)

pass                                     ms      p95
shade                                  3.63     3.82
shadow raster                          0.66     0.73
weighted character skinning            0.32     0.33
motion vectors                         0.18     0.20
sky volume                             0.17     0.18
tonemap                                0.17     0.17
sssr resolve                           0.15     0.15
transparency                           0.12     0.12
player hair                            0.11     0.11
taa                                    0.11     0.11
occlusion pyramid                      0.10     0.11
occluder raster                        0.09     0.10
bloom                                  0.09     0.09
reflection mips                        0.05     0.05
near shadow raster                     0.05     0.10
remaining raster                       0.05     0.05
visibility history                     0.04     0.04
hair sun shadow                        0.03     0.03
shadow cull                            0.01     0.01

inside shade                             ms    up to   share
  visibility and depth reads           0.03     0.03      1%
  triangle and normal                  0.07     0.09      2%
  material and textures                0.35     0.45     10%
  sun shadow                           0.67     1.12     18%
  sky visibility                      -0.01     1.10     -0%
  screen-space AO and contact          0.94     2.04     26%
  sun bounce, reflected sky            0.03     2.07      1%
  ambient and irradiance               0.23     2.30      6%
  reflections and sun                  0.11     2.41      3%
  skin, coat, local lights             1.09     3.50     30%
  emission, styling, glow              0.03     3.53      1%
  fog                                  0.11     3.64      3%
```

## C-downhill-rush-1440
```
NVIDIA GeForce RTX 5070 Ti, 2560x1440, rendered at 2560x1440, 1700 plain frames
GPU 4.95 ms a frame (median; p95 5.31)

pass                                     ms      p95
shade surface                          1.27     1.36
shade terms                            0.77     0.97
shade                                  0.68     0.68
shadow raster                          0.42     0.49
occluder raster                        0.36     0.36
near shadow raster                     0.27     0.28
weighted character skinning            0.19     0.20
tonemap                                0.17     0.17
motion vectors                         0.16     0.18
taa                                    0.12     0.12
occlusion pyramid                      0.11     0.11
bloom                                  0.10     0.10
sssr resolve                           0.07     0.08
reflection mips                        0.07     0.08
visibility history                     0.06     0.06
player hair                            0.03     0.04
remaining raster                       0.02     0.02
hair sun shadow                        0.02     0.02
occluder cull                          0.01     0.01
shadow cull                            0.01     0.01

inside shade surface                     ms    up to   share
  visibility and depth reads           0.03     0.03      3%
  triangle and normal                  0.10     0.13      8%
  material and textures                1.13     1.27     89%

inside shade terms                       ms    up to   share
  visibility and depth reads           0.04     0.04      6%
  triangle and normal                  0.09     0.13     12%
  sun shadow                           0.25     0.38     33%
  sky visibility                       0.01     0.39      1%
  screen-space AO and contact          0.37     0.77     49%

inside shade                             ms    up to   share
  visibility and depth reads           0.04     0.04      6%
  triangle and normal                  0.09     0.13     14%
  stored surface and shadow            0.03     0.16      4%
  sun bounce, reflected sky            0.01     0.18      2%
  ambient and irradiance               0.08     0.25     12%
  reflections and sun                  0.05     0.30      7%
  skin, coat, local lights             0.15     0.45     22%
  emission, styling, glow              0.11     0.55     16%
  fog                                  0.12     0.68     18%
```

## C-neon-siege-1440
```
NVIDIA GeForce RTX 5070 Ti, 2560x1440, rendered at 2560x1440, 1700 plain frames
GPU 1.63 ms a frame (median; p95 1.87)

pass                                     ms      p95
shade surface                          0.31     0.32
shade                                  0.29     0.29
shade terms                            0.22     0.23
tonemap                                0.15     0.15
motion vectors                         0.12     0.32
taa                                    0.10     0.11
occlusion pyramid                      0.10     0.10
bloom                                  0.09     0.10
sssr resolve                           0.07     0.07
visibility history                     0.05     0.05
reflection mips                        0.05     0.09
occluder raster                        0.04     0.06

inside shade surface                     ms    up to   share
  visibility and depth reads           0.03     0.03      9%
  triangle and normal                  0.06     0.09     20%
  material and textures                0.22     0.31     71%

inside shade                             ms    up to   share
  visibility and depth reads           0.03     0.03     11%
  triangle and normal                  0.06     0.09     21%
  stored surface and shadow            0.01     0.10      2%
  sun bounce, reflected sky            0.02     0.12      7%
  ambient and irradiance               0.04     0.16     14%
  reflections and sun                  0.05     0.21     18%
  skin, coat, local lights             0.03     0.24     12%
  emission, styling, glow              0.04     0.28     13%
  fog                                  0.01     0.29      2%

inside shade terms                       ms    up to   share
  visibility and depth reads           0.03     0.03     15%
  triangle and normal                  0.06     0.09     25%
  sun shadow                           0.08     0.17     35%
  sky visibility                       0.02     0.19      8%
  screen-space AO and contact          0.04     0.23     18%
```

## C-hello-warp-1440
```
NVIDIA GeForce RTX 5070 Ti, 2560x1440, rendered at 2560x1440, 1700 plain frames
GPU 1.74 ms a frame (median; p95 2.00)

pass                                     ms      p95
shade terms                            0.58     0.59
shade                                  0.24     0.25
shade surface                          0.17     0.17
tonemap                                0.11     0.11
taa                                    0.10     0.11
occlusion pyramid                      0.10     0.10
motion vectors                         0.10     0.26
bloom                                  0.09     0.10
sssr resolve                           0.07     0.07
reflection mips                        0.05     0.09
visibility history                     0.05     0.05
occluder raster                        0.03     0.03
near shadow raster                     0.01     0.01

inside shade terms                       ms    up to   share
  visibility and depth reads           0.03     0.03      5%
  triangle and normal                  0.05     0.08      8%
  sun shadow                           0.13     0.21     22%
  sky visibility                       0.02     0.22      3%
  screen-space AO and contact          0.36     0.58     61%

inside shade                             ms    up to   share
  visibility and depth reads           0.04     0.04     16%
  triangle and normal                  0.05     0.09     20%
  stored surface and shadow            0.01     0.09      2%
  sun bounce, reflected sky            0.01     0.11      6%
  ambient and irradiance               0.03     0.14     13%
  reflections and sun                  0.04     0.18     16%
  skin, coat, local lights             0.03     0.21     11%
  emission, styling, glow              0.03     0.24     12%
  fog                                  0.01     0.24      3%

inside shade surface                     ms    up to   share
  visibility and depth reads           0.03     0.03     17%
  triangle and normal                  0.05     0.08     30%
  material and textures                0.09     0.17     54%
```
