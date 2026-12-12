-- Two soft beats in the paper heart. The folds part into a warm chord.
length(0.615)
local size = rand(0.96, 1.04)
local pulse = env({ {0.004, 1}, {0.094, 0, 2}, {0.022, 0}, {0.005, 0.8}, {0.144, 0, 3} })
local heart = sine(157 * size) + lowpass(noise(), 725) * 1.65
local petals = bandpass(noise(), sweep(920, 2310, 8) * size, 1.25) * hump(0.207)
local bud = sine(392) + sine(787) * 0.21
local open = sine(493.88) * 0.8 + sine(587.33) + sine(1174.66) * 0.17
local rise = env({ {0.033, 0}, {0.038, 1}, {0.449, 0, 2} })
local glow = env({ {0.124, 0}, {0.041, 1}, {0.437, 0, 2} })
return heart * pulse * 0.13 + petals * 0.139 + bud * rise * 0.093 + open * glow * 0.07
