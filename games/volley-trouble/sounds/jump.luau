-- The LÖVE version's jump cue.
length(0.055)
local wave = expr("(sin(tau * (230 * t + (1500) * t * t)) * 0.6 + sin(2 * (tau * (230 * t + (1500) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.055, 1)) * (1 - min(t / 0.055, 1)) * 0.55")
