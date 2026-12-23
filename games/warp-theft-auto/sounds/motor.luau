-- Exhaust interior dimensions in metres, from collector to open tailpipe.
local sedan = {
    model = "inline_four",
    muffler = {
        inlet_length = 1.85, inlet_diameter = 0.050,
        chamber_length = 0.46, chamber_diameter = 0.165,
        outlet_length = 0.66, outlet_diameter = 0.045,
        packing = 0.78,
    },
}
local sport = {
    model = "inline_five",
    muffler = {
        inlet_length = 1.38, inlet_diameter = 0.062,
        chamber_length = 0.28, chamber_diameter = 0.116,
        outlet_length = 0.45, outlet_diameter = 0.060,
        packing = 0.32,
    },
}
local wagon = {
    model = "boxer_four",
    muffler = {
        inlet_length = 2.15, inlet_diameter = 0.052,
        chamber_length = 0.62, chamber_diameter = 0.182,
        outlet_length = 0.82, outlet_diameter = 0.049,
        packing = 0.88,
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
return motor(sedan, 900)
