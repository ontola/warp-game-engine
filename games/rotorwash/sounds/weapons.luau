-- The gun under the floor, what it hits, and what comes back.

-- One round of the 30 mm chain gun, felt through the airframe: a hard knock,
-- a short bark, the bolt. Ten a second overlap, so each is over in 0.2 s.
sound("gun", function()
    length(0.32)
    local knock = sine(sweep(165 * rand(0.94, 1.06), 48, 70)) * expr("exp(-t * 21)")
    local bark = lowpass(noise(), 1500 * rand(0.85, 1.15)) * expr("exp(-t * 46)")
    local crack = highpass(noise(), 2400) * expr("exp(-t * 190)")
    local bolt = after(0.045, modal(noise() * expr("exp(-t * 500)"), 830 * rand(0.96, 1.04), 1, { { 1, 0.04, 0.6 }, { 2.7, 0.025, 0.4 } }))
    return expr("tanh(x * 1.7)", { x = knock * 1.1 + bark * 0.9 + crack * 0.25 + bolt * 0.22 })
end)

-- A Hellfire off its rail: the kick of the motor, then a roar that tears away.
sound("missile", function()
    length(3.2)
    local kick = sine(sweep(95, 34, 18)) * expr("exp(-t * 9)")
    local roar = lowpass(noise(), 1700) * expr("smoothstep(0, 0.03, t) * exp(-t * 2.1)")
    local tear = highpass(noise(), 2600) * expr("smoothstep(0.02, 0.12, t) * exp(-t * 3.4)")
    local body = lowpass(noise("brown"), 210) * expr("exp(-t * 1.5)") * 3.2
    return expr("tanh(x * 1.6)", { x = kick + roar * 0.9 + tear * 0.35 + body })
end)

-- A missile goes past the cabin: it swells within a third of a second to a torn
-- low roar right beside the ear, drops in pitch as it passes and rumbles away.
sound("flyby", function()
    length(2.6)
    local swell = expr("pow(min(t / 0.34, 1), 3) * exp(-max(t - 0.34, 0) * 2.7)")
    local drop = expr("0.36 + 0.64 * exp(-max(t - 0.3, 0) * 9)")
    local low = lowpass(noise("brown"), expr("760 * d", { d = drop })) * 5.5
    local tear = bandpass(noise(), expr("1500 * d", { d = drop }), 0.7) * expr("0.7 + 0.5 * w", { w = wander(38) })
    local body = sine(expr("88 * d", { d = drop }))
    return expr("tanh((x * 1.5 + y * 0.8 + z * 0.7) * e * 3.2) * min(1, e * 2.2)", { x = low, y = tear, z = body, e = swell })
end)

-- A Hydra rocket out of its tube: a crack, then a hiss that is gone at once.
-- Nine a second overlap.
sound("hydra", function()
    length(0.9)
    local crack = highpass(noise(), 1800) * expr("exp(-t * 60)")
    local kick = sine(sweep(140 * rand(0.92, 1.08), 46, 34)) * expr("exp(-t * 17)")
    local hiss = bandpass(noise(), 2100 * rand(0.85, 1.2), 0.6) * expr("smoothstep(0, 0.03, t) * exp(-t * 6.5)")
    local roar = lowpass(noise(), 700) * expr("smoothstep(0, 0.02, t) * exp(-t * 8)")
    return expr("tanh(x * 1.5)", { x = crack * 0.6 + kick * 0.8 + hiss * 0.8 + roar })
end)

-- A shell bursting on the ground or on armour.
sound("burst", function()
    length(0.9)
    local pop = lowpass(noise(), 900) * expr("exp(-t * 17)")
    local thud = sine(sweep(120, 44, 30)) * expr("exp(-t * 11)")
    local dirt = highpass(dust(420, 1), 900) * expr("smoothstep(0.03, 0.09, t) * exp(-t * 7)")
    return expr("tanh(x * 1.6)", { x = pop + thud * 0.8 + dirt * 0.12 })
end)

-- A vehicle going up: the bang, a rolling body, metal coming down.
sound("explosion", function()
    length(4)
    local bang = lowpass(noise(), 1900) * expr("exp(-t * 20)") * 1.4
    local kick = sine(sweep(130, 30, 16)) * expr("exp(-t * 4.5)")
    local roll = lowpass(noise("brown"), 150) * expr("smoothstep(0, 0.07, t) * pow(max(1 - t / 3.6, 0), 1.8) * (0.8 + 0.2 * w)", { w = wander(7) }) * 4.5
    local scrap = modal(dust(9, 1) * expr("smoothstep(0.5, 0.8, t) * exp(-t * 1.6)"), 690, 1, { { 1, 0.16, 0.5 }, { 2.76, 0.1, 0.3 }, { 5.4, 0.06, 0.2 } })
    return expr("tanh(x * 1.5)", { x = bang + kick + roll + scrap * 0.3 })
end)

