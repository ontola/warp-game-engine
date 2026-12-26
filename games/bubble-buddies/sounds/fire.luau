-- The fire cue, after the LÖVE version's.
length(0.028)
local ping = expr("sin(tau * 2600 * t) * 0.14 + sin(tau * 420 * t) * 0.1")
local puff = highpass(noise(), 2500) * 0.12
return (ping + puff) * expr("(1 - min(t / 0.028, 1)) * (1 - min(t / 0.028, 1))")
