-- The folded back foot springs straight and a loose paper edge flutters up.
length(0.195)
local flex = rand(0.91, 1.09)
local push = lowpass(noise(), 1050) * decay(0.052, 2)
local spring = sine(sweep(145, 348, 17) * flex) * decay(0.117, 2)
local edge = bandpass(noise(), sweep(660, 2680, 13) * flex, 1.15)
local flutter = env({ {0.014, 1}, {0.022, 0.23}, {0.025, 0.82}, {0.033, 0.19}, {0.019, 0.36}, {0.075, 0} })
return push * 0.68 + spring * 0.183 + edge * flutter * 0.37
