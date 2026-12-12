-- The two teeth of a tiny wooden ratchet brush and settle in turn.
length(0.108)
local size = rand(0.84, 1.15)
local peg = sine(331 * size) + sine(907 * size) * 0.56 + lowpass(noise(), 1375 * size) * 2.7
local clicks = env({ {0.001, 1}, {0.026, 0, 2}, {0.014, 0}, {0.002, 0.58}, {0.052, 0, 3} })
local drag = bandpass(noise(), 1620 * size, 0.92) * hump(0.082)
return peg * clicks * 0.099 + lowpass(drag, 4010) * 0.13
