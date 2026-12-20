-- Homing picked up: a radar's two pings, the second one locked. 0.5 s.
length(0.5)
local one = expr("sin(tau * 880 * t) * exp(-t * 14) * 0.35")
local two = expr("(sin(tau * 1320 * (t - 0.16)) + 0.4 * sin(tau * 2640 * (t - 0.16))) * step(0.16, t) * exp(-(t - 0.16) * 9) * 0.35")
return expr("(a + b) * (t < 0.5)", { a = one, b = two })
