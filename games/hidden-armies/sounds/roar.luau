-- Corrugated jaws clap shut. A cardboard tube gives the growl its vowel.
length(0.405)
local size = rand(0.93, 1.07)
local clap = env({ {0.002, 1}, {0.012, 0.15}, {0.002, 0.78}, {0.069, 0, 3} })
local board = sine(sweep(249, 86, 47) * size) + bandpass(noise(), 1330 * size, 0.8) * 1.8
local pitch = sweep(142, 62, 7) * size + sine(sweep(26, 13, 6)) * 5
local growl = saw(pitch) + lowpass(noise(), 1350) * 2.6
local tube = bandpass(growl, sweep(626, 253, 8) * size, 1.75)
local flutter = 0.81 + sine(sweep(35, 18, 8)) * 0.19
local breath = env({ {0.032, 0.65}, {0.032, 1}, {0.085, 0.78}, {0.249, 0, 2} })
return board * clap * 0.186 + (tube * 0.286 + tri(pitch) * 0.16) * flutter * breath
