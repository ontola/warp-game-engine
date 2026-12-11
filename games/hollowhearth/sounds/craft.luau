-- Two workbench taps. A brass fastener sings as it seats.
length(0.472)
local wood = rand(0.94, 1.06)
local tap = env({ {0.002, 1}, {0.076, 0, 4}, {0.018, 0}, {0.002, 0.79}, {0.103, 0, 4} })
local bench = sine(194 * wood) + sine(467 * wood) * 0.45 + lowpass(noise(), 1650) * 2.8
local rub = bandpass(noise(), 1950 * wood, 1.1) * hump(0.136)
local function brass(at, hz, tail)
    local ring = sine(hz) + sine(hz * 2.03) * 0.27 + sine(hz * 3.84) * 0.105
    return ring * env({ {at, 0}, {0.003, 1}, {tail, 0, 4} })
end
return bench * tap * 0.232 + rub * 0.22 + brass(0.102, 587.33, 0.18) * 0.105
    + brass(0.168, 784, 0.294) * 0.148
