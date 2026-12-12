-- The folded hook grips the scenery. A taut thread sings against a brass pin.
length(0.238)
local size = rand(0.91, 1.09)
local knot = sine(sweep(364, 125, 141) * size) + lowpass(noise(), 1240 * size) * 2.12
local tooth = bandpass(noise(), 2470 * size, 1.26)
local click = env({ {0.001, 1}, {0.018, 0}, {0.008, 0}, {0.002, 0.73}, {0.032, 0, 3} })
local thread = rand(0.991, 1.009)
local ring = sine(784 * thread) + sine(1174.66 * thread) * 0.36 + sine(2372 * thread) * 0.14
local catch = env({ {0.024, 0}, {0.002, 1}, {0.202, 0, 3} })
return knot * decay(0.112, 3) * 0.27 + tooth * click * 0.34 + ring * catch * 0.135
