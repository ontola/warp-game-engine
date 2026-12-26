-- The shield cue, after the LÖVE version's.
length(0.12)
local wave = expr("sin(tau * 400 * (t - 0.65 * t * t / (2 * 0.12))) * 0.4")
return wave * expr("(1 - min(t / 0.12, 1)) * (1 - min(t / 0.12, 1))")
