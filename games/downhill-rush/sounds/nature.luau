-- Downhill Rush: the living mountain. Birds and other animals call one at a
-- time from somewhere around the riders (lib/nature.module.luau picks who and
-- when); the brook and the leaves are beds. The songs follow what each bird
-- really sings: its pitch range, tempo and phrase.

-- An envelope through { time, level } points in seconds from the start of the
-- sound (`env` itself counts each from the one before).
local function line(points)
  local steps, before = {}, 0
  for _, p in points do
    table.insert(steps, { p[1] - before, p[2] })
    before = p[1]
  end
  return env(steps)
end

-- A phrase as one whistling voice: notes { start, length, from Hz, to Hz,
-- level }, seconds, with a soft start and end to each.
local function phrase(notes)
  local pitch, level = { { 0, notes[1][3] } }, { { 0, 0 } }
  for _, n in notes do
    local at, len, f0, f1, g = n[1], n[2], n[3], n[4], n[5] or 1
    local soft = math.min(0.012, len * 0.3)
    table.insert(pitch, { at + 0.0005, f0 })
    table.insert(pitch, { at + len, f1 })
    table.insert(level, { at + 0.0005, 0 })
    table.insert(level, { at + soft, g })
    table.insert(level, { at + len - soft, g * 0.7 })
    table.insert(level, { at + len, 0 })
  end
  return line(pitch), line(level)
end

local function whistle(notes, breath)
  local f, a = phrase(notes)
  f = f * rand(0.96, 1.04)
  -- A little second harmonic and breath, or it is a test tone.
  return (sine(f) + sine(f * 2) * 0.07 + bandpass(noise(), f, 12) * (breath or 0.25) * 0.15) * a * 0.4
end

-- Chaffinch: a rattling run downhill, faster and faster, and a flourish.
sound("bird_chaffinch", function()
  length(2.6)
  local notes, at, gap = {}, 0.02, 0.17
  for i = 1, 12 do
    local f = 5000 - i * 180
    table.insert(notes, { at, gap * 0.62, f, f - 1300, 0.5 + i * 0.03 })
    at += gap
    gap *= 0.925
  end
  table.insert(notes, { at + 0.02, 0.09, 2600, 4400, 0.9 })
  table.insert(notes, { at + 0.13, 0.16, 4900, 2500, 1 })
  return whistle(notes, 0.2)
end)

-- Great tit: tea-cher, tea-cher, tea-cher.
sound("bird_tit", function()
  length(2.0)
  local notes = {}
  for i = 0, 4 do
    local at = 0.02 + i * 0.34
    table.insert(notes, { at, 0.11, 5300, 5150, 0.8 })
    table.insert(notes, { at + 0.15, 0.13, 3750, 3650, 1 })
  end
  return whistle(notes, 0.15)
end)

-- Blackbird: slow, low and fluty, with a scratchy end.
sound("bird_blackbird", function()
  length(3.0)
  return whistle({
    { 0.02, 0.24, 1950, 2250, 0.9 }, { 0.3, 0.2, 2600, 2150, 1 }, { 0.55, 0.32, 1750, 1900, 1 },
    { 0.95, 0.14, 2350, 2900, 0.9 }, { 1.13, 0.3, 2500, 1850, 1 }, { 1.52, 0.05, 5200, 6300, 0.35 },
    { 1.59, 0.05, 6100, 4700, 0.35 }, { 1.67, 0.06, 5400, 6600, 0.3 }, { 1.76, 0.08, 6000, 4300, 0.25 },
  }, 0.3)
end)

-- Robin: thin silver runs that change direction all the time.
sound("bird_robin", function()
  length(2.6)
  return whistle({
    { 0.02, 0.18, 6100, 5700, 0.6 }, { 0.24, 0.07, 4300, 5600, 0.8 }, { 0.33, 0.07, 5500, 4000, 0.8 }, { 0.42, 0.07, 4200, 5400, 0.8 },
    { 0.55, 0.3, 3300, 2900, 1 }, { 0.92, 0.05, 6400, 5200, 0.6 }, { 0.99, 0.05, 6300, 5100, 0.6 }, { 1.06, 0.05, 6100, 4900, 0.6 },
    { 1.13, 0.05, 5900, 4700, 0.55 }, { 1.24, 0.34, 2700, 3500, 0.9 }, { 1.64, 0.2, 5000, 3600, 0.5 },
  }, 0.2)
end)

-- Cuckoo, far off: a falling third.
sound("bird_cuckoo", function()
  length(3.4)
  local notes = {}
  for i = 0, 2 do
    local at = 0.02 + i * 1.1
    table.insert(notes, { at, 0.17, 690, 670, 0.9 })
    table.insert(notes, { at + 0.32, 0.27, 552, 540, 1 })
  end
  return whistle(notes, 0.5)
end)

