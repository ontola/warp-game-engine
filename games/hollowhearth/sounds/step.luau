-- Cardstock compresses under the heel, then scuffs under the toe.
length(0.12)
local heel = lowpass(noise(), 580 * rand(0.85, 1.18)) * decay(0.042, 2)
local scuff = bandpass(noise(), 1600 * rand(0.85, 1.18), 0.8) * hump(0.10)
return heel * 0.38 + scuff * 0.18
