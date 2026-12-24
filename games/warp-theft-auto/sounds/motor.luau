-- One motor patch per car model: its firing layout (an engine preset) and
-- its exhaust interior in metres, from collector to open tailpipe.

-- Toyama Sedan: a flat four into unequal headers, the boxer burble.
local sedan = {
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
    model = "inline_four",
    muffler = {
        inlet_length = 2.30, inlet_diameter = 0.050,
        chamber_length = 0.66, chamber_diameter = 0.190,
        outlet_length = 0.90, outlet_diameter = 0.047,
        packing = 0.92,
    },
}

local function motor(settings, idleRpm, exhaustTrimDb)
    loop()
    local rpm = param("rpm", idleRpm)
    local speed = param("speed", 0)
    local load = param("load", 0)
    local exhaust = engine(settings, rpm, param("throttle", 0), load, param("cut", 0), param("gear", 1), speed)
    if exhaustTrimDb then exhaust = exhaust * db(exhaustTrimDb) end
    local road = tyres(speed, param("slip", 0), param("contact", 0), param("loose", 0), param("soft", 0), param("wet", 0))
    return (exhaust + road * 0.28) * adsr(0.05, 0.1, 1, 0.12)
end

sound("motor_sport", function() return motor(sport, 850, -4) end)
sound("motor_wagon", function() return motor(wagon, 800, -6) end)
sound("motor_hatch", function() return motor(hatch, 900, -3) end)
sound("motor_mv6", function() return motor(mv6, 1000, -5) end)
sound("motor_van", function() return motor(van, 750, -7) end)
return motor(sedan, 900)
