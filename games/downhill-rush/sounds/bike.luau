-- Downhill Rush: the bikes and their riders. Recordings in samples.lock
-- replace these patches by name; the patches are what plays without them.

-- Every tyre on screen as one bed: rolling, sliding, loose ground. The game
-- sets the parameters.
sound("roll", function()
  loop()
  local speed = param("speed", 0)
  local road = tyres(speed, param("slip", 0), param("contact", 1), param("loose", 0.6), param("soft", 0.2), param("wet", 0))
  return road * 0.5 * param("gain", 1) * adsr(0.08, 0.1, 1, 0.2)
end)

-- The freewheel when a rider stops pedalling: the hub's pawls click over the
-- ratchet, TEETH to a turn of the wheel, so it is a slow tick-tick at a
-- crawl and a zipping rattle at speed.
sound("freewheel", function()
  loop()
  local TEETH, ROUND = 18, 2.1 -- metres round the tyre
  local rate = clamp(param("speed", 6), 0.3, 25) * (TEETH / ROUND) * (1 + wander(2) * 0.012)
  -- Seconds since the last click, from a saw that wraps at each tooth. A
  -- greased pawl drops softly: the tap swells over a millisecond, no snap.
  local since = (saw(rate) * 0.5 + 0.5) / rate
  local tap = lowpass(noise(), 5200) * expr("s * 1400 * exp(1 - s * 1400)", { s = since })
  -- The pawls are not all alike, and the wheel is not quite true.
  local uneven = 0.75 + sine(rate * 0.5) * 0.14 + sine(rate / TEETH) * 0.12
  local pawl = bandpass(tap * uneven, 2600 * rand(0.94, 1.06), 1.4)
  local shell = bandpass(tap * uneven, 1150, 2.2) -- the hub shell, a hollow little tock
  return lowpass(pawl * 0.55 + shell * 0.9, 4200) * 0.8 * param("gain", 1) * adsr(0.06, 0.05, 1, 0.08)
end)

-- A bunny hop: the tyres let go and the frame springs up.
sound("hop", function()
  length(0.22)
  local air = bandpass(noise(), sweep(500 * rand(0.9, 1.1), 1900, 14), 1.2) * hump(0.2) * 0.5
  local spring = sine(sweep(150, 260, 20)) * expdecay(0.04) * 0.35
  return air + spring
end)

-- Wheels back on the ground. `hard` (0..1) adds the rattle of a rough one.
sound("land", function()
  length(0.4)
  local hard = param("hard", 0)
  local thud = sine(sweep(120 * rand(0.9, 1.1), 48, 28)) * expdecay(0.07) * 0.9
  local grit = lowpass(noise(), 900) * expdecay(0.05) * 0.5
  local rattle = modal(highpass(noise(), 1500) * expdecay(0.004), 620 * rand(0.9, 1.15), 1, { { 1, 0.12, 1 }, { 2.3, 0.08, 0.6 }, { 3.7, 0.05, 0.4 } }) * 0.02 * hard
  return thud + grit + rattle
end)

-- Off the bike: a body hits the dirt and the bike clatters after it.
sound("crash", function()
  length(1.1)
  local body = sine(sweep(105 * rand(0.9, 1.1), 42, 22)) * expdecay(0.09) * 1.0 + lowpass(noise(), 700) * expdecay(0.08) * 0.7
  local function clank(at, f, g)
    return after(at, modal(highpass(noise(), 1200) * expr("exp(-max(t - a, 0) * 500)", { a = at }), f, 1, { { 1, 0.16, 1 }, { 2.6, 0.1, 0.6 }, { 4.1, 0.06, 0.35 } }) * 0.02 * g)
  end
  local bike = clank(0.07, 540 * rand(0.85, 1.2), 1) + clank(0.26 * rand(0.8, 1.2), 760 * rand(0.85, 1.2), 0.7) + clank(0.5 * rand(0.8, 1.2), 430 * rand(0.85, 1.2), 0.45)
  local gravel = bandpass(noise(), 2400, 0.8) * decay(0.7, 2.5) * 0.18
  return body + bike + gravel
end)

-- A limb or a helmet meets the ground again.
sound("thud", function()
  length(0.25)
  return sine(sweep(95 * rand(0.85, 1.2), 45, 30)) * expdecay(0.06) * 0.8 + lowpass(noise(), 500) * expdecay(0.04) * 0.4
end)

-- The rider's opinion of all this.
sound("ouch", function()
  length(0.32)
  local f = sweep(190 * rand(0.8, 1.3), 120, 9)
  local voice = saw(f) * 0.6 + noise() * 0.08
  return (bandpass(voice, 760, 4) + bandpass(voice, 1180, 5) * 0.6) * hump(0.3) * 0.9
end)

-- Two riders bump bars.
sound("knock", function()
  length(0.2)
  local hit = highpass(noise(), 900) * expdecay(0.004)
  return modal(hit, 340 * rand(0.85, 1.2), 1, { { 1, 0.06, 1 }, { 2.2, 0.04, 0.5 } }) * 0.03 + sine(sweep(140, 70, 40)) * expdecay(0.03) * 0.5
end)

-- Brushing a rock or a trunk at speed.
sound("scrape", function()
  length(0.28)
  local rub = bandpass(noise(), 2100 * rand(0.8, 1.25), 1.5) * decay(0.25, 2) * 0.45
  local knock = sine(sweep(210, 120, 30)) * expdecay(0.03) * 0.4
  return rub + knock
end)

-- Into the stream.
sound("splash", function()
  length(0.6)
  local slap = lowpass(noise(), sweep(3200, 500, 7)) * expdecay(0.1) * 0.7
  local spray = highpass(noise(), 3000) * hump(0.5) * 0.14
  return slap + spray
end)

-- Back in the race.
sound("respawn", function()
  length(0.3)
  return sine(sweep(420, 880, 9)) * hump(0.26) * 0.3 + tri(sweep(840, 1760, 9)) * hump(0.26) * 0.1
end)
