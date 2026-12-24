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

-- The tracker has the target: two quick rising pips.
sound("lock", function()
    length(0.24)
    return sine(expr("1250 + 420 * step(0.09, t)")) * expr("smoothstep(0, 0.004, t) * (1 - smoothstep(0.06, 0.075, t)) + smoothstep(0.09, 0.094, t) * (1 - smoothstep(0.17, 0.22, t))") * 0.4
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
