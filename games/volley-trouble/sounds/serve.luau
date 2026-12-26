-- The LÖVE version's serve cue.
length(0.12)
local wave = expr("(sin(tau * (520 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (520 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.12, 1)) * (1 - min(t / 0.12, 1)) * 0.55")
