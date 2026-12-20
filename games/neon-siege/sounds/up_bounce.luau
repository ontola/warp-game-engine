-- Bounce picked up: a ball's hops, closer together and higher. 0.45 s.
length(0.45)
local a = expr("sin(tau * 440 * t) * exp(-t * 22) * 0.45")
local b = expr("sin(tau * 590 * (t - 0.16)) * step(0.16, t) * exp(-(t - 0.16) * 22) * 0.45")
local c = expr("sin(tau * 790 * (t - 0.27)) * step(0.27, t) * exp(-(t - 0.27) * 16) * 0.45")
return expr("(a + b + c) * (t < 0.45)", { a = a, b = b, c = c })
