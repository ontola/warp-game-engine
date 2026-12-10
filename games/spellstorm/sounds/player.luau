-- Spellstorm: the wizards' own sounds (bus "player" in mix.json).
-- A modal() resonator rings far louder than its input: each is scaled by 0.03.
-- Every element sound takes the element's timbre from app/src/sound.rs:
--   tone   base pitch (Hz)      bright  0 dull .. 1 brilliant
--   grit   0 clean .. 1 crackle  wet     0 dry .. 1 bubbly
--   airy   0 solid .. 1 breathy  size    how big (1 normal)
-- Levels here are about -6 dBFS peak; mix.json sets what you hear.

local function timbre()
  return param("tone", 700), param("bright", 0.5), param("grit", 0.1), param("wet", 0), param("airy", 0.3)
end

-- A bolt leaving the staff: a falling chirp, a breath of air, the element's
-- crackle or bubbles. Short: you fire several a second.
sound("bolt", function()
  local tone, bright, grit, wet, airy = timbre()
  length(0.22)
  local chirp = sine(sweep(expr("t3 * j", { t3 = tone * 3, j = rand(0.94, 1.06) }), tone, 32)) * expdecay(0.045)
  local hiss = bandpass(noise(), expr("900 + 3500 * b", { b = bright }), 1.4) * decay(0.16, 2) * expr("0.25 + 0.6 * a", { a = airy })
  local crackle = dust(expr("60 + 900 * g", { g = grit }), 1) * decay(0.14, 1.5) * expr("g", { g = grit })
  local bubble = sine(expr("f * (1.6 + 0.6 * sin(t * 70))", { f = tone })) * decay(0.12, 2) * expr("0.35 * w", { w = wet })
  return mix(chirp * 0.45, hiss * 0.5, crackle * 0.5, bubble) * 0.9
end)

-- A spell cast with RT: a swelling whoosh with the element's colour and a
-- low body, longer and fuller than a bolt.
local function cast(name, len, low)
  sound(name, function()
    local tone, bright, grit, wet, airy = timbre()
    local size = param("size", 1)
    length(len)
    local swell = hump(len * 0.7)
    local whoosh = bandpass(noise("pink"), sweep(expr("500 + 2500 * b", { b = bright }), 300, 6), 0.9) * swell * expr("0.5 + 0.5 * a", { a = airy })
    local body = sine(sweep(tone * 1.5, expr("f * l", { f = tone, l = low }), 9)) * decay(len, 1.4) * 0.5
    local crackle = dust(expr("80 + 1200 * g", { g = grit }), 1) * swell * expr("0.6 * g", { g = grit })
    local bubble = sine(expr("f * (1.2 + 0.8 * fract(t * 11))", { f = tone })) * swell * expr("0.3 * w", { w = wet })
    return expr("tanh(x * 1.3 * s)", { x = mix(whoosh * 0.7, body, crackle, bubble), s = size }) * 0.8
  end)
end
cast("cast", 0.45, 0.7)
cast("cast_plant", 0.4, 0.5)
cast("cast_enchant", 0.5, 1.2)

-- The Nova round the wizard: a rising swell that bursts outward.
sound("cast_nova", function()
  local tone, bright, grit, wet, airy = timbre()
  length(0.9)
  local rise = bandpass(noise("pink"), sweep(200, expr("1200 + 3000 * b", { b = bright }), 4), 1.1) * hump(0.5) * 0.6
  local burst = after(0.32, lowpass(noise(), expr("1500 + 5000 * b", { b = bright })) * expr("exp(-(t - 0.32) * 7)") * 0.7)
  local thump = after(0.32, sine(sweep(tone, expr("f * 0.4", { f = tone }), 12)) * expr("exp(-(t - 0.32) * 6)") * 0.6)
  return mix(rise, burst, thump) * 0.8
end)

-- An element loaded into the queue: a small rising chime in its pitch.
sound("load", function()
  local tone, bright = timbre()
  length(0.25)
  local f = expr("clamp(f * 2, 300, 2600)", { f = tone })
  local ping = sine(sweep(f, expr("f * 1.5", { f = f }), 18)) * expdecay(0.06)
  local shimmer = sine(expr("f * 3", { f = f })) * expdecay(0.03) * expr("0.3 * b", { b = bright })
  return mix(ping, shimmer) * 0.45
end)

