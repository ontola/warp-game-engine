-- Street props struck by a car (breakables.module.luau). Each is a thump
-- of the bumper plus the material ringing or splintering. `db` scales with
-- the impact speed in the game.

-- Cast iron and sheet steel: a hydrant, bollard, meter, bin or chair.
sound("prop_metal", function()
  length(1.1)
  local thump = sine(sweep(120 * rand(0.85, 1.15), 48, 22)) * expdecay(0.09) * 0.8
  local strike = highpass(noise(), 900) * expdecay(0.004)
  local ring = modal(strike, 430 * rand(0.8, 1.25), 1, { { 1, 0.5, 1 }, { 2.32, 0.35, 0.7 }, { 3.9, 0.22, 0.45 }, { 5.4, 0.12, 0.3 } }) * 0.05
  local scrape = after(0.06, bandpass(noise(), 2600, 1.5) * expr("exp(-max(t - 0.06, 0) * 9)") * 0.12)
  return thump + ring + scrape
end)

-- A wooden crate or sawhorse plank: a dry crack and splinters.
sound("prop_wood", function()
  length(0.8)
  local thump = sine(sweep(160 * rand(0.85, 1.15), 70, 30)) * expdecay(0.06) * 0.7
  local crack = bandpass(noise(), 1400 * rand(0.8, 1.2), 1.2) * expdecay(0.03) * 0.9
  local body = modal(noise() * expdecay(0.003), 260 * rand(0.85, 1.2), 1, { { 1, 0.06, 1 }, { 2.7, 0.04, 0.5 } }) * 0.05
  local splinters = after(0.03, highpass(dust(90, 1), 2500) * expr("exp(-max(t - 0.03, 0) * 7)") * 0.35)
  return thump + crack + body + splinters
end)

-- Hollow plastic: a cone, a wheelie bin, a water barrier.
sound("prop_plastic", function()
  length(0.6)
  local f = 95 * rand(0.8, 1.3)
  local boom = sine(sweep(f * 1.8, f, 25)) * expdecay(0.07) * 0.9
  local shell = bandpass(noise(), 700 * rand(0.8, 1.2), 2) * expdecay(0.04) * 0.6
  local rattle = after(0.08, lowpass(dust(40, 1), 1800) * expr("exp(-max(t - 0.08, 0) * 10)") * 0.25)
  return boom + shell + rattle
end)

-- Cardboard: a soft papery whump.
sound("prop_card", function()
  length(0.45)
  local whump = lowpass(noise("pink"), 520) * expdecay(0.06) * 1.4
  local paper = bandpass(noise(), 2100, 0.8) * expdecay(0.05) * 0.25
  return whump + paper + sine(sweep(110, 55, 30)) * expdecay(0.05) * 0.5
end)

-- A hydrant sheared off its riser: the clank and a rushing jet that fades.
sound("hydrant_burst", function()
  length(9)
  local jet = (bandpass(noise(), 1500, 0.6) * 0.5 + lowpass(noise("pink"), 400) * 0.6)
    * expr("min(t * 12, 1) * exp(-t * 0.25)")
  local spatter = highpass(dust(220, 1), 3000) * expr("min(t * 6, 1) * exp(-t * 0.3)") * 0.2
  return (jet + spatter) * 0.5
end)
