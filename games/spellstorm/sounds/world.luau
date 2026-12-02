-- Spellstorm: the world (bus "world" for props, "ambience" for the bed).

-- A prop shattered: wood or stone breaking.
sound("prop_break", function()
  local size = param("size", 1)
  length(0.8)
  local crack = bandpass(noise(), 1800, 1.5) * expdecay(0.02) * 0.8
  local body = (modal(lowpass(noise(), 1200) * expdecay(0.01), expr("180 * j / s", { j = rand(0.85, 1.15), s = size }), 1, { { 1, 0.12, 1 }, { 2.4, 0.07, 0.6 }, { 4.1, 0.04, 0.4 } }) * 0.03) * 0.6
  local bits = lowpass(dust(120, 1), 3000) * decay(0.6, 2) * 0.5
  return mix(crack, body, bits) * 0.75
end)

-- A prop knocked but standing.
sound("prop_chip", function()
  length(0.25)
  local knock = (modal(lowpass(noise(), 2000) * expdecay(0.004), expr("260 * j", { j = rand(0.85, 1.15) }), 1, { { 1, 0.08, 1 }, { 2.6, 0.04, 0.5 } }) * 0.03)
  return knock * 0.5
end)

-- The bed under a level: eight seconds that fade in and out, retriggered
-- every six by the app so they overlap. Biome colour comes as params:
--   wind (outside), drip (caves), rumble (deep), fire (the pit),
--   chill (the keep), choir (chapel and catacombs).
sound("ambience", function()
  local wind = param("wind", 0.3)
  local drip = param("drip", 0)
  local rumble = param("rumble", 0.3)
  local fire = param("fire", 0)
  local chill = param("chill", 0)
  local choir = param("choir", 0)
  length(8)
  local env = expr("sin(pi * clamp(t / 8, 0, 1)) ^ 0.5")
  local gust = bandpass(noise("pink"), expr("500 + 350 * sin(t * 0.7) + 200 * sin(t * 1.9)"), 0.7) * expr("w * (0.5 + 0.5 * sin(t * 0.9 + 2))", { w = wind }) * 0.5
  local drips = bandpass(dust(expr("2.5 * d", { d = drip }), 1), expr("1800 * j", { j = rand(0.8, 1.3) }), 9) * 1.5
  local deep = lowpass(noise("brown"), 120) * expr("r", { r = rumble }) * 1.2
  local crackle = lowpass(dust(expr("30 * f", { f = fire }), 1), 4000) * 0.35 + lowpass(noise("brown"), 300) * expr("0.6 * f", { f = fire })
  local frost = highpass(noise(), 5000) * expr("c * (0.5 + 0.5 * sin(t * 0.5))", { c = chill }) * 0.12
  local voices = lowpass(sine(expr("147 + 2 * sin(t * 0.3)")) + sine(220) * 0.6 + sine(expr("294 + 3 * sin(t * 0.21)")) * 0.4, 800) * expr("h * (0.5 + 0.5 * sin(t * 0.4))", { h = choir }) * 0.08
  return mix(gust, drips, deep, crackle, frost, voices) * env * 0.5
end)
