-- What the hands do in the cockpit, and what it says back. Close, dry and
-- small, so each switch answers under the noise of the machine.

-- A click is a sharp tick into a stiff panel: a few short resonances.
local function click(freq, ring, hard)
    local hit = highpass(noise(), 900) * expr("exp(-t * k)", { k = hard })
    return modal(hit, freq, 1, { { 1, ring, 0.7 }, { 2.31, ring * 0.6, 0.45 }, { 4.7, ring * 0.35, 0.3 } }) + hit * 0.25
end

-- A bat toggle: the lever crossing its spring, then the stop 22 ms later.
sound("switch_toggle", function()
    length(0.25)
    local throw = click(1700 * rand(0.94, 1.06), 0.018, 900)
    return throw * 0.35 + after(0.022, click(980 * rand(0.95, 1.05), 0.035, 420)) * 0.8
end)

-- A square push key on a display's rim: rubbery down, crisp contact.
sound("switch_key", function()
    length(0.18)
    return lowpass(click(2300 * rand(0.96, 1.04), 0.010, 1100), 5200) * 0.5 + sine(sweep(240, 120, 60)) * expr("exp(-t * 90)") * 0.25
end)

-- A power lever sliding to its next gate.
sound("switch_lever", function()
    length(0.5)
    local slide = bandpass(noise(), 900, 0.8) * expr("smoothstep(0, 0.05, t) * (1 - smoothstep(0.17, 0.2, t))") * 0.16
    return slide + after(0.19, click(520 * rand(0.96, 1.04), 0.07, 260))
end)

-- A spring-loaded guard flipping up.
sound("switch_guard", function()
    length(0.35)
    return click(2900, 0.03, 700) * 0.4 + after(0.05, click(1450 * rand(0.96, 1.04), 0.05, 380)) * 0.7
end)

-- The battery contactor behind the seat: a heavy clunk through the airframe.
sound("contactor", function()
    length(0.7)
    local thud = sine(sweep(150, 62, 40)) * expr("exp(-t * 16)")
    return thud * 0.7 + click(340, 0.11, 200) * 0.8 + after(0.016, click(620, 0.06, 300)) * 0.4
end)

-- Two tones that ask to be looked at: a new caution.
sound("caution", function()
    length(0.62)
    local gate = expr("smoothstep(0, 0.006, t) * (1 - smoothstep(0.17, 0.21, t)) + smoothstep(0.27, 0.276, t) * (1 - smoothstep(0.46, 0.6, t))")
    return (sine(880) + sine(1318) * 0.55 + sine(2640) * 0.08) * gate * 0.35
end)

-- Low rotor speed: the horn nobody forgets, 4 beats a second until it stops.
sound("horn", function()
    loop()
    local beat = expr("smoothstep(0, 0.02, fract(t * 4)) * (1 - smoothstep(0.55, 0.62, fract(t * 4)))")
    return lowpass(square(392) * 0.5 + square(494) * 0.4, 2400) * beat * adsr(0.01, 0.1, 1, 0.05) * 0.4
end)

-- The ground comes up: one hard, high double beep, played faster and faster.
sound("ground", function()
    length(0.12)
    return (square(1480) * 0.35 + sine(1480) + sine(2220) * 0.5) * expr("smoothstep(0, 0.002, t) * (1 - smoothstep(0.075, 0.09, t))") * 0.4
end)

-- What makes an alarm bite: tones that clash (a semitone, a tritone), driven
-- hard and chopped faster than an ear can follow at ease.
local function clash(low, chop)
    local tones = square(low) * 0.42 + square(low * 1.0595) * 0.38 + square(low * 1.4142) * 0.34 + sine(low * 2.12) * 0.3
    return drive(tones, 2.2) * expr("0.35 + 0.65 * step(0.42, fract(t * c))", { c = chop })
end

