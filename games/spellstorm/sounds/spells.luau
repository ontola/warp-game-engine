-- Spellstorm: what spells do when they land (bus "spells" in mix.json).
-- Element sounds take the element's timbre (tone, bright, grit, wet, airy)
-- from app/src/sound.rs, like player.luau. `size` scales the hit.

local function timbre()
  return param("tone", 700), param("bright", 0.5), param("grit", 0.1), param("wet", 0), param("airy", 0.3)
end

-- A bolt ending on a monster, a wall or the floor: a short element splash.
sound("impact", function()
  local tone, bright, grit, wet, airy = timbre()
  local size = param("size", 1)
  length(0.3)
  local knock = sine(sweep(expr("f * 1.4", { f = tone }), expr("f * 0.6", { f = tone }), 40)) * expdecay(0.03) * 0.6
  local splash = bandpass(noise(), expr("700 + 4000 * b", { b = bright }), 1.2) * expdecay(0.05) * expr("0.3 + 0.4 * a", { a = airy })
  local crackle = dust(expr("200 + 1500 * g", { g = grit }), 1) * decay(0.2, 2) * expr("0.7 * g", { g = grit })
  local blip = sine(expr("f * (2 + sin(t * 90))", { f = tone })) * decay(0.15, 2) * expr("0.3 * w", { w = wet })
  return expr("tanh(x * (0.7 + 0.3 * s))", { x = mix(knock, splash, crackle, blip), s = size }) * 0.75
end)

-- A fireball's blast: a low thump, a roar of noise and a crackling tail.
sound("boom", function()
  local size = param("size", 1)
  length(1.6)
  local thump = sine(sweep(110, 38, 9)) * expdecay(0.18) * 0.9
  local roar = lowpass(noise("brown"), sweep(4000, 300, 3)) * decay(1.2, 2.2) * 0.8
  local crackle = dust(400, 1) * decay(1.4, 2) * 0.35
  return expr("tanh(x * 1.2 * s)", { x = mix(thump, roar, crackle), s = size }) * 0.8
end)

-- A nova's shockwave: a wide whump with the element's colour on top.
sound("nova", function()
  local tone, bright, grit, wet, airy = timbre()
  length(1.1)
  local whump = sine(sweep(140, 45, 7)) * expdecay(0.2) * 0.7
  local wave = bandpass(noise("pink"), sweep(expr("800 + 3000 * b", { b = bright }), 250, 4), 0.8) * decay(0.9, 1.6) * 0.6
  local crackle = dust(expr("100 + 900 * g", { g = grit }), 1) * decay(0.8, 2) * expr("0.6 * g", { g = grit })
  local shimmer = sine(expr("f * 2", { f = tone })) * decay(0.7, 2) * expr("0.15 + 0.2 * b", { b = bright })
  return mix(whump, wave, crackle, shimmer) * 0.8
end)

-- A thunderbolt out of the sky: a crack, then rolling thunder.
sound("thunder", function()
  length(2.4)
  local crack = highpass(noise(), 1800) * expdecay(0.025) * 0.9
  local snap = dust(3000, 1) * expdecay(0.06) * 0.5
  local roll = lowpass(noise("brown"), 500) * expr("(0.4 + 0.6 * abs(sin(t * 7.0 + 1.3 * sin(t * 2.1)))) * exp(-t * 1.6)") * 1.1
  return mix(crack, snap, roll) * 0.3
end)

-- An arc of lightning between two points: an electric buzz with sparks.
sound("zap", function()
  length(0.35)
  local buzz = bandpass(saw(expr("120 * j", { j = rand(0.9, 1.1) })), 2200, 1.5) * decay(0.3, 1.5) * 0.6
  local sparks = highpass(dust(2500, 1), 3000) * decay(0.25, 2) * 0.5
  return mix(buzz, sparks) * 0.75
end)

-- A thrown spell landing (a boulder, a lava bomb, a mud ball).
sound("land", function()
  local tone, bright, grit, wet = timbre()
  local size = param("size", 1)
  length(0.9)
  local thud = sine(sweep(120, 45, 14)) * expdecay(0.12) * 0.9
  local debris = lowpass(dust(expr("200 + 600 * g", { g = grit }), 1), expr("800 + 3000 * b", { b = bright })) * decay(0.6, 2) * 0.5
  local slop = bandpass(noise(), sweep(900, 250, 10), 2) * decay(0.4, 2) * expr("0.6 * w", { w = wet })
  return expr("tanh(x * s)", { x = mix(thud, debris, slop), s = size }) * 0.8
end)

-- A glob of liquid hitting the floor.
sound("splat", function()
  local tone = timbre()
  length(0.4)
  local plop = sine(sweep(expr("f * 1.2", { f = tone }), expr("f * 0.4", { f = tone }), 25)) * expdecay(0.05) * 0.5
  local wet = bandpass(noise(), sweep(2500, 600, 15), 1.5) * decay(0.3, 2) * 0.5
  return mix(plop, wet) * 0.7
end)

-- Stone or ice spikes out of the floor.
sound("spikes", function()
  local tone, bright = timbre()
  length(0.7)
  local grind = bandpass(noise("pink"), sweep(300, expr("1200 + 2500 * b", { b = bright }), 6), 1.5) * hump(0.25) * 0.7
  local hit = (modal(highpass(noise(), 1000) * expdecay(0.004), expr("400 + 1200 * b", { b = bright }), 1, { { 1, 0.15, 1 }, { 2.3, 0.08, 0.5 } }) * 0.03) * 0.35
  return mix(grind, hit) * 0.75
end)

-- A spray (flamethrower) running; live it is a looped recording.
sound("spray", function()
  length(1.0)
  return lowpass(noise("brown"), 900) * 0.4
end)
