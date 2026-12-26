-- The LÖVE version's reform cue.
length(0.15)
local wave = expr("(sin(tau * (440 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (440 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.15, 1)) * (1 - min(t / 0.15, 1)) * 0.55")
