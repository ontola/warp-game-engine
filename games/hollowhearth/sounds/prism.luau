-- A music-box tine catches the light, then a smaller star answers it.
length(0.467)
local size = rand(0.994, 1.006)
local function tine(hz, at, tail)
    local f = hz * size
    local glass = sine(f) + sine(2.013 * f) * 0.26 + sine(3.91 * f) * 0.094
    return glass * env({ {at, 0}, {0.003, 1}, {tail, 0, 3} })
end
local pick = bandpass(noise(), 1640, 1.2) * decay(0.044, 3)
local star = tine(784, 0.002, 0.264) + tine(1174.66, 0.058, 0.245) * 0.74
return pick * 0.192 + star * 0.128 + tine(1568, 0.174, 0.28) * 0.046
