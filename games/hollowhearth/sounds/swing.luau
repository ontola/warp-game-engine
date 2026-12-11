-- A flexible page bends through the air, then flicks back at the tip.
length(0.22)
local sheet = bandpass(noise(), sweep(800, 2300, 20), 0.85) * hump(0.15)
local snap = bandpass(noise(), 3100 * rand(0.83, 1.15), 1.1)
local release = env({ { 0.065, 0 }, { 0.004, 1 }, { 0.028, 0 } })
return sheet * 0.30 + snap * release * 0.44
