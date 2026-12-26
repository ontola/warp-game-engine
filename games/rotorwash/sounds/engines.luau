-- The machine: a small turbine that wakes everything (the APU), two engines
-- and the rotor. Each is one long voice whose parameters follow the
-- simulation, so the start-up is heard in the order the hands make it.
-- `open` is 0 inside the canopy and 1 outside it.

-- What it is held to: recordings of real turbine helicopters (close by, in the
-- cabin, passing over), compared by octave and by pulse. They are mostly
-- noise: air torn by blades in bursts, with narrow, unsteady whines far below.

-- Wheels of blades whine, but never as one clean note: a narrow band of noise
-- round it, a tone that shivers, and a second row of blades beside it.
local function whine(f, second, seed)
    local shiver = expr("f * (1 + 0.004 * w + 0.0025 * v)", { f = f, w = wander(3.1 + seed), v = wander(17 + seed * 3) })
    local band = bandpass(noise(), f, 22) * 1.5 + bandpass(noise(), expr("f * b", { f = f, b = second }), 14) * 0.8
    local tone = sine(shiver) * expr("0.10 + 0.05 * w", { w = wander(9 + seed) })
    return band + tone
end
-- The canopy keeps the edge off, not the noise out.
local function cabin(x, open, closed)
    return lowpass1(x, expr("c * pow(12000 / c, o)", { c = closed, o = open }))
end

-- speed: 0..1. Whoop up to a hoarse scream behind the pilot.
sound("apu", function()
    loop()
    local n = lowpass1(param("speed", 0), 6)
    local open = param("open", 0)
    local f = expr("180 + 3050 * pow(n, 1.35)", { n = n })
    local tone = whine(f, 1.502, 0) * expr("0.55 * pow(n, 0.8)", { n = n })
    local air = bandpass(noise(), expr("300 + 2600 * n", { n = n }), 0.8) * expr("n * n", { n = n })
    -- It lights at a fifth of its speed: a soft whump, then the burner.
    local burn = lowpass(noise("brown"), 260) * expr("smoothstep(0.18, 0.32, n) * 0.35", { n = n })
    return cabin(tone * 0.13 + air * 0.9 + burn, open, 2100) * adsr(0.05, 0.1, 1, 0.4) * 0.5
end)

-- ng: gas generator speed 0..1; heat 0..1: how hot it burns; torque 0..1.
sound("turbine", function()
    loop()
    local n = lowpass1(param("ng", 0), 5)
    local heat = lowpass1(param("heat", 0), 4)
    local torque = lowpass1(param("torque", 0), 3)
    local open = param("open", 0)
    local tune = param("tune", 1)
    local f = expr("(90 + 4300 * pow(n, 1.25)) * tune", { n = n, tune = tune })
    local whistle = whine(f, 0.618, 1) * expr("smoothstep(0.02, 0.35, n) * (0.55 + 0.25 * q)", { n = n, q = torque })
    -- The gearbox between them and the rotor: teeth that grind, not sing.
    local teeth = expr("620 * pow(n, 1.5) * tune", { n = n, tune = tune })
    local mesh = (tri(teeth) * expr("0.35 + 0.65 * abs(r)", { r = lowpass1(noise(), 90) * 5 }) * 0.35 + bandpass(noise(), teeth, 5) + bandpass(noise(), expr("2.03 * f", { f = teeth }), 7) * 0.8)
        * expr("smoothstep(0.45, 0.9, n) * (0.25 + 0.45 * q)", { n = n, q = torque })
    -- Air sucked in and blown out: most of what an engine is, close by.
    local air = bandpass(noise(), expr("300 + 2300 * n", { n = n }), 0.4) * expr("n * n * (0.8 + 0.2 * w)", { n = n, w = wander(5) })
    local roar = lowpass(noise("brown"), expr("160 + 420 * h", { h = heat })) * expr("(0.30 * h + 0.45 * q) * smoothstep(0, 0.2, h)", { h = heat, q = torque })
    -- Igniters tick while the starter turns it cold.
    local spark = highpass(noise(), 3000) * expr("exp(-fract(t * 3.4) * 110) * s", { s = param("spark", 0) }) * 0.35
    return cabin(whistle * 0.055 + mesh * 0.42 + air * 0.40 + roar * 0.6 + spark, open, 2600) * adsr(0.05, 0.1, 1, 0.5) * 0.25
end)

