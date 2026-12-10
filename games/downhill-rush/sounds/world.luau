-- Downhill Rush: everything else on the mountain.

-- A car on the road, heard as it comes past. `gain` fades it in and out.
sound("car", function()
  loop()
  local hum = lowpass(saw(72 + wander(1.5) * 4) + saw(108) * 0.5, 420) * 0.5
  local road = lowpass(noise("pink"), 1100) * 0.35
  return (hum + road) * param("gain", 1) * adsr(0.25, 0.1, 1, 0.4)
end)

sound("horn", function()
  length(0.55)
  local tone = square(415) * 0.5 + square(523) * 0.5
  return lowpass(tone, 2600) * env { { 0, 0 }, { 0.02, 1 }, { 0.45, 1 }, { 0.55, 0 } } * 0.35
end)

-- A rider meets a bonnet.
sound("car_hit", function()
  length(0.9)
  local thump = sine(sweep(130, 45, 20)) * expdecay(0.1) + lowpass(noise(), 900) * expdecay(0.06) * 0.8
  local panel = modal(noise() * expdecay(0.005), 210, 1, { { 1, 0.2, 1 }, { 1.7, 0.14, 0.6 }, { 2.9, 0.1, 0.4 } }) * 0.03
  local glass = after(0.05, highpass(dust(60, 1), 5000) * expr("exp(-max(t - 0.05, 0) * 6)") * 0.25)
  return thump + panel + glass
end)

-- A bear has seen you.
sound("bear", function()
  length(1.3)
  local f = 68 * rand(0.9, 1.1) + wander(5) * 9
  local throat = saw(f) * (0.6 + lowpass(noise(), 40) * 6)
  return (lowpass(throat, 520) + bandpass(throat, 900, 3) * 0.4) * hump(1.25) * 0.9
end)

sound("bear_hit", function()
  length(0.9)
  local f = sweep(110, 70, 3) + wander(7) * 12
  local throat = saw(f) * (0.6 + lowpass(noise(), 55) * 7)
  local swipe = bandpass(noise(), sweep(900, 2600, 18), 1) * hump(0.16) * 0.5
  return lowpass(throat, 800) * hump(0.85) + swipe + sine(sweep(120, 50, 22)) * expdecay(0.09) * 0.8
end)

-- Something woolly, antlered or long-eared bolts.
sound("sheep", function()
  length(0.7)
  local f = 410 * rand(0.85, 1.15) * (1 + lfo("sine", 11, 0.05))
  local v = saw(f) * (0.75 + lfo("sine", 11, 0.25))
  return (bandpass(v, 1250, 3) + bandpass(v, 2500, 4) * 0.4) * hump(0.65) * 0.5
end)

sound("deer", function()
  length(0.45)
  local snort = bandpass(noise(), 1500, 1.2) * hump(0.14) * 0.5
  local hooves = lowpass(dust(26, 1), 600) * decay(0.45, 1.2) * 1.2
  return snort + hooves
end)

sound("hare", function()
  length(0.34)
  local function thump(at)
    return after(at, sine(sweep(170, 80, 40)) * expr("exp(-max(t - a, 0) * 60)", { a = at }))
  end
  return (thump(0) + thump(0.11) * 0.8 + thump(0.21) * 0.6) * 0.5 + bandpass(noise(), 2600, 2) * hump(0.3) * 0.08
end)

-- A hiker hears you coming.
sound("hiker", function()
  length(0.34)
  local f = sweep(230 * rand(0.8, 1.3), 300, 4)
  local voice = saw(f) * 0.6 + noise() * 0.05
  return (bandpass(voice, 820, 4) + bandpass(voice, 1900, 5) * 0.5) * hump(0.3) * 0.7
end)

-- And one that did not get out of the way.
sound("hiker_hit", function()
  length(0.5)
  local f = sweep(210 * rand(0.8, 1.2), 110, 7)
  local voice = saw(f) * 0.6 + noise() * 0.1
  local oof = (bandpass(voice, 560, 4) + bandpass(voice, 1000, 5) * 0.5) * hump(0.4) * 0.8
  return oof + sine(sweep(100, 45, 25)) * expdecay(0.07) * 0.9
end)

-- The start gate drops.
sound("gate", function()
  length(0.5)
  local wood = modal(noise() * expdecay(0.003), 260, 1, { { 1, 0.05, 1 }, { 2.4, 0.03, 0.6 }, { 4.2, 0.02, 0.3 } }) * 0.04
  return wood + sine(sweep(90, 45, 18)) * expdecay(0.1) * 0.7
end)

-- Somebody at the finish brought a cowbell.
sound("cowbell", function()
  length(1.2)
  local function ring(at, g)
    return after(at, modal(noise() * expr("exp(-max(t - a, 0) * 700)", { a = at }), 545 * rand(0.98, 1.02), 1, { { 1, 0.22, 1 }, { 1.48, 0.2, 0.8 }, { 2.9, 0.08, 0.3 } }) * 0.02 * g)
  end
  return ring(0, 1) + ring(0.19, 0.8) + ring(0.41, 1) + ring(0.58, 0.7)
end)

-- The mountain's own voice: wind, with birds where there are any and
-- cicadas where it is hot. One bed; the game sets the mix per landscape.
sound("ambience", function()
  loop()
  local wind = bandpass(noise("pink"), 420 + wander(0.25) * 220, 0.7) * (0.5 + wander(0.4) * 0.3) * param("wind", 0.6)
  local whistle = bandpass(noise(), 1900 + wander(0.3) * 500, 6) * clamp(wander(0.5) * 2 - 0.6, 0, 1) * 0.12 * param("whistle", 0)
  local bird = sine(2900 + wander(9) * 700 + lfo("sine", 27, 280)) * clamp(wander(1.1) * 5 - 3.2, 0, 1) * 0.1
  local bird2 = sine(4100 + wander(13) * 500 + lfo("sine", 19, 350)) * clamp(wander(0.7) * 5 - 3.4, 0, 1) * 0.07
  local cicada = bandpass(noise(), 4600, 5) * (0.5 + square(46) * 0.5) * (0.6 + wander(0.3) * 0.4) * 0.1 * param("cicadas", 0)
  return (wind * 0.5 + whistle + (bird + bird2) * param("birds", 1) + cicada) * param("gain", 1) * adsr(0.6, 0.1, 1, 0.6)
end)

-- Rain on the trail: a steady hiss with a soft patter under it.
sound("rain", function()
  loop()
  local hiss = bandpass(noise(), 5200 + wander(0.2) * 600, 0.6) * (0.75 + wander(0.6) * 0.25)
  local patter = bandpass(noise("pink"), 950, 0.8) * (0.6 + wander(3) * 0.4)
  return (hiss * 0.3 + patter * 0.25) * param("gain", 1) * adsr(0.8, 0.1, 1, 0.8)
end)
