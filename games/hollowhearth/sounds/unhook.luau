-- A soft twang as the line goes slack, followed by a curl of loose twine.
length(0.177)
local size = rand(0.92, 1.08)
local twang = sine(sweep(662, 243, 30) * size) * decay(0.098, 2)
local flick = bandpass(noise(), sweep(2700, 693, 18) * size, 0.92)
local tail = env({ {0.005, 0.79}, {0.013, 0.13}, {0.026, 1}, {0.062, 0.24}, {0.063, 0} })
local brush = lowpass(noise(), 966 * size)
return twang * 0.118 + (flick * 0.24 + brush * 0.43) * tail
