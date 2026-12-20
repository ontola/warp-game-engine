-- A riffle shuffle: a fast burr of card edges. 0.6 s.
length(0.6)
local burr = bandpass(noise(), 2600, 1.5) * (sine(38) * 0.5 + 0.5) * hump(0.6) * 0.5
return burr
