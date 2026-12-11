-- A hard clack over a thick backing board. Smaller chips land in staggered pairs.
length(0.39)
local pitch = rand(0.93, 1.08)
local slab = sine(sweep(348, 116, 113) * pitch) * decay(0.141, 2)
local clack = sine(457 * pitch) * decay(0.073, 2) + sine(1186 * pitch) * decay(0.095, 3) * 0.65
local split = bandpass(noise(), 2370 * pitch, 0.82) * decay(0.042, 3)
local rubble = bandpass(noise() + dust(210, 2), sweep(1520, 525, 10), 0.92)
local crack = env({ { 0.013, 0 }, { 0.008, 1 }, { 0.032, 0.2 }, { 0.005, 0.91 }, { 0.16, 0, 2 } })
local function chip(at, hz, gain)
    local f = hz * rand(0.88, 1.13)
    local knock = sine(f) + sine(f * 2.71) * 0.33 + bandpass(noise(), f * 3, 0.7) * 1.42
    local bounce = env({ { at, 0 }, { 0.001, 1 }, { 0.061, 0, 3 }, { 0.001, 0.33 }, { 0.045, 0, 3 } })
    return knock * bounce * gain
end
local chips = chip(0.082, 370, 0.115) + chip(0.178, 613, 0.080) + chip(0.251, 810, 0.044)
return slab * 0.33 + clack * 0.166 + split * 0.40 + rubble * crack * 0.46 + chips
