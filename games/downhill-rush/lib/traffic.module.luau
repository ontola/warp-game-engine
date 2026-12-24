--!strict
-- What else is moving on the mountain: cars on the roads, wildlife that bolts
-- when a rider comes close, hikers on the trail and the odd bear that charges.
-- Everything lives in mountain space like the riders, and anything big enough
-- knocks you off.
--
-- The models are a few pooled meshes made once in `init` (so nothing is ever
-- built mid-race); a new mountain only repaints them.

local Rng = require("lib/rng")
local Bike = require("lib/bike")
local Course = require("lib/course")
local LowPoly = require("lib/lowpoly")

local abs, min, max, sin, cos, atan2, sqrt, floor, asin = math.abs, math.min, math.max, math.sin, math.cos, math.atan2, math.sqrt, math.floor, math.asin
local clamp = math.clamp
local huge = math.huge
local vec = vector.create
local cross, normalize = vector.cross, vector.normalize
local hex, darkened, lightened = LowPoly.hex, LowPoly.darkened, LowPoly.lightened
local UP = vec(0, 1, 0)
local SURFACE_PROPS = 3

local CAR_HALF_LENGTH = 1.9
local CAR_HALF_WIDTH = 0.95
local LANE = 1.45 -- Cars keep right of the road's centre line.
local BEAR_RADIUS = 0.85
local BEAR_SPEED = 7.5 -- A bear outruns a slow rider, not a fast one.
local BEAR_SIGHT = 15.0
local BEAR_LEASH = 28.0 -- How far a bear chases from its patch.
local HIKER_RADIUS = 0.55
local HIKER_WALK = 1.1
local RIDER_SCALE = Bike.SCALE

local CARS, BEARS, HIKERS, ANIMALS, BOULDERS = 6, 2, 8, 20, 7
local BOULDER_ROOM = 160
local BOULDER_RADIUS = 1.05
local CAR_ROOM, BEAR_ROOM, HIKER_ROOM, ANIMAL_ROOM = 560, 380, 260, 340
local HIDDEN = vec(0, -1500, 0)
local FANS = if game.phone() then 5 else 18
local PEOPLE_SCALE = 1.2

local function sign(x: number): number
	return if x > 0 then 1 elseif x < 0 then -1 else 0
end
local function lerp(a: number, b: number, t: number): number
	return a + (b - a) * t
end
local function move_toward(a: number, b: number, step: number): number
	return if abs(b - a) <= step then b elseif b > a then a + step else a - step
end
local function to_euler(x: vector, y: vector, z: vector): vector
	return vec(asin(clamp(-z.y, -1, 1)), atan2(z.x, z.z), atan2(x.y, y.y))
end

