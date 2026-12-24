
### B-spaceracer-city-1p-2160
3840x2160, 1 view(s), 360 GPU samples of 360 frames, dropped 0, errors 0, tick beside: False; under load 2842 MHz (min 2707), 219 W, P0, GPU 88%, 37 samples
GPU covered p50 16.78 / p95 19.38 (first to last 17.07) | CPU frame 2.42 / 2.88 | encode 1.52 / 1.88 | submit span 1.21 / 1.54 | tick 0.34 / 0.48 | game draw 0.24 | timed passes a frame 29 (max 31)
top: shade 8.08 (x1); shadow raster 1.36 (x1.88); shade surface 1.30 (x1); shade terms 1.27 (x1); sssr resolve 0.85 (x1); motion blur 0.32 (x0.592); occluder raster 0.30 (x1); motion vectors 0.28 (x1); near shadow raster 0.27 (x1); tonemap 0.26 (x1); taa 0.26 (x1); sprites 0.23 (x1)

### B-spaceracer-city-4p-2160
3840x2160, 4 view(s), 360 GPU samples of 360 frames, dropped 0, errors 0, tick beside: False; under load 2842 MHz (min 2835), 202 W, P0, GPU 85%, 49 samples
GPU covered p50 20.47 / p95 22.94 (first to last 21.49) | CPU frame 3.66 / 4.57 | encode 2.67 / 3.30 | submit span 1.85 / 2.36 | tick 0.24 / 0.34 | game draw 0.27 | timed passes a frame 110 (max 115)
top: shade 8.51 (x4); shadow raster 2.13 (x4.5); shade surface 1.56 (x4); shade terms 1.22 (x4); near shadow raster 0.99 (x4); sssr resolve 0.82 (x4); occluder cull 0.65 (x4); near shadow cull 0.50 (x4); motion blur 0.46 (x3.59); occluder raster 0.40 (x4); warp humans 0.39 (x4); sun clipmap cull 0.37 (x3.5)

### B-spaceracer-forest-1p-2160
3840x2160, 1 view(s), 360 GPU samples of 360 frames, dropped 0, errors 0, tick beside: False; under load 2820 MHz (min 2550), 257 W, P0, GPU 86%, 27 samples
GPU covered p50 12.22 / p95 13.62 (first to last 12.47) | CPU frame 1.90 / 2.59 | encode 1.20 / 1.61 | submit span 0.95 / 1.26 | tick 0.28 / 0.44 | game draw 0.15 | timed passes a frame 28 (max 49)
top: shadow raster 2.84 (x1.88); shade terms 1.37 (x1); sky volume 1.20 (x1); shade 1.09 (x1); occluder raster 1.03 (x1); shade surface 1.01 (x1); motion blur 0.55 (x1); near shadow raster 0.55 (x1); sprites 0.38 (x1); motion vectors 0.33 (x1); tonemap 0.32 (x1); taa 0.27 (x1)

### B-spaceracer-forest-4p-2160
3840x2160, 4 view(s), 360 GPU samples of 360 frames, dropped 0, errors 0, tick beside: False; under load 2835 MHz (min 2617), 231 W, P0, GPU 82%, 43 samples
GPU covered p50 17.61 / p95 20.12 (first to last 18.49) | CPU frame 3.62 / 5.15 | encode 2.61 / 4.09 | submit span 1.75 / 2.74 | tick 0.23 / 0.35 | game draw 0.23 | timed passes a frame 107 (max 130)
top: shadow raster 4.67 (x4.5); near shadow raster 2.18 (x4); sky volume 1.62 (x4); shade terms 1.35 (x4); shade 1.25 (x4); occluder raster 1.17 (x4); shade surface 1.03 (x4); motion blur 0.52 (x4); occluder cull 0.39 (x4); near shadow cull 0.36 (x4); tonemap 0.34 (x4); occlusion pyramid 0.33 (x4)

### B-terrain-fly-trees-1440
2560x1440, 1 view, 480 GPU samples; under load 2865 MHz (min 825), 117 W, P0/P3, GPU 62%, 55 samples
GPU covered 13.39 / 20.67 | encode 4.51 / 6.03 | submit span 3.59 / 5.10 | game draw 0.86 / 1.44 | terrain update 0.74 / 1.01 | wall incl. readback 22.64 / 31.09 | timed root passes 46 max 62
top: voxel sun clipmap splat raster 3.42 (x1.59); shade terrain 2.96 (x1); GPU forest selection residency 1.32 (x1); voxel splats 0.82 (x1); voxel sun clipmap splats 0.81 (x1.59); terrain coarse 0.52 (x1); sun clipmap cull 0.39 (x1.59); voxel splat raster 0.31 (x1); shadow tile damage and clear 0.26 (x1); voxel near sun splats 0.25 (x1); near shadow cull 0.20 (x1); shadow raster 0.20 (x1.59)

### B-terrain-fly-no-trees-1440
2560x1440, 1 view, 480 GPU samples; under load 2865 MHz (min 2520), 97 W, P0, GPU 44%, 34 samples
GPU covered 5.74 / 6.18 | encode 3.96 / 5.42 | submit span 3.27 / 4.66 | game draw 0.76 / 1.17 | terrain update 0.67 / 0.92 | wall incl. readback 14.17 / 16.12 | timed root passes 47 max 62
top: shade terrain 2.15 (x1); GPU forest selection residency 0.58 (x1); terrain coarse 0.50 (x1); sky volume 0.18 (x1); voxel sun clipmap splats 0.16 (x1.59); sun clipmap cull 0.15 (x1.59); shadow tile damage and clear 0.14 (x1); motion vectors 0.13 (x1); tonemap 0.11 (x1); taa 0.11 (x1); voxel brick hzb 0.11 (x1); occlusion pyramid 0.11 (x1)
