-- A goose honk: a nasal reed (saw through two vowel bands) that bends up
-- and drops, with a breathy edge. Two quick honks.
length(0.42)
local size = rand(0.94, 1.08)
local function honk(at, dur)
  local pitch = sweep(330, 290, 8) * size
  local reed = saw(pitch) + lowpass(noise(), 2000) * 0.5
  local nasal = bandpass(reed, 1050 * size, 2.2) * 1.4 + bandpass(reed, 2500 * size, 3) * 0.6
  local e = env({ {at, 0}, {0.015, 1}, {dur * 0.6, 0.8}, {dur * 0.4, 0, 2} })
  return nasal * e
end
return (honk(0, 0.16) + honk(0.2, 0.2)) * 0.35
