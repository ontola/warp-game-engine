-- Accordion wings push air down, fan open at the creases and fold back in.
length(0.302)
local size = rand(0.87, 1.12)
local air = lowpass(noise(), sweep(1020, 358, 14) * size)
local push = env({ {0.022, 1}, {0.103, 0, 2}, {0.048, 0.44}, {0.12, 0, 2} })
local cloth = bandpass(noise(), sweep(2017, 770, 12) * size, 1.34)
local paper = bandpass(noise() + dust(239, 1), 2880 * size, 1.1)
local fan = env({
    {0.011, 0.51}, {0.012, 0.25}, {0.014, 1}, {0.017, 0.21}, {0.013, 0.74},
    {0.062, 0}, {0.037, 0.37}, {0.028, 0.16}, {0.016, 0.31}, {0.083, 0},
})
local hinge = sine(sweep(207, 106, 34) * size) * hump(0.094)
return air * push * 0.91 + lowpass(cloth * 0.31 + paper * 0.13, 4800) * fan + hinge * 0.075
