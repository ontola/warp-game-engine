-- The laser fires: a tight zap that dives, with a spark of noise up front. 0.16 s.
length(0.16)
local zap = expr("tanh(sin(tau * (500 * t + 2600 * 0.03 * (1 - exp(-t / 0.03)))) * 3) * exp(-t * 20) * 0.3")
local spark = highpass(noise(), 5000) * decay(0.03, 3) * 0.2
return expr("(a + b) * (t < 0.16)", { a = zap, b = spark })
