-- The LÖVE version's bump cue.
length(0.09)
local wave = expr("(sin(tau * (540 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (540 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.09, 1)) * (1 - min(t / 0.09, 1)) * 0.55")
