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

-- Candidate lines a bot scores per tick while it picks its way (of about twenty).
local LINES_PER_TICK = 4

local function new(seed: number, skill: number)
	local rng = Rng.new(seed)
	local self = { skill = skill }
	local target_d = 0.0
	local rethink = 0.0
	local caution = 0.0 -- > 0 while the chosen line has a ledge coming up.
	local stuck = 0.0
	local progress_s = 0.0
	local bold = rng.float() < 0.15 + skill * 0.3 -- Takes the risky lines.

	function self.start_at(d: number)
		target_d = d
		rethink = 0.0
		stuck = 0.0
		scan = nil
	end

	-- Score lines across the slope over the next stretch and aim for the best.
	-- A scan reads the ground some four hundred times, so it is spread over
	-- several ticks (LINES_PER_TICK candidate lines each) from where the bike
	-- was when it started.
	local scan: any = nil

	local function start_scan(b: any, c: any)
		local reach = 18.0 + b.v * 1.6
		local near = {}
		for _, o in c.obstacles_near(b.s + reach * 0.5) do
			if o.s > b.s and o.s < b.s + reach then table.insert(near, o) end
		end
		-- What the slope itself loses over each 1.5 m step: the same for every line.
		local fall = {}
		local u = 2.0
		while u < reach do
			table.insert(fall, c.base_height(b.s + u) - c.base_height(b.s + u + 1.5))
			u += 1.5
		end
		scan = {
			s = b.s, d = b.d, reach = reach, near = near, fall = fall,
			mid = c.valley_mid(b.s + reach * 0.5),
			dd = -Course.CORRIDOR + 1.5, best = b.d, best_cost = huge, best_ledge = false,
		}
	end

	local function score_line(sc: any, c: any, dd: number)
		local s0, d0, reach = sc.s, sc.d, sc.reach
		local cost = abs(dd - d0) * 0.12 + (dd - sc.mid) * (dd - sc.mid) * 0.002
		local ledge = false
		local u = 2.0
		local n = 1
		-- Once the line has settled on dd (12 m out), the ground 1.5 m on is
		-- the next sample: carry it over instead of reading it twice.
		local carried: number? = nil
		while u < reach do
			local s = s0 + u
			-- The line drifts from here to dd as we ride towards it.
			local d = lerp(d0, dd, clamp(u / 12.0, 0.0, 1.0))
			local here = carried or c.height_rough(s, d)
			local beyond = c.height_rough(s + 1.5, d)
			carried = if u >= 12.0 then beyond else nil
			-- Height lost over the next 1.5 m beyond what the slope itself loses.
			local drop = here - beyond - sc.fall[n]
			if drop > 1.2 then
				cost += drop * (if drop > 2.5 then 6.0 else 1.5)
				ledge = true
			end
			if c.in_water(s, d) then cost += 0.3 end
			if not c.inside(s, d, 1.0) then cost += 3.0 end
			if c.water_depth(s, d) > 0.2 then cost += 4.0 end
			u += 1.5
			n += 1
		end
		for _, o in sc.near do
			local d_at = lerp(d0, dd, clamp((o.s - s0) / 12.0, 0.0, 1.0))
			if abs(o.d - d_at) < o.r + 1.1 then
				cost += if o.kind == "rock" and o.r < 0.6 then 1.0 else 6.0
			end
		end
		cost += rng.float() * (1.0 - skill) * 3.0
		if cost < sc.best_cost then
			sc.best_cost, sc.best, sc.best_ledge = cost, dd, ledge
		end
	end

	local function finish_scan(sc: any, b: any, c: any)
		local reach = sc.reach
		target_d = sc.best
		caution = if sc.best_ledge then 1.0 else 0.0
		-- A big cliff coming up: head for the nearest chute in good time.
		local band = c.band_ahead(b.s, reach + 25.0)
		-- Ledges lie slanted: what counts is where this one crosses the bot's line.
		local edge = if band then c.band_edge_s(band, b.d) else 0.0
		if band and band.h > 3.0 and edge > b.s - 1.0 then
			local pick = huge
			for _, chute in band.chutes do
				if abs(chute.d - b.d) < abs(pick - b.d) then pick = chute.d end
			end
			if pick < huge then
				target_d = pick
				if edge - b.s < 30.0 then caution = 1.0 end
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

	local function advance_scan(b: any, c: any)
		local sc = scan
		for _ = 1, LINES_PER_TICK do
			if sc.dd > Course.CORRIDOR - 1.5 then
				scan = nil
				finish_scan(sc, b, c)
				return
			end
			score_line(sc, c, sc.dd)
			sc.dd += 1.5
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
			scan = nil
		end
		rethink -= dt
		if rethink <= 0.0 and not scan then
			rethink = lerp(0.5, 0.2, skill) + rng.float() * 0.15
			start_scan(b, c)
		end
		if scan then advance_scan(b, c) end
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
		-- Set pieces with one sure way through: keep to the trail. A bold
		-- bot takes a fork's quick side and the big ramp.
		local guide = c.guide_at(b.s + look)
		if guide then
			local kind = guide.kind
			target_d = c.trail_d(b.s + look)
			if kind == "ridge" then
				target_v = min(target_v, 5.5 + skill * 1.5)
			elseif kind == "fork" and bold then
				target_d = guide.rd
				-- The gap wants speed.
				if guide.gs > b.s then target_v = max(target_v, 11.0) end
			elseif kind == "mega" and bold then
				local lip = guide.lips[1]
				if lip.s > b.s - 2.0 then
					target_d = lip.d
					target_v = max(target_v, 11.0)
				end
			end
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
