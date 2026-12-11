-- A blunt puncture through corrugated board, two catches, then loose scraps.
length(0.32)
local pitch = rand(0.89, 1.11)
local punch = sine(sweep(320, 95, 93) * pitch) * decay(0.138, 2)
local fold = sine(236 * pitch) * decay(0.059, 2)
local nick = bandpass(noise(), 1360 * pitch, 0.75) * decay(0.043, 3)
local tear = bandpass(noise(), sweep(2550, 840, 11) * pitch, 0.84)
local catches = bandpass(dust(260, 1), 1600 * pitch, 0.92)
local rip = env({ { 0.011, 0 }, { 0.009, 1 }, { 0.024, 0.32 }, { 0.010, 0.85 }, { 0.075, 0, 2 } })
local scraps = lowpass(noise(), 970 * pitch)
local fall = env({ { 0.094, 0 }, { 0.012, 1 }, { 0.049, 0.17 }, { 0.008, 0.64 }, { 0.14, 0, 2 } })
return punch * 0.33 + fold * 0.16 + nick * 0.39 + (tear * 0.41 + catches * 0.75) * rip + scraps * fall * 0.38
