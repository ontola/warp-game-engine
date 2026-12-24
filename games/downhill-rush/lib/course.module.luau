--!strict
-- A procedurally generated mountainside. A broad trail offers a way down;
-- riders can choose their own line through cliff bands, boulder fields,
-- forest, scree and streams.
--
-- Everything lives in mountain space: `s` is the distance along the fall line
-- (downhill), `d` the sideways offset (positive is the rider's right). Height
-- is the analytic function `height(s, d)`; the drawn terrain samples the same
-- function, so what you see is what you ride.
--
-- Building a mountain takes a while, so it is done in slices: call
-- `course.step()` once a tick until it returns true (or `course.finish()` in a
-- test). Everything but the obstacles is ready after `new`.

local Rng = require("lib/rng")

local floor, abs, sin, cos, sqrt, exp, max, min = math.floor, math.abs, math.sin, math.cos, math.sqrt, math.exp, math.max, math.min
local atan2, noise, huge, pi = math.atan2, math.noise, math.huge, math.pi
local TAU = pi * 2

local DS = 1.0
local CORRIDOR = 26.0 -- The valley floor never reaches further than this either side.
local TRACK_HALF = 3.4 -- Half width of the start and finish gates.
local EDGE = 70.0 -- Terrain extends this far sideways.
local START_LINE = 50.0 -- Riders line up here, with hillside behind for the camera.
local RUNOUT = 60.0

local GRASS, DIRT, ROCK, SCREE, WATER, ICE, TRAIL, ASPHALT, WOOD, ROOF = 0, 1, 2, 3, 4, 5, 6, 7, 8, 9

local BIOMES = { "alpine", "forest", "autumn", "desert", "snow" }
local DIFFICULTIES = { "easy", "normal", "hard", "extreme" }
-- Indexed by difficulty + 1.
local HAZARD = { 0.6, 1.0, 1.15, 1.3 } -- Cliff band height.
local STEEP = { 0.82, 1.0, 1.1, 1.2 } -- Grade.
local DENSITY = { 0.55, 1.0, 1.3, 1.6 } -- Trees and rocks on the open slope.
local GAP = { 1.35, 1.0, 0.88, 0.78 } -- Gully and slalom lane width.
local GORGE = { -1.5, 0.0, 0.8, 1.6 } -- Extra gorge width, m.
local BRIDGE = { 1.0, 0.0, -0.3, -0.5 } -- Extra bridge width, m.
local CRASH_TOLERANCE = 1.15
local TRAIL_HALF = { 4.8, 4.2, 3.8, 3.5 } -- Half width of the trail kept clear of trees.
local PACE = { { 1.5, 0.07, 5.5 }, { 2.0, 0.1, 7.0 }, { 2.5, 0.12, 8.0 }, { 3.0, 0.15, 9.0 } } -- Camera: start, ramp, top speed.
local ROUGH_HALF = 24
local BAND_REACH = 16.0 -- A ledge's edge strays at most this far up or down the slope from its `s`.
local CHASM_REACH = 8.0 -- And a gorge's centre line this far.
local SCREEN_HOME = pi / 4 -- The usual way down the screen: an eighth turn to the right of straight down.
local SCREEN_TURN = 1.0 -- Which way the camera turns to move the run to the right on screen.

local function clamp(x: number, lo: number, hi: number): number
	return if x < lo then lo elseif x > hi then hi else x
end

local function lerp(a: number, b: number, t: number): number
	return a + (b - a) * t
end

local function smoothstep(a: number, b: number, x: number): number
	local t = (x - a) / (b - a)
	if t <= 0 then return 0 end
	if t >= 1 then return 1 end
	return t * t * (3 - 2 * t)
end

local function contains(list: { string }, v: string): boolean
	for _, x in list do
		if x == v then return true end
	end
	return false
end

local function new(p_seed: number, p_length: number?, p_difficulty: number?, p_biome: string?)
	local seed = floor(p_seed)
	local difficulty = clamp(floor(p_difficulty or 1), 0, 3)
	local dk = difficulty + 1
	local length = p_length or 900.0
	local total = length + RUNOUT
	local rng = Rng.new(seed)
	local biome = BIOMES[1 + rng.u32() % #BIOMES]
	if p_biome and contains(BIOMES, p_biome) then biome = p_biome end
	local snow = biome == "snow"

	-- Smooth noise, three octaves, about -1..1. `math.noise` has no seed, so
	-- the seed picks the slice of 3D noise this mountain is cut from.
	local Z = (seed % 9973) * 0.731 + 0.37
	local Z2, Z3, ZD = Z + 17.31, Z + 41.77, Z + 77.13
	local F = 0.012
	local function n2(x: number, y: number): number
		x *= F
		y *= F
		return (noise(x, y, Z) + 0.5 * noise(x * 2, y * 2, Z2) + 0.25 * noise(x * 4, y * 4, Z3)) * 0.95
	end
	local function detail(x: number, y: number): number
		return noise(x * 0.35, y * 0.35, ZD) * 1.6
	end

	local n = floor(total / DS) + 2
	local smax = n - 1.001
	local theta, cx, cz, base, curv, view = table.create(n, 0), table.create(n, 0), table.create(n, 0), table.create(n, 0), table.create(n, 0), table.create(n, 0)
	local screen = table.create(n, 0)
	local trail, trail_widths = table.create(n, 0), table.create(n, 0)
	local sections: { any } = {}
	local bands: { any } = {}
	local roads: { any } = {}
	local streams: { any } = {}
	local obstacles: { any } = {}
	local buckets: { [number]: { any } } = {}
	local merged: { [number]: { any } } = {}

	local function sample(arr: { number }, s: number): number
		local f = if s < 0 then 0 elseif s > smax then smax else s
		local i = floor(f)
		local a = arr[i + 1]
		return a + (arr[i + 2] - a) * (f - i)
	end

	-- How wild the ground is. Start and finish are ordinary places on the
	-- mountain; only around the grid the ground calms down a little.
	local function wild_at(s: number): number
		if s > START_LINE - 30.0 then return lerp(0.75, 1.0, smoothstep(START_LINE - 4.0, START_LINE + 22.0, s)) end
		return lerp(1.0, 0.75, smoothstep(START_LINE - 60.0, START_LINE - 30.0, s))
	end

	-- Things that only depend on s, tabulated once per metre.
	local wild_t, mid_t, el_t, er_t, rise_l, rise_r = table.create(n, 0), table.create(n, 0), table.create(n, 0), table.create(n, 0), table.create(n, 0), table.create(n, 0)
	for j = 1, n do
		local s = (j - 1) * DS
		local w = wild_at(s)
		-- The valley floor drifts from side to side and swells and narrows,
		-- each bank on its own, so the way down never runs straight for long.
		local mid = w * 11.0 * n2(s * 0.75 + 3000.0, 0.0)
		local l = 10.0 + 8.0 * (0.5 + 0.5 * n2(s * 1.3 + 5000.0, 0.0))
		local r = 10.0 + 8.0 * (0.5 + 0.5 * n2(s * 1.3 + 9000.0, 0.0))
		wild_t[j] = w
		mid_t[j] = mid
		el_t[j] = lerp(-CORRIDOR + 6.0, clamp(mid - l, -CORRIDOR, CORRIDOR - 20.0), w)
		er_t[j] = lerp(CORRIDOR - 6.0, clamp(mid + r, -CORRIDOR + 20.0, CORRIDOR), w)
		rise_l[j] = clamp(0.55 + 0.75 * n2(s * 0.9 + 8800.0, 0.0), 0.08, 1.0)
		rise_r[j] = clamp(0.55 + 0.75 * n2(s * 0.9 + 7700.0, 0.0), 0.08, 1.0)
	end

	-- Where the valley walls start on the left and right. Never wider than
	-- CORRIDOR; at the start and finish the valley is full width.
	local function edges(s: number): (number, number)
		return sample(el_t, s), sample(er_t, s)
	end

	-- Middle of the valley floor at s, wandering left and right of the fall line.
	local function valley_mid(s: number): number
		return sample(mid_t, s)
	end

	local function inside(s: number, d: number, margin: number?): boolean
		local l, r = edges(s)
		local m = margin or 0.0
		return d > l + m and d < r - m
	end

	-- Open the valley to its full width over a stretch, for set pieces that
	-- need the room.
	local function widen(from: number, len: number)
		for j = max(1, floor(from - 14.0)), min(n, floor(from + len + 14.0) + 1) do
			local at = (j - 1) * DS
			local t = smoothstep(from - 14.0, from, at) * (1.0 - smoothstep(from + len, from + len + 14.0, at))
			el_t[j] = lerp(el_t[j], -CORRIDOR + 2.0, t)
			er_t[j] = lerp(er_t[j], CORRIDOR - 2.0, t)
			mid_t[j] = lerp(mid_t[j], 0.0, t)
		end
	end

	-- ── Sections ────────────────────────────────────────────────────────────

	local function plan_sections()
		local bag: { string } = {}
		local last = ""
		local s = START_LINE + 22.0
		local village_done, mega_done = false, false
		local mega_from = START_LINE + (length - START_LINE) * rng.range(0.3, 0.6)
		while s < length - 70.0 do
			if #bag == 0 then
				bag = { "band", "band", "turn", "flat", "kicker", "gully", "slalom", "open", "chasm", "lake",
					"fork", "ridge", "traverse", "wood", "rockfall", "herd" }
				if biome == "desert" then
					bag = { "band", "band", "turn", "kicker", "gully", "slalom", "chasm", "chasm", "open",
						"fork", "ridge", "traverse", "wood", "rockfall", "herd" }
				elseif biome ~= "alpine" then
					table.insert(bag, "lake")
				end
				-- One village a mountain at most.
				if not village_done then table.insert(bag, "village") end
				for k = #bag, 2, -1 do
					local m = rng.int(1, k)
					bag[k], bag[m] = bag[m], bag[k]
				end
			end
			local kind = table.remove(bag) :: string
			if kind == last and #bag > 0 then
				table.insert(bag, 1, kind)
				kind = table.remove(bag) :: string
			end
			-- Every mountain has one huge ramp, somewhere in its middle.
			if not mega_done and s > mega_from then
				table.insert(bag, kind)
				kind = "mega"
			end
			if kind == "mega" then mega_done = true end
			if kind == "village" then village_done = true end
			last = kind
			local sec: any = { kind = kind, s = s, len = 30.0, grade = -1.0 }
			if kind == "band" then
				local big = rng.chance(0.5)
				local h = (if big then rng.range(4.5, 7.0) else rng.range(1.4, 2.6)) * HAZARD[dk]
				-- The shelf above a ledge rises out of the slope; keep it gentle
				-- enough that a rider who stalls there can still roll on.
				local approach = max(rng.range(14.0, 20.0), h * 4.2)
				-- No two ledges alike. Each lies at its own slant across the
				-- slope, bends into a bay or round a nose, and wanders along
				-- its edge; some peter out to one side, some are broken into
				-- high and low stretches, some drop in two steps.
				local slant = if rng.chance(0.25) then rng.range(-0.12, 0.12) else rng.range(0.25, 0.75) * (if rng.chance(0.5) then 1.0 else -1.0)
				local bow = if rng.chance(0.3) then rng.range(4.0, 8.0) * (if rng.chance(0.5) then 1.0 else -1.0) else rng.range(-2.5, 2.5)
				local reach = BAND_REACH
				local b = {
					s = s + reach + approach + 4.0, h = h, approach = approach, chutes = {} :: { any }, reach = reach,
					slant = slant, bow = bow,
					w1 = rng.range(1.2, 3.2), f1 = rng.range(0.09, 0.2), p1 = rng.float() * TAU,
					w2 = rng.range(0.5, 1.4), f2 = rng.range(0.3, 0.55), p2 = rng.float() * TAU,
					-- Height along the edge: `fade` is the side (-1 left, 1 right)
					-- on which it runs out into the slope, `broken` how far the
					-- low stretches sink, `steps` one drop or two.
					fade = if rng.chance(0.3) then (if rng.chance(0.5) then 1.0 else -1.0) else 0.0,
					fade_at = rng.range(3.0, 12.0),
					broken = if rng.chance(0.35) then rng.range(0.35, 0.55) else 0.2,
					steps = if h > 2.4 and rng.chance(0.3) then 2 else 1,
					tread = rng.range(4.0, 6.5),
				}
				local el, er = edges(b.s)
				for _ = 1, (if big then rng.int(1, 2) else rng.int(2, 3)) do
					table.insert(b.chutes, { d = rng.range(el + 4.0, er - 4.0), w = rng.range(2.5, 4.5) })
				end
				-- The marked route has a generous chute; other lines remain technical.
				b.chutes[1].w = max(b.chutes[1].w, TRAIL_HALF[dk] * 2.0 + 1.2)
				-- The slant turns about the marked chute, so `b.s` is where the
				-- trail meets the ledge.
				b.d0 = b.chutes[1].d
				table.insert(bands, b)
				sec.len = reach * 2.0 + approach + 16.0
				sec.grade = 0.42
				sec.band = b
			elseif kind == "turn" then
				sec.len = rng.range(52.0, 60.0)
				sec.angle = rng.range(1.0, 1.25)
				sec.grade = rng.range(0.3, 0.45)
			elseif kind == "flat" then
				sec.len = rng.range(25.0, 40.0)
				sec.grade = 0.08
			elseif kind == "kicker" then
				sec.len = 40.0
				sec.grade = 0.34
				sec.lips = {}
				local d0 = rng.range(-CORRIDOR + 6.0, CORRIDOR - 6.0)
				for k = 0, rng.int(1, 3) - 1 do
					local d = d0 + (k - 1) * rng.range(9.0, 12.0) * (if d0 < 0.0 then 1.0 else -1.0)
					local ls = s + 20.0 + rng.range(-4.0, 4.0)
					local el, er = edges(ls)
					table.insert(sec.lips, { s = ls, d = clamp(d, el + 4.0, er - 4.0), w = rng.range(2.5, 4.0), h = rng.range(1.0, 1.6), run = rng.range(5.0, 7.0) })
				end
			elseif kind == "gully" then
				sec.len = rng.range(55.0, 80.0)
				sec.grade = 0.5
				sec.d0 = rng.range(-3.0, 3.0)
				sec.amp = rng.range(2.5, 4.5)
				sec.freq = TAU / rng.range(26.0, 40.0)
				sec.hw = max(3.0, 3.5 * GAP[dk])
			elseif kind == "slalom" then
				sec.len = rng.range(40.0, 55.0)
				sec.grade = 0.36
			elseif kind == "open" then
				sec.len = rng.range(20.0, 40.0)
			elseif kind == "lake" then
				-- A tarn on a bench: flat water you can ride round, or into.
				sec.len = rng.range(34.0, 44.0)
				sec.grade = 0.05
				sec.cs = s + sec.len * 0.5
				sec.rs = rng.range(8.0, 12.0)
				sec.rd = rng.range(6.0, 10.0)
				local el, er = edges(sec.cs)
				sec.cd = rng.range(el + sec.rd * 0.4, er - sec.rd * 0.4)
				sec.frozen = snow
			elseif kind == "chasm" then
				-- A gorge right across the slope: cross on a rock bridge, or
				-- hit the ramp and fly it.
				sec.len = 34.0 + CHASM_REACH * 2.0
				sec.grade = 0.3
				sec.cs = s + 22.0 + CHASM_REACH
				sec.slant = if rng.chance(0.3) then 0.0 else rng.range(0.15, 0.45) * (if rng.chance(0.5) then 1.0 else -1.0)
				sec.w = rng.range(5.5, 7.5) + GORGE[dk]
				sec.depth = rng.range(9.0, 14.0)
				local el, er = edges(sec.cs)
				sec.bridges = {}
				for _ = 1, (if difficulty == 0 then 2 else rng.int(1, 2)) do
					table.insert(sec.bridges, { d = rng.range(el + 3.0, er - 3.0), w = rng.range(1.8, 2.6) + BRIDGE[dk] })
				end
				local rd = rng.range(el + 4.0, er - 4.0)
				for _, br in sec.bridges do
					if abs(rd - br.d) < 6.0 then rd = clamp(br.d + (if br.d < 0.0 then 7.0 else -7.0), el + 4.0, er - 4.0) end
				end
				sec.ramp = { d = rd, w = 2.6, h = 1.5, run = 6.0 }
				-- The gorge slants about its first crossing.
				sec.d0 = sec.bridges[1].d
				-- Some crossings are plank bridges.
				for _, br in sec.bridges do
					br.wood = rng.chance(0.5)
				end
			elseif kind == "fork" then
				-- A rock rib splits the valley. The trail takes the broad side
				-- and winds; the narrow side is a straight, packed line with a
				-- gap to clear: quicker, if you make it.
				sec.len = rng.range(70.0, 85.0)
				sec.grade = 0.38
				widen(s, sec.len)
				sec.side = if rng.chance(0.5) then 1.0 else -1.0
				sec.div = sec.side * rng.range(4.5, 6.5)
				sec.rd = sec.div + sec.side * 7.0
				sec.sd = sec.div - sec.side * 9.0
				sec.gs = s + sec.len * rng.range(0.5, 0.62)
				sec.gw = rng.range(4.2, 5.4) + GORGE[dk] * 0.5
				sec.depth = rng.range(8.0, 11.0)
				sec.ramp = { d = sec.rd, w = 2.4, h = 1.3, run = 6.0 }
				sec.phase = rng.float() * TAU
			elseif kind == "ridge" then
				-- A crest with the ground fallen away on both sides.
				sec.len = rng.range(50.0, 65.0)
				sec.grade = 0.3
				sec.d0 = rng.range(-3.0, 3.0)
				sec.amp = rng.range(1.2, 2.8)
				sec.freq = TAU / rng.range(36.0, 50.0)
				sec.hw = max(1.9, 2.5 * GAP[dk])
				sec.depth = rng.range(8.0, 11.0)
			elseif kind == "mega" then
				-- The big one: a long steep run-in, a lip as high as a rider,
				-- and the slope falling away underneath.
				sec.len = 84.0
				widen(s, sec.len)
				sec.grades = function(at: number): number
					local u = at - s
					return if u < 32.0 then 0.55 elseif u < 39.0 then 0.25 elseif u < 68.0 then 0.82 else 0.12
				end
				sec.grade = 0.5
				local ld = rng.range(-3.0, 3.0)
				sec.lips = { { s = s + 37.0, d = ld, w = 3.2, h = 3.0, run = 13.0 } }
				sec.side = if rng.chance(0.5) then 1.0 else -1.0
				sec.sd = ld + sec.side * 9.5
			elseif kind == "traverse" then
				-- The way swings across the slope and runs along it on a bench,
				-- the hill up one side and down the other, then swings back.
				sec.len = rng.range(105.0, 120.0)
				sec.swing = 30.0
				sec.angle = rng.range(0.9, 1.15)
				sec.grade = 0.2
			elseif kind == "wood" then
				-- Things somebody built: a log ride, a wall ride, a plank kicker.
				sec.len = 50.0
				sec.grade = 0.3
				local td = valley_mid(s + 25.0) + rng.range(-2.0, 2.0)
				local side = if rng.chance(0.5) then 1.0 else -1.0
				sec.td = td
				sec.skinny = { s = s + 9.0, len = rng.range(15.0, 20.0), d = td + side * rng.range(6.0, 7.5), hw = 0.9, h = rng.range(0.9, 1.3) }
				sec.wall = { s = s + 14.0, len = rng.range(14.0, 18.0), d = td - side * rng.range(6.5, 8.0), side = -side, h = rng.range(2.4, 3.0), w = 3.4 }
				sec.lips = { { s = s + 40.0, d = td + side * rng.range(5.5, 7.0), w = 1.7, h = 1.25, run = 5.0 } }
			elseif kind == "village" then
				-- A few houses on a shelf. The street runs through the middle;
				-- two barns are dug into the slope, so their roofs are ramps.
				sec.len = 72.0
				sec.grade = 0.22
				widen(s, sec.len)
				sec.sd = rng.range(-2.5, 2.5)
				local side = if rng.chance(0.5) then 1.0 else -1.0
				sec.lips = {
					{ s = s + 26.0, d = sec.sd + side * 8.5, w = 2.8, h = 2.4, run = 8.5 },
					{ s = s + 52.0, d = sec.sd - side * 8.5, w = 2.8, h = 2.4, run = 8.5 },
				}
			elseif kind == "rockfall" then
				-- Steep and loose: boulders come down across it (see traffic).
				sec.len = rng.range(48.0, 60.0)
				sec.grade = 0.5
				sec.slide = rng.chance(0.4)
				sec.from = if rng.chance(0.5) then 1.0 else -1.0
			elseif kind == "herd" then
				-- A quiet bench a herd crosses (see traffic).
				sec.len = 34.0
				sec.grade = 0.16
				sec.from = if rng.chance(0.5) then 1.0 else -1.0
			end
			table.insert(sections, sec)
			s += sec.len + rng.range(8.0, 18.0)
		end
	end

	local function section_at(s: number, kind: string?): any
		for _, sec in sections do
			if s >= sec.s and s < sec.s + sec.len and (kind == nil or sec.kind == kind) then return sec end
		end
		return nil
	end

	-- A narrow crossing on a quiet bench; the trail stays dirt before and after.
	local function plan_roads()
		for _, sec in sections do
			if sec.kind == "flat" or sec.kind == "open" then
				table.insert(roads, {
					s = sec.s + sec.len * 0.5,
					half_width = 3.2,
					min_d = -EDGE,
					max_d = EDGE,
					skew = if floor(sec.s) % 2 == 0 then 0.045 else -0.045,
					phase = (seed % 17) + sec.s * 0.01,
				})
			end
		end
	end

	-- Distance down the mountain at a road centreline's sideways coordinate.
	local function road_line(road: any, d: number): number
		return road.s + road.skew * d + 1.2 * (sin(d / 24.0 + road.phase) - sin(road.phase))
	end

	local function road_at(s: number, d: number?): any
		for _, road in roads do
			if abs(s - road.s) <= road.half_width + 8.0 then
				if d == nil or (d >= road.min_d and d <= road.max_d and abs(s - road_line(road, d)) < road.half_width) then return road end
			end
		end
		return nil
	end

	local function on_road(s: number, d: number, margin: number?): boolean
		local m = margin or 0.0
		for _, road in roads do
			if abs(s - road.s) < 14.0 + m * 1.1 and d >= road.min_d - m and d <= road.max_d + m then
				-- Conservative radius clearance also covers the gentle diagonal/curve.
				if abs(s - road_line(road, d)) < road.half_width + m * 1.1 then return true end
			end
		end
		return false
	end

	-- ── Fall line ───────────────────────────────────────────────────────────

	local function generate_line()
		-- Between the set pieces the fall line wanders gently.
		local plan = table.create(n, 0)
		local i = floor(START_LINE / DS)
		local side = if rng.chance(0.5) then 1.0 else -1.0
		while i < n do
			i += rng.int(6, 24)
			local radius = rng.range(45.0, 110.0)
			local turn_len = rng.int(18, 40)
			if rng.chance(0.7) then side = -side end
			for j = 0, turn_len - 1 do
				if i + j >= n then break end
				plan[i + j + 1] = side / radius * sin(j / turn_len * pi)
			end
			i += turn_len
		end
		-- Steep, steeper, and the set pieces' own grades.
		local grade = table.create(n, 0)
		local g = 0.3
		local target = 0.3
		for j = 0, n - 1 do
			local sj = j * DS
			if j % 30 == 0 then target = rng.range(0.28, 0.55) * STEEP[dk] end
			local sec = section_at(sj)
			local want = if sec and sec.grades then sec.grades(sj) elseif sec and sec.grade >= 0.0 then sec.grade else target
			if want > 0.2 then want *= STEEP[dk] end
			g = lerp(g, want, 0.12)
			-- The start is just a place on the mountain: only the grid itself is
			-- a little gentler, so nobody rolls off before the gate drops.
			local lead = smoothstep(START_LINE - 6.0, START_LINE + 14.0, sj)
			grade[j + 1] = lerp(0.2, g, lead)
		end
		local th, x, z, y = 0.0, 0.0, 0.0, 0.0
		for j = 0, n - 1 do
			local sj = j * DS
			local k = plan[j + 1]
			local sec = section_at(sj, "turn")
			if sec then
				-- A hard swing to one side, away from wherever the valley has wandered.
				if sec.dir == nil then
					sec.dir = if abs(th) > 0.25 then (if th > 0 then -1.0 else 1.0) else (if rng.chance(0.5) then 1.0 else -1.0)
				end
				local t = (sj - sec.s) / sec.len
				k = sec.dir * sec.angle / (0.64 * sec.len) * sin(t * pi)
			end
			sec = section_at(sj, "traverse")
			if sec then
				if sec.dir == nil then
					sec.dir = if abs(th) > 0.15 then (if th > 0 then -1.0 else 1.0) else (if rng.chance(0.5) then 1.0 else -1.0)
				end
				-- Out across the slope, along it, and back.
				local u, sw = sj - sec.s, sec.swing
				if u < sw then
					k = sec.dir * sec.angle / (0.64 * sw) * sin(u / sw * pi)
				elseif u > sec.len - sw then
					k = -sec.dir * sec.angle / (0.64 * sw) * sin((u - (sec.len - sw)) / sw * pi)
				else
					k = 0.0
				end
			end
			local th_next = clamp(th + k * DS, -1.3, 1.3)
			curv[j + 1] = (th_next - th) / DS
			th = th_next
			theta[j + 1] = th
			cx[j + 1] = x
			cz[j + 1] = z
			base[j + 1] = y
			x += sin(th) * DS
			z += cos(th) * DS
			y -= grade[j + 1] * DS
		end
		-- The camera keeps to the valley's overall direction, so bends and
		-- swings show up on screen as riding off to one side.
		local half = 110
		local sum = table.create(n + 1, 0)
		for j = 1, n do
			sum[j + 1] = sum[j] + theta[j]
		end
		for j = 1, n do
			local a, b = max(1, j - half), min(n, j + half)
			view[j] = (sum[b + 1] - sum[a]) / (b - a + 1)
		end
		-- Which way the run heads on screen: `side` is the angle from straight
		-- down the screen, positive towards the right. Most mountains run to
		-- the bottom right, a few to the bottom left or straight down. And
		-- the camera does not follow every hard turn: where it holds, the
		-- riders swing across the screen and ride on in a new direction,
		-- until a later turn (or, failing that, the camera) brings them back.
		local roll = rng.float()
		local home = if roll < 0.74 then SCREEN_HOME elseif roll < 0.87 then -SCREEN_HOME else rng.range(-0.2, 0.2)
		local side = home
		local step = table.create(n, home)
		local from, left_at = 1, -1.0
		local function fill(to: number)
			for j = from, min(n, to) do
				step[j] = side
			end
			from = max(from, to + 1)
		end
		for _, sec in sections do
			if sec.kind == "turn" then
				local a, b = floor(sec.s) + 1, min(n, floor(sec.s + sec.len) + 1)
				local mid = floor((a + b) / 2)
				-- Too long away from home with no turn to bring it back.
				if side ~= home and left_at >= 0.0 and sec.s - left_at > 320.0 then
					fill(floor(left_at + 260.0))
					side = home
				end
				local held = side + (theta[b] - theta[a]) * SCREEN_TURN
				local back = abs(held - home) < abs(side - home) - 0.2
				if abs(held) <= 1.35 and rng.chance(if back then 0.9 elseif side == home then 0.6 else 0.25) then
					fill(mid)
					-- Close to home is home, so it settles instead of drifting.
					side = if abs(held - home) < 0.3 then home else held
					left_at = if side == home then -1.0 else sec.s
				end
			elseif sec.kind == "traverse" then
				-- The camera holds through a traverse, so it runs across the screen.
				local a = floor(sec.s) + 1
				local b = min(n, a + floor(sec.swing))
				local held = side + (theta[b] - theta[a]) * SCREEN_TURN
				if abs(held) <= 1.5 then
					local keep = side
					fill(a + floor(sec.swing * 0.5))
					side = held
					fill(floor(sec.s + sec.len - sec.swing * 0.5) + 1)
					side = keep
				end
			end
		end
		if side ~= home and left_at >= 0.0 and total - left_at > 320.0 then
			fill(floor(left_at + 260.0))
			side = home
		end
		fill(n)
		sum[1] = 0.0
		for j = 1, n do
			sum[j + 1] = sum[j] + step[j]
		end
		for j = 1, n do
			local a, b = max(1, j - half), min(n, j + half)
			screen[j] = (sum[b + 1] - sum[a]) / (b - a + 1)
			view[j] += (SCREEN_HOME - screen[j]) * SCREEN_TURN
		end
	end

	local function heading(s: number): number
		return sample(theta, s)
	end
	local function base_height(s: number): number
		return sample(base, s)
	end

	local function forward(s: number): (number, number)
		local th = heading(s)
		return sin(th), cos(th)
	end

	-- Positive `d` lies on the rider's right. Returns x, z.
	local function right(s: number): (number, number)
		local th = heading(s)
		return -cos(th), sin(th)
	end

	-- ── Set piece shapes ────────────────────────────────────────────────────

	-- Smooth coves and spurs across each ledge, shared by drawing and contact.
	local function band_edge_s(b: any, d: number): number
		local x = d - b.d0
		local q = x / 18.0
		local off = b.slant * x + b.bow * q * q + b.w1 * (sin(d * b.f1 + b.p1) - sin(b.d0 * b.f1 + b.p1)) + b.w2 * sin(d * b.f2 + b.p2)
		-- Eases off towards the limit instead of stopping dead, so a long
		-- slant curls round at the valley sides.
		local lim = b.reach - 1.0
		return b.s + lim * off / sqrt(lim * lim + off * off)
	end

	-- How much of its height a ledge has at d: 0..1.
	local function band_lift(b: any, d: number): number
		local k = 1.0 - b.broken * (0.5 + 0.5 * sin(d * 0.21 + b.p1 * 2.0)) * (0.6 + 0.4 * sin(d * 0.47 + b.p2))
		k *= 0.85 + 0.15 * n2(d * 3.0 + b.s, 0.0)
		if b.fade ~= 0.0 then k *= 1.0 - smoothstep(b.fade_at, b.fade_at + 14.0, (d - b.d0) * b.fade) end
		return k
	end

	local function chasm_center_s(sec: any, d: number): number
		local off = sec.slant * (d - sec.d0) + 1.6 * sin(d * 0.19 + sec.cs * 0.07) + 0.65 * sin(d * 0.41 + seed)
		local lim = CHASM_REACH - 0.5
		return sec.cs + lim * off / sqrt(lim * lim + off * off)
	end

	local function chasm_half(sec: any, d: number): number
		return sec.w * 0.5 + 0.45 * sin(d * 0.29 + sec.cs * 0.11)
	end

	-- 0.6 m: a ledge you fly off. Inside a chute it stretches into a ramp you can roll.
	local function ledge_width(b: any, d: number): number
		local w = 0.6
		local long = max(9.0, b.h * 2.8)
		for _, c in b.chutes do
			local t = 1.0 - smoothstep(c.w * 0.5, c.w * 0.5 + 1.5, abs(d - c.d))
			if t > 0 then w = max(w, lerp(0.6, long, t)) end
		end
		return w
	end

	local function lake_q(sec: any, s: number, d: number): number
		local a = (s - sec.cs) / sec.rs
		local b = (d - sec.cd) / sec.rd
		-- A wobbly shoreline, not an ellipse.
		local ang = atan2(b, a)
		local wob = 1.0 + 0.18 * sin(ang * 3.0 + sec.cs) + 0.1 * sin(ang * 5.0)
		return sqrt(a * a + b * b) / wob
	end

	-- Centre of the gully path at s.
	local function gully_line(sec: any, s: number): number
		return valley_mid(s) + sec.d0 + sec.amp * sin((s - sec.s) * sec.freq)
	end

	local function gully_fade(sec: any, s: number): number
		return smoothstep(sec.s, sec.s + 8.0, s) * (1.0 - smoothstep(sec.s + sec.len - 8.0, sec.s + sec.len, s))
	end

	local function stream_line(st: any, d: number): number
		return st.s + sin(d * st.wiggle + st.phase) * 3.0
	end

	local function ends_fade(sec: any, s: number, m: number): number
		return smoothstep(sec.s, sec.s + m, s) * (1.0 - smoothstep(sec.s + sec.len - m, sec.s + sec.len, s))
	end

	-- The crest of a ridge section at s.
	local function ridge_line(sec: any, s: number): number
		return valley_mid(s) + sec.d0 + sec.amp * sin((s - sec.s) * sec.freq)
	end

	-- The broad, winding side of a fork.
	local function fork_line(sec: any, s: number): number
		return sec.sd + 2.6 * sin((s - sec.s) * TAU / 34.0 + sec.phase) * ends_fade(sec, s, 12.0)
	end

	-- How far a traverse's ground is from level across the slope at d: the
	-- bench itself is flat, the hill climbs on one side and falls on the other.
	local function traverse_tilt(sec: any, s: number, d: number): number
		local x = d - valley_mid(s)
		local ax = abs(x) - 3.6
		if ax <= 0.0 then return 0.0 end
		local th = sample(theta, s)
		return -sin(th) * 0.5 * (if x > 0.0 then 1.0 else -1.0) * min(ax, 15.0) * ends_fade(sec, s, 16.0)
	end

	-- Built things in a `wood` section: the lift of the log ride and the wall
	-- ride at (s, d).
	local function wood_lift(sec: any, s: number, d: number): number
		local h = 0.0
		local sk = sec.skinny
		local u = s - sk.s
		if u > 0.0 and u < sk.len then
			local across = 1.0 - smoothstep(sk.hw, sk.hw + 0.45, abs(d - sk.d))
			if across > 0.0 then h = sk.h * smoothstep(0.0, 3.5, u) * (1.0 - smoothstep(sk.len - 0.5, sk.len, u)) * across end
		end
		local wl = sec.wall
		u = s - wl.s
		if u > 0.0 and u < wl.len then
			local x = (d - wl.d) * wl.side
			if x > 0.0 and x < wl.w + 0.9 then
				local along = smoothstep(0.0, 3.0, u) * (1.0 - smoothstep(wl.len - 3.0, wl.len, u))
				-- A bank that steepens as it rises, with a sheer back.
				local up = (min(x, wl.w) / wl.w) ^ 1.6
				h = max(h, wl.h * along * up * (1.0 - smoothstep(wl.w + 0.3, wl.w + 0.9, x)))
			end
		end
		return h
	end

	-- What is near each metre of the run, so `height` only looks at the few
	-- set pieces that can matter: {secs, bands, streams, road, lake}.
	local near: { any } = table.create(n, false)

	local function build_near()
		local function mark(lo: number, hi: number, field: string, item: any, single: boolean)
			for j = max(1, floor(lo)), min(n, floor(hi) + 2) do
				local e = near[j]
				if not e then
					e = { secs = false, bands = false, streams = false, road = false, lake = false, calm = false }
					near[j] = e
				end
				if single then
					if not e[field] then e[field] = item end
				else
					if not e[field] then e[field] = {} end
					table.insert(e[field], item)
				end
			end
		end
		for _, sec in sections do
			mark(sec.s - 3.0, sec.s + sec.len + 3.0, "secs", sec, false)
			if sec.kind == "lake" then mark(sec.cs - sec.rs * 1.6, sec.cs + sec.rs * 1.6, "lake", sec, true) end
			local k = sec.kind
			if k == "village" or k == "traverse" or k == "mega" or k == "ridge" or k == "wood" then mark(sec.s, sec.s + sec.len, "calm", sec, true) end
		end
		for _, b in bands do
			mark(b.s - b.reach - b.approach - 4.0, b.s + b.reach + max(9.0, b.h * 2.8) * 0.5 + b.tread + 4.0, "bands", b, false)
		end
		for _, st in streams do
			mark(st.s - 8.0, st.s + 8.0, "streams", st, false)
		end
		for _, road in roads do
			mark(road.s - road.half_width - 8.0, road.s + road.half_width + 8.0, "road", road, true)
		end
	end

	local function near_at(s: number): any
		local f = if s < 0 then 0 elseif s > smax then smax else s
		return near[floor(f) + 1]
	end

	-- ── Height ──────────────────────────────────────────────────────────────

	local function height(s: number, d: number): number
		local f = if s < 0 then 0 elseif s > smax then smax else s
		local i = floor(f)
		local t = f - i
		local j = i + 1
		local a = base[j]
		local h = a + (base[j + 1] - a) * t
		a = wild_t[j]
		local wild = a + (wild_t[j + 1] - a) * t
		a = mid_t[j]
		local mid = a + (mid_t[j + 1] - a) * t
		a = el_t[j]
		local ex = a + (el_t[j + 1] - a) * t
		a = er_t[j]
		local ey = a + (er_t[j + 1] - a) * t
		-- Valley walls keep the field together. They wander in and out, so the
		-- valley pinches and opens like a real one. The foot of the hillside is
		-- warped so it runs out in spurs and bays instead of following the
		-- valley like a kerb.
		local dw = d + n2(s * 2.6 + 4400.0, d * 2.6) * 7.0 * wild
		local o = max(dw - ey, ex - dw)
		if o > 0.0 then
			-- Hillsides, not walls: in places they rear up, in others the slope
			-- just carries on sideways and you can ride out across it.
			local rt = if dw > ey then rise_r else rise_l
			a = rt[j]
			local rise = a + (rt[j + 1] - a) * t
			local lump = n2(s * 2.2 + 600.0, d * 2.2)
			h += rise * (o * (0.4 + 0.35 * (lump + 0.5)) + 0.01 * o * o)
			h += n2(s * 1.6, d * 1.6) * min(o * 0.5, 6.0)
		end
		local across = d - mid
		h += 0.003 * across * across

		local e = near[j]
		local calm = 1.0
		if e then
			local lake = e.lake
			if lake then calm = smoothstep(0.9, 1.5, lake_q(lake, s, d)) end
			-- Built and levelled ground: a village shelf, a traverse's bench,
			-- the big ramp's lane, a ridge's crest.
			local cs = e.calm
			if cs then
				local kind = cs.kind
				if kind == "village" then
					calm *= 1.0 - 0.85 * ends_fade(cs, s, 10.0)
				elseif kind == "traverse" then
					calm *= 1.0 - 0.8 * ends_fade(cs, s, 14.0) * (1.0 - smoothstep(3.6, 8.0, abs(d - mid)))
				elseif kind == "mega" then
					calm *= 1.0 - 0.9 * ends_fade(cs, s, 8.0) * (1.0 - smoothstep(4.5, 8.0, abs(d - cs.lips[1].d)))
				elseif kind == "ridge" then
					calm *= 1.0 - 0.7 * ends_fade(cs, s, 6.0)
				elseif kind == "wood" then
					calm *= 1.0 - 0.6 * ends_fade(cs, s, 8.0)
				end
			end
		end
		-- Big knolls and hollows across the whole slope, so the valley floor
		-- rolls instead of lying flat between two banks.
		h += wild * calm * n2(s * 1.3 + 2600.0, d * 1.3) * 2.8
		-- Rolls, spines and hollows, then rubble on top. Calm round a lake and
		-- on a road.
		if e then
			local road = e.road
			if road and d >= road.min_d and d <= road.max_d then
				calm *= 1.0 - 0.92 * (1.0 - smoothstep(road.half_width, road.half_width + 3.0, abs(s - road_line(road, d))))
			end
		end
		wild *= calm
		h += wild * (n2(s * 4.0, d * 4.0) * 1.55 + n2(s * 14.0 + 300.0, d * 14.0) * 0.28)
		h += wild * detail(s, d) * 0.16
		if not e then return h end

		-- Cliff bands.
		local bs = e.bands
		if bs then
			for _, b in bs do
				local u = s - band_edge_s(b, d)
				-- Chutes continue below the ledge: do not cut their ramp short.
				if u >= -b.approach and u <= max(9.0, b.h * 2.8) * 0.5 + b.tread then
					local lift = b.h * band_lift(b, d)
					-- The shelf builds up over the approach, so the ground eases
					-- off before the ledge, then the full height drops away.
					local shelf = smoothstep(-b.approach, -b.approach * 0.35, u)
					local w = ledge_width(b, d)
					local drop = 1.0 - smoothstep(-w * 0.5, w * 0.5, u)
					if b.steps == 2 then
						-- Two drops with a tread between; a chute's ramp runs
						-- through both.
						local wide = smoothstep(0.6, 3.0, w)
						local two = 0.5 * (drop + 1.0 - smoothstep(-w * 0.5, w * 0.5, u - b.tread))
						drop = lerp(two, 1.0 - smoothstep(-w * 0.5, w * 0.5 + b.tread, u), wide)
					end
					h += lift * shelf * drop
				end
			end
		end

		-- Kicker lips, gorges, tarns and gully banks.
		local secs = e.secs
		if secs then
			for _, sec in secs do
				if s >= sec.s - 2.0 and s <= sec.s + sec.len + 2.0 then
					local kind = sec.kind
					if kind == "fork" then
						local x = (d - sec.div) * sec.side
						local fade = ends_fade(sec, s, 10.0)
						-- The rib between the two ways.
						h += fade * 3.2 * (1.0 - smoothstep(1.2, 3.2, abs(x))) * (0.8 + 0.2 * n2(s * 5.0 + 70.0, 0.0))
						if x > 0.0 then
							local u = s - sec.gs
							local half = sec.gw * 0.5
							local ramp = sec.ramp
							if u > -half - ramp.run and u < -half then
								h += ramp.h * ((u + half + ramp.run) / ramp.run) ^ 2.2 * (1.0 - smoothstep(ramp.w, ramp.w + 1.0, abs(d - ramp.d)))
							elseif abs(u) < half then
								h -= sec.depth * (1.0 - smoothstep(half - 0.5, half, abs(u))) * smoothstep(2.6, 3.4, x)
							end
						end
					elseif kind == "ridge" then
						local off = abs(d - ridge_line(sec, s))
						if off > sec.hw then h -= sec.depth * ends_fade(sec, s, 5.0) * smoothstep(sec.hw, sec.hw + 1.4, off) end
					elseif kind == "traverse" then
						h += traverse_tilt(sec, s, d)
					elseif kind == "wood" then
						h += wood_lift(sec, s, d)
					end
					if kind == "kicker" or kind == "mega" or kind == "wood" or kind == "village" then
						for _, lip in sec.lips do
							local u = s - lip.s
							if u >= -lip.run and u <= 0.6 then
								local side = 1.0 - smoothstep(lip.w, lip.w + 1.2, abs(d - lip.d))
								if side > 0.0 then
									-- A ramp that kicks up at the end, then the lip drops away.
									local up = if u <= 0.0 then lip.h * ((u + lip.run) / lip.run) ^ 2.2 else lip.h * (1.0 - u / 0.6)
									h += up * side
								end
							end
						end
					elseif kind == "chasm" then
						local u = s - chasm_center_s(sec, d)
						local half = chasm_half(sec, d)
						local ramp = sec.ramp
						if u > -half - ramp.run and u < -half then
							local side = 1.0 - smoothstep(ramp.w, ramp.w + 1.0, abs(d - ramp.d))
							h += ramp.h * ((u + half + ramp.run) / ramp.run) ^ 2.2 * side
						end
						if abs(u) < half then
							local hole = 1.0 - smoothstep(half - 0.5, half, abs(u))
							for _, br in sec.bridges do
								hole *= smoothstep(br.w * 0.5, br.w * 0.5 + 0.4, abs(d - br.d))
							end
							h -= hole * sec.depth
						end
					elseif kind == "lake" then
						if not sec.frozen then
							local q = lake_q(sec, s, d)
							if q < 1.6 then
								-- A bowl under the water and a low grassy rim round it.
								h -= 2.4 * (1.0 - smoothstep(0.25, 1.05, q))
								h += 0.7 * exp(-((q - 1.18) / 0.16) ^ 2)
							end
						end
					elseif kind == "gully" then
						local off = abs(d - gully_line(sec, s))
						if off > sec.hw then
							local fade = gully_fade(sec, s)
							if fade > 0 then h += fade * smoothstep(sec.hw, sec.hw + 2.2, off) * (1.7 + 0.7 * n2(s * 3.0 + 50.0, d * 3.0)) end
						end
					end
				end
			end
		end

		-- Streams cut a little channel.
		local sts = e.streams
		if sts then
			local depth = 0.0
			for _, st in sts do
				local u = s - stream_line(st, d)
				if abs(u) <= 4.0 then depth = max(depth, 0.8 * exp(-u * u / 2.2)) end
			end
			h -= depth
		end

		-- Frozen tarns: the ice is one flat sheet at the old water line.
		if snow and secs then
			for _, sec in secs do
				if sec.kind == "lake" and abs(s - sec.cs) <= sec.rs * 1.5 then
					local q = lake_q(sec, s, d)
					if q < 1.3 then return lerp(h, sample(base, sec.cs) - 0.1, 1.0 - smoothstep(1.0, 1.28, q)) end
				end
			end
		end
		return h
	end

	local function stream_depth(s: number, d: number): number
		local e = near_at(s)
		local sts = e and e.streams
		if not sts then return 0.0 end
		local depth = 0.0
		for _, st in sts do
			local u = s - stream_line(st, d)
			if abs(u) <= 4.0 then depth = max(depth, 0.8 * exp(-u * u / 2.2)) end
		end
		return depth
	end

	local function lake_near(s: number, reach: number): any
		local e = near_at(s)
		local lake = e and e.lake
		if lake and abs(s - lake.cs) < lake.rs * reach then return lake end
		return nil
	end

	local function lake_calm(s: number, d: number): number
		local lake = lake_near(s, 1.6)
		return if lake then smoothstep(0.9, 1.5, lake_q(lake, s, d)) else 1.0
	end

	-- The lake's surface height, or -inf where there is no lake.
	local function water_level(s: number): number
		local lake = lake_near(s, 1.5)
		if lake then return base_height(lake.cs) - (if lake.frozen then 0.1 else 0.45) end
		return -huge
	end

	local function lake_section(s: number): any
		local e = near_at(s)
		local lake = e and e.lake
		if lake and s >= lake.s and s < lake.s + lake.len then return lake end
		return nil
	end

	-- How deep the lake is here; 0 on dry ground.
	local function water_depth(s: number, d: number): number
		local sec = lake_section(s)
		if not sec or sec.frozen or abs(s - sec.cs) >= sec.rs * 1.5 or lake_q(sec, s, d) > 1.18 then return 0.0 end
		return max(0.0, base_height(sec.cs) - 0.45 - height(s, d))
	end

	-- True on a frozen lake.
	local function on_ice(s: number, d: number): boolean
		if not snow then return false end
		local sec = lake_section(s)
		return sec ~= nil and lake_q(sec, s, d) < 1.12
	end

	-- Ground far below the slope: you're at the bottom of a gorge.
	local function in_chasm(s: number, d: number): boolean
		local e = near_at(s)
		local secs = e and e.secs
		if not secs then return false end
		for _, sec in secs do
			local k = sec.kind
			if (k == "chasm" or k == "fork" or k == "ridge") and s >= sec.s and s < sec.s + sec.len then return height(s, d) < base_height(s) - 3.0 end
		end
		return false
	end

	local function on_path(s: number, d: number): boolean
		local e = near_at(s)
		local secs = e and e.secs
		if not secs then return false end
		for _, sec in secs do
			if s >= sec.s and s < sec.s + sec.len then
				if sec.kind == "gully" then
					if gully_fade(sec, s) > 0.3 and abs(d - gully_line(sec, s)) < sec.hw + 0.4 then return true end
				elseif sec.kind == "kicker" then
					for _, lip in sec.lips do
						if s - lip.s > -lip.run - 2.0 and s - lip.s < 0.6 and abs(d - lip.d) < lip.w + 0.6 then return true end
					end
				elseif sec.kind == "mega" then
					-- The run-in and the landing are one packed lane.
					local lip = sec.lips[1]
					if abs(d - lip.d) < lip.w + 0.8 and s < lip.s + 0.6 then return true end
				elseif sec.kind == "fork" then
					-- The quick side's line.
					if abs(d - sec.rd) < 2.3 and ends_fade(sec, s, 10.0) > 0.5 then return true end
				end
			end
		end
		return false
	end

	-- Planks or roof tiles underfoot: WOOD, ROOF or nil.
	local function built_surface(s: number, d: number): number?
		local e = near_at(s)
		local secs = e and e.secs
		if not secs then return nil end
		for _, sec in secs do
			if s >= sec.s - 1.0 and s < sec.s + sec.len + 1.0 then
				local kind = sec.kind
				if kind == "wood" then
					if wood_lift(sec, s, d) > 0.04 then return WOOD end
					local lip = sec.lips[1]
					if s - lip.s > -lip.run and s - lip.s < 0.6 and abs(d - lip.d) < lip.w + 0.5 then return WOOD end
				elseif kind == "village" then
					for _, lip in sec.lips do
						if s - lip.s > -lip.run and s - lip.s < 0.7 and abs(d - lip.d) < lip.w + 1.0 then return ROOF end
					end
				elseif kind == "chasm" then
					local u = s - chasm_center_s(sec, d)
					local half = chasm_half(sec, d)
					if abs(u) < half + 1.2 then
						for _, br in sec.bridges do
							if br.wood and abs(d - br.d) < br.w * 0.5 + 0.5 then return WOOD end
						end
					end
				end
			end
		end
		return nil
	end

	-- A section where the trail is the way through and bots should keep to it.
	local function guide_at(s: number): any
		local e = near_at(s)
		local secs = e and e.secs
		if not secs then return nil end
		for _, sec in secs do
			local k = sec.kind
			if s >= sec.s and s < sec.s + sec.len and (k == "fork" or k == "ridge" or k == "traverse" or k == "wood" or k == "village" or k == "mega") then return sec end
		end
		return nil
	end

	-- Ground slope along s and d (rise per metre).
	local function gradient(s: number, d: number): (number, number)
		local e = 0.15
		return (height(s + e, d) - height(s - e, d)) / (2 * e), (height(s, d + e) - height(s, d - e)) / (2 * e)
	end

	-- The height of the water surface over (s, d), nil where it is dry.
	local function water_top(s: number, d: number): number?
		local e = near_at(s)
		if not e then return nil end
		if e.lake and water_depth(s, d) > 0.0 then return water_level(s) end
		local sts = e.streams
		if sts then
			for _, st in sts do
				local mid = stream_line(st, d)
				if abs(s - mid) < 1.25 then return height(mid, d) + 0.42 end
			end
		end
		return nil
	end

	local function in_water(s: number, d: number): boolean
		local e = near_at(s)
		if not e then return false end
		if e.lake and water_depth(s, d) > 0.05 then return true end
		local sts = e.streams
		if sts then
			for _, st in sts do
				if abs(s - stream_line(st, d)) < 1.1 then return true end
			end
		end
		return false
	end

	-- ── Trail ───────────────────────────────────────────────────────────────
	-- One way down that is always rideable: a winding line of packed dirt with
	-- no trees or big boulders on it. It finds a chute through every cliff
	-- band, a bridge (or the ramp) over every gorge, a lane through every
	-- slalom, the path down every gully, and goes round lakes. It doesn't avoid
	-- kickers, and broad stretches vary in width, with brief narrow crossings
	-- over gorges. Leave it and you're on your own.

	local function trail_width_at(s: number): number
		local half = TRAIL_HALF[dk] + 0.65 * sin(s * 0.025 + seed) + 0.25 * sin(s * 0.071)
		for _, sec in sections do
			if abs(s - sec.s) < 140 then
				if sec.kind == "ridge" then
					half = lerp(half, min(half, sec.hw - 0.3), ends_fade(sec, s, 6.0))
				elseif sec.kind == "gully" then
					half = lerp(half, min(half, sec.hw - 0.35), gully_fade(sec, s))
				elseif sec.kind == "chasm" and #sec.bridges > 0 then
					local br = sec.bridges[1]
					local gap = chasm_half(sec, br.d)
					local distance = abs(s - chasm_center_s(sec, br.d))
					local narrow = 1.0 - smoothstep(gap + 3.0, gap + 9.0, distance)
					half = lerp(half, min(half, max(0.5, br.w * 0.5 - 0.15)), narrow)
				end
			end
		end
		return half
	end

	local function trail_half(s: number?): number
		if s == nil or s < 0.0 then return TRAIL_HALF[dk] end
		return sample(trail_widths, s)
	end

	local function trail_d(s: number): number
		return sample(trail, s)
	end

	local function on_trail(s: number, d: number): boolean
		return s > START_LINE + 4.0 and abs(d - trail_d(s)) < trail_half(s)
	end

	local function make_trail()
		local raw = table.create(n, 0)
		for j = 1, n do
			trail_widths[j] = trail_width_at((j - 1) * DS)
		end
		for j = 1, n do
			local s = (j - 1) * DS
			local el, er = edges(s)
			local th = trail_widths[j]
			-- On open ground it wanders across the valley on its own.
			local d = mid_t[j] + 9.0 * n2(s * 0.45 + 8800.0, 0.0)
			for _, sec in sections do
				if s > sec.s - 22.0 and s < sec.s + sec.len + 16.0 then
					local pull = smoothstep(sec.s - 22.0, sec.s - 4.0, s) * (1.0 - smoothstep(sec.s + sec.len + 2.0, sec.s + sec.len + 16.0, s))
					if pull > 0.0 then
						local want = d
						local kind = sec.kind
						if kind == "gully" then
							want = gully_line(sec, clamp(s, sec.s, sec.s + sec.len))
						elseif kind == "slalom" then
							local lane = sec.lanes[1]
							local at = clamp(s, sec.s, sec.s + sec.len)
							want = valley_mid(at) + lane.off + lane.amp * sin(at * lane.freq + lane.phase)
						elseif kind == "chasm" then
							local crossing = if #sec.bridges > 0 then sec.bridges[1] else sec.ramp
							want = crossing.d
						elseif kind == "fork" then
							want = fork_line(sec, clamp(s, sec.s, sec.s + sec.len))
						elseif kind == "ridge" then
							want = ridge_line(sec, clamp(s, sec.s, sec.s + sec.len))
						elseif kind == "mega" or kind == "village" then
							want = sec.sd
						elseif kind == "traverse" then
							want = valley_mid(s)
						elseif kind == "wood" then
							want = sec.td
						elseif kind == "lake" then
							-- Round the side with more room.
							local room = er - (sec.cd + sec.rd) > (sec.cd - sec.rd) - el
							want = sec.cd + (sec.rd * 1.3 + th + 1.0) * (if room then 1.0 else -1.0)
						end
						d = lerp(d, want, pull)
					end
				end
			end
			for _, b in bands do
				local below = b.s + max(9.0, b.h * 1.4)
				if s > b.s - b.approach - 24.0 and s < below + 17.0 then
					local pull = smoothstep(b.s - b.approach - 24.0, b.s - b.approach, s) * (1.0 - smoothstep(below + 4.0, below + 17.0, s))
					if pull > 0.0 then d = lerp(d, b.chutes[1].d, pull) end
				end
			end
			raw[j] = clamp(d, el + th + 0.5, er - th - 0.5)
		end
		-- A little smoothing so it bends like a trail, not a staircase.
		for j = 1, n do
			local acc, cnt = 0.0, 0
			for q = max(1, j - 3), min(n, j + 3) do
				acc += raw[q]
				cnt += 1
			end
			trail[j] = acc / cnt
		end
	end

	-- ── Surface ─────────────────────────────────────────────────────────────

	-- What the ground is made of, for grip and for paint.
	local function surface(s: number, d: number, slope: number?): number
		local e = near_at(s)
		if e then
			if in_water(s, d) then return WATER end
			if on_ice(s, d) then return ICE end
			if e.road and on_road(s, d) then return ASPHALT end
			local built = built_surface(s, d)
			if built then return built end
			if on_path(s, d) then return DIRT end
		end
		if on_trail(s, d) then return TRAIL end
		local sl = slope
		if sl == nil or sl < 0.0 then
			local gs, gd = gradient(s, d)
			sl = sqrt(gs * gs + gd * gd)
		end
		if sl > 1.3 then return ROCK end
		-- Warp the patch noise so dirt and scree come in winding, uneven shapes.
		local ws = s + n2(s * 3.0 + 3100.0, d * 3.0) * 6.0
		local wd = d + n2(d * 3.0 + 4100.0, s * 3.0) * 6.0
		if wild_at(s) > 0.5 and n2(ws * 2.2 + 700.0, wd * 2.2) > 0.32 then return SCREE end
		if n2(ws * 3.0 + 1500.0, wd * 3.0) > 0.18 then return DIRT end
		return GRASS
	end

	local GRIP = { [WOOD] = 0.92, [ROOF] = 0.9, [WATER] = 0.55, [ICE] = 0.28, [SCREE] = 0.6, [ROCK] = 0.85, [GRASS] = if snow then 0.75 else 0.9, [TRAIL] = if snow then 0.85 else 1.0, [DIRT] = 1.0, [ASPHALT] = 1.0 }

	-- How well tyres hold on the ground here, relative to packed dirt.
	local function grip_of(kind: number): number
		return GRIP[kind]
	end
	local function grip(s: number, d: number, slope: number?): number
		return GRIP[surface(s, d, slope)]
	end

	-- ── Streams ─────────────────────────────────────────────────────────────

	local function place_streams()
		if biome == "desert" or snow then return end
		local s = START_LINE + 60.0
		while s < length - 40.0 do
			local clear = true
			for _, sec in sections do
				if sec.kind ~= "open" and sec.kind ~= "flat" and s > sec.s - 6.0 and s < sec.s + sec.len + 6.0 then clear = false end
			end
			if road_at(s) or road_at(s - 6.0) or road_at(s + 6.0) then clear = false end
			if clear then
				table.insert(streams, { s = s, wiggle = rng.range(0.08, 0.2), phase = rng.float() * TAU })
				s += rng.range(120.0, 200.0)
			else
				s += 10.0
			end
		end
	end

	local function band_ahead(s: number, within: number): any
		for _, b in bands do
			if b.s + b.reach >= s and b.s - b.reach <= s + within then return b end
		end
		return nil
	end

	-- ── Obstacles ───────────────────────────────────────────────────────────

	-- Which tree grows here. Each biome has its own mix, and the mix drifts
	-- along the run, so you ride through pine stands, then birches, then oaks.
	local function tree_look(s: number, d: number): string
		local zone = n2(s * 0.6 + 7000.0, d * 0.3)
		local roll = rng.float()
		if biome == "alpine" then
			if zone > 0.25 then return if roll < 0.7 then "birch" else "pine" end
			return if roll < 0.6 then "pine" elseif roll < 0.93 then "fir" else "dead"
		elseif biome == "forest" then
			if zone > 0.2 then return if roll < 0.7 then "pine" else "fir" end
			if zone < -0.3 then return if roll < 0.7 then "birch" else "oak" end
			return if roll < 0.65 then "oak" elseif roll < 0.9 then "pine" else "birch"
		elseif biome == "autumn" then
			if zone > 0.2 then return if roll < 0.75 then "birch" else "autumn" end
			return if roll < 0.6 then "autumn" elseif roll < 0.8 then "oak" else "fir"
		elseif biome == "desert" then
			if zone > 0.3 then return if roll < 0.6 then "dead" else "cactus" end
			return if roll < 0.8 then "cactus" elseif roll < 0.95 then "dead" else "joshua"
		elseif biome == "snow" then
			if zone > 0.3 then return if roll < 0.6 then "snowpine" else "dead" end
			return if roll < 0.7 then "snowfir" elseif roll < 0.95 then "snowpine" else "dead"
		end
		return "pine"
	end

	local function add_obstacle(s: number, d: number, r: number, h: number, kind: string, set_piece: boolean?)
		if s < 0 or s > total then return end
		-- Clear the entire transverse road, even far away from the bike trail.
		if on_road(s, d, r + 0.6) then return end
		-- Occasional low stones remain on dirt.
		if abs(d - trail_d(s)) < trail_half(s) + r then
			if not (kind == "rock" and r < 0.6 and (set_piece or rng.chance(0.4))) then return end
		end
		if not set_piece then
			local sec = section_at(s)
			if sec then
				if sec.kind == "gully" or sec.kind == "slalom" then return end
				if sec.kind == "chasm" and abs(s - chasm_center_s(sec, d)) < chasm_half(sec, d) + 8.0 then return end
				local k = sec.kind
				if k == "fork" then
					-- The rib is planted on purpose; the quick side's take-off and landing stay clear.
					local x = (d - sec.div) * sec.side
					if abs(x) < 3.6 then return end
					if x > 0.0 and abs(s - sec.gs) < sec.gw * 0.5 + 9.0 then return end
				elseif k == "ridge" then
					return
				elseif k == "mega" then
					if abs(d - sec.lips[1].d) < 6.0 then return end
				elseif k == "village" then
					if abs(d - sec.sd) < 17.0 then return end
				elseif k == "wood" then
					if abs(d - sec.td) < 11.0 then return end
				elseif k == "traverse" then
					if abs(d - valley_mid(s)) < 4.5 then return end
				end
			end
			if water_depth(s, d) > 0.0 or lake_calm(s, d) < 0.6 then return end
			if on_path(s, d) or on_path(s + 6.0, d) then return end
		end
		-- Room on the grid for a full field, and nothing else special about it.
		if s > START_LINE - 15.0 and s < START_LINE + 7.0 and abs(d) < 6.5 + r then return end
		if s > length - 12.0 and s < length + 6.0 and abs(d) < TRACK_HALF + 3.0 then return end
		for _, b in bands do
			if abs(s - b.s) < r + 5.0 + b.reach and abs(s - band_edge_s(b, d)) < r + 1.5 then return end
		end
		if stream_depth(s, d) > 0.2 then return end
		local look = kind
		if kind == "tree" then
			look = tree_look(s, d)
			if look == "cactus" then r = 0.35 end
		end
		-- `y` is the ground under it; `low` rocks sit below axle height and
		-- are ridden over instead of hit.
		local ob = { s = s, d = d, r = r, h = h, kind = kind, look = look, id = #obstacles + 1, y = height(s, d), low = kind == "rock" and h < 0.66 }
		table.insert(obstacles, ob)
		local key = floor(s / 10.0)
		local b = buckets[key]
		if not b then
			b = {}
			buckets[key] = b
		end
		table.insert(b, ob)
	end

	-- Gully banks thick with boulders and pines.
	local function scatter_gully(sec: any)
		local s = sec.s + 6.0
		while s < sec.s + sec.len - 4.0 do
			local mid = gully_line(sec, s)
			local d = -CORRIDOR - 4.0
			while d < CORRIDOR + 4.0 do
				local dd = d + rng.range(-0.6, 0.6)
				local off = abs(dd - mid)
				if off > sec.hw + 1.6 and rng.chance(0.75) then
					if rng.chance(0.4) then
						add_obstacle(s, dd, 0.45, 9.0, "tree", true)
					else
						local r = rng.range(0.7, 1.5)
						add_obstacle(s, dd, r, r * 0.9, "rock", true)
					end
				elseif off < sec.hw - 0.6 and rng.chance(0.05) then
					add_obstacle(s, dd, 0.4, 0.32, "rock", true)
				end
				d += 2.4
			end
			s += rng.range(2.2, 3.2)
		end
	end

	-- Trees along a fork's rib, and boulders on the inside of the broad
	-- side's bends.
	local function scatter_fork(sec: any)
		local s = sec.s + 6.0
		while s < sec.s + sec.len - 6.0 do
			if rng.chance(0.8) then
				if rng.chance(0.6) then
					add_obstacle(s, sec.div + rng.range(-0.7, 0.7), 0.45, 9.0, "tree", true)
				else
					local r = rng.range(0.8, 1.3)
					add_obstacle(s, sec.div + rng.range(-0.6, 0.6), r, r * 0.9, "rock", true)
				end
			end
			s += rng.range(2.4, 3.6)
		end
		for k = 1, 4 do
			local at = sec.s + sec.len * (0.12 + 0.19 * k)
			local line = fork_line(sec, at)
			local bend = if line > sec.sd then -1.0 else 1.0
			for _ = 1, rng.int(2, 3) do
				local r = rng.range(0.6, 1.1)
				add_obstacle(at + rng.range(-2.0, 2.0), line + bend * (trail_half(at) + r + rng.range(0.6, 2.2)), r, r * 0.9, "rock", true)
			end
		end
	end

	-- A village: houses either side of the street, hay bales about.
	local function scatter_village(sec: any)
		local function place(s: number, d: number, r: number, h: number, look: string)
			for _, lip in sec.lips do
				if s > lip.s - lip.run - r - 1.5 and s < lip.s + 9.0 and abs(d - lip.d) < lip.w + r + 1.5 then return end
			end
			local before = #obstacles
			add_obstacle(s, d, r, h, look, true)
			if #obstacles > before then obstacles[#obstacles].yaw = rng.range(-0.25, 0.25) end
		end
		local s = sec.s + 7.0
		local side = if rng.chance(0.5) then 1.0 else -1.0
		while s < sec.s + sec.len - 6.0 do
			place(s, sec.sd + side * rng.range(9.5, 13.0), 2.7, 4.0, "house")
			if rng.chance(0.45) then place(s + rng.range(3.0, 5.0), sec.sd - side * rng.range(15.0, 19.0), 2.7, 4.0, "house") end
			if rng.chance(0.7) then place(s + rng.range(4.0, 7.0), sec.sd - side * rng.range(5.6, 7.5), 0.75, 1.0, "hay") end
			side = -side
			s += rng.range(9.0, 13.0)
		end
	end

	-- A thicket of trees and boulders with two or three lanes winding through
	-- it. No rows: it should look grown, not planted.
	local function scatter_slalom(sec: any)
		local s = sec.s + 4.0
		while s < sec.s + sec.len - 2.0 do
			local d = -CORRIDOR - 2.0
			while d < CORRIDOR + 2.0 do
				local ps = s + rng.range(-0.9, 0.9)
				local pd = d + rng.range(-0.9, 0.9)
				local clear = false
				for _, lane in sec.lanes do
					local at = valley_mid(ps) + lane.off + lane.amp * sin(ps * lane.freq + lane.phase)
					if abs(pd - at) < 1.9 * GAP[dk] then clear = true end
				end
				if abs(pd - trail_d(ps)) < trail_half(ps) + 0.6 then clear = true end
				if not clear and rng.chance(0.62) then
					if n2(ps * 3.0 + 800.0, pd * 3.0) > 0.0 then
						add_obstacle(ps, pd, 0.45, 9.0, "tree", true)
					else
						local r = rng.range(0.6, 1.3)
						add_obstacle(ps, pd, r, r * 0.9, "rock", true)
					end
				end
				d += 2.3
			end
			s += 2.3
		end
	end

	-- Forest clumps with gaps to thread, boulder fields, loose rocks: one row
	-- of the open slope.
	local function scatter_row(s: number)
		local d = -CORRIDOR - 14.0
		while d < CORRIDOR + 14.0 do
			local ss = s + rng.range(0.0, 4.0)
			local dd = d + rng.range(-1.0, 1.0)
			local forest = n2(ss * 1.4 + 900.0, dd * 1.4)
			local rocky = n2(ss * 1.8 + 2300.0, dd * 1.8)
			local roll = rng.float()
			local el, er = edges(ss)
			-- The woods reach down into the valley in tongues and leave
			-- clearings up the sides, so no tree line traces the valley edge.
			local wall = max(dd - er, el - dd) + n2(ss * 1.1 + 5300.0, dd * 1.1) * 10.0
			if wall > 3.0 and roll < 0.3 and n2(ss * 2.5 + 1200.0, dd * 2.5) < 0.15 then
				-- The valley sides are wooded.
				add_obstacle(ss, dd, 0.45, 9.0, "tree")
			elseif forest > 0.12 and roll < 0.38 * DENSITY[dk] then
				add_obstacle(ss, dd, 0.45, 9.0, "tree")
			elseif rocky > 0.18 and roll < 0.22 * DENSITY[dk] then
				local r = rng.range(0.8, 2.0)
				add_obstacle(ss, dd, r, r * 0.9, "rock")
			elseif roll < 0.035 * DENSITY[dk] then
				local r = rng.range(0.3, 0.55)
				add_obstacle(ss, dd, r, r * 0.8, "rock")
			end
			-- Riders set off from somewhere in the thick of it: a clearing in
			-- the woods, with boulders about, never a bare field.
			if s < START_LINE + 45.0 and roll > 0.55 and roll < 0.55 + 0.3 * DENSITY[dk] then
				local tree = n2(ss * 2.0 + 4100.0, dd * 2.0) > -0.25
				if biome == "desert" or not tree then
					local r = rng.range(0.7, 1.8)
					add_obstacle(ss + 1.5, dd + 1.2, r, r * 0.9, "rock")
				else
					add_obstacle(ss + 1.5, dd + 1.2, 0.45, 9.0, "tree")
				end
			end
			d += 3.0
		end
	end

	-- Obstacles in the 30 m around s. The list is shared: don't change it.
	local EMPTY: { any } = {}
	local function obstacles_near(s: number): { any }
		local key = floor(s / 10.0)
		local out = merged[key]
		if out then return out end
		out = {}
		for k = key - 1, key + 1 do
			local b = buckets[k]
			if b then
				for _, ob in b do
					table.insert(out, ob)
				end
			end
		end
		if #out == 0 then out = EMPTY end
		merged[key] = out
		return out
	end

	-- The low rocks among them: part of the riding surface.
	local merged_low: { [number]: { any } } = {}
	local function low_rocks_near(s: number): { any }
		local key = floor(s / 10.0)
		local out = merged_low[key]
		if out then return out end
		out = EMPTY
		for _, ob in obstacles_near(s) do
			if ob.low then
				if out == EMPTY then out = {} end
				table.insert(out, ob)
			end
		end
		merged_low[key] = out
		return out
	end

	-- A coarse height lookup for planning (bots), filled in one 1 m row at a
	-- time as it's first asked for. Physics always uses the exact `height`.
	local rough_rows: { [number]: { number } } = {}
	local function rough_row(i: number): { number }
		local row = rough_rows[i]
		if row then return row end
		row = table.create(ROUGH_HALF * 2 + 1, 0)
		for j = 0, ROUGH_HALF * 2 do
			row[j + 1] = height(i, j - ROUGH_HALF)
		end
		rough_rows[i] = row
		return row
	end

	-- Fill in up to `rows` missing rows between two distances, nearest first,
	-- so the first riders to plan a line there don't pay for all of them at
	-- once. Returns how many it made.
	local function warm_rough(from_s: number, to_s: number, rows: number): number
		local made = 0
		for i = floor(from_s), floor(to_s) + 1 do
			if made >= rows then break end
			if not rough_rows[i] then
				rough_row(i)
				made += 1
			end
		end
		return made
	end

	local function height_rough(s: number, d: number): number
		local i = floor(s)
		local fs = s - i
		local fd = clamp(d + ROUGH_HALF, 0.0, ROUGH_HALF * 2 - 0.001)
		local j = floor(fd)
		local r0 = rough_row(i)
		local r1 = rough_row(i + 1)
		local a = lerp(r0[j + 1], r0[j + 2], fd - j)
		local b = lerp(r1[j + 1], r1[j + 2], fd - j)
		return lerp(a, b, fs)
	end

	-- World position of a point on the mountain: x, y, z.
	local function world(s: number, d: number, y: number?): (number, number, number)
		local th = heading(s)
		return sample(cx, s) - cos(th) * d, y or height(s, d), sample(cz, s) + sin(th) * d
	end

	-- ── Build ───────────────────────────────────────────────────────────────

	plan_sections()
	plan_roads()
	generate_line()
	place_streams()
	build_near()
	-- Slalom lanes first: the trail threads one of them.
	for _, sec in sections do
		if sec.kind == "slalom" then
			sec.lanes = {}
			for _ = 1, rng.int(2, 3) do
				table.insert(sec.lanes, { off = rng.range(-9.0, 9.0), amp = rng.range(2.0, 5.0), freq = TAU / rng.range(18.0, 34.0), phase = rng.float() * TAU })
			end
		end
	end
	make_trail()

	local self: any = {
		DS = DS, CORRIDOR = CORRIDOR, TRACK_HALF = TRACK_HALF, EDGE = EDGE, START_LINE = START_LINE, RUNOUT = RUNOUT,
		seed = seed, length = length, total = total, biome = biome, difficulty = difficulty, samples = n,
		crash_limit = CRASH_TOLERANCE, pace = PACE[dk],
		sections = sections, bands = bands, roads = roads, streams = streams, obstacles = obstacles,
		ready = false,
		height = height, gradient = gradient, surface = surface, grip = grip, grip_of = grip_of,
		edges = edges, valley_mid = valley_mid, inside = inside, world = world, forward = forward, right = right,
		heading = heading, base_height = base_height,
		curvature = function(s: number) return sample(curv, s) end,
		view_heading = function(s: number) return sample(view, s) end,
		-- The way the run heads on screen at s: radians from straight down, positive to the right.
		screen_side = function(s: number) return sample(screen, s) end,
		centre = function(s: number): (number, number) return sample(cx, s), sample(cz, s) end,
		trail_d = trail_d, trail_half = trail_half, on_trail = on_trail, on_path = on_path,
		section_at = section_at, road_at = road_at, road_line = road_line, on_road = on_road,
		water_level = water_level, water_depth = water_depth, in_chasm = in_chasm, on_ice = on_ice, in_water = in_water, water_top = water_top,
		lake_calm = lake_calm, lake_q = lake_q, stream_line = stream_line,
		band_ahead = band_ahead, band_edge_s = band_edge_s, chasm_center_s = chasm_center_s, chasm_half = chasm_half,
		gully_line = gully_line, gully_fade = gully_fade,
		ridge_line = ridge_line, fork_line = fork_line, guide_at = guide_at, ends_fade = ends_fade, built_surface = built_surface,
		-- Rain: every surface but tarmac holds this much less.
		set_slick = function(k: number)
			for kind, g in GRIP do
				if kind ~= ASPHALT then GRIP[kind] = g * k end
			end
		end,
		obstacles_near = obstacles_near, low_rocks_near = low_rocks_near, height_rough = height_rough, warm_rough = warm_rough, noise = n2, detail = detail, wild = wild_at,
	}

	-- The obstacles, a slice per call. Returns true once the mountain is ready.
	local piece = 1
	local row_s = 0.0
	function self.step(rows: number?): boolean
		if self.ready then return true end
		while piece <= #sections do
			local sec = sections[piece]
			piece += 1
			if sec.kind == "gully" then
				scatter_gully(sec)
				return false
			elseif sec.kind == "slalom" then
				scatter_slalom(sec)
				return false
			elseif sec.kind == "fork" then
				scatter_fork(sec)
				return false
			elseif sec.kind == "village" then
				scatter_village(sec)
				return false
			end
		end
		for _ = 1, rows or 12 do
			if row_s >= total - 4.0 then
				table.clear(merged)
				table.clear(merged_low)
				self.ready = true
				return true
			end
			scatter_row(row_s)
			row_s += 4.0
		end
		return false
	end

	-- Share of the obstacle work done, 0..1.
	function self.progress(): number
		return if self.ready then 1 else (piece / (#sections + 1)) * 0.3 + (row_s / total) * 0.7
	end

	function self.finish()
		while not self.step(64) do end
	end

	return self
end

return {
	new = new,
	BIOMES = BIOMES,
	DIFFICULTIES = DIFFICULTIES,
	GRASS = GRASS, DIRT = DIRT, ROCK = ROCK, SCREE = SCREE, WATER = WATER, ICE = ICE, TRAIL = TRAIL, ASPHALT = ASPHALT, WOOD = WOOD, ROOF = ROOF,
	CORRIDOR = CORRIDOR, TRACK_HALF = TRACK_HALF, EDGE = EDGE, START_LINE = START_LINE, RUNOUT = RUNOUT,
}
