--!strict
-- What riders leave on the ground: short tyre strips where a locked wheel
-- slid, and a splat where a crash hurt. One mesh, rewritten when something
-- changes. Its origin follows the camera so every vertex stays near it.

local Bike = require("lib/bike")
local Course = require("lib/course")
local LowPoly = require("lib/lowpoly")

local abs, sin, cos, floor = math.abs, math.sin, math.cos, math.floor
local vec = vector.create
local cross, normalize, magnitude = vector.cross, vector.normalize, vector.magnitude
local hex = LowPoly.hex
local UP = vec(0, 1, 0)

local LIMIT = 200 -- Tyre segments kept.
local LIFETIME = 14.0
local WIDTH = 0.15
local SPLATS = 14
local SPLAT_SIDES = 7
local ROOM = LIMIT * 2 + SPLATS * SPLAT_SIDES
local RADIUS = 150.0
local AXLE = 0.98 * Bike.SCALE * 0.5 -- Half the wheelbase as drawn.
local DIRT, ASPHALT, SNOW, BLOOD = hex("4c3829"), hex("202328"), hex("86929c"), hex("8f1d1d")

local function new()
	local id, err = world.mesh({ { data = buffer.create(ROOM * 96), surface = 3, roughness = 0.9 } }, { reshape = RADIUS, solid = false, visible = true })
	if not id then error(`marks: {err}`) end
	local lp = LowPoly.new(ROOM)
	local self = {}
	local segments: { any } = {}
	local splats: { any } = {}
	local last: { [number]: { any } } = {}
	local time = 0.0
	local changed = false
	local origin = vec(0, 0, 0)

	function self.clear()
		table.clear(segments)
		table.clear(splats)
		table.clear(last)
		changed = true
	end

	local function contact(b: any, c: any, side: number): (vector?, vector?)
		if not b.grounded or b.crashed or not b.brake_locked or b.v < 0.3 then return nil, nil end
		local along = side * AXLE
		local s = b.s + cos(b.psi) * cos(b.pitch) * along * Bike.path_scale(c, b.s, b.d)
		local d = b.d + sin(b.psi) * cos(b.pitch) * along
		local ground = c.height(s, d)
		-- Do not project a wheel hanging over a ledge down onto distant terrain.
		if abs(b.y + sin(b.pitch) * along - ground) > 0.3 or c.water_depth(s, d) > 0.1 then return nil, nil end
		local color = if c.surface(s, d) == Course.ASPHALT then ASPHALT elseif c.biome == "snow" then SNOW else DIRT
		local x, y, z = c.world(s, d, ground + 0.04)
		return vec(x, y, z), color
	end

	-- Once a tick per rider (`key` tells them apart).
	function self.sample(key: number, b: any, c: any)
		local mine = last[key]
		if not mine or mine[3] ~= b.placement_id then
			mine = { false, false, b.placement_id }
			last[key] = mine
		end
		for wheel = 1, 2 do
			local point, color = contact(b, c, if wheel == 1 then 1.0 else -1.0)
			if not point then
				mine[wheel] = false
				continue
			end
			local was = mine[wheel]
			if was then
				local distance = magnitude(point - was)
				if distance < 0.12 then continue end
				-- Respawns and big skips never draw a bridge.
				if distance < 2.0 then
					table.insert(segments, { a = was, b = point, time = time, color = color })
					changed = true
				end
			end
			mine[wheel] = point
		end
	end

	function self.splat(c: any, s: number, y: number, d: number, size: number)
		local x, _, z = c.world(s, d)
		table.insert(splats, { at = vec(x, c.height(s, d) + 0.05, z), size = size, turn = (s * 7.3 + d * 3.1) % 6.283 })
		if #splats > SPLATS then table.remove(splats, 1) end
		changed = true
	end

	-- Once a tick: age the marks and redraw them when they changed.
	function self.update(dt: number, centre: vector)
		time += dt
		while #segments > 0 and (time - segments[1].time > LIFETIME or #segments > LIMIT) do
			table.remove(segments, 1)
			changed = true
		end
		if magnitude(centre - origin) > 60.0 then
			origin = vec(floor(centre.x), floor(centre.y), floor(centre.z))
			changed = true
		end
		if not changed then return end
		changed = false
		lp.clear()
		for _, seg in segments do
			local a, b = seg.a - origin, seg.b - origin
			if magnitude(a) < RADIUS - 2 and magnitude(b) < RADIUS - 2 then
				local edge = normalize(cross(b - a, UP)) * WIDTH * 0.5
				lp.quad(a - edge, a + edge, b + edge, b - edge, seg.color)
			end
		end
		for _, sp in splats do
			local at = sp.at - origin
			if magnitude(at) < RADIUS - 3 then
				local r = 0.45 * sp.size
				for i = 0, SPLAT_SIDES - 1 do
					local a0 = sp.turn + i / SPLAT_SIDES * 6.283
					local a1 = sp.turn + (i + 1) / SPLAT_SIDES * 6.283
					local r0 = r * (0.7 + 0.3 * sin(a0 * 3.0 + sp.turn))
					local r1 = r * (0.7 + 0.3 * sin(a1 * 3.0 + sp.turn))
					lp.tri(at, at + vec(cos(a1) * r1, 0, sin(a1) * r1), at + vec(cos(a0) * r0, 0, sin(a0) * r0), BLOOD)
				end
			end
		end
		lp.close()
		world.reshape(id, 1, lp.buf)
		world.set(id, { pos = origin })
	end

	return self
end

return { new = new }