-- A missile is coming: a shriek of clashing tones that leaps up and down,
-- played end to end until it is gone.
sound("incoming", function()
    length(0.36)
    local low = expr("690 + 290 * step(0.17, t) - 140 * smoothstep(0, 0.17, t) * (1 - step(0.17, t))")
    return highpass(clash(low, 23), 420) * expr("smoothstep(0, 0.003, t) * (1 - smoothstep(0.32, 0.355, t))") * 0.5
end)

-- An engine is gone: two low clashing blasts and a rattling bell over them, on
-- and on. urge: 0..1, how loud it still is after the crew has heard it.
sound("engine_fail", function()
    loop()
    local urge = lowpass1(param("urge", 1), 1.5)
    local turn = expr("step(0.5, fract(t * 1.7))")
    local blast = lowpass(clash(expr("311 + 104 * x", { x = turn }), 11), 3000)
    local bell = modal(highpass(noise(), 1500) * expr("exp(-fract(t * 13.6) * 28)"), 1870, 1, { { 1, 0.07, 0.6 }, { 1.504, 0.05, 0.45 }, { 2.77, 0.03, 0.25 } })
    return (blast * 0.42 + bell * 0.3) * urge * adsr(0.01, 0.1, 1, 0.15) * 0.62
end)

-- Shot down, all the way to the ground: what a broken machine does. Nothing in
-- it climbs but the wind. speed: metres a second.
sound("falling", function()
    loop()
    -- It tumbles: the open side comes into the wind and out of it again.
    local tumble = expr("0.62 + 0.38 * sin(t * 4.3 + 1.1 * sin(t * 1.7))")
    local v = lowpass1(param("speed", 30), 3)
    local gale = bandpass(noise("pink"), expr("190 + 8 * v + 240 * r", { v = v, r = tumble }), 0.55) * expr("pow(clamp(v / 60, 0.15, 1.6), 1.4) * r", { v = v, r = tumble }) * 3.0
    local torn = bandpass(noise(), expr("900 + 14 * v", { v = v }), 1.4) * expr("clamp(v / 70, 0, 1.2) * r * r * (0.6 + 0.4 * w)", { v = v, r = tumble, w = wander(9) }) * 0.8
    -- What is left of the blades beats the hull, slower and slower: one is
    -- gone, and no two blows are alike.
    local turn = expr("4.2 * t + 26 * (1 - exp(-t / 2.6))")
    local u = expr("fract(p + 0.10 * sin(floor(p) * 2.7))", { p = turn })
    local luck = hold(expr("clamp(0.8 + x, 0.1, 1.6)", { x = lowpass1(noise(), 60) * 6 }), expr("u < 0.5", { u = u }))
    local blow = expr("l * (1 - 0.85 * step(2.5, mod(floor(p), 4)))", { l = luck, p = turn })
    local thump = sine(expr("46 + 60 * exp(-u * 24)", { u = u })) * expr("exp(-u * 9) * smoothstep(0, 0.02, u) * b", { u = u, b = blow })
    local crack = noise() * expr("exp(-u * 55) * b", { u = u, b = blow })
    -- The frame rings with every blow and groans in between.
    local frame = modal(crack, 173, 1, { { 1, 0.16, 0.7 }, { 2.63, 0.10, 0.5 }, { 5.17, 0.06, 0.4 }, { 9.3, 0.03, 0.3 } })
    local loose = modal(highpass(noise(), 1200) * expr("step(0.86, x) * 0.7", { x = expr("fract(sin(floor(t * 31) * 12.9898) * 43758.5)") }), 1240, 1, { { 1, 0.03, 0.4 }, { 1.71, 0.02, 0.35 }, { 2.9, 0.015, 0.3 } })
    -- Engines without a load run down, one with its teeth gone; and fire.
    local down = expr("exp(-t / 3.2)")
    local spool = bandpass(noise(), expr("500 + 2600 * d", { d = down }), 7) * expr("0.2 + 1.4 * d", { d = down })
    local grind = lowpass(saw(expr("38 + 95 * d + 5 * w", { d = down, w = wander(14) })), 900) * expr("(0.25 + 0.75 * abs(r)) * (0.25 + 0.6 * d)", { r = lowpass1(noise(), 60) * 6, d = down })
    local fire = lowpass(noise("brown"), 240) * expr("0.7 + 0.5 * w", { w = wander(6) })
    return drive(gale + torn + thump * 1.5 + lowpass(crack, 3200) * 0.7 + frame * 0.8 + loose * 0.35 + spool * 0.5 + grind * 0.4 + fire * 0.8, 1.2) * adsr(0.03, 0.1, 1, 0.05) * 0.5
end)

