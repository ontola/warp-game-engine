-- The rubber face squashes against the desk, then peels off the page.
length(0.28)
local size = rand(0.94, 1.06)
local block = sine(sweep(292, 92, 83) * size) + sine(189 * size) * 0.53
local pad = lowpass(noise(), 1370 * size) * 2.15
local slam = (block + pad) * env({ {0.002, 1}, {0.152, 0, 3} })
local rim = bandpass(noise(), 2080 * size, 1.1) + sine(568 * size) * 0.36
local click = env({ {0.001, 1}, {0.029, 0, 3}, {0.014, 0}, {0.001, 0.66}, {0.046, 0, 3} })
local paper = bandpass(noise(), sweep(880, 3410, 8) * size, 1.2)
local peel = env({ {0.065, 0}, {0.035, 0.63}, {0.019, 0.11}, {0.013, 1}, {0.138, 0, 2} })
return slam * 0.27 + rim * click * 0.3 + paper * peel * 0.31
