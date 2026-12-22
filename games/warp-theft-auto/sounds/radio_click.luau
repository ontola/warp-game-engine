-- A police radio opening: a squelch burst between two key clicks. 0.42 s.
length(0.42)
local hiss = bandpass(noise(), 2300, 0.9) * expr("step(0.02, t) * (1 - step(0.34, t))", {}) * 0.22
local clicks = highpass(noise(), 1800) * expr("exp(-t * 260) + step(0.34, t) * exp(-(t - 0.34) * 260)", {}) * 0.3
return hiss + clicks
