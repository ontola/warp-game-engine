-- A rocket leaves: a thump and a hiss that swells off. 0.4 s.
length(0.4)
local thump = expr("sin(tau * (70 * t + 180 * 0.03 * (1 - exp(-t / 0.03)))) * exp(-t * 18) * 0.5")
local hiss = bandpass(noise(), 1400) * decay(0.38, 2) * 0.5
return expr("tanh(a + b) * min(t / 0.004, 1) * (t < 0.4)", { a = thump, b = hiss })