-- Not enough mana: a dull two-tone fizzle.
sound("no_mana", function()
  length(0.3)
  local buzz = lowpass(square(sweep(180, 120, 10)), 900) * decay(0.25, 1.5) * 0.35
  local fizz = highpass(noise(), 3000) * decay(0.2, 2) * 0.15
  return mix(buzz, fizz)
end)

-- The staff shaken empty: a rattle of loose sparks.
sound("shake", function()
  length(0.5)
  local rattle = bandpass(dust(60, 1), 2500, 2) * hump(0.45) * 0.9
  local swish = bandpass(noise(), 1200, 0.8) * hump(0.4) * 0.3
  return mix(rattle, swish) * 2
end)

-- A dodge roll: cloth and a soft footfall.
sound("roll", function()
  length(0.35)
  local cloth = bandpass(noise("pink"), sweep(600, 1800, 8), 0.7) * hump(0.3) * 0.5
  local step = after(0.26, lowpass(noise(), 400) * expr("exp(-(t - 0.26) * 40)") * 0.6)
  return mix(cloth, step) * 2.4
end)

-- A staff swing: a fast airy swish.
sound("swing", function()
  length(0.24)
  local swish = bandpass(noise(), sweep(700, 2600, 12), 1.3) * hump(0.2) * 0.8
  return swish * 0.8
end)

-- A bullet knocked back: a bright metallic ting.
sound("deflect", function()
  length(0.5)
  local strike = highpass(noise(), 2500) * expdecay(0.006)
  local ring = (modal(strike, expr("1800 * j", { j = rand(0.92, 1.08) }), 1, { { 1, 0.25, 1 }, { 2.76, 0.12, 0.5 }, { 5.4, 0.06, 0.3 } }) * 0.03)
  return mix(ring * 0.4, strike * 0.3) * 0.8
end)

-- Blood drunk: two warm gulps.
sound("drink", function()
  length(0.4)
  local gulp = sine(sweep(260, 160, 30)) * hump(0.09) * 0.6
  local gulp2 = after(0.16, sine(sweep(230, 140, 30)) * expr("sin(pi * clamp((t - 0.16) / 0.09, 0, 1))") * 0.55)
  return mix(gulp, gulp2) * 0.7
end)

-- A soul taken: a soft glassy chime.
sound("soul", function()
  length(0.6)
  local f = expr("1320 * j", { j = rand(0.97, 1.03) })
  local a = sine(f) * expdecay(0.18)
  local b = sine(expr("f * 1.5", { f = f })) * expdecay(0.12) * 0.5
  return mix(a, b) * 0.3
end)

-- A wizard hurt: a grunt-like low thump and a bright sting.
sound("hurt", function()
  length(0.35)
  local thump = sine(sweep(160, 70, 18)) * expdecay(0.08) * 0.7
  local sting = bandpass(noise(), 2200, 2) * expdecay(0.04) * 0.5
  return mix(thump, sting) * 0.8
end)

-- A wizard falls: a long falling tone.
sound("wizard_down", function()
  length(1.4)
  local fall = saw(sweep(330, 90, 2.5)) * decay(1.3, 1.2)
  return lowpass(fall, 1200) * 0.35
end)

-- Back on their feet: a rising major arpeggio.
sound("revive", function()
  length(0.9)
  local n1 = sine(523) * hump(0.25) * 0.4
  local n2 = after(0.15, sine(659) * expr("sin(pi * clamp((t - 0.15) / 0.25, 0, 1))") * 0.4)
  local n3 = after(0.3, sine(784) * expr("exp(-(t - 0.3) * 4) * step(0.3, t)") * 0.4)
  return mix(n1, n2, n3) * 0.6
end)

-- A footstep (live it is a recording; this is the offline/CI stand-in).
sound("step", function()
  length(0.15)
  return lowpass(noise("brown"), 700) * expdecay(0.025) * 0.6
end)
