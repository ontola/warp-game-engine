-- Laser picked up: a beam charging to a bright steady hum. 0.5 s.
length(0.5)
local hum = expr("tanh(sin(tau * (220 * t + 1600 * t * t)) * 3) * 0.28 * min(t / 0.3, 1) * min((0.5 - t) / 0.15, 1)")
local shine = expr("sin(tau * 2637 * t) * step(0.28, t) * exp(-(t - 0.28) * 12) * 0.2")
return expr("(a + b) * (t < 0.5)", { a = hum, b = shine })
