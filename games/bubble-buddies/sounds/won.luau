-- The won cue, after the LÖVE version's.
length(0.4)
local wave = expr("sin(tau * 980 * (t - 0.65 * t * t / (2 * 0.4))) * 0.4")
return wave * expr("(1 - min(t / 0.4, 1)) * (1 - min(t / 0.4, 1))")
