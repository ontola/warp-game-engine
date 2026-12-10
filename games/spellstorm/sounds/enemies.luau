-- Spellstorm: monsters (bus "enemies" in mix.json). Enemy bullets take the
-- element timbre too; `size` is how big the monster is (1 normal, 2+ boss).

local function timbre()
  return param("tone", 700), param("bright", 0.5), param("grit", 0.1), param("wet", 0), param("airy", 0.3)
end

-- A monster's bullet: a lower, rounder pew than the wizards' bolts, so the
-- ear tells them apart.
sound("enemy_shot", function()
  local tone, bright, grit, wet = timbre()
  length(0.25)
  local f = expr("clamp(f * 0.7, 90, 900)", { f = tone })
  local pew = tri(sweep(expr("f * 2", { f = f }), f, 20)) * expdecay(0.06) * 0.55
  local hiss = bandpass(noise(), expr("500 + 1500 * b", { b = bright }), 1) * expdecay(0.04) * 0.2
  local fizz = dust(expr("50 + 500 * g", { g = grit }), 1) * decay(0.18, 2) * expr("0.4 * g", { g = grit })
  return mix(pew, hiss, fizz) * 0.8
end)

-- A claw or a bite: a heavy whoosh and a meaty hit.
sound("monster_melee", function()
  local size = param("size", 1)
  length(0.4)
  local whoosh = bandpass(noise("pink"), sweep(400, 1500, 10), 1) * hump(0.18) * 0.6
  local hit = after(0.14, lowpass(noise(), 700) * expr("exp(-(t - 0.14) * 30)") * 0.8)
  local growl = saw(expr("70 / s * (1 + 0.1 * sin(t * 40))", { s = size })) * hump(0.3) * 0.15
  return mix(whoosh, lowpass(hit, 1500), lowpass(growl, 600)) * 2.4
end)

-- A ground slam: a low boom and grit.
sound("slam", function()
  local size = param("size", 1)
  length(1.0)
  local boom = sine(sweep(expr("90 / s", { s = size }), 32, 10)) * expdecay(0.22) * 0.9
  local grit = lowpass(dust(500, 1), 2500) * decay(0.7, 2) * 0.4
  local dust_ = lowpass(noise("brown"), 600) * decay(0.8, 2) * 0.6
  return expr("tanh(x * 1.3)", { x = mix(boom, grit, dust_) }) * 0.8
end)

-- A boss's slam: the same, bigger and longer.
sound("boss_slam", function()
  length(1.8)
  local boom = sine(sweep(70, 26, 6)) * expdecay(0.4)
  local crack = highpass(noise(), 1500) * expdecay(0.03) * 0.5
  local rumble = lowpass(noise("brown"), 300) * decay(1.6, 1.8) * 0.9
  local debris = lowpass(dust(300, 1), 2000) * decay(1.4, 2) * 0.35
  return expr("tanh(x * 1.4)", { x = mix(boom, crack, rumble, debris) }) * 0.85
end)

-- A charge: a rising rush of air and stomps.
sound("monster_dash", function()
  local size = param("size", 1)
  length(0.7)
  local rush = bandpass(noise("pink"), sweep(300, 1400, 3), 0.8) * hump(0.6) * 0.7
  local stomps = lowpass(dust(expr("12 / s", { s = size }), 1), 300) * hump(0.6) * 1.2
  return mix(rush, stomps) * 1.5
end)

-- A lobbed glob leaving a monster: a wet throw.
sound("lob", function()
  local tone = timbre()
  length(0.4)
  local throw_ = bandpass(noise(), sweep(500, 1600, 12), 1.2) * hump(0.25) * 0.5
  local gloop = sine(sweep(expr("f * 0.5", { f = tone }), expr("f", { f = tone }), 15)) * hump(0.2) * 0.35
  return mix(throw_, gloop) * 0.8
end)

-- A boss winding up its next pattern: a growing, threatening drone. Every
-- big attack is telegraphed by ear as well as by eye.
sound("boss_wind", function()
  length(1.4)
  local drone = lowpass(saw(sweep(55, 82, 2)) + saw(sweep(55.5, 83, 2)), sweep(300, 1600, 2)) * hump(1.3) * 0.35
  local hiss = bandpass(noise(), sweep(400, 2400, 2), 1.5) * hump(1.3) * 0.2
  return mix(drone, hiss) * 0.85
end)

-- A monster dies: a falling squeal and a soft collapse. `size` and `how`
-- (0 plain, 1 freeze, 2 gore, 3 burn, 4 shock, 5 void) colour it.
sound("monster_die", function()
  local size = param("size", 1)
  local how = param("how", 0)
  length(0.8)
  local squeal = bandpass(saw(sweep(expr("320 / s", { s = size }), expr("90 / s", { s = size }), 6)), 900, 1.2) * decay(0.5, 1.5) * 0.5
  local collapse = after(0.12, lowpass(noise("brown"), 500) * expr("exp(-(t - 0.12) * 9)") * 0.6)
  local shatter = highpass(dust(1500, 1), 3000) * decay(0.4, 2) * expr("(abs(h - 1) < 0.5) * 0.6", { h = how })
  local gore = bandpass(noise(), 700, 1.5) * decay(0.25, 2) * expr("(abs(h - 2) < 0.5) * 0.5", { h = how })
  local sizzle = highpass(dust(800, 1), 2000) * decay(0.6, 1.5) * expr("(abs(h - 3.5) < 0.9) * 0.5", { h = how })
  local suck = sine(sweep(80, 600, 4)) * hump(0.5) * expr("(abs(h - 5) < 0.5) * 0.4", { h = how })
  return mix(squeal, collapse, shatter, gore, sizzle, suck) * 0.8
end)

-- A summoning circle: a dark rising chord.
sound("summon", function()
  length(1.0)
  local a = sine(sweep(110, 220, 3)) * hump(0.9) * 0.3
  local b = sine(sweep(131, 262, 3)) * hump(0.9) * 0.2
  local air = bandpass(noise("pink"), sweep(300, 1500, 3), 1) * hump(0.9) * 0.25
  return mix(a, b, air) * 0.6
end)

-- A monster's footstep (offline/CI stand-in for the recordings).
sound("monster_step", function()
  length(0.2)
  return lowpass(noise("brown"), 400) * expdecay(0.04) * 0.7
end)
