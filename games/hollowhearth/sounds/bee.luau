-- A soft button tap with a two-note, rising paper-kazoo buzz as the bee rebounds.
length(.24)
local pitch = rand(.972, 1.025)
local buzz = env({{.012,187}, {.049,228}, {.015,185}, {.068,334}, {.091,310}}) * pitch
local hum = tri(buzz) * .168 + bandpass(saw(buzz), 1030, 1.84) * .115
local lift = env({{.013,1}, {.049,.48}, {.025,.71}, {.15,0,2}})
local tap = sine(sweep(812, 255, 54)) * .16 + bandpass(noise(), 1900, 1.3) * .36
return tap * hump(.048) + hum * lift
