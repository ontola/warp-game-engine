-- A buckling board knocks low, with a second hollow panel resonance.
length(0.25)
local pitch = rand(0.87, 1.13)
local board = sine(pitch * 175) * decay(0.103, 2) + sine(pitch * 298) * decay(0.060, 2) * 0.38
local crease = bandpass(noise(), 1900 * pitch, 0.8) * decay(0.045, 2)
return board * 0.42 + crease * 0.42
