-- The hit cue, after the LÖVE version's.
length(0.034)
local ping = expr("sin(tau * 1900 * t) * 0.14 + sin(tau * 420 * t) * 0.1")
local puff = highpass(noise(), 2500) * 0.25
return (ping + puff) * expr("(1 - min(t / 0.034, 1)) * (1 - min(t / 0.034, 1))")