-- The tracker has the target: two quick rising pips.
sound("lock", function()
    length(0.24)
    return sine(expr("1250 + 420 * step(0.09, t)")) * expr("smoothstep(0, 0.004, t) * (1 - smoothstep(0.06, 0.075, t)) + smoothstep(0.09, 0.094, t) * (1 - smoothstep(0.17, 0.22, t))") * 0.4
end)

-- The laser marks a spot of ground: one low, soft pip.
sound("mark", function()
    length(0.16)
    return sine(780) * expr("smoothstep(0, 0.006, t) * exp(-t * 26)") * 0.34
end)

-- The gun is armed: a soft tone, no more than a touch.
sound("arm", function()
    length(0.2)
    return sine(560) * expr("smoothstep(0, 0.02, t) * (1 - smoothstep(0.07, 0.19, t))") * 0.3
end)

-- The intercom opening before a message.
sound("radio", function()
    length(0.3)
    local hiss = bandpass(noise(), 2100, 0.9) * expr("step(0.015, t) * (1 - step(0.22, t))") * 0.2
    return hiss + highpass(noise(), 1800) * expr("exp(-t * 300) + step(0.22, t) * exp(-(t - 0.22) * 300)") * 0.25
end)

-- The electrics: fans behind the panels and 400 Hz in the transformers.
sound("avionics", function()
    loop()
    local on = lowpass1(param("on", 0), 0.7)
    local fans = bandpass(noise("pink"), expr("500 + 900 * x", { x = on }), 0.7) * 0.5
    local hum = sine(400) * 0.035 + sine(800) * 0.018 + sine(expr("2150 * x", { x = on })) * 0.012
    return (fans + hum) * on * adsr(0.05, 0.1, 1, 0.3) * 0.5
end)

-- A switch that does nothing: a dull knock against a stop.
sound("switch_dead", function()
    length(0.25)
    return lowpass(click(310 * rand(0.96, 1.04), 0.045, 240), 1400) * 0.9 + after(0.075, lowpass(click(260, 0.04, 260), 1200)) * 0.6
end)

-- A ballpoint pulled across the line on the clipboard.
sound("pen", function()
    length(0.42)
    local drag = expr("smoothstep(0, 0.02, t) * (1 - smoothstep(0.24, 0.31, t)) * (0.55 + 0.45 * sin(t * 61 + 3 * sin(t * 23)))")
    local paper = bandpass(noise(), expr("2600 + 1500 * smoothstep(0, 0.3, t)"), 1.1) * drag * 0.5
    return paper + click(1900, 0.008, 1300) * 0.25 + after(0.30, click(1250, 0.012, 900)) * 0.22
end)

-- The boost pump in the floor: a small electric motor pushing fuel. It
-- labours until the line is full. on: 0..1, fuel pressure 0..1.
sound("pump", function()
    loop()
    local on = lowpass1(param("on", 0), 5)
    local fuel = lowpass1(param("fuel", 0), 4)
    local turn = expr("(74 + 34 * x - 9 * p) * (1 + 0.006 * w)", { x = on, p = fuel, w = wander(6) })
    local motor = lowpass(saw(turn) * 0.5 + tri(expr("2.98 * f", { f = turn })) * 0.35, 620)
    local gurgle = bandpass(noise("brown"), expr("240 + 120 * w", { w = wander(11) }), 1.6) * expr("(1 - p) * 1.6 + 0.05", { p = fuel })
    -- With the line full it runs light, and the machine drowns it.
    return (motor * expr("0.09 + 0.46 * (1 - p)", { p = fuel }) + gurgle) * on * adsr(0.05, 0.1, 1, 0.3) * 0.25
end)

