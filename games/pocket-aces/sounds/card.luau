-- A card slides over felt and snaps down. 0.14 s.
length(0.14)
local f = rand(0.9, 1.1)
local hiss = bandpass(noise(), 3200 * f, 1.2) * decay(0.05, 2) * 0.5
local snap = after(0.06, highpass(noise(), 1800) * decay(0.025, 2) * 0.6)
return (hiss + snap) * 0.7
