--!strict
-- Where a rider in the air is over the ground: a ring in the rider's colour
-- straight below, lying on the slope, that closes in as the bike comes down.
-- One mesh for everyone, rewritten on the ticks somebody is in the air.

local LowPoly = require("lib/lowpoly")

local sin, cos, floor, min = math.sin, math.cos, math.floor, math.min
local vec = vector.create
local magnitude = vector.magnitude

local RIDERS = 8
local SEGMENTS = 14
local ROOM = RIDERS * (SEGMENTS * 2 + 6)
local RADIUS = 150.0
local MIN_HEIGHT = 0.45 -- Wheels this far off the ground before the ring shows.
local GLOW = 2 -- surface.wgsl: props with this finish light up.

local function new()
	local id, err = world.mesh({ { data = buffer.create(ROOM * 96), surface = 3, roughness = 0.9 } }, { reshape = RADIUS, solid = false, visible = true })
	if not id then error(`landing: {err}`) end
	local lp = LowPoly.new(ROOM)
	local self = {}
	local origin = vec(0, 0, 0)
	local drawn = false

	-- Once a tick, with the riders as the game keeps them (bike, color, out,
	-- respawn_left).
	function self.update(riders: { any }, c: any, centre: vector)
		local any_up = false
		for _, r in riders do
			local b = r.bike
			if not r.out and r.respawn_left <= 0.0 and not b.grounded and not b.crashed then
				local ground = c.height(b.s, b.d)
				local up = b.y - ground
				if up > MIN_HEIGHT then
					if not any_up then
						any_up = true
						lp.clear()
						lp.finish(GLOW)
						if magnitude(centre - origin) > 60.0 then origin = vec(floor(centre.x), floor(centre.y), floor(centre.z)) end
					end
					local gs, gd = c.gradient(b.s, b.d)
					local outer = 0.6 + 0.16 * min(up, 5.0)
					local inner = outer - 0.22
					local appear = min(1.0, (up - MIN_HEIGHT) / 0.3)
					local function at(a: number, radius: number): vector
						local ds, dd = cos(a) * radius, sin(a) * radius
						local x, y, z = c.world(b.s + ds, b.d + dd, ground + gs * ds + gd * dd + 0.09)
						return vec(x, y, z) - origin
					end
					local col = r.color
					for i = 0, SEGMENTS - 1 do
						local a0, a1 = i / SEGMENTS * 6.2832, (i + 1) / SEGMENTS * 6.2832
						lp.quad(at(a0, inner * appear), at(a0, outer * appear), at(a1, outer * appear), at(a1, inner * appear), col)
					end
					-- The spot itself.
					local mid = at(0.0, 0.0)
					for i = 0, 5 do
						lp.tri(mid, at(i / 6 * 6.2832, 0.2), at((i + 1) / 6 * 6.2832, 0.2), col)
					end
				end
			end
		end
		if any_up or drawn then
			if not any_up then lp.clear() end
			lp.close()
			world.reshape(id, 1, lp.buf)
			world.set(id, { pos = origin })
			drawn = any_up
		end
	end

	function self.clear()
		lp.clear()
		lp.close()
		world.reshape(id, 1, lp.buf)
		drawn = false
	end

	return self
end

return { new = new }
