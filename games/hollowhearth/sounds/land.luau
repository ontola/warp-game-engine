-- A boxy thump followed by a second layer of corrugation buckling.
length(0.215)
local stiffness = rand(0.91, 1.09)
local weight = sine(sweep(216, 79, 91) * stiffness) * decay(0.159, 2.6)
local pad = lowpass(noise(), sweep(1400, 455, 45) * stiffness) * decay(0.115, 2)
local buckle = env({ {0.004, 0.93}, {0.013, 0.18}, {0.009, 1}, {0.034, 0.16}, {0.017, 0.44}, {0.115, 0} })
local paper = bandpass(noise() + dust(194, 1), 1410 * stiffness, 0.85)
return weight * 0.22 + pad * 0.69 + paper * buckle * 0.33
