-- The panels of a pop-up room fan out, then settle into a little G chord.
length(0.858)
local fan = env({
    {0.016, 1}, {0.045, 0.14}, {0.018, 0.94}, {0.04, 0.16},
    {0.014, 0.86}, {0.037, 0.15}, {0.011, 0.8}, {0.146, 0},
})
local paper = bandpass(noise(), sweep(880, 2640, 6) * rand(0.91, 1.09), 1.08)
local crease = lowpass(noise(), 865) + bandpass(dust(255, 1), 2880, 1.2)
local foot = env({ {0.231, 0}, {0.003, 1}, {0.166, 0, 3} })
local frame = (sine(99) + lowpass(noise(), 1350) * 2.7) * foot
local function panel(at, hz, tail)
    local tone = sine(hz) + sine(hz * 2.005) * 0.24 + sine(hz * 3.02) * 0.12
    return tone * env({ {at, 0}, {0.006, 1}, {tail, 0, 4} })
end
local chord = panel(0.021, 293.66, 0.2) + panel(0.092, 392, 0.23) + panel(0.159, 493.88, 0.26)
    + panel(0.232, 196, 0.505) + panel(0.26, 587.33, 0.49) + panel(0.287, 784, 0.562)
return (paper * 0.35 + crease * 0.6) * fan + frame * 0.18 + chord * 0.115
