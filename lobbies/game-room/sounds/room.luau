-- The Game Room's sound effects (src/sound.rs plays them, panned by x).
-- Short and soft: the room is where people talk.

-- A hop: a quick rising blip with a puff.
sound("jump", function()
  length(0.18)
  local blip = sine(sweep(320, 620, 18)) * expdecay(0.05) * 0.22
  local puff = bandpass(noise(), 900, 0.8) * expdecay(0.03) * 0.12
  return mix(blip, puff)
end)

-- Off a wall: a knock and a higher blip.
sound("walljump", function()
  length(0.22)
  local knock = (modal(lowpass(noise(), 1800) * expdecay(0.004), 210, 1, { { 1, 0.06, 1 }, { 2.3, 0.03, 0.4 } }) * 0.03) * 0.6
  local blip = sine(sweep(420, 820, 16)) * expdecay(0.05) * 0.18
  return mix(knock, blip)
end)

-- Feet on the floor; "hard" 0..1 from the fall speed.
sound("land", function()
  local hard = param("hard", 0.5)
  length(0.3)
  local thud = lowpass(noise("brown"), expr("220 + 380 * h", { h = hard })) * expdecay(0.06) * expr("0.2 + 0.45 * h", { h = hard })
  local scuff = bandpass(noise(), 1400, 0.7) * expdecay(0.025) * expr("0.08 + 0.15 * h", { h = hard })
  return mix(thud, scuff)
end)

-- Picking something up: a soft pluck.
sound("grab", function()
  length(0.2)
  return tri(sweep(500, 760, 25)) * expdecay(0.06) * 0.18
end)

-- Something thrown: an airy whoosh.
sound("throw", function()
  length(0.3)
  return bandpass(noise(), sweep(700, 1900, 6), 1.2) * hump(0.26) * 0.3
end)

-- Something put down.
sound("drop", function()
  length(0.2)
  return tri(sweep(520, 340, 20)) * expdecay(0.05) * 0.15
end)

-- A punch or kick that swings.
sound("punch", function()
  length(0.18)
  local swish = bandpass(noise(), sweep(1600, 600, 12), 1.0) * hump(0.12) * 0.25
  return swish
end)

-- Someone got hit: a padded thump with a slap on top.
sound("hit", function()
  length(0.3)
  local body = lowpass(noise("brown"), 300) * expdecay(0.08) * 0.45
  local slap = bandpass(noise(), 2200, 1.1) * expdecay(0.015) * 0.35
  local bonk = sine(sweep(260, 140, 14)) * expdecay(0.07) * 0.25
  return mix(body, slap, bonk)
end)

-- Blaster: a classic falling pew.
sound("blaster", function()
  length(0.22)
  local pew = lowpass(square(sweep(1400, 260, 14)), 3500) * expdecay(0.06) * 0.12
  local zing = sine(sweep(2600, 900, 18)) * expdecay(0.04) * 0.08
  return mix(pew, zing)
end)

-- Popcorn: a pop.
sound("popcorn", function()
  length(0.12)
  local pop = bandpass(noise(), expr("1500 * j", { j = rand(0.8, 1.3) }), 2.5) * expdecay(0.012) * 0.6
  local tick = sine(expr("700 * j", { j = rand(0.8, 1.3) })) * expdecay(0.02) * 0.12
  return mix(pop, tick)
end)

-- Minigun: one short round (played fast, so each round is quiet).
sound("minigun", function()
  length(0.08)
  local crack = bandpass(noise(), 2400, 1.2) * expdecay(0.01) * 0.3
  local body = lowpass(noise("brown"), 500) * expdecay(0.02) * 0.35
  return mix(crack, body)
end)

-- Bazooka: a deep launch with a hiss trailing off.
sound("bazooka", function()
  length(0.7)
  local thump = lowpass(noise("brown"), 250) * expdecay(0.1) * 0.5
  local hiss = bandpass(noise(), sweep(900, 2600, 3), 0.8) * decay(0.6, 2) * 0.25
  local tone = sine(sweep(110, 55, 6)) * expdecay(0.12) * 0.35
  return mix(thump, hiss, tone)
end)

-- Laser beam: a bright zap with a hum.
sound("laser", function()
  length(0.6)
  local zap = lowpass(saw(sweep(1800, 220, 6)), 4000) * expdecay(0.15) * 0.12
  local hum = sine(110) * hump(0.5) * 0.12 + sine(220.5) * hump(0.5) * 0.06
  local sizzle = highpass(noise(), 5000) * expdecay(0.1) * 0.06
  return mix(zap, hum, sizzle)
end)

-- Saber: a humming swing.
sound("slash", function()
  length(0.35)
  local swing = bandpass(noise(), sweep(800, 2400, 8), 2.0) * hump(0.3) * 0.25
  local hum = saw(sweep(140, 190, 6)) * hump(0.3) * 0.05
  return mix(swing, lowpass(hum, 900))
end)

-- Ball off a wall or the floor: a rubbery boing.
sound("bounce", function()
  length(0.25)
  return sine(sweep(240, 150, 12)) * expdecay(0.08) * 0.3 + lowpass(noise("brown"), 400) * expdecay(0.02) * 0.3
end)

-- A bomb: a deep boom, a crack and debris settling.
sound("boom", function()
  length(1.8)
  local crack = lowpass(noise(), 4000) * expdecay(0.03) * 0.8
  local boom = lowpass(noise("brown"), sweep(500, 90, 2.5)) * decay(1.4, 2.5) * 1.6
  local sub = sine(sweep(70, 38, 2)) * expdecay(0.35) * 0.7
  local debris = lowpass(dust(60, 1), 3000) * after(0.15, decay(1.2, 2)) * 0.25
  return mix(crack, boom, sub, debris) * 0.8
end)

-- Knocked out of the room: a falling whistle.
sound("ejected", function()
  length(0.8)
  return sine(sweep(1400, 300, 1.6)) * hump(0.75) * 0.12
end)

-- A player arrives in the room: a bright two-note chime with a shimmer.
sound("spawn", function()
  length(1.0)
  local a = sine(784) * expdecay(0.25) * 0.18
  local b = after(0.09, sine(1175) * expr("exp(-(t - 0.09) * 4)") * 0.16)
  local shimmer = highpass(noise(), 6000) * hump(0.5) * 0.04
  return mix(a, b, shimmer)
end)

-- A station used (TV, shelf, door, the code field): a warm confirm.
sound("confirm", function()
  length(0.5)
  local a = tri(523) * expdecay(0.1) * 0.18
  local b = after(0.07, tri(784) * expr("exp(-(t - 0.07) * 8)") * 0.18)
  return mix(a, b)
end)

-- A line at the bottom of the screen: a soft tick.
sound("toast", function()
  length(0.2)
  return sine(sweep(1400, 1100, 30)) * expdecay(0.03) * 0.18
end)
