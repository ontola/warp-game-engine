-- Three facets roll past in quick succession, ending on a softer flat.
length(0.268)
local pitch = rand(0.87, 1.14)
local roll = env({ {0.008, 1}, {0.051, 0.16}, {0.013, 0.83}, {0.057, 0.12}, {0.014, 0.67}, {0.121, 0} })
local flats = lowpass(noise(), 640 * pitch)
local fold = bandpass(noise(), sweep(925, 2320, 14) * pitch, 1.05)
local flicks = bandpass(dust(364, 1), 3050, 1.3)
local scrape = env({ {0.042, 0.85}, {0.028, 0.26}, {0.037, 1}, {0.03, 0.15}, {0.041, 0.74}, {0.084, 0} })
return flats * roll * 0.92 + lowpass(fold * 0.42 + flicks * 0.82, 5300) * scrape
