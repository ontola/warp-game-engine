--!strict
-- A computer rider using ordinary controls. There is no rail to follow, so it
-- reads the slope ahead: it scores a fan of lines for cliffs, trees and
-- boulders, picks the cheapest, and brakes for whatever that line throws at it.

local Rng = require("lib/rng")
local Bike = require("lib/bike")
local Course = require("lib/course")

local abs, min, max, sin, cos, atan2, sqrt = math.abs, math.min, math.max, math.sin, math.cos, math.atan2, math.sqrt
local clamp = math.clamp
local huge = math.huge

local function lerp(a: number, b: number, t: number): number
	return a + (b - a) * t
end
local function sign(x: number): number
	return if x > 0 then 1 elseif x < 0 then -1 else 0
end

local function new(seed: number, skill: number)
	local rng = Rng.new(seed)
	local self = { skill = skill }
	local target_d = 0.0
	local rethink = 0.0
	local caution = 0.0 -- > 0 while the chosen line has a ledge coming up.
	local stuck = 0.0
	local progress_s = 0.0

	function self.start_at(d: number)
		target_d = d
		rethink = 0.0
		stuck = 0.0
	end

	-- Score lines across the slope over the next stretch and aim for the best.
	local function choose_line(b: any, c: any)
		local reach = 18.0 + b.v * 1.6
		local near = {}
		for _, o in c.obstacles_near(b.s + reach * 0.5) do
			if o.s > b.s and o.s < b.s + reach then table.insert(near, o) end
		end
		local best, best_cost, best_ledge = b.d, huge, false
		local mid = c.valley_mid(b.s + reach * 0.5)
		local dd = -Course.CORRIDOR + 1.5
		while dd <= Course.CORRIDOR - 1.5 do
			local cost = abs(dd - b.d) * 0.12 + (dd - mid) * (dd - mid) * 0.002
			local ledge = false
			local u = 2.0
			while u < reach do
				local s = b.s + u
				-- The line drifts from here to dd as we ride towards it.
				local d = lerp(b.d, dd, clamp(u / 12.0, 0.0, 1.0))
				-- Height lost over the next 1.5 m beyond what the slope itself loses.
				local drop = c.height_rough(s, d) - c.height_rough(s + 1.5, d) - (c.base_height(s) - c.base_height(s + 1.5))
				if drop > 1.2 then
					cost += drop * (if drop > 2.5 then 6.0 else 1.5)
					ledge = true
				end
				if c.in_water(s, d) then cost += 0.3 end
				if not c.inside(s, d, 1.0) then cost += 3.0 end
				if c.water_depth(s, d) > 0.2 then cost += 4.0 end
				u += 1.5
			end
			for _, o in near do
				local d_at = lerp(b.d, dd, clamp((o.s - b.s) / 12.0, 0.0, 1.0))
				if abs(o.d - d_at) < o.r + 1.1 then
					cost += if o.kind == "rock" and o.r < 0.6 then 1.0 else 6.0
				end
			end
			cost += rng.float() * (1.0 - skill) * 3.0
			if cost < best_cost then
				best_cost, best, best_ledge = cost, dd, ledge
			end
			dd += 1.5
		end
		target_d = best
		caution = if best_ledge then 1.0 else 0.0
		-- A big cliff coming up: head for the nearest chute in good time.
		local band = c.band_ahead(b.s, reach + 25.0)
		if band and band.h > 3.0 then
			local pick = huge
			for _, chute in band.chutes do
				if abs(chute.d - b.d) < abs(pick - b.d) then pick = chute.d end
			end
			if pick < huge then
				target_d = pick
				if band.s - b.s < 30.0 then caution = 1.0 end
			end
		end
		-- A gorge: line up with a rock bridge well before it.
		local gorge = c.section_at(b.s + reach + 10.0, "chasm") or c.section_at(b.s + 12.0, "chasm") or c.section_at(b.s, "chasm")
		if gorge and gorge.cs + gorge.w > b.s then
			local pick = huge
			for _, br in gorge.bridges do
				if abs(br.d - b.d) < abs(pick - b.d) then pick = br.d end
			end
			if pick < huge then
				target_d = pick
				if gorge.cs - b.s < 30.0 then caution = 1.0 end
			end
		end
	end

	-- Controls for this moment: steer, pedal, brake, hop.
	function self.think(b: any, c: any, dt: number): (number, number, number, boolean)
		if b.crashed then return 0, 0, 0, false end
		-- Stuck against something: pick a line well to one side.
		if b.s > progress_s + 1.0 or b.s < progress_s - 5.0 then
			progress_s = b.s
			stuck = 0.0
		else
			stuck += dt
		end
		if stuck > 0.8 then
			stuck = 0.0
			progress_s = b.s
			target_d = b.d + (if rng.float() < 0.5 then 4.0 else -4.0)
			rethink = 1.5
		end
		rethink -= dt
		if rethink <= 0.0 then
			rethink = lerp(0.5, 0.2, skill) + rng.float() * 0.15
			choose_line(b, c)
		end
		if not b.grounded then
			-- In the air: square the bike up for the landing and keep off the levers.
			return clamp(-b.yaw * 3.0, -1.0, 1.0), 0, 0, false
		end
		-- Rough ground and steep pitches want a calmer pace.
		local steep = (c.height_rough(b.s + 4.0, b.d) - c.height_rough(b.s + 8.0, b.d)) / 4.0
		local target_v = 7.0 + skill * 3.5 - max(0.0, steep - 0.3) * 8.0
		if caution > 0.0 then target_v = min(target_v, 4.5 + skill) end
		if c.in_water(b.s + 4.0, b.d) then target_v = min(target_v, 7.0) end
		local look = 5.0 + b.v * 0.4
		-- In a gully there is only one way down: follow the path.
		local gully = c.section_at(b.s + look, "gully")
		if gully and c.gully_fade(gully, b.s + look) > 0.2 then
			target_d = c.gully_line(gully, b.s + look)
			target_v = min(target_v, 6.0 + skill * 1.5)
		end
		local desired = atan2(target_d - b.d, look)
		local across = c.height_rough(b.s, b.d + 0.5) - c.height_rough(b.s, b.d - 0.5)
		local rate = Bike.turn_rate(b.v)
		local feed = -c.curvature(b.s) * b.v * cos(b.psi) * Bike.path_scale(c, b.s, b.d) / max(0.4, rate)
		-- Lean into the side slope so it doesn't drag us off the line.
		local steer = clamp((desired - b.psi) * 3.0 + feed + across * 0.6, -1.0, 1.0)
		-- Never ask the tyres for more than they have.
		local hold = Bike.GRIP * c.grip(b.s, b.d, 0.5) / max(b.v, 1.0) / rate
		steer = clamp(steer, -hold, hold)
		-- Something solid right in front: swerve and scrub speed.
		local hx, hy = cos(b.psi), sin(b.psi)
		local hop = false
		for _, o in c.obstacles_near(b.s) do
			local small = o.r < 0.6
			if not (o.kind == "rock" and small) then
				local rs, rd = o.s - b.s, o.d - b.d
				local along = rs * hx + rd * hy
				if along >= 0.0 and along <= 3.0 + b.v * 0.5 then
					local side = hx * rd - hy * rs
					if abs(side) < o.r + 0.7 then
						steer = if abs(side) > 0.05 then -sign(side) else 1.0
						target_v = min(target_v, 4.0)
					end
				end
			end
			if small and b.invulnerable <= 0.0 then
				local ahead = o.s - b.s
				if ahead > 0.6 and ahead < 1.2 + b.v * 0.12 and abs(o.d - b.d) < o.r + 0.4 then
					hop = rng.float() < 0.4 + skill * 0.6
				end
			end
		end
		target_v = max(target_v, 2.5)
		local pedal, brake = 0.0, 0.0
		if b.v < target_v - 0.6 then
			pedal = 1.0
		elseif b.v > target_v + 0.4 then
			brake = clamp((b.v - target_v) / 2.5, 0.25, 1.0)
		end
		return steer, pedal, brake, hop
	end

	return self
end

return { new = new }
