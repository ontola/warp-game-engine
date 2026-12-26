-- The LÖVE version's smash cue.
length(0.19)
local wave = expr("(sin(tau * (125 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (125 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.19, 1)) * (1 - min(t / 0.19, 1)) * 0.55")