-- nr: rotor speed 0..1; load 0..1: how hard the blades bite; slap 0..1:
-- blades meeting their own wake in a hard turn or a descent.
sound("rotor", function()
    loop()
    local n = lowpass1(param("nr", 0), 6)
    local load = lowpass1(param("load", 0.3), 5)
    local slap = lowpass1(param("slap", 0), 5)
    local open = param("open", 0)
    -- Four blades, 4.8 turns a second. No two are alike: each has its own
    -- weight and is a little early or late, the same every turn, and the air
    -- it meets differs every time.
    local turn = expr("(s * 0.5 + 0.5) * 4", { s = saw(expr("4.8 * n", { n = n })) })
    local u = expr("fract(p + 0.022 * sin(floor(p) * 2.1 + 0.6))", { p = turn })
    local own = expr("1 + 0.17 * sin(floor(p) * 1.9 + 1.2)", { p = turn })
    local luck = hold(expr("clamp(1 + x, 0.45, 1.6)", { x = lowpass1(noise(), 60) * 4 }), expr("u < 0.5", { u = u }))
    local hit = expr("a * b", { a = own, b = luck })
    -- The clap: air pushed aside and let go, short enough to be a blow.
    local width = expr("0.040 - 0.012 * l - 0.010 * s", { l = load, s = slap })
    local clap = expr("-x * exp(-0.5 * x * x)", { x = expr("(u - 0.3) / w", { u = u, w = width }) })
    local thump = clap * expr("h * pow(n, 3) * (0.5 + 0.7 * l + 0.7 * s)", { h = hit, n = n, l = load, s = slap })
    -- With it the tearing: a burst of noise, up at once, gone in a third of
    -- the way to the next blade, brighter as the blade comes over.
    local burst = expr("smoothstep(0.24, 0.30, u) * exp(-max(u - 0.30, 0) * 7) + 0.10", { u = u })
    local tear = (bandpass(noise(), expr("430 + 330 * b", { b = burst }), 0.7) * 1.9 + bandpass(noise(), expr("1100 + 1500 * b", { b = burst }), 0.6) * 0.55)
        * expr("b * h * pow(n, 2.5) * (0.45 + 0.7 * l + 0.8 * s)", { b = burst, h = hit, n = n, l = load, s = slap })
    -- Slow blades swish past one by one.
    local swish = bandpass(noise(), expr("260 + 700 * n", { n = n }), 0.9) * expr("exp(-pow((u - 0.35) / 0.16, 2)) * h * smoothstep(0.02, 0.15, n) * (1 - smoothstep(0.35, 0.8, n))", { u = u, h = hit, n = n })
    -- The air they throw down beats on the hull.
    local wash = lowpass(noise("pink"), expr("180 + 320 * l", { l = load })) * expr("pow(n, 2) * (0.4 + 0.6 * l) * (0.45 + 0.55 * b)", { n = n, l = load, b = burst })
    -- The tail rotor: a buzz behind, five times as fast.
    local tail = bandpass(noise(), expr("97 * n + 20", { n = n }), 9) * expr("pow(n, 3) * 0.9", { n = n }) + tri(expr("96.6 * n * (1 + 0.004 * w)", { n = n, w = wander(4) })) * expr("pow(n, 3) * 0.05", { n = n })
    return cabin(drive(swish * 0.9 + thump * 0.95 + wash * 0.8 + tear * 1.9 + tail * 0.35, 1.2), open, 2400) * adsr(0.05, 0.1, 1, 0.4) * 0.48
end)

-- Air past the canopy. speed in m/s.
sound("wind", function()
    loop()
    local v = lowpass1(param("speed", 0), 2)
    local gust = expr("0.8 + 0.2 * w", { w = wander(0.7) })
    local rush = bandpass(noise("pink"), expr("220 + 9 * v", { v = v }), 0.5) * expr("pow(clamp(v / 75, 0, 1.4), 1.6)", { v = v })
    return rush * gust * adsr(0.05, 0.1, 1, 0.5) * 2.2
end)
