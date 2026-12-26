-- The pickup cue, after the LÖVE version's.
length(0.15)
local wave = expr("sin(tau * 880 * (t - 0.65 * t * t / (2 * 0.15))) * 0.4")
return wave * expr("(1 - min(t / 0.15, 1)) * (1 - min(t / 0.15, 1))")
