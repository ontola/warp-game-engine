-- One handling profile per model. All dimensions are in the same chassis frame
-- as Sideways' cars.luau. Omitted fields inherit Warp's compact road car.
local catalog = {}
catalog.models = {
    sedan = {name="Toyama Sedan", wheelFinish="silver", motorSound="motor", handling={}},
    sport = {
        name="Comet Sport", wheelFinish="silver", motorSound="motor_sport", handling={
            mass=1160, inertia={1660,1780,455}, cg={0,.13,-.035}, tyre_grip_scale=1.15,
            drive={0,1}, diff_preload={0,48}, diff_ramp={0,.36},
            spring={38500,36400}, bump={3550,3220}, rebound={5150,4770},
            arb={9800,8500}, brake={1850,1210}, max_steer_deg=33,
            idle_rpm=850, limit_rpm=7400, upshift_rpm=7040, downshift_rpm=3100,
            engine_inertia=.14, torque={{850,150},{2300,235},{4000,338},{5550,354},{6900,294},{7700,0}},
            final=4.13, shift_time=.095, drag=.42,
            boxes={{1.78,.54,4.05,0,.34,0},{1.46,.44,1.96,0,.82,.1}},
        },
    },
    wagon = {
        name="Harbor Wagon", wheelFinish="wagon", motorSound="motor_wagon", handling={
            mass=1570, inertia={2540,2870,690}, cg={0,.22,-.16},
            drive={.65,.35}, centre_lock=170, diff_preload={14,18},
            spring={39900,39300}, bump={3670,3480}, rebound={5400,5080},
            arb={10400,6200}, brake={1990,1410}, max_steer_deg=34,
            idle_rpm=800, limit_rpm=5500, upshift_rpm=5020, downshift_rpm=1850,
            engine_inertia=.24, torque={{800,138},{1500,252},{2250,320},{3100,310},{4200,251},{5300,142},{5850,0}},
            gears={3.4,3.25,2.04,1.42,1.10,.87}, final=3.84, shift_time=.19, drag=.57,
            boxes={{1.78,.54,4.05,0,.34,0},{1.46,.68,2.55,0,.96,.40}},
        },
    },
    hatch = {
        -- Sideways' Asti Stradale: a turbo four driving all four wheels.
        name="Asti Stradale", wheelFinish="silver", motorSound="motor_hatch", handling={
            mass=1250, inertia={1780,1960,520}, cg={0,.15,-.02}, tyre_grip_scale=1.08,
            drive={.47,.53}, centre_lock=120, diff_preload={20,40}, diff_ramp={.2,.34},
            spring={37500,35800}, bump={3500,3250}, rebound={5050,4800},
            arb={9600,8200}, brake={1900,1250}, max_steer_deg=33,
            idle_rpm=900, limit_rpm=6800, upshift_rpm=6400, downshift_rpm=2900,
            engine_inertia=.15, torque={{900,140},{2000,230},{2750,305},{3500,318},{5000,296},{6200,250},{7000,0}},
            final=4.18, shift_time=.12, drag=.45,
            boxes={{1.78,.50,3.79,0,.31,-.02},{1.40,.52,1.95,0,.82,-.02}},
        },
    },
}

local starters = {"sedan", "sport", "wagon", "sedan"}
local street = {"wagon", "sedan", "hatch", "sport", "sedan", "wagon", "hatch", "sedan", "sport"}
function catalog.streetModel(index,seed)
    if starters[index] then return starters[index] end
    -- No RNG draws: model selection cannot perturb seeded traffic, people or paint.
    return street[1+(index-1+(seed or 0))%#street]
end

function catalog.wheelFinish(id,index)
    -- The first parked Toyama keeps its signature gold alloy.
    if id=="sedan" and index==1 then return nil end
    return catalog.models[id].wheelFinish
end

function catalog.register()
    for id,row in catalog.models do vehicles.profile(id,row.handling) end
end
return catalog