local function new()
	local self: any = { cars = {}, bears = {}, hikers = {}, animals = {}, boulders = {}, fans = {}, on = nil }
	local course: any = nil
	local rng = Rng.new(1)
	local lp = LowPoly.new(600)
	local time = 0.0

	local function pool(count: number, room: number, radius: number, size: number): { any }
		local list = table.create(count)
		for i = 1, count do
			local id, err = world.mesh({ { data = buffer.create(room * 96), surface = SURFACE_PROPS, roughness = 0.8 } },
				{ reshape = radius, solid = false, visible = false, size = size, pos = HIDDEN + vec(i * 4, 0, room) })
			if not id then error(`traffic: {err}`) end
			list[i] = { id = id, room = room, shown = false, user = nil }
		end
		return list
	end
	local car_pool = pool(CARS, CAR_ROOM, 3.0, 1)
	local bear_pool = pool(BEARS, BEAR_ROOM, 2.6, 1)
	local hiker_pool = pool(HIKERS, HIKER_ROOM, 2.4, RIDER_SCALE * 0.9)
	local animal_pool = pool(ANIMALS, ANIMAL_ROOM, 2.4, 1)
	-- Sheep are a baked model (tools/bake_props.py); the slot draws through
	-- it instead of its low-poly mesh while the mountain has sheep.
	world.warm("assets/props/sheep.glb")
	for i, slot in animal_pool do
		slot.mesh_id = slot.id
		slot.sheep_id = world.spawn("assets/props/sheep.glb", { pos = HIDDEN + vec(i * 4, 0, -40), size = 1.15, solid = false, visible = false, tag = "sheep" })
	end
	local boulder_pool = pool(BOULDERS, BOULDER_ROOM, 2.4, 1)
	local SHIRTS = { "d9534f", "3f7fd9", "e7c14b", "4f9a6a", "9b59b6", "e67e22" }
	-- Hikers and the people watching are Warp Humans ([humans.hikers] and
	-- [humans.fans] in game.toml), a little larger than life like the riders.
	for i, slot in hiker_pool do
		slot.human = humans.spawn("hikers", { pos = HIDDEN + vec(i * 2, 0, 0), look = (i - 1) % 4, scale = PEOPLE_SCALE })
		if slot.human then humans.set(slot.human, { visible = false, pose = "walk", shirt = hex(SHIRTS[(i - 1 + (i - 1) // 4) % #SHIRTS + 1]) }) end
	end
	local fan_people: { any } = {}
	for i = 1, FANS do
		local id = humans.spawn("fans", { pos = HIDDEN + vec(i * 2, 0, 10), look = (i - 1) % 6, scale = PEOPLE_SCALE })
		if id then
			-- People who share a look still differ by their shirt.
			humans.set(id, { visible = false, pose = "idle", shirt = hex(SHIRTS[(i - 1 + (i - 1) // 6) % #SHIRTS + 1]) })
			table.insert(fan_people, { id = id, user = nil })
		end
	end

	local function commit(slot: any, what: string)
		if lp.dropped > 0 or lp.count() > slot.room * 3 then error(`traffic: {what} has {lp.count() / 3} triangles, room for {slot.room}`) end
		local data = buffer.create(slot.room * 96)
		buffer.copy(data, 0, lp.buf, 0, lp.count() * 32)
		world.reshape(slot.id, 1, data)
		lp.clear()
	end
	local function show(slot: any, on: boolean)
		if slot.shown ~= on then
			slot.shown = on
			world.set(slot.id, if on then { visible = true } else { visible = false, pos = HIDDEN })
		end
	end
	local function emit(event: string, s: number, d: number, kind: string?)
		if self.on then self.on(event, s, d, kind) end
	end
	local function W(s: number, d: number): vector
		local x, y, z = course.world(s, d)
		return vec(x, y, z)
	end
	-- Yaw that turns a model's nose (-Z) from one mountain point to another.
	local function facing(s: number, d: number, ds: number, dd: number): number
		local p, q = W(s, d), W(s + ds, d + dd)
		return atan2(-(q.x - p.x), -(q.z - p.z))
	end
	-- The same for a Warp Human, whose face is +Z.
	local function human_facing(s: number, d: number, ds: number, dd: number): number
		local p, q = W(s, d), W(s + ds, d + dd)
		return atan2(q.x - p.x, q.z - p.z)
	end

	-- ── Models ──────────────────────────────────────────────────────────────

	local PAINTS = { "c94d46", "3f6fb5", "e7c14b", "f0ece0", "3c8a63", "8a5fb0" }
	local function car_mesh(slot: any, k: number)
		local paint, glass, rubber = hex(PAINTS[(k - 1) % #PAINTS + 1]), hex("304756"), hex("293038")
		lp.finish(1)
		lp.box(vec(0, 0.7, 0), vec(1.8, 0.65, 3.8), paint)
		lp.box(vec(0, 1.22, 0.25), vec(1.6, 0.6, 2.0), glass)
		lp.box(vec(0, 1.56, 0.25), vec(1.7, 0.12, 2.15), paint)
		lp.finish(0)
		for _, x in { -0.85, 0.85 } do
			for _, z in { -1.2, 1.2 } do
				lp.ring(vec(x, 0.4, z), 0.32, 0.11, rubber, 10, vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1))
			end
			lp.box(vec(x * 0.7, 0.8, -1.92), vec(0.32, 0.18, 0.05), hex("fff1b7"))
			lp.box(vec(x * 0.7, 0.8, 1.92), vec(0.32, 0.18, 0.05), hex("c94d46"))
		end
		lp.box(vec(0, 0.46, -1.92), vec(1.82, 0.13, 0.08), hex("c6c7bb"))
		lp.box(vec(0, 0.46, 1.92), vec(1.82, 0.13, 0.08), hex("c6c7bb"))
		commit(slot, "car")
	end

	local function bear_mesh(slot: any, snow: boolean)
		local fur = if snow then hex("ece8dc") else hex("5b3d27")
		local dark = darkened(fur, 0.45)
		lp.blob(vec(0, 1.0, 0.1), vec(0.75, 0.62, 1.05), fur, rng, 3, 8, 0.1)
		lp.blob(vec(0, 1.22, -0.5), vec(0.62, 0.5, 0.5), darkened(fur, 0.05), rng, 3, 8, 0.08)
		lp.blob(vec(0, 1.2, -1.15), vec(0.36, 0.34, 0.4), fur, rng, 3, 6, 0.05)
		lp.blob(vec(0, 1.08, -1.5), vec(0.18, 0.15, 0.2), lightened(fur, 0.25), rng, 2, 6, 0.03)
		lp.box(vec(0, 1.13, -1.68), vec(0.12, 0.08, 0.06), dark)
		for _, x in { -0.22, 0.22 } do
			lp.blob(vec(x, 1.52, -1.1), vec(0.1, 0.1, 0.06), darkened(fur, 0.15), rng, 2, 5, 0.02)
			lp.box(vec(x * 0.6, 1.3, -1.48), vec(0.06, 0.06, 0.04), hex("151515"))
		end
		for _, x in { -0.42, 0.42 } do
			for _, z in { -0.45, 0.6 } do
				lp.beam(vec(x, 0.05, z), vec(x, 0.85, z), 0.26, darkened(fur, 0.12))
				lp.box(vec(x, 0.06, z - 0.06), vec(0.3, 0.12, 0.38), dark)
			end
		end
		commit(slot, "bear")
	end

	local SKINS = { "f1c7a1", "c8946b", "8d5a3b" }
	local function hiker_mesh(slot: any, k: number)
		local shirt, skin = hex(SHIRTS[(k - 1) % #SHIRTS + 1]), hex(SKINS[(k * 2) % #SKINS + 1])
		local trousers = if k % 2 == 0 then hex("39424e") else hex("7a6a4f")
		lp.box(vec(0, 1.17, 0), vec(0.42, 0.56, 0.26), shirt)
		lp.box(vec(0, 1.2, 0.2), vec(0.34, 0.44, 0.18), hex("5b4636")) -- Backpack.
		lp.blob(vec(0, 1.6, 0), vec(0.13, 0.15, 0.13), skin, rng, 3, 6, 0.02)
		lp.cone(vec(0, 1.7, 0), 0.2, 0.1, 0.12, 8, darkened(shirt, 0.35)) -- Sun hat.
		for _, x in { -0.27, 0.27 } do
			lp.beam(vec(x, 1.4, 0), vec(x * 1.1, 0.95, -0.05), 0.09, shirt)
		end
		for _, x in { -0.11, 0.11 } do
			lp.beam(vec(x, 0.9, 0), vec(x, 0.08, 0), 0.13, trousers)
			lp.box(vec(x, 0.04, -0.05), vec(0.14, 0.09, 0.24), hex("2b2622"))
		end
		lp.beam(vec(0.32, 1.0, -0.1), vec(0.36, 0.0, -0.3), 0.03, hex("b9b9b9")) -- A walking pole.
		commit(slot, "hiker")
	end

	local function animal_mesh(slot: any, kind: string, snow: boolean)
		local want = if kind == "sheep" and slot.sheep_id then slot.sheep_id else slot.mesh_id
		if slot.id ~= want then
			world.set(slot.id, { visible = false, pos = HIDDEN })
			slot.id, slot.shown = want, false
		end
		if want == slot.sheep_id then return end
		local dark = hex("403a35")
		local coat = if kind == "sheep" then hex("ede4cd") else hex("b78552")
		if kind == "hare" then coat = if snow then hex("ebe7da") else hex("b9a48a") end
		local body_y = if kind == "deer" then 0.83 elseif kind == "sheep" then 0.65 else 0.35
		local size = if kind == "sheep" then vec(0.58, 0.46, 0.81) elseif kind == "hare" then vec(0.3, 0.28, 0.46) else vec(0.46, 0.36, 0.77)
		lp.blob(vec(0, body_y, 0), size, coat, rng, 3, 8, 0.12)
		for _, x in { -1, 1 } do
			for _, z in { -1, 1 } do
				local foot = vec(x * size.x * 0.62, 0.08, z * size.z * 0.65)
				lp.beam(foot, foot + vec(0, body_y - 0.15, 0), if kind ~= "hare" then 0.12 else 0.1, darkened(coat, 0.15))
				lp.box(foot, vec(0.16, 0.14, 0.22), dark)
			end
		end
		lp.blob(vec(0, body_y + 0.1, size.z), vec(0.16, 0.16, 0.2), lightened(coat, 0.2), rng, 2, 6, 0.05)
		-- The head, a little raised as if it has just heard something.
		local head = vec(0, body_y + 0.14, -size.z * 0.8)
		local face = if kind ~= "sheep" then darkened(coat, 0.2) else dark
		lp.blob(head + vec(0, 0.04, -0.16), vec(0.26, 0.28, 0.34), face, rng, 3, 6, 0.03)
		for _, x in { -1, 1 } do
			local ear = head + vec(x * 0.17, 0.28, -0.07)
			lp.blob(ear + vec(x * 0.08, 0.14, 0), vec(0.085, if kind == "hare" then 0.38 else 0.17, 0.09), coat, rng, 2, 5, 0.0)
			lp.box(head + vec(x * 0.235, 0.13, -0.3), vec(0.06, 0.075, 0.065), hex("24272a"))
			if kind == "deer" then
				local antler = head + vec(x * 0.14, 0.23, -0.04)
				lp.beam(antler, antler + vec(x * 0.18, 0.65, 0.1), 0.06, hex("d4c4a4"))
				lp.beam(antler + vec(x * 0.12, 0.4, 0.06), antler + vec(x * 0.32, 0.52, -0.1), 0.05, hex("d4c4a4"))
			end
		end
		lp.blob(head + vec(0, -0.01, -0.42), vec(0.13, 0.09, 0.09), dark, rng, 2, 5, 0.0)
		commit(slot, kind)
	end

	local function boulder_mesh(slot: any, col: vector)
		lp.blob(vec(0, 0, 0), vec(BOULDER_RADIUS, BOULDER_RADIUS * 0.92, BOULDER_RADIUS), col, rng, 3, 7, 0.22)
		commit(slot, "boulder")
	end

	for k, slot in car_pool do car_mesh(slot, k) end
	for k, slot in hiker_pool do hiker_mesh(slot, k) end
	local bears_snow: boolean? = nil
	local animal_kind = ""
	local boulder_look = ""

	-- ── A new mountain ──────────────────────────────────────────────────────

	local next_car: { number } = {}

	local function place_bears()
		if course.biome == "desert" then return end
		for _ = 1, (if course.length > 700.0 then 2 else 1) do
			for _ = 1, 20 do
				local s = rng.range(160.0, course.length - 80.0)
				local side = if rng.float() < 0.5 then 1.0 else -1.0
				local d = course.trail_d(s) + side * (course.trail_half(s) + rng.range(7.0, 12.0))
				local gs, gd = course.gradient(s, d)
				if not course.in_water(s, d) and gs * gs + gd * gd <= 0.36 then
					table.insert(self.bears, { s = s, d = d, hs = s, hd = d, heading = math.pi, charge = 0.0, rest = 0.0, slot = bear_pool[#self.bears + 1] })
					break
				end
			end
		end
	end

	local function place_hikers()
		local s = Course.START_LINE + 70.0
		while s < course.length - 40.0 do
			local group = if rng.float() < 0.6 then 1 else 2
			local dir = if rng.float() < 0.5 then 1.0 else -1.0 -- Walking down or back up.
			for k = 0, group - 1 do
				local hs = s + k * 1.6
				local d = course.trail_d(hs) + rng.range(-0.6, 0.6) * course.trail_half(hs) + k * 0.7
				if not course.in_water(hs, d) then
					local n = #self.hikers + 1
					table.insert(self.hikers, { s = hs, d = d, dir = dir, aside = 0.0, wait = 0.0, heard = false, react = rng.range(0.0, 0.9),
						down = 0.0, phase = 0.0, tilt = 0.0, slot = hiker_pool[(n - 1) % HIKERS + 1] })
				end
			end
			s += rng.range(70.0, 130.0)
		end
	end

	-- People watching beside the start, the finish and the big jumps, a few
	-- metres off the way, looking at it.
	local function fan_spot(s: number, d: number)
		if s < 2.0 or s > course.length + 8.0 or course.in_water(s, d) then return end
		for _, o in course.obstacles_near(s) do
			local a, b = o.s - s, o.d - d
			if a * a + b * b < (o.r + 1.0) * (o.r + 1.0) then return end
		end
		local mid = course.trail_d(s)
		table.insert(self.fans, { s = s, d = d, ls = 0.0, ld = mid - d, t = rng.float(), pace = rng.range(0.0, 0.5),
			cheer = rng.float() < 0.75, person = nil })
	end
	local function place_fans()
		local function line(s0: number, s1: number, gap: number)
			local s = s0
			while s < s1 do
				for side = -1, 1, 2 do
					local mid = course.trail_d(s)
					fan_spot(s + rng.range(-0.8, 0.8), mid + side * (course.trail_half(s) + rng.range(2.5, 5.5)))
				end
				s += gap * rng.range(0.7, 1.3)
			end
		end
		line(course.START_LINE - 4.0, course.START_LINE + 22.0, 3.2)
		line(course.length - 26.0, course.length + 4.0, 3.0)
		for _, sec in course.sections do
			if sec.kind == "mega" or sec.kind == "village" then line(sec.s + sec.len * 0.3, sec.s + sec.len * 0.7, 6.0) end
		end
	end

	-- Sheep, deer and hares graze beside the trail, three to every other chunk.
	local function place_animals(kind: string)
		local CHUNK = 30.0
		for key = 1, floor(course.length / CHUNK), 2 do
			local side = if key % 4 == 1 then -1.0 else 1.0
			for k = 0, 2 do
				for attempt = 0, 7 do
					local s = key * CHUNK + 12.0 + k * 4.0 + attempt * 3.0
					local d = course.trail_d(s) + side * (course.trail_half(s) + 5.0 + k * 1.4)
					local surface = course.surface(s, d)
					local gs, gd = course.gradient(s, d)
					local clear = (surface == Course.GRASS or surface == Course.DIRT) and gs * gs + gd * gd <= 0.3025
					if clear then
						for _, o in course.obstacles_near(s) do
							local a, b = o.s - s, o.d - d
							if a * a + b * b < (o.r + 1.8) * (o.r + 1.8) then
								clear = false
								break
							end
						end
					end
					if clear then
						table.insert(self.animals, { s = s, d = d, kind = kind, yaw = course.heading(s) + side * 0.8 + k * 0.3, phase = rng.float() * 6.283,
							run = nil, slot = nil, radius = if kind == "hare" then 0.35 else 0.6 })
						break
					end
				end
			end
		end
	end

	-- A herd that sets off across the way when the riders come near: a
	-- moving fence with gaps in it.
	local function place_herds(kind: string)
		for _, sec in course.sections do
			if sec.kind == "herd" then
				local dir = -sec.from
				for i = 0, 6 do
					local s = sec.s + sec.len * 0.5 + ((i * 3) % 5 - 2) * 1.5 + rng.range(-0.5, 0.5)
					local d = sec.from * (Course.CORRIDOR * 0.55 + i * 2.6 + rng.range(-0.4, 0.4))
					table.insert(self.animals, { s = s, d = d, kind = kind, yaw = 0.0, phase = rng.float() * 6.283,
						run = nil, slot = nil, radius = if kind == "hare" then 0.35 else 0.6,
						herd = { dir = dir, speed = if kind == "hare" then 3.4 else rng.range(2.0, 2.6), sec = sec, going = false, done = false } })
				end
			end
		end
	end

	function self.set_course(c: any)
		course = c
		rng = Rng.new(c.seed * 13 + 7)
		time = 0.0
		for _, list in { car_pool, bear_pool, hiker_pool, animal_pool, boulder_pool } do
			for _, slot in list do
				show(slot, false)
				slot.user = nil
			end
		end
		table.clear(self.cars)
		table.clear(self.bears)
		table.clear(self.hikers)
		table.clear(self.animals)
		table.clear(self.boulders)
		for _, person in fan_people do
			if person.user then humans.set(person.id, { visible = false, pos = HIDDEN }) end
			person.user = nil
		end
		table.clear(self.fans)
		local stone = if c.biome == "desert" then hex("c98f6c") elseif c.biome == "snow" then hex("8a8f9c") else hex("8d8a86")
		if boulder_look ~= c.biome then
			boulder_look = c.biome
			for k, slot in boulder_pool do boulder_mesh(slot, stone * (0.66 + (k % 3) * 0.05)) end
		end
		table.clear(next_car)
		for i = 1, #c.roads do next_car[i] = rng.range(0.0, 2.5) end
		local snow = c.biome == "snow"
		if bears_snow ~= snow then
			bears_snow = snow
			for _, slot in bear_pool do bear_mesh(slot, snow) end
		end
		local kind = if c.biome == "desert" or snow then "hare" elseif c.biome == "forest" or c.biome == "autumn" then "deer" else "sheep"
		local look = kind .. (if snow then "-snow" else "")
		if animal_kind ~= look then
			animal_kind = look
			for _, slot in animal_pool do animal_mesh(slot, kind, snow) end
		end
		place_bears()
		place_hikers()
		place_fans()
		place_animals(kind)
		place_herds(kind)
		for _, sec in c.sections do
			if sec.kind == "rockfall" then
				sec.wait = 0.0
				sec.burst = 0
			end
		end
	end

	-- ── Cars ────────────────────────────────────────────────────────────────

	-- Where along the mountain the car is: on its lane of the road.
	local function car_s(car: any): number
		return course.road_line(car.road, car.d) - car.dir * LANE
	end

	local function step_cars(bikes: { any }, lead: number, dt: number)
		for i, road in course.roads do
			-- Traffic only runs on roads someone is about to ride across, or is on.
			if road.s >= lead - 40.0 and road.s <= lead + 140.0 then
				next_car[i] -= dt
				if next_car[i] <= 0.0 then
					next_car[i] = rng.range(2.5, 6.0)
					local slot = nil
					for _, sl in car_pool do
						if not sl.user then
							slot = sl
							break
						end
					end
					if slot then
						local dir = if rng.float() < 0.5 then 1.0 else -1.0
						local car = { road = road, d = -dir * (road.max_d - 2.0), dir = dir, speed = rng.range(12.0, 17.0), slot = slot, s = 0.0, honked = false }
						slot.user = car
						car.s = car_s(car)
						table.insert(self.cars, car)
						emit("car", car.s, car.d)
					end
				end
			end
		end
		for i = #self.cars, 1, -1 do
			local car = self.cars[i]
			car.d += car.dir * car.speed * dt
			if abs(car.d) > car.road.max_d - 1.0 then
				show(car.slot, false)
				car.slot.user = nil
				table.remove(self.cars, i)
				continue
			end
			local cs = car_s(car)
			car.s = cs
			for _, b in bikes do
				if b.crashed or b.invulnerable > 0.0 then continue end
				-- A rider in the way ahead: lean on the horn.
				local gap = (b.d - car.d) * car.dir
				if not car.honked and gap > 2.0 and gap < 16.0 and abs(b.s - cs) < 2.5 then
					car.honked = true
					emit("horn", cs, car.d)
				end
				if b.y > course.height(cs, car.d) + 1.7 then continue end -- Jumped clean over the bonnet.
				if abs(b.d - car.d) < CAR_HALF_LENGTH + Bike.RADIUS and abs(b.s - cs) < CAR_HALF_WIDTH + Bike.RADIUS then
					-- Thrown the way the car was going, and up over the bonnet.
					Bike.struck(b, vec(sign(b.s - cs) * 1.5, 2.5 + car.speed * 0.15, car.dir * car.speed * 0.85), "car")
					emit("car_hit", b.s, b.d)
				end
			end
		end
	end

	-- ── Wildlife ────────────────────────────────────────────────────────────
	-- Ride up on them and they bolt, not always the smart way: plenty run
	-- straight across your line.

	local function step_animals(bikes: { any }, lead: number, dt: number)
		for _, a in self.animals do
			if a.s < lead - 70.0 or a.s > lead + 110.0 then continue end
			local near, best = nil, huge
			for _, b in bikes do
				if not b.crashed then
					local dist = sqrt((b.s - a.s) * (b.s - a.s) + (b.d - a.d) * (b.d - a.d))
					if dist < best then
						best, near = dist, b
					end
				end
			end
			if not near then continue end
			local kind = a.kind
			local herd = a.herd
			if herd and not herd.done then
				-- Off they go, one behind the other, and nothing hurries them.
				if not herd.going and lead > herd.sec.s - 50.0 then
					herd.going = true
					emit("spook", a.s, a.d, kind)
				end
				if herd.going and not a.run then
					a.d += herd.dir * herd.speed * dt
					a.yaw = facing(a.s, a.d, 0.0, herd.dir)
					a.walk = true
					if a.d * herd.dir > Course.CORRIDOR + 6.0 then
						herd.done = true
						a.walk = false
					end
				end
			elseif not a.run and best < (if kind == "sheep" then 7.0 else 10.0) then
				-- Bolt sideways, to whichever side it picks in its panic.
				local side = if rng.float() < 0.5 then 1.0 else -1.0
				local rs = rng.range(-0.2, 0.5)
				local len = sqrt(rs * rs + 1)
				a.run = { s = rs / len, d = side / len, speed = if kind == "sheep" then 3.5 elseif kind == "deer" then 8.0 else 7.0, left = rng.range(1.8, 3.0) }
				emit("spook", a.s, a.d, kind)
			end
			local run = a.run
			if run then
				run.left -= dt
				if run.left <= 0.0 then
					a.run = nil
				else
					a.s += run.s * run.speed * dt
					a.d += run.d * run.speed * dt
					if abs(a.d) > Course.CORRIDOR + 12.0 then run.d = -run.d end
					a.yaw = facing(a.s, a.d, run.s, run.d)
				end
			end
			-- Hitting one at speed puts you over the bars. Slowly, you just bump it.
			if best < a.radius + Bike.RADIUS and near.grounded and near.invulnerable <= 0.0 then
				if near.v > (if kind == "hare" then 7.0 else 3.5) then
					Bike.crash(near, "animal")
				else
					near.v *= 0.5
					near.wobble = max(near.wobble, 0.5)
				end
				emit("animal_hit", a.s, a.d, kind)
				-- Off it goes, the other way.
				local as, ad = a.s - near.s, a.d - near.d
				local len = max(sqrt(as * as + ad * ad), 0.001)
				a.run = { s = as / len, d = ad / len, speed = 9.0, left = 2.5 }
			end
		end
	end

	-- ── Falling rock ────────────────────────────────────────────────────────
	-- On a `rockfall` section boulders come bounding down off one valley side
	-- and across the way. Either one every couple of seconds, or a slide: a
	-- pause, then a whole clutch at once.

	local function step_boulders(bikes: { any }, lead: number, dt: number)
		for _, sec in course.sections do
			if sec.kind == "rockfall" and lead > sec.s - 40.0 and lead < sec.s + sec.len then
				sec.wait -= dt
				if sec.wait <= 0.0 then
					local slot = nil
					for _, sl in boulder_pool do
						if not sl.user then
							slot = sl
							break
						end
					end
					if sec.slide then
						sec.burst += 1
						sec.wait = if sec.burst % 5 == 0 then rng.range(3.5, 5.0) else rng.range(0.25, 0.5)
					else
						sec.wait = rng.range(1.3, 2.4)
					end
					if slot then
						local from = if rng.float() < 0.8 then sec.from else -sec.from
						local s = clamp(lead + rng.range(16.0, 42.0), sec.s + 2.0, sec.s + sec.len - 8.0)
						local bo = { s = s, d = from * (Course.CORRIDOR + 5.0), vs = rng.range(2.5, 6.0), vd = -from * rng.range(5.5, 8.5),
							slot = slot, roll = 0.0, phase = rng.float() * 6.283, hop = rng.range(0.35, 0.8), pos = vec(0, 0, 0) }
						slot.user = bo
						table.insert(self.boulders, bo)
						emit("boulder", bo.s, bo.d)
					end
				end
			end
		end
		for i = #self.boulders, 1, -1 do
			local bo = self.boulders[i]
			bo.s += bo.vs * dt
			bo.d += bo.vd * dt
			local speed = sqrt(bo.vs * bo.vs + bo.vd * bo.vd)
			bo.roll += speed / BOULDER_RADIUS * dt
			bo.phase += dt * 5.5
			if abs(bo.d) > Course.CORRIDOR + 7.0 and bo.d * bo.vd > 0.0 or bo.s > course.total - 5.0 then
				show(bo.slot, false)
				bo.slot.user = nil
				table.remove(self.boulders, i)
				continue
			end
			local ground = course.height(bo.s, bo.d)
			local lift = abs(sin(bo.phase)) * bo.hop
			for _, b in bikes do
				if b.crashed or b.invulnerable > 0.0 then continue end
				local ds, dd = b.s - bo.s, b.d - bo.d
				if ds * ds + dd * dd < (BOULDER_RADIUS + Bike.RADIUS) ^ 2 and b.y < ground + lift + BOULDER_RADIUS * 2.0 + 0.3 then
					Bike.struck(b, vec(bo.vs * 0.9, 3.0, bo.vd * 0.9), "boulder")
					emit("boulder_hit", b.s, b.d)
				end
			end
		end
	end

	-- ── Bears ───────────────────────────────────────────────────────────────
	-- Come close and it charges at you; keep your speed up and you leave it
	-- behind.

	local function step_bears(bikes: { any }, dt: number)
		for _, bear in self.bears do
			bear.rest = max(0.0, bear.rest - dt)
			local target, best = nil, huge
			for _, b in bikes do
				if not b.crashed and b.invulnerable <= 0.0 then
					local dist = sqrt((b.s - bear.s) * (b.s - bear.s) + (b.d - bear.d) * (b.d - bear.d))
					if dist < best then
						best, target = dist, b
					end
				end
			end
			local hs, hd = bear.hs - bear.s, bear.hd - bear.d
			local from_home = sqrt(hs * hs + hd * hd)
			if target and best < BEAR_SIGHT and bear.rest <= 0.0 and from_home < BEAR_LEASH then
				-- Charge where the rider is going to be, not where they are.
				if bear.charge <= 0.0 then emit("bear", bear.s, bear.d) end
				bear.charge += dt
				local lead = target.v * clamp(best / BEAR_SPEED, 0.0, 1.0) * 0.6
				local ts = target.s + cos(target.psi) * lead - bear.s
				local td = target.d + sin(target.psi) * lead - bear.d
				local len = max(sqrt(ts * ts + td * td), 0.001)
				bear.heading = atan2(td, ts)
				bear.s += ts / len * BEAR_SPEED * dt
				bear.d += td / len * BEAR_SPEED * dt
				if bear.charge > 4.0 then
					bear.charge = 0.0
					bear.rest = 3.0
				end
			else
				bear.charge = 0.0
				-- Amble back to its patch.
				if from_home > 1.0 then
					bear.heading = atan2(hd, hs)
					bear.s += hs / from_home * 1.6 * dt
					bear.d += hd / from_home * 1.6 * dt
				end
			end
			if target then
				local dist = sqrt((target.s - bear.s) * (target.s - bear.s) + (target.d - bear.d) * (target.d - bear.d))
				if dist < BEAR_RADIUS + Bike.RADIUS and target.y < course.height(bear.s, bear.d) + 1.6 then
					Bike.struck(target, vec(cos(bear.heading) * 5.0, 2.0, sin(bear.heading) * 5.0), "bear")
					emit("bear_hit", bear.s, bear.d)
					bear.rest = 4.0
					bear.charge = 0.0
				end
			end
		end
	end

	-- ── Hikers ──────────────────────────────────────────────────────────────
	-- People out for a walk on the trail. Hear a rider coming and they step
	-- aside, but not all of them in time. Ride into one and you both go down.

	local function step_hikers(bikes: { any }, lead: number, dt: number)
		for _, h in self.hikers do
			if h.s < lead - 70.0 or h.s > lead + 110.0 then continue end
			local near, best = nil, huge
			for _, b in bikes do
				if not b.crashed then
					local dist = sqrt((b.s - h.s) * (b.s - h.s) + (b.d - h.d) * (b.d - h.d))
					if dist < best then
						best, near = dist, b
					end
				end
			end
			h.walking = false
			if h.down > 0.0 then
				-- Knocked flat: lie there a moment, then get up again.
				h.down -= dt
				continue
			end
			local coming = near ~= nil and best < 11.0 and near.s < h.s + 1.0
			if coming and not h.heard then
				h.heard = true
				h.wait = h.react
				-- Off the trail on the nearer side, a step past its edge.
				local mid = course.trail_d(h.s)
				local side = if abs(h.d - mid) > 0.1 then sign(h.d - mid) elseif rng.float() < 0.5 then 1.0 else -1.0
				h.aside = mid + side * (course.trail_half(h.s) + 2.0)
				emit("hiker", h.s, h.d)
			end
			if h.heard then
				h.wait -= dt
				if h.wait <= 0.0 then
					-- Hurry aside.
					h.walking = abs(h.aside - h.d) > 0.05
					h.d = move_toward(h.d, h.aside, 2.6 * dt)
				end
				if not coming and best > 14.0 then h.heard = false end
			else
				-- Stroll along the trail.
				h.walking = true
				h.s += h.dir * HIKER_WALK * dt
				local mid, half = course.trail_d(h.s), course.trail_half(h.s) * 0.7
				h.d = lerp(h.d, clamp(h.d, mid - half, mid + half), dt)
			end
			if near and best < HIKER_RADIUS + Bike.RADIUS and near.grounded and near.invulnerable <= 0.0 then
				local fast = near.v > 2.0
				if near.v > 4.0 then
					-- Over the bars, and the hiker goes flying too.
					Bike.struck(near, vec(cos(near.psi), 0.6, sin(near.psi)) * 1.2, "hiker")
				else
					near.v *= 0.4
					near.wobble = max(near.wobble, 0.6)
				end
				h.down = if fast or near.crashed then 3.0 else 1.2
				h.heard = false
				emit("hiker_hit", h.s, h.d)
			end
		end
	end

	-- One physics step: move everything, then see who got hit.
	function self.step(bikes: { any }, lead: number, dt: number)
		if not course then return end
		time += dt
		step_cars(bikes, lead, dt)
		step_animals(bikes, lead, dt)
		step_boulders(bikes, lead, dt)
		step_bears(bikes, dt)
		step_hikers(bikes, lead, dt)
	end

	-- ── Show ────────────────────────────────────────────────────────────────

	-- Put every model where its owner is. Once a tick, after the steps.
	function self.pose(focus_s: number, dt: number)
		if not course then return end
		for _, car in self.cars do
			local ahead = W(course.road_line(car.road, car.d + car.dir * 0.6) - car.dir * LANE, car.d + car.dir * 0.6)
			local behind = W(course.road_line(car.road, car.d - car.dir * 0.6) - car.dir * LANE, car.d - car.dir * 0.6)
			local forward = normalize(ahead - behind)
			local right = normalize(cross(UP, forward))
			local up = normalize(cross(forward, right))
			car.pos = W(car.s, car.d)
			world.set(car.slot.id, { pos = car.pos, rot = to_euler(-right, up, -forward) })
			show(car.slot, true)
		end
		for _, bear in self.bears do
			local near = bear.s > focus_s - 70.0 and bear.s < focus_s + 110.0
			if near then
				-- A lumbering gallop while it charges.
				local gallop = if bear.charge > 0.0 then abs(sin(time * 18.0)) * 0.12 else 0.0
				local p = W(bear.s, bear.d)
				bear.pos = p
				world.set(bear.slot.id, { pos = p + vec(0, gallop, 0), rot = vec(0, facing(bear.s, bear.d, cos(bear.heading), sin(bear.heading)), 0) })
			end
			show(bear.slot, near)
		end
		for _, h in self.hikers do
			local near = h.s > focus_s - 70.0 and h.s < focus_s + 110.0
			local slot = h.slot
			if near then
				slot.user = h
				if h.walking then h.phase += dt * 9.0 end
				-- Cut-out style, like the bear: the whole body hops along with
				-- a little side-to-side rock. Flat on their back after a hit.
				h.tilt = lerp(h.tilt, if h.down > 0.0 then -1.45 else 0.0, min(1.0, dt * 9.0))
				local fs, fd = h.dir, 0.0
				if h.heard then
					fs, fd = 0.0, if abs(h.aside - h.d) > 0.05 then sign(h.aside - h.d) else h.dir
				end
				if slot.human then
					if not slot.human_on then
						slot.human_on = true
						humans.set(slot.human, { visible = true })
					end
					humans.set(slot.human, { pos = W(h.s, h.d), yaw = human_facing(h.s, h.d, fs, fd), pose = if h.down > 0.0 then "down" elseif h.walking then "walk" else "idle" })
				else
					local bob = if h.walking then abs(sin(h.phase)) * 0.12 * RIDER_SCALE * 0.9 else 0.0
					world.set(slot.id, { pos = W(h.s, h.d) + vec(0, bob, 0), rot = vec(h.tilt, facing(h.s, h.d, fs, fd), if h.walking then sin(h.phase) * 0.08 else 0.0) })
					show(slot, true)
				end
			elseif slot.user == h then
				slot.user = nil
				show(slot, false)
				if slot.human and slot.human_on then
					slot.human_on = false
					humans.set(slot.human, { visible = false, pos = HIDDEN })
				end
			end
		end
		-- People watching: the nearest spots get a person; they cheer and wave
		-- as the riders come by.
		for _, f in self.fans do
			local near = f.s > focus_s - 45.0 and f.s < focus_s + 80.0
			if near and not f.person then
				for _, person in fan_people do
					if not person.user then
						person.user = f
						f.person = person
						humans.set(person.id, { visible = true, pos = W(f.s, f.d), yaw = human_facing(f.s, f.d, f.ls, f.ld), pose = "idle" })
						break
					end
				end
			elseif not near and f.person then
				humans.set(f.person.id, { visible = false, pos = HIDDEN })
				f.person.user = nil
				f.person = nil
			end
			if f.person then
				local close = abs(f.s - focus_s) < 22.0
				f.t = (f.t + dt * (0.7 + f.pace)) % 1.0
				humans.set(f.person.id, { pose = if close and f.cheer then "wave" else "idle", t = f.t })
			end
		end
		for _, bo in self.boulders do
			-- Rolls about the axis across its way, and bounds.
			local x, y, z = course.world(bo.s, bo.d)
			local ax, ay, az = course.world(bo.s + bo.vs * 0.1, bo.d + bo.vd * 0.1)
			bo.pos = vec(x, y + BOULDER_RADIUS * 0.9 + abs(sin(bo.phase)) * bo.hop, z)
			world.set(bo.slot.id, { pos = bo.pos, rot = vec(bo.roll, atan2(ax - x, az - z), 0) })
			show(bo.slot, true)
		end
		for _, a in self.animals do
			local near = a.s > focus_s - 60.0 and a.s < focus_s + 100.0
			if near and not a.slot then
				for _, slot in animal_pool do
					if not slot.user then
						slot.user = a
						a.slot = slot
						break
					end
				end
			elseif not near and a.slot then
				show(a.slot, false)
				a.slot.user = nil
				a.slot = nil
			end
			if a.slot then
				local phase = a.phase + time
				-- Hares hop on the spot; anything running bounds along.
				local hop = if a.run then abs(sin(time * 14.0)) * 0.18 elseif a.walk then abs(sin(time * 7.0 + a.phase)) * 0.07 elseif a.kind == "hare" then max(0.0, sin(phase * 1.5)) ^ 6 * 0.22 else 0.0
				world.set(a.slot.id, { pos = W(a.s, a.d) + vec(0, hop, 0), rot = vec(if a.run then 0.0 else sin(phase * 0.9) * 0.05, a.yaw, 0) })
				show(a.slot, true)
			end
		end
	end

	return self
end

return { new = new }
