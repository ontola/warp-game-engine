-- The LÖVE version's swing cue.
length(0.045)
local wave = expr("(sin(tau * (310 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (310 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.045, 1)) * (1 - min(t / 0.045, 1)) * 0.55")