-- A woodpecker drums on a dead trunk: fifteen blows in under a second.
sound("woodpecker", function()
  length(1.1)
  local level, at, gap = { { 0, 0 } }, 0.01, 0.052
  for i = 1, 15 do
    local g = math.sin(math.pi * (i + 2) / 19)
    table.insert(level, { at, 0 })
    table.insert(level, { at + 0.0008, g })
    table.insert(level, { at + 0.005, 0 })
    at += gap
    gap *= 0.975
  end
  return modal(noise() * line(level), 820 * rand(0.85, 1.15), 1, { { 1, 0.035, 1 }, { 1.9, 0.025, 0.6 }, { 3.3, 0.012, 0.35 } }) * 0.06
end)

-- A buzzard circling: one long falling mew.
sound("buzzard", function()
  length(1.6)
  local f, a = phrase({ { 0.02, 0.18, 2100, 2750, 0.8 }, { 0.2, 0.95, 2700, 1650, 1 } })
  local v = saw(f * rand(0.95, 1.05) * (1 + wander(30) * 0.012))
  return (bandpass(v, f, 5) + bandpass(v, f * 2, 6) * 0.35 + bandpass(noise(), f, 6) * 0.1) * a * 0.18
end)

-- A raven, deep and rough.
sound("raven", function()
  length(1.5)
  local f = 210 * rand(0.92, 1.08)
  local a = line({ { 0, 0 }, { 0.03, 1 }, { 0.26, 0.8 }, { 0.33, 0 }, { 0.62, 0 }, { 0.65, 1 }, { 0.9, 0.8 }, { 0.98, 0 } })
  local v = saw(f + wander(40) * 26) + noise() * 0.35
  return (bandpass(v, 1150, 4) + bandpass(v, 1750, 5) * 0.7 + bandpass(v, 620, 3) * 0.5) * a * 0.35
end)

-- A marmot's alarm whistle.
sound("marmot", function()
  length(1.4)
  local notes = {}
  for i = 0, 2 do table.insert(notes, { 0.02 + i * 0.36, 0.17, 2550, 2950, 1 - i * 0.15 }) end
  return whistle(notes, 0.35)
end)

-- A mourning dove in the desert: one rise and three falls.
sound("dove", function()
  length(3.2)
  return whistle({ { 0.02, 0.25, 480, 520, 0.6 }, { 0.3, 0.35, 700, 560, 1 }, { 1.0, 0.42, 500, 470, 0.9 }, { 1.65, 0.42, 500, 470, 0.85 }, { 2.3, 0.45, 500, 465, 0.75 } }, 0.6)
end)

-- A cactus wren: a dry engine that will not start.
sound("wren", function()
  length(1.9)
  local level = { { 0, 0 } }
  for i = 0, 13 do
    local at, g = 0.02 + i * 0.115, 0.5 + 0.5 * math.min(1, i / 5)
    table.insert(level, { at, 0 })
    table.insert(level, { at + 0.015, g })
    table.insert(level, { at + 0.075, 0 })
  end
  local v = saw(340 * rand(0.92, 1.08)) + noise() * 0.5
  return (bandpass(v, 2000, 3) + bandpass(v, 3100, 5) * 0.5) * line(level) * 0.35
end)

-- An owl when the light goes.
sound("owl", function()
  length(2.8)
  return whistle({ { 0.02, 0.45, 760, 820, 0.9 }, { 1.05, 0.12, 700, 690, 0.4 }, { 1.3, 0.95, 830, 720, 1 } }, 0.5) * (1 + lfo("sine", 14, 0.18))
end)

-- Leaves and needles in the wind: many small rustles that swell together.
sound("leaves", function()
  loop()
  local gust = clamp(0.45 + wander(0.17) * 0.45 + wander(0.6) * 0.2, 0.08, 1)
  local rush = bandpass(noise("pink"), 1500 + gust * 1500, 0.5) * gust
  local fine = highpass(noise(), 4200) * gust * gust * 0.16
  return (rush * 0.8 + fine) * param("gain", 1) * adsr(1.2, 0.1, 1, 1.0)
end)

-- Water over stones: a soft rush, and bubbles that each ring at a pitch of
-- their own.
sound("brook", function()
  loop()
  local rush = bandpass(noise("pink"), 900 + wander(1.1) * 160, 0.6) * (0.75 + wander(2.3) * 0.25)
  local fizz = highpass(noise(), 3600) * (0.5 + wander(3.1) * 0.3) * 0.05
  local function bubbles(rate, lo, hi)
    local drop = dust(rate, 1)
    local f = lo + hold(noise() * 0.5 + 0.5, drop) * (hi - lo)
    return bandpass(drop, f, 22) * 3
  end
  return (rush * 0.45 + fizz + bubbles(14, 420, 900) + bubbles(22, 800, 1700) * 0.7 + bubbles(16, 1500, 2900) * 0.45) * 0.5 * param("gain", 1) * adsr(0.6, 0.1, 1, 0.6)
end)
