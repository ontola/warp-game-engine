-- Two little syllables, the second curling up like a question. Paper lips flap.
length(0.35)
local pitch = rand(0.963, 1.037)
local f = env({ {0.003, 247}, {0.039, 334}, {0.072, 223}, {0.053, 275},
    {0.082, 409}, {0.086, 367} }) * pitch
local mouth = env({ {0.016, 620}, {0.055, 1120}, {0.066, 550},
    {0.074, 780}, {0.125, 1190} })
local buzz = saw(f)
local voice = tri(f) * 0.115 + bandpass(buzz, mouth, 2.1) * 0.148
    + bandpass(buzz, 1790, 2.3) * 0.067
local words = env({ {0.018, 0.88}, {0.042, 0.74}, {0.054, 0}, {0.027, 0},
    {0.024, 1}, {0.081, 0.74}, {0.099, 0} })
local lips = env({ {0.008, 1}, {0.054, 0, 2}, {0.066, 0}, {0.011, 0.86}, {0.092, 0, 2} })
return voice * words + bandpass(noise(), mouth * 2.6, 1.2) * lips * 0.21
