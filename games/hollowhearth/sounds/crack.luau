-- A tear starts with a sharp nick. Fibres catch and release as it runs.
length(0.4)
local nick = highpass(noise(), 1600) * decay(0.032, 2)
local fibres = bandpass(noise(), sweep(2900, 1350, 6), 0.8)
local pull = env({ { 0.012, 0 }, { 0.021, 0.94 }, { 0.054, 0.38 }, { 0.023, 0.83 }, { 0.13, 0.18 }, { 0.07, 0 } })
local catches = bandpass(dust(125, 1), 2300, 1.1)
return nick * 0.46 + (fibres * 0.54 + catches * 0.45) * pull
