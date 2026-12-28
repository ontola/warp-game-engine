-- Two motor patches per car model. `motor_x` computes the whole engine as
-- moving gas: the best sound, at about a tenth of a processor core, for the
-- cars people drive and the nearest other one. `motor_x_far` is the cheap pulse
-- model for the rest of the traffic: a firing layout (an engine preset) and an
-- exhaust interior in metres, from collector to open tailpipe.
-- ambience.module.luau chooses.

-- Toyama Sedan: a flat four into unequal headers, the boxer burble.
local sedan = {
    gas = { gas = "boxer-4", redline = 7100, gain = 2.5 },
    model = "boxer_four",
    muffler = {
        inlet_length = 1.70, inlet_diameter = 0.057,
        chamber_length = 0.49, chamber_diameter = 0.154,
        outlet_length = 0.63, outlet_diameter = 0.054,
        packing = 0.72,
    },
}
-- Comet Sport: a 90s turbo straight six, smooth and rising, a free-flowing pipe.
local sport = {
    gas = { gas = "inline-6", redline = 7400, gain = 2.4 },
    model = "inline_six",
    muffler = {
        inlet_length = 1.52, inlet_diameter = 0.064,
        chamber_length = 0.30, chamber_diameter = 0.122,
        outlet_length = 0.48, outlet_diameter = 0.062,
        packing = 0.36,
    },
}
-- Harbor Wagon: a family five, the half-order warble behind a long, packed box.
local wagon = {
    gas = { gas = "inline-5", redline = 5500, gain = 2.8, idle_gain = 0.35 },
    model = "inline_five",
    muffler = {
        inlet_length = 2.15, inlet_diameter = 0.052,
        chamber_length = 0.62, chamber_diameter = 0.182,
        outlet_length = 0.82, outlet_diameter = 0.049,
        packing = 0.88,
    },
}
-- Asti Stradale: the classic 2.0 l turbo four, a hard edge at full throttle.
local hatch = {
    gas = { gas = "inline-4-cam", redline = 6800, gain = 2.1 },
    model = "inline_four",
    muffler = {
        inlet_length = 1.50, inlet_diameter = 0.056,
        chamber_length = 0.42, chamber_diameter = 0.145,
        outlet_length = 0.61, outlet_diameter = 0.053,
        packing = 0.65,
    },
}

-- MV6: a 3.0 l rally V6 behind the seats, short and barely silenced.
local mv6 = {
    gas = { gas = "v6-sport", redline = 8400, gain = 2.3 },
    model = "v6",
    muffler = {
        inlet_length = 1.05, inlet_diameter = 0.066,
        chamber_length = 0.26, chamber_diameter = 0.118,
        outlet_length = 0.36, outlet_diameter = 0.064,
        packing = 0.28,
    },
}

-- Porter Van: a low-revving 2.4 l four under the seats, a long, heavily packed system.
local van = {
    gas = { gas = "inline-4", redline = 5000, gain = 1.8 },
    model = "inline_four",
    muffler = {
        inlet_length = 2.30, inlet_diameter = 0.050,
        chamber_length = 0.66, chamber_diameter = 0.190,
        outlet_length = 0.90, outlet_diameter = 0.047,
        packing = 0.92,
    },
}

-- `farTrimDb` brings the pulse model to the level of the gas engine.
local function motor(car, far, idleRpm, farTrimDb)
    loop()
    local rpm = param("rpm", idleRpm)
    local speed = param("speed", 0)
    local load = param("load", 0)
    local settings = if far then { model = car.model, muffler = car.muffler } else car.gas
    local exhaust = engine(settings, rpm, param("throttle", 0), load, param("cut", 0), param("gear", 1), speed)
    if far then exhaust = exhaust * db(farTrimDb) end
    local road = tyres(speed, param("slip", 0), param("contact", 0), param("loose", 0), param("soft", 0), param("wet", 0))
    return (exhaust + road * 0.28) * adsr(0.05, 0.1, 1, 0.12)
end

for name, car in {
    motor = { sedan, 900, -7 },
    motor_sport = { sport, 850, -9 },
    motor_wagon = { wagon, 800, -9 },
    motor_hatch = { hatch, 900, -5 },
    motor_mv6 = { mv6, 1000, -7 },
    motor_van = { van, 750, -7 },
} do
    local model, idle, trim = car[1], car[2], car[3]
    if name ~= "motor" then sound(name, function() return motor(model, false, idle, trim) end) end
    sound(name .. "_far", function() return motor(model, true, idle, trim) end)
end
return motor(sedan, false, 900)
