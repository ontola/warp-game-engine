# Soft ground contact around Sideways grass roots

29 November 2026. Mancave, Windows. `codex/sideways-vegetation-performance` on top of the [gravel and litter change](2026-11-29-sideways-bank-soil.md) in `6d49c689`.

The native Sideways GPU meadow requests a ground-contact strength of 0.60 and a soft diffuse-sun footprint. The sky-only candidate at 0.55 changed a typical visible ground sample by about one encoded brightness value out of 255 in the sunny Open A fixture. A matched comparison made that change difficult to see.

The daylight variant uses a falloff around each retained world-space tuft centre. The full terrain shader evaluates diffuse sky and diffuse sun in the same four cells, displacing the sun lookup up to 8 cm. It blends the effect with the establishment habitat and omits exposed rock and the road shoulder. The two contributions are calculated in opaque shading. This introduces no shadow map, runtime texture reads or additional rendering pass for the footprints. The optional camera-local edge shadow takes precedence for direct sunlight. Contact-only scenes now retain meadow lighting when the shader specializes its terrain features.

![Earlier sky-only contact at left and soft daylight contact at right, same bank and camera](../images/sideways-grass-contact.jpg)

## Fixed-camera check

The CPU raster uses the Open A one-kilometre stage, seed 4242, a fixed instant of wind and a 440 by 320 crop of the 1920 by 1080 camera. The source, wind and soil are identical in both panels. For the 40-blade windswept recipe at source seed 0, Warp's top-view bake gives coverage of 31.3%, 31.7% and 32.9% across the three tuft variants. The test uses grass size and patch density 1, a soft footprint radius of about 29.5 cm and diffuse sky plus directional sun. It omits tree shadows, GI, post-processing and GPU filtering.

For 24,761 visible ground samples within 3 cm horizontally of an established blade anchor, median encoded brightness fell by 9.2 out of 255 compared with the earlier sky-only candidate. Across 15,929 ground samples more than 15 cm from the nearest anchor, the median fell by 1.0. Some gaps also receive a soft shadow because this approximation covers groups of blades. Both panels use the same geometry, camera, soil material and light sources. The occupied Mancave GPU was not timed. The [older GPU timing experiment](meadow-contact-ao-r59.md) measures the earlier sky-only algorithm.
