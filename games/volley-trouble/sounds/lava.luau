-- The LÖVE version's lava cue.
length(0.16)
local wave = expr("(sin(tau * (110 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (110 * t + (-120) * t * t))) * 0.18)")
local mix = wave * 0.4 + noise() * 0.25
return mix * expr("(1 - min(t / 0.16, 1)) * (1 - min(t / 0.16, 1)) * 0.55")
