-- A folded blade gathers air, then its edge flicks past the ear.
length(0.10)
local pitch = rand(0.91, 1.12)
local rush = bandpass(noise(), sweep(550, 1850, 16) * pitch, 0.88)
local bend = env({ { 0.042, 0.54 }, { 0.020, 1 }, { 0.033, 0, 2 } })
local edge = bandpass(noise(), 3150 * pitch, 1.4)
local flick = env({ { 0.047, 0 }, { 0.009, 1 }, { 0.024, 0, 2 } })
return rush * bend * 0.26 + edge * flick * 0.14
