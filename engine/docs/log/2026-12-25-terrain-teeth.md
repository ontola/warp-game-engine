# Teeth on far domes and a dark strip along cliffs

Joep's picture of terrain_fly (swiss, seed 1, `--at 0,0,60,0.4,-0.25`,
1280x720): rock domes about a kilometre away had triangular teeth, and a stepped
dark strip ran along the valley behind them. Based on 96b831f1.

**Teeth.** The patch selection estimated a patch's error from one sample at its
centre. Measured against the field at a quarter of the cut, 192 of 2426 patches
in view were more than 3 pixels off, the worst 8, all with a prediction under
1.5. `Settings::measured_error` now splits what measures too far off. In the
test's count (cells of 2 m and up): 171 patches over 3 pixels before, 1 after,
5989 to 7018 patches. The first selection took 0.8 s with the measuring against
0.02 without (lavapipe container, 4 threads); after that a second of flight at
80 m/s took 218 ms against 144, on the worker thread.

Cheaper predictors from second differences of the height on 5x5 or 9x9 points
were tried: splitting the worst 20 % by them caught 113 to 136 of the 192.

All round at 650 pixels a radian (a headset) a factor of 2 asks for 16 to 28 %
more patches, 3 for 3 to 5 %. Chopper Duo's headset mode uses 3.

**Strip.** The painted forest took its site from the slope blended across a
triangle. Between pasture and a cliff that passes through the slope of a wooded
valley side. `forest_site` blends the site of the corners instead.

**Not it.** Measuring shadow casters outside the view the same way changed
nothing in the angular edge of the ridge's shadow in the foreground.

**Time.** RTX 5070 Ti, terrain_fly seed 1, card forest, 2560x1440, whole frame
GPU p50, two runs each, 96b831f1 against e89a3081: ground 6.88/6.92 and
6.91/6.93, above 6.02/6.05 and 6.09/6.09, flight 6.57/6.52 and 6.50/6.49 ms.
