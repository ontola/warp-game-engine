-- Downhill Rush: the screen. Not placed in the world.

sound("count", function()
  length(0.2)
  return (sine(660) + tri(1320) * 0.2) * env { { 0, 0 }, { 0.005, 1 }, { 0.12, 0.8 }, { 0.2, 0 } } * 0.3
end)

sound("go", function()
  length(0.7)
  local horn = lowpass(saw(440) + saw(554) + saw(659) * 0.7, 3200) * 0.2
  return horn * env { { 0, 0 }, { 0.01, 1 }, { 0.5, 0.9 }, { 0.7, 0 } }
end)

-- A life gone.
sound("life", function()
  length(0.4)
  return tri(sweep(620, 240, 7)) * hump(0.38) * 0.4
end)

-- Out of the round: three notes down the stairs.
sound("out", function()
  length(1.0)
  local function note(at, f)
    return after(at, lowpass(saw(f) + saw(f * 1.006), 1600) * expr("exp(-max(t - a, 0) * 5)", { a = at }) * 0.2)
  end
  return note(0, 392) + note(0.22, 349) + note(0.44, 277)
end)

-- Somebody dropped off the back of the screen.
sound("poof", function()
  length(0.35)
  return bandpass(noise(), sweep(1800, 500, 9), 1) * hump(0.3) * 0.5
end)

sound("join", function()
  length(0.3)
  return sine(880) * expdecay(0.05) * 0.3 + after(0.09, sine(1320) * expr("exp(-max(t - 0.09, 0) * 16)") * 0.3)
end)

-- Round won.
sound("win", function()
  length(1.6)
  local function note(at, f, len)
    local v = square(f) * 0.5 + tri(f * 2) * 0.3
    return after(at, lowpass(v, 3800) * expr("exp(-max(t - a, 0) * k)", { a = at, k = len }) * 0.16)
  end
  return note(0, 523, 9) + note(0.13, 659, 9) + note(0.26, 784, 9) + note(0.42, 1047, 2.6) + note(0.42, 784, 2.6) * 0.6
end)

-- The whole match won.
sound("match", function()
  length(3.0)
  local function note(at, f, len)
    local v = square(f) * 0.5 + tri(f * 2) * 0.3 + saw(f * 0.5) * 0.25
    return after(at, lowpass(v, 3600) * expr("exp(-max(t - a, 0) * k)", { a = at, k = len }) * 0.14)
  end
  return note(0, 523, 8) + note(0.16, 523, 8) + note(0.32, 523, 8) + note(0.5, 698, 4) + note(0.9, 659, 7) + note(1.1, 784, 7)
    + note(1.32, 1047, 1.6) + note(1.32, 784, 1.6) * 0.7 + note(1.32, 659, 1.6) * 0.6
end)
