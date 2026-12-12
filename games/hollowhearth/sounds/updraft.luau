-- A puff under the brim, three paper feather flicks and a rising whistle.
length(0.424)
local size = rand(0.9, 1.1)
local gust = lowpass(noise(), sweep(327, 1620, 9) * size)
local lift = env({ {0.024, 1}, {0.108, 0.43}, {0.282, 0, 2} })
local flutter = env({
    {0.012, 1}, {0.037, 0.1}, {0.008, 0.75}, {0.049, 0.08}, {0.01, 0.42}, {0.096, 0, 2},
})
local plumes = bandpass(noise(), sweep(1060, 3300, 9) * size, 1.25)
local whistle = sine(sweep(287, 848, 5) * size) * hump(0.315)
return gust * lift * 0.87 + lowpass(plumes, 4100) * flutter * 0.35 + whistle * 0.049
