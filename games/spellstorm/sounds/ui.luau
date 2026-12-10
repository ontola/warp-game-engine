-- Spellstorm: the screen (bus "ui" in mix.json). Not placed in the world.

-- A big banner over the screen: a low gong with a bright edge.
sound("banner", function()
  length(2.0)
  local strike = lowpass(noise(), 1500) * expdecay(0.01)
  local gong = (modal(strike, 98, 1, { { 1, 1.6, 1 }, { 2.01, 1.1, 0.5 }, { 2.76, 0.8, 0.35 }, { 5.4, 0.4, 0.15 } }) * 0.03)
  return gong * 0.15
end)

-- A new spell form in the grimoire: a page turn and a sparkle.
sound("tome", function()
  length(1.0)
  local page = bandpass(noise(), sweep(1200, 3500, 8), 0.9) * hump(0.2) * 0.4
  local s1 = after(0.15, sine(1047) * expr("exp(-(t - 0.15) * 5)") * 0.25)
  local s2 = after(0.25, sine(1568) * expr("exp(-(t - 0.25) * 5)") * 0.2)
  return mix(page, s1, s2) * 1.6
end)

-- A line at the bottom of the screen: a soft tick.
sound("toast", function()
  length(0.2)
  return sine(sweep(1400, 1100, 30)) * expdecay(0.03) * 0.25
end)

-- A level begins: a deep swell and a bell.
sound("level_start", function()
  length(3.0)
  local swell = lowpass(saw(55) + saw(55.4) + saw(82.5) * 0.5, sweep(200, 1200, 1.5)) * hump(2.4) * 0.15
  local bell = after(1.0, (modal(lowpass(noise(), 2000) * expr("step(1, t) * exp(-max(t - 1, 0) * 300)"), 392, 1, { { 1, 1.2, 1 }, { 2.4, 0.7, 0.4 }, { 3.9, 0.4, 0.2 } }) * 0.03) * 0.4)
  return mix(swell, bell) * 0.7
end)

-- Everyone fell: a long low minor chord, fading.
sound("you_died", function()
  length(4.0)
  local env = expr("min(1, t * 3) * exp(-t * 0.7)")
  local chord = lowpass(saw(55) + saw(65.4) * 0.8 + saw(82.4) * 0.6 + saw(110.2) * 0.4, 700) * env * 0.18
  local toll = (modal(lowpass(noise(), 1000) * expdecay(0.01), 73, 1, { { 1, 2.5, 1 }, { 2.03, 1.5, 0.4 } }) * 0.03) * 0.4
  return mix(chord, toll) * 0.8
end)

-- The run won: a bright rising fanfare.
sound("victory", function()
  length(3.0)
  local function note(at, f, len)
    return after(at, (saw(f) * 0.5 + sine(f * 2) * 0.5) * expr("exp(-(t - a) * l)", { a = at, l = len }))
  end
  local line = lowpass(mix(note(0, 392, 4), note(0.18, 523, 4), note(0.36, 659, 4), note(0.54, 784, 1.2)), 3500)
  return line * 0.8
end)

-- Something new unlocked (element, spell); live it is a glockenspiel jingle.
sound("unlock", function()
  length(0.8)
  return sine(1568) * expdecay(0.2) * 0.3
end)

-- A tome taken (offline/CI stand-in; live it is a harp and glockenspiel flourish).
sound("relic", function()
  length(1.2)
  local a = sine(1568) * expdecay(0.3) * 0.25
  local b = after(0.12, sine(2093) * expr("exp(-(t - 0.12) * 3)") * 0.25)
  local c = after(0.24, sine(2637) * expr("exp(-(t - 0.24) * 3)") * 0.25)
  return mix(a, b, c)
end)
