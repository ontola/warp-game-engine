-- A bank's electric alarm bell heard from across the street: a clapper
-- hammering a steel gong about 22 times a second. 3.2 s.
length(3.2)
local clapper = noise() * expr("step(0.82, fract(t * 22)) * smoothstep(0, 0.05, t) * (1 - smoothstep(2.6, 3.2, t))", {})
local gong = modal(clapper, 1250, 1, { { 1, 0.35, 0.8 }, { 2.32, 0.25, 0.5 }, { 4.1, 0.18, 0.3 } })
return lowpass(gong, 5200) * 0.32
