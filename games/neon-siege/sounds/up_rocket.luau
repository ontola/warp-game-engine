-- Rockets picked up: two heavy clunks, loaded. 0.45 s.
length(0.45)
local one = expr("tanh(sin(tau * lerp(190, 80, min(t / 0.1, 1)) * t) * 4) * exp(-t * 18) * 0.5")
local two = expr("tanh(sin(tau * 110 * (t - 0.17)) * 4) * step(0.17, t) * exp(-(t - 0.17) * 12) * 0.55")
local metal = bandpass(noise(), 2500) * decay(0.05, 3) * 0.5
return expr("tanh(a + b + c) * 0.7 * (t < 0.45)", { a = one, b = two, c = metal })
