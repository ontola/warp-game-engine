-- Slide a tab into its slot. The frame knocks and a smaller catch clicks shut.
length(0.185)
local size = rand(0.93, 1.07)
local slide = bandpass(noise(), sweep(910, 2700, 34) * size, 0.85) * hump(0.043)
local seat = env({ {0.029, 0}, {0.002, 1}, {0.129, 0, 3} })
local box = sine(143 * size) + sine(318 * size) * 0.44 + lowpass(noise(), 1150) * 2.7
local lock = env({ {0.069, 0}, {0.001, 1}, {0.067, 0, 4} })
local click = sine(655 * size) + sine(1533 * size) * 0.53 + bandpass(noise(), 2650, 1.2) * 1.9
return slide * 0.36 + box * seat * 0.214 + click * lock * 0.18
