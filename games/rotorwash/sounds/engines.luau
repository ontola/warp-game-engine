-- The machine: a small turbine that wakes everything (the APU), two engines
-- and the rotor. Each is one long voice whose parameters follow the
-- simulation, so the start-up is heard in the order the hands make it.
-- `open` is 0 inside the canopy and 1 outside it.

-- Spinning blades sing: a bright whine with neighbours that beat against it.
local function whine(freq, bend)
    return sine(freq) * 0.5 + sine(expr("f * 1.0061", { f = freq })) * 0.32 + sine(expr("f * b", { f = freq, b = bend })) * 0.22
end
local function cabin(x, open, closed)
    return lowpass(x, expr("c * pow(11000 / c, o)", { c = closed, o = open }), 0.6)
end

-- speed: 0..1. Whoop up to a hoarse scream behind the pilot.
sound("apu", function()
    loop()
    local n = lowpass1(param("speed", 0), 6)
    local open = param("open", 0)
    local f = expr("180 + 3050 * pow(n, 1.35)", { n = n })
    local tone = whine(f, 1.502) * expr("0.55 * pow(n, 0.8)", { n = n })
    local air = bandpass(noise(), expr("300 + 2600 * n", { n = n }), 0.8) * expr("n * n", { n = n })
    -- It lights at a fifth of its speed: a soft whump, then the burner.
    local burn = lowpass(noise("brown"), 260) * expr("smoothstep(0.18, 0.32, n) * 0.35", { n = n })
    return cabin(tone * 0.55 + air * 0.55 + burn, open, 2100) * adsr(0.05, 0.1, 1, 0.4) * 0.38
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
    local whistle = whine(f, 0.618) * expr("smoothstep(0.02, 0.35, n) * (0.55 + 0.25 * q)", { n = n, q = torque })
    -- The gearbox between them and the rotor, lower and rougher.
    local mesh = tri(expr("1130 * pow(n, 1.5) * tune", { n = n, tune = tune })) * expr("smoothstep(0.55, 0.9, n) * (0.12 + 0.3 * q)", { n = n, q = torque })
    local air = bandpass(noise(), expr("250 + 3400 * n", { n = n }), 0.6) * expr("n * n * 0.9", { n = n })
    local roar = lowpass(noise("brown"), expr("120 + 330 * h", { h = heat })) * expr("(0.24 * h + 0.30 * q) * smoothstep(0, 0.2, h)", { h = heat, q = torque })
    -- Igniters tick while the starter turns it cold.
    local spark = highpass(noise(), 3000) * expr("exp(-fract(t * 3.4) * 110) * s", { s = param("spark", 0) }) * 0.35
    return cabin(whistle * 0.42 + mesh * 0.5 + air * 0.35 + roar + spark, open, 2500) * adsr(0.05, 0.1, 1, 0.5) * 0.34
end)

-- nr: rotor speed 0..1; load 0..1: how hard the blades bite; slap 0..1:
-- blades meeting their own wake in a hard turn or a descent.
sound("rotor", function()
    loop()
    local n = lowpass1(param("nr", 0), 6)
    local load = lowpass1(param("load", 0.3), 5)
    local slap = lowpass1(param("slap", 0), 5)
    local open = param("open", 0)
    -- Four blades, 4.8 turns a second.
    local pass = expr("19.2 * n", { n = n })
    local beat = sine(pass) * 0.5 + 0.5
    -- Slow blades swish past one by one; fast ones thump.
    local swish = bandpass(noise(), expr("260 + 700 * n", { n = n }), 0.9) * expr("pow(b, 5) * smoothstep(0.02, 0.15, n) * (1 - 0.75 * smoothstep(0.35, 0.8, n))", { b = beat, n = n })
    local thump = (sine(expr("2 * p", { p = pass })) * 0.75 + sine(expr("3 * p", { p = pass })) * 0.6 + sine(expr("4 * p", { p = pass })) * 0.35 + sine(expr("6 * p", { p = pass })) * 0.2)
        * expr("pow(n, 3) * (0.35 + 0.65 * l) * (0.45 + 0.55 * b)", { n = n, l = load, b = beat })
    local wash = lowpass(noise("pink"), expr("240 + 520 * l", { l = load })) * expr("pow(n, 2) * (0.45 + 0.75 * l) * (0.4 + 0.6 * pow(b, 2))", { n = n, l = load, b = beat })
    local crack = bandpass(noise(), 520, 0.7) * expr("pow(b, 22) * s * n * 2.6", { b = beat, s = slap, n = n })
    -- The tail rotor's drone: 5 times as many blades a second.
    local tail = tri(expr("5.03 * p", { p = pass })) * expr("pow(n, 3) * 0.12", { n = n })
    return cabin(drive(swish * 0.8 + thump * 0.8 + wash * 1.5 + crack + tail, 1.3), open, 1500) * adsr(0.05, 0.1, 1, 0.4) * 0.42
end)

-- Air past the canopy. speed in m/s.
sound("wind", function()
    loop()
    local v = lowpass1(param("speed", 0), 2)
    local gust = expr("0.8 + 0.2 * w", { w = wander(0.7) })
    local rush = bandpass(noise("pink"), expr("220 + 9 * v", { v = v }), 0.5) * expr("pow(clamp(v / 75, 0, 1.4), 1.6)", { v = v })
    return rush * gust * adsr(0.05, 0.1, 1, 0.5) * 2.2
end)
