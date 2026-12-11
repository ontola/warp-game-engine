-- Foil over card, with two bright splinters ringing free of the low knock.
length(0.45)
local pitch = rand(0.97, 1.03)
local backing = sine(sweep(356, 134, 122) * pitch) * decay(0.124, 2)
local split = bandpass(noise(), 2400 * pitch, 0.88) * decay(0.043, 3)
local body = sine(516 * pitch) * decay(0.126, 2)
local chink = sine(1318 * pitch) * decay(0.273, 3) + sine(2254 * pitch) * decay(0.17, 3) * 0.52
local foil = bandpass(noise() + dust(193, 1.8), 1670 * pitch, 0.93)
local peel = env({ { 0.014, 0 }, { 0.008, 1 }, { 0.022, 0.36 }, { 0.012, 0.82 }, { 0.105, 0, 2 } })
local high = sine(1976 * pitch) * env({ { 0.069, 0 }, { 0.002, 1 }, { 0.177, 0, 3 } })
local low = sine(988 * pitch) * env({ { 0.145, 0 }, { 0.003, 1 }, { 0.29, 0, 3 } })
return backing * 0.30 + split * 0.33 + body * 0.13 + chink * 0.12 + foil * peel * 0.33 + high * 0.055 + low * 0.069