-- The rotor brake lets go: pressure bleeds off, the calipers knock back.
sound("brake_release", function()
    length(1.1)
    local hiss = bandpass(noise(), expr("5200 - 2600 * smoothstep(0, 0.8, t)"), 0.7) * expr("smoothstep(0, 0.02, t) * exp(-t * 4.2)") * 0.55
    local knock = click(210, 0.12, 160) * 0.9 + sine(sweep(120, 55, 30)) * expr("exp(-t * 20)") * 0.6
    return hiss + after(0.09, knock)
end)

-- A generator's contactor, and the hum of the load it takes.
sound("generator", function()
    length(1.0)
    local thud = sine(sweep(130, 70, 40)) * expr("exp(-t * 22)") * 0.7
    local load = (sine(400) + sine(800) * 0.5 + sine(1200) * 0.25) * expr("smoothstep(0, 0.03, t) * exp(-t * 5)") * 0.16
    return thud + click(430, 0.08, 220) * 0.75 + after(0.012, click(820, 0.04, 380)) * 0.35 + load
end)

-- The stability system tries its servos: one axis, then the other.
sound("servos", function()
    length(1.2)
    local gate = expr("smoothstep(0.08, 0.12, t) * (1 - smoothstep(0.46, 0.50, t)) + smoothstep(0.58, 0.62, t) * (1 - smoothstep(0.96, 1.0, t))")
    local pitch = expr("430 + 210 * sin(max(t - 0.1, 0) * 15.7) + 90 * step(0.55, t)")
    local motor = tri(pitch) * 0.35 + bandpass(noise(), expr("3 * f", { f = pitch }), 9) * 1.1
    return lowpass(motor, 3200) * gate * 0.4 + after(1.0, click(700, 0.03, 420)) * 0.4
end)

-- The parking brake lets go: a clank through the wheels, and the struts sigh.
sound("park_release", function()
    length(1.0)
    local clank = sine(sweep(105, 48, 30)) * expr("exp(-t * 13)") * 0.9 + click(270, 0.13, 180) * 0.8 + after(0.03, click(515, 0.06, 260)) * 0.35
    return clank + after(0.10, bandpass(noise(), 900, 0.9) * expr("smoothstep(0, 0.05, t) * exp(-t * 6)")) * 0.35
end)

-- Fuel catches: a deep whoomp behind the seats that rolls off into the roar.
sound("light_off", function()
    length(1.8)
    local swell = expr("smoothstep(0, 0.09, t) * exp(-max(t - 0.09, 0) * 3.4)")
    local body = lowpass(noise("brown"), expr("90 + 520 * exp(-t * 3)")) * swell * 2.6
    return drive(body + sine(sweep(74, 38, 6)) * swell * 0.7, 1.3) * 0.8
end)

-- A display has passed its test: one short pip, each side its own.
sound("display", function()
    length(0.16)
    local f = expr("1480 + 370 * s", { s = param("side", 0) })
    return sine(f) * expr("smoothstep(0, 0.004, t) * (1 - smoothstep(0.07, 0.12, t))") * 0.22
end)

-- The machine is ready for the next hand: two soft rising notes.
sound("ready", function()
    length(0.7)
    local first = (sine(660) + sine(1320) * 0.25) * expr("smoothstep(0, 0.008, t) * exp(-t * 11)")
    local second = (sine(990) + sine(1980) * 0.25) * expr("smoothstep(0, 0.008, t) * exp(-t * 7)")
    return (first + after(0.12, second)) * 0.3
end)
