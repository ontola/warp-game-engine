-- A soft heel tap, then the sole brushes across the painted floor.
length(0.115)
local size = rand(0.84, 1.16)
local heel = sine(sweep(255, 108, 108) * size) * decay(rand(0.041, 0.065), 2)
local sole = lowpass(noise(), 820 * size) * decay(0.046, 2)
local toe = bandpass(noise(), sweep(2000, 900, 17) * size, 0.93)
local slide = env({ {0.003, 0.76}, {0.012, 0.12}, {0.014, 0.64}, {0.068, 0} })
return heel * 0.108 + sole * 0.45 + lowpass(toe, 5200) * slide * rand(0.15, 0.30)