-- An anti-aircraft gun firing at you from the ground.
sound("flak", function()
    length(0.5)
    return expr("tanh(x * 1.5)", { x = lowpass(noise(), 800) * expr("exp(-t * 24)") + sine(sweep(140, 60, 40)) * expr("exp(-t * 15)") })
end)

-- Blades through a tree: twigs crackle, and deeper in the wood cracks.
sound("branches", function()
    length(0.6)
    local bite = param("bite", 0.4)
    local twigs = bandpass(dust(420, 1), 2600 * rand(0.8, 1.25), 0.7) * expr("exp(-t * 7)") * 1.4
    local leaves = highpass(noise(), 2400) * expr("smoothstep(0, 0.02, t) * exp(-t * 9) * 0.25")
    local wood = modal(noise() * expr("exp(-t * 180)"), 190 * rand(0.8, 1.3), 1, { { 1, 0.05, 1 }, { 2.7, 0.04, 0.7 }, { 5.1, 0.02, 0.5 } })
    return expr("tanh(x * 1.6 + y * b * 3)", { x = twigs + leaves, y = wood, b = bite })
end)

-- A round into a trunk: a dry crack and chips.
sound("splinter", function()
    length(0.4)
    local crack = modal(noise() * expr("exp(-t * 400)"), 330 * rand(0.8, 1.3), 1, { { 1, 0.03, 1 }, { 2.9, 0.02, 0.8 }, { 5.6, 0.012, 0.6 } })
    local chips = bandpass(dust(260, 1), 3100 * rand(0.8, 1.2), 0.8) * expr("exp(-t * 12)")
    return expr("tanh(x * 4 + y * 1.2)", { x = crack, y = chips })
end)

-- A tree goes: the stem tears, the crown rushes down, and it lands.
sound("timber", function()
    length(3.4)
    local tear = bandpass(dust(90, 1), 900 * rand(0.8, 1.2), 1.2) * expr("exp(-t * 2.2) * 2.2")
    local rush = bandpass(noise(), 1500, 0.5) * expr("0.35 * smoothstep(0.5, 2.0, t) * (1 - smoothstep(2.1, 3.1, t))")
    local thud = lowpass(noise(), 130) * expr("4 * smoothstep(2.09, 2.1, t) * exp((2.1 - t) * 7)")
    local snap = bandpass(dust(300, 1), 1900, 0.8) * expr("smoothstep(2.09, 2.1, t) * exp((2.1 - t) * 5)")
    return expr("tanh(p + q + r + s)", { p = tear, q = rush, r = thud, s = snap })
end)

-- A building comes down: it cracks, the storeys thunder onto each other and
-- the last bricks trickle after.
sound("collapse", function()
    length(6.5)
    local crack = bandpass(dust(70, 1), 520 * rand(0.8, 1.2), 1.1) * expr("exp(-t * 2.6) * 3")
    local floors = lowpass(noise(), 105) * expr("(3.2 * smoothstep(0.35, 0.5, t) * exp((0.5 - t) * 3.2) + 4 * smoothstep(1.0, 1.05, t) * exp((1.05 - t) * 3) + 5 * smoothstep(1.7, 1.75, t) * exp((1.75 - t) * 1.6))")
    local rubble = bandpass(dust(420, 1), 780, 0.6) * expr("1.8 * smoothstep(0.4, 1.8, t) * exp(-max(t - 2.0, 0) * 1.1)")
    local trickle = highpass(dust(60, 1), 1600) * expr("0.5 * smoothstep(1.8, 2.8, t) * (1 - smoothstep(4.0, 6.4, t))")
    return expr("tanh(p + q + r + s)", { p = crack, q = floors, r = rubble, s = trickle })
end)

-- Blade tips on concrete: a hard metal clatter with grit.
sound("scrape", function()
    length(0.35)
    local knock = modal(noise() * expr("exp(-t * 220)"), 620 * rand(0.85, 1.2), 1, { { 1, 0.09, 1 }, { 2.3, 0.07, 0.8 }, { 4.1, 0.05, 0.6 }, { 6.7, 0.03, 0.4 } })
    local grit = highpass(dust(900, 1), 1800) * expr("exp(-t * 11)")
    return expr("tanh(x * 3 + y)", { x = knock, y = grit })
end)
