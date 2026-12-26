-- The LÖVE version's win cue.
length(0.45)
local wave = expr("(sin(tau * (780 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (780 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.45, 1)) * (1 - min(t / 0.45, 1)) * 0.55")
