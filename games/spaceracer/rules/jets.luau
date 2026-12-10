-- Presentation only. Loaded on the next race; distances in metres.
-- The retained ship meshes all use these same engine and mounting anchors.
local metres_per_unit = .75
return {
    -- A short ignition discharge; the bright jet continues for the whole boost.
    boost_arc_start = 38, boost_arc_sustain = 5, boost_arc_decay = 12,
    boost_arc_duration = .32, boost_arc_width = .20,
    speed_kmh_per_unit = metres_per_unit * 3.6,
    sonic_speed = 343 / metres_per_unit, sonic_reset_speed = 325 / metres_per_unit,
    vapor_life = .72, vapor_opacity = .25,
    boost_arc_spread = 12, boost_arc_height = 7,
    boost_width = 1.25, boost_radiance = 1.8, boost_release = .55, engine_glare_pixels = 14,
    warp_world_pixels = 48, warp_view_pixels = 64,
    -- Warp drive (X): blinding. Wake streaks (x radiance), road light (cd),
    -- bloom multiple and exposure push (EV, brighter) at full warp.
    warp_wake = 2, warp_light_power = 60000, warp_bloom = 12, warp_exposure_ev = 2.5,
    emp_spark_fade = .7, sentry_spark_life = .11,
    damage_smoke_energy = 22, hit_fire_damage = 15, hit_fire_seconds = 1.2,
    respawn_light_power = 2100,
    nozzle = {2.45, -.12, -3.65}, reverse = {2.45, -.05, 2.2},
    socket = {0, 1.15, -1.8},
    idle_length = 0, throttle_length = 2.8, acceleration_length = .8,
    boost_length = 3.4, width = 1.0,
    response = 22, brake_response = 30,
    radiance = 2.6, exhaust_color = {.12, .4, 1}, trail_radiance = .065, light_power = 650, boost_light_power = 3400,
    trail_life = .24, trail_interval = .016,
    heat_pixels = .7, boost_heat_pixels = 2.3,
    -- Joep 2026-12-10: the boost look becomes the normal jet (no lightning);
    -- a boost adds a bigger jet that swells toward its tail, plus lightning.
    cruise_look = 1, boost_extra = 1.3, boost_flare = 1,
}
