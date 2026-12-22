-- A mission card hit: a short rising whoosh into a deep sub drop with a
-- bright metallic ring on top. 2.2 s.
length(2.2)
local whoosh = bandpass(noise(), sweep(500, 2600, 3), 1.2) * expr("smoothstep(0, 0.22, t) * (t < 0.26)", {}) * 0.22
local sub = after(0.24, sine(sweep(92, 34, 3)) * decay(1.5, 2) * 0.55)
local thud = after(0.24, lowpass(noise(), 260) * decay(0.22, 3) * 0.5)
local ring = after(0.24, modal(noise() * decay(0.01, 1), 880, 1, { { 1, 1.6, 0.5 }, { 2.76, 1.0, 0.25 }, { 5.4, 0.6, 0.12 } }) * 0.12)
return whoosh + sub + thud + ring
