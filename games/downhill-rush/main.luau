local Course = require("lib/course")
local Bike = require("lib/bike")
local Mountain = require("lib/mountain")
local c, b, m
local t = 0
local focus = 52
local function init()
	m = Mountain.new()
	c = Course.new(3, 800, 1, "alpine")
	c.finish()
	m.set_course(c)
	for _ = 1, 400 do if m.update(focus, 1000) then break end end
	game.log(`built {m.built} props {m.last_props} dropped {m.last_dropped}`)
	b = Bike.new()
	Bike.place(b, c, 50, 0, 0)
end
local function tick(dt)
	t += 1
	for _ = 1, 2 do
		local aim = c.trail_d(b.s + 8) - b.d
		local steer = math.clamp(math.atan2(aim, 8) - b.psi, -1, 1) * 2
		Bike.step(b, c, steer, if b.v < 9 then 1 else 0, if b.v > 13 then 0.5 else 0, false, 1 / 120)
	end
	focus = math.max(focus, b.s)
	m.update(focus, 15)
	local yaw = c.view_heading(focus)
	local fwd = vector.create(math.sin(yaw), 0, math.cos(yaw))
	local a = math.rad(-45)
	local up_dir = -vector.create(fwd.x * math.cos(a) + fwd.z * math.sin(a), 0, -fwd.x * math.sin(a) + fwd.z * math.cos(a))
	local x, y, z = c.world(focus + 10, 0, c.base_height(focus + 10))
	local centre = vector.create(x, y, z)
	camera.set(1, { pos = centre - up_dir * 26 + vector.create(0, 27, 0), target = centre, fov = 52 })
end
return { init = init, tick = tick }
