-- The LÖVE version's spike cue.
length(0.14)
local wave = expr("(sin(tau * (175 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (175 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.14, 1)) * (1 - min(t / 0.14, 1)) * 0.55")
