-- Two quick stitches pull tight. A little brass stud pops through the card.
length(0.305)
local size = rand(0.92, 1.08)
local stitch = env({ {0.003, 1}, {0.029, 0, 2}, {0.009, 0}, {0.003, 0.79}, {0.028, 0, 2} })
local thread = bandpass(noise(), sweep(1090, 3270, 27) * size, 1.3)
local tack = env({ {0.069, 0}, {0.001, 1}, {0.081, 0, 3} })
local stud = lowpass(noise(), 1850) * 2.25 + sine(313 * size) + sine(611 * size) * 0.35
local shine = env({ {0.074, 0}, {0.003, 1}, {0.22, 0, 3} })
local brass = sine(987.77) + sine(1480) * 0.34 + sine(2980 * size) * 0.12
return lowpass(thread, 6100) * stitch * 0.38 + stud * tack * 0.225 + brass * shine * 0.132
