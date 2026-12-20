-- A rocket goes off: a deep falling thud under a crack and a rumble. 0.7 s.
length(0.7)
local thud = expr("sin(tau * (42 * t + 170 * 0.06 * (1 - exp(-t / 0.06)))) * exp(-t * 6) * 0.9")
local rumble = lowpass(noise(), 900) * decay(0.6, 3) * 0.9
local crack = lowpass(noise(), 6000) * decay(0.06, 3) * 0.5
return expr("tanh((a + b + c) * 1.4) * 0.7 * min((0.7 - t) / 0.05, 1) * (t < 0.7)", { a = thud, b = rumble, c = crack })
