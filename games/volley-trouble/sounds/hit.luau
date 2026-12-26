-- The LÖVE version's hit cue.
length(0.085)
local wave = expr("(sin(tau * (370 * t + (-120) * t * t)) * 0.6 + sin(2 * (tau * (370 * t + (-120) * t * t))) * 0.18)")
return wave * expr("(1 - min(t / 0.085, 1)) * (1 - min(t / 0.085, 1)) * 0.55")
