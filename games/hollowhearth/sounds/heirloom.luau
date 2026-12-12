-- A little wind-up music box climbs a G major chord and skips home.
length(1.1)
local pin = bandpass(noise(), 2670, 1.2)
local function key(at, hz, tail)
    local pluck = env({ {at, 0}, {0.002, 1}, {0.034, 0, 3} })
    local ring = env({ {at, 0}, {0.004, 1}, {tail, 0, 3} })
    local tine = sine(hz) + sine(hz * 2.01) * 0.22 + sine(hz * 4.12) * 0.09
    return (tine * ring + pin * pluck) * 0.185
end
local lift = key(0.001, 392, 0.275) + key(0.092, 493.88, 0.254) + key(0.183, 587.33, 0.33)
local turn = key(0.32, 987.77, 0.245) + key(0.408, 880, 0.21) * 0.76
local home = key(0.532, 392, 0.5) * 0.74 + key(0.554, 784, 0.535)
return lift + turn + home
