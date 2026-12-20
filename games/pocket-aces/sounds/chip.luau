-- One clay chip set down on another. 0.1 s.
length(0.1)
local f = rand(0.9, 1.1)
local click = bandpass(noise(), 4200 * f, 3) * decay(0.03, 2)
local tone = sine(2400 * f) * decay(0.03, 2) * 0.25
return (click + tone) * 0.6
