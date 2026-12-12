-- Thread slips off a paper bobbin. Its rim chatters as it starts to spin.
length(0.16)
local size = rand(0.93, 1.08)
local pin = sine(sweep(423, 204, 90) * size) + lowpass(noise(), 1520) * 2.45
local line = bandpass(noise(), sweep(640, 3870, 15) * size, 1.63)
local roll = sine(sweep(35, 122, 22) * size) * 0.27 + 0.73
local unwind = env({ {0.005, 0.36}, {0.034, 1}, {0.029, 0.68}, {0.087, 0, 2} })
local twine = sine(sweep(368, 903, 19) * size)
return pin * decay(0.054, 2) * 0.17 + (lowpass(line, 5900) * roll * 0.43 + twine * 0.054) * unwind
