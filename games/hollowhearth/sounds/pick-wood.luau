-- The trunk is a hollow cardboard tube. A strip tears loose and flops down.
length(0.42)
local pitch = rand(0.91, 1.10)
local trunk = sine(sweep(285, 157, 127) * pitch) * decay(0.155, 2)
local bark = sine(331 * pitch) * decay(0.086, 2) + sine(727 * pitch) * decay(0.041, 3) * 0.55
local snap = bandpass(noise(), 2030 * pitch, 1.1) * decay(0.032, 2)
local fibres = bandpass(noise() + dust(204, 2), sweep(2750, 985, 8) * pitch, 1.15)
local rip = env({ { 0.023, 0 }, { 0.007, 1 }, { 0.018, 0.24 }, { 0.004, 0.91 }, { 0.102, 0, 2 } })
local branch = sine(122 * pitch) + sine(263 * pitch) * 0.49 + lowpass(noise(), 900) * 1.48
local fall = env({ { 0.161, 0 }, { 0.003, 1 }, { 0.105, 0, 2 }, { 0.002, 0.32 }, { 0.094, 0, 2 } })
local leaves = bandpass(noise(), 1850 * pitch, 0.85)
local settle = env({ { 0.145, 0 }, { 0.042, 1 }, { 0.21, 0, 2 } })
return trunk * 0.285 + bark * 0.19 + snap * 0.395 + fibres * rip * 0.36 + branch * fall * 0.125 + leaves * settle * 0.13
