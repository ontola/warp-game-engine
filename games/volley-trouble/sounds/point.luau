-- The LÖVE version's point cue.
length(0.26)
local wave = expr("(sin(tau * (610 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (610 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.26, 1)) * (1 - min(t / 0.26, 1)) * 0.55")
