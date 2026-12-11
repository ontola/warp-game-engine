-- Two padded thumb-piano plucks, a fifth apart, as the scrap tucks into the bag.
length(0.25)
local pitch = rand(0.991, 1.009)
local function pluck(hz)
    local f = hz * pitch
    return sine(f) + sine(f * 2.01) * 0.17 + sine(f * 3.96) * 0.07
end
local first = env({ { 0.003, 1 }, { 0.092, 0, 2.8 } })
local second = env({ { 0.062, 0 }, { 0.004, 1 }, { 0.18, 0, 3.6 } })
local tuck = bandpass(noise(), 975, 1.1) * decay(0.058, 2)
return pluck(523) * first * 0.166 + pluck(784) * second * 0.164 + tuck * 0.21
