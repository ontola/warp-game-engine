--!strict
-- The rules of a round, line for line the Godot game's match.gd: no
-- rendering, input devices or host connection. Cells and bug positions are
-- in tiles: x right, y down the screen (the garden's z). A cell is a vector
-- with whole x and y; `key(c)` indexes the tables.
local Rng = require("lib/rng")

local abs, floor, ceil, min, max, sqrt, atan2, sin, cos = math.abs, math.floor, math.ceil, math.min, math.max, math.sqrt, math.atan2, math.sin, math.cos
local clamp = math.clamp
local vec = vector.create

local M = {}

M.RADIUS = 0.26
local RADIUS = M.RADIUS
local LEFT, RIGHT, UP, DOWN = vec(-1, 0, 0), vec(1, 0, 0), vec(0, -1, 0), vec(0, 1, 0)
M.DIRS = { LEFT, RIGHT, UP, DOWN }
local DIRS = M.DIRS
-- Only the bang itself burns you: after these three ticks the cell is safe, also
-- while its last fire and smoke still fade (Joep, 20 Dec; it was 0.65 s).
local FLAME_TIME = 0.05
-- Gardens with a shape to them (see `shape`): walls, ponds, islands.
M.SHAPES = { "Pond island", "Winding stream", "Twin ponds", "Stone fort", "Four gardens", "Diamond", "Whirlwind", "Heart pond", "Smiley garden" }
-- The classic gardens: pillars and loose stones.
M.CLASSICS = { "Clover garden", "Seed crossroads", "Pebble islands", "Scattered stones", "Boulder field" }
M.LAYOUTS = table.clone(M.CLASSICS)
for _, name in M.SHAPES do table.insert(M.LAYOUTS, name) end
-- What a cell holds: 0 open ground, 1 rock, 2 sand, 3 water. Nothing walks or
-- rolls over water, but a blast passes right across it.
M.WATER = 3
M.SIZES = { Small = vec(11, 9, 0), Medium = vec(13, 11, 0), Large = vec(15, 13, 0) }
-- Odd sizes keep the outer wall and the classic pillar grid lined up.
M.AUTO_SIZES = {
	[2] = { vec(11, 9, 0), vec(13, 9, 0) },
	[3] = { vec(13, 11, 0), vec(15, 9, 0) },
	[4] = { vec(13, 11, 0), vec(15, 11, 0), vec(15, 13, 0) },
}
-- Power-up odds when a sand mound hides one: the classic pair stays common,
-- the wild ones are rare enough to feel like a find.
M.POWER_ODDS = {
	{ "capacity", 0.20 }, { "range", 0.20 }, { "speed", 0.11 }, { "kick", 0.09 }, { "remote", 0.07 }, { "pierce", 0.07 },
	{ "line", 0.06 }, { "ghost", 0.06 }, { "square", 0.05 }, { "mega", 0.05 }, { "skull", 0.04 },
}
M.MAX_CAPACITY = 5
-- A skull pickup curses its bug for a while; touching another bug passes it on.
M.CURSES = { "slow", "reverse", "drop" }
M.CURSE_TIME = 10.0
M.MAX_RANGE = 12
M.KICK_SPEED = 7.0
M.DEFAULTS = {
	ai_players = 3, teams = "Free-for-all", arena = "Surprise me", size = "Auto", friendly_fire = false,
	fuse = 24, speed = 32, crates = 55, pickups = true,
}

local function key(c: vector): number
	return c.x + c.y * 64
end
M.key = key

local function cell(x: number, y: number): vector
	return vec(x, y, 0)
end
M.cell = cell

-- Godot's roundi: halves away from zero.
local function roundi(x: number): number
	return if x >= 0 then floor(x + 0.5) else -floor(-x + 0.5)
end

local function move_toward(from: number, to: number, delta: number): number
	if abs(to - from) <= delta then return to end
	return from + (if to > from then delta else -delta)
end

local function limit_length(v: vector, len: number): vector
	local l = vector.magnitude(v)
	if l > len and l > 0 then return v * (len / l) end
	return v
end

local function sign(x: number): number
	return if x > 0 then 1 elseif x < 0 then -1 else 0
end

function M.new()
	local self: any = {
		settings = table.clone(M.DEFAULTS),
		w = 13, h = 11, layout = "Clover garden",
		cells = {}, bugs = {}, bombs = {}, flames = {}, pickups = {}, events = {},
		ended = false, winner = -2, next_bomb = 0, age = 0.0, seed_value = 0,
	}
	local rng = Rng.new(1)

	local function spawns(): { vector }
		local w, h = self.w, self.h
		return { cell(1, 1), cell(w - 2, h - 2), cell(w - 2, 1), cell(1, h - 2) }
	end
	self.spawns = spawns

	local function inside(c: vector): boolean
		return c.x > 0 and c.y > 0 and c.x < self.w - 1 and c.y < self.h - 1
	end
	self.inside = inside

	local function get(c: vector, default: number): number
		if c.x < 0 or c.y < 0 or c.x >= self.w or c.y >= self.h then return default end
		return self.cells[key(c)] or default
	end
	self.get = get

	-- Two pictures, nine cells by seven: they fill a small garden and sit in the
	-- middle of a larger one. o rock, w water, s sand.
	local PICTURES = {
		["Heart pond"] = {
			".........",
			"..ww.ww..",
			".wwwwwww.",
			".wwwwwww.",
			"..wwwww..",
			"...www...",
			"....w....",
		},
		["Smiley garden"] = {
			".........",
			"..ww.ww..",
			"..ww.ww..",
			"....s....",
			".o.....o.",
			"..ooooo..",
			".........",
		},
	}

	-- What a shaped garden has on a cell: "o", "w", "s" (sand, nearly always) or
	-- "." for the usual mix. dx, dy count from the middle; hx, hy is the last
	-- cell inside the border, where the corners are the spawns.
	local function shape(c: vector): string
		local layout = self.layout
		local dx, dy = c.x - (self.w - 1) / 2, c.y - (self.h - 1) / 2
		local hx, hy = (self.w - 3) / 2, (self.h - 3) / 2
		local a, b = abs(dx), abs(dy)
		local pillar = c.x % 2 == 0 and c.y % 2 == 0
		if layout == "Pond island" then
			-- A moat with four fords, and an island full of sand in the middle.
			local rx, ry = hx - 2, min(hy - 1, 3)
			if a <= rx and b <= ry then
				if a == rx and b == ry then return "." end
				if a == rx or b == ry then return if dx == 0 or dy == 0 then "." else "w" end
				return "s"
			end
			return if pillar and (a > rx + 1 or b > ry + 1) then "o" else "."
		elseif layout == "Winding stream" then
			-- A stream from top to bottom, the same turned half round, with fords.
			local function bend(y: number): number
				return roundi(sin(y * 1.1) * min(hx - 3, 2))
			end
			local function stream(x: number, y: number): boolean
				local here, before = bend(y), bend(if y > 0 then y - 1 else y + 1)
				return x >= min(here, before) and x <= max(here, before)
			end
			if stream(dx, dy) then return if dy == 0 or b == hy then "." else "w" end
			if not pillar then return "." end
			for oy = -1, 1 do
				for ox = -1, 1 do
					if stream(dx + ox, dy + oy) then return "." end
				end
			end
			return "o"
		elseif layout == "Twin ponds" then
			local far = floor(hx / 2) + 1
			local px, reach = a - far, if hy >= 5 then 2.3 else 1.1
			if px * px + dy * dy <= reach * reach then return "w" end
			if a == 0 then return if c.y % 2 == 0 then "o" else "." end
			return if pillar and a ~= 1 and px * px + dy * dy > (reach + 1.2) * (reach + 1.2) then "o" else "."
		elseif layout == "Stone fort" then
			-- Thick corners, a gate in each wall, treasure sand and four pillars inside.
			local rx, ry = hx - 2, min(hy - 1, 3)
			if a <= rx and b <= ry then
				if a == rx or b == ry then return if dx == 0 or dy == 0 then "s" else "o" end
				return if a == 1 and b == 1 and rx > 2 then "o" else "s"
			end
			return "."
		elseif layout == "Four gardens" then
			-- Hedges of stone make four rooms with a door between each two.
			local door_x, door_y = floor(hx / 2) + 1, floor(hy / 2) + 1
			if a == 0 and b == 0 then return "o" end
			if a == 0 then return if b == door_y then "." else "o" end
			if b == 0 then return if a == door_x then "." else "o" end
			return if (hx - a) % 2 == 1 and (hy - b) % 2 == 1 and a > 1 and b > 1 then "o" else "."
		elseif layout == "Diamond" then
			local ring = a + b
			if ring == 0 then return "w" end
			if ring == 3 or (ring == 6 and hx >= 6) then return if a == 0 or b == 0 then "." else "o" end
			return if ring < 3 then "s" else "."
		elseif layout == "Whirlwind" then
			-- Four arms, each starting beside the middle and turning the same way.
			if dx == 1 and dy <= -1 and b < hy then return "o" end
			if dy == 1 and dx >= 1 and a < hx - 1 then return "o" end
			if dx == -1 and dy >= 1 and b < hy then return "o" end
			if dy == -1 and dx <= -1 and a < hx - 1 then return "o" end
			return if hx >= 5 and hy >= 4 and a == hx - 2 and b == hy - 1 then "o" else "."
		end
		local picture = PICTURES[layout]
		if not picture then return "." end
		if a <= 4 and b <= 3 then return string.sub(picture[dy + 4], dx + 5, dx + 5) end
		-- Round the picture of a large garden: loose stones one cell from the wall.
		return if (b == 4 and hy > 4 and a == 2) or (a == 5 and hx > 5 and b == 2) then "o" else "."
	end

	local function rock(c: vector): boolean
		local w, h = self.w, self.h
		local pillar = c.x % 2 == 0 and c.y % 2 == 0
		local layout = self.layout
		if layout == "Seed crossroads" then
			return pillar and c.x ~= floor(w / 2) and c.y ~= floor(h / 2)
		elseif layout == "Pebble islands" then
			-- Two open pillar columns; a small garden opens its middle row instead.
			if w >= 13 then return pillar and c.x ~= 4 and c.x ~= w - 5 end
			return pillar and c.y ~= floor(h / 2)
		elseif layout == "Scattered stones" then
			-- Free-standing stones, never touching: open lanes in every direction.
			if c.x > floor(w / 2) or c.y > floor(h / 2) then return false end
			return (c.x + c.y) % 2 == 0 and rng.float() < 0.32
		elseif layout == "Boulder field" then
			-- The pillar grid, with some pillars gone and others grown into long boulders.
			if c.x > floor(w / 2) or c.y > floor(h / 2) then return false end
			if pillar then return rng.float() < 0.8 end
			return (c.x % 2 == 0 or c.y % 2 == 0) and rng.float() < 0.18
		end
		return pillar
	end

	-- Every open cell must be reachable from every spawn once the sand is gone.
	local function connected(rocks: { [number]: number }): boolean
		local first = spawns()[1]
		local seen = { [key(first)] = true }
		local queue = { first }
		local head = 1
		while head <= #queue do
			local c = queue[head]
			head += 1
			for _, d in DIRS do
				local n = c + d
				if inside(n) and not seen[key(n)] and not rocks[key(n)] then
					seen[key(n)] = true
					table.insert(queue, n)
				end
			end
		end
		for y = 1, self.h - 2 do
			for x = 1, self.w - 2 do
				local k = key(cell(x, y))
				if not rocks[k] and not seen[k] then return false end
			end
		end
		return true
	end

	-- Rock cells for this round: the border plus the layout's interior rocks.
	-- Second result: the cells of a shape that want sand.
	local function rocks_for(): ({ [number]: number }, { [number]: boolean })
		local w, h = self.w, self.h
		for _ = 1, 12 do
			local rocks: { [number]: number } = {}
			local rich: { [number]: boolean } = {}
			local shaped = table.find(M.SHAPES, self.layout) ~= nil
			for y = 0, h - 1 do
				for x = 0, w - 1 do
					local c = cell(x, y)
					if not inside(c) then
						rocks[key(c)] = 1
					elseif shaped then
						local what = shape(c)
						if what == "o" then rocks[key(c)] = 1 elseif what == "w" then rocks[key(c)] = M.WATER end
						if what == "s" then rich[key(c)] = true end
					elseif rock(c) then
						rocks[key(c)] = 1
					end
				end
			end
			-- Random layouts mirror one quarter so every corner spawn sees the same garden.
			if self.layout == "Scattered stones" or self.layout == "Boulder field" then
				local list = {}
				for k in rocks do table.insert(list, k) end
				for _, k in list do
					local x, y = k % 64, floor(k / 64)
					rocks[key(cell(w - 1 - x, y))] = 1
					rocks[key(cell(x, h - 1 - y))] = 1
					rocks[key(cell(w - 1 - x, h - 1 - y))] = 1
				end
			end
			for _, s in spawns() do
				rocks[key(s)] = nil
				for _, d in DIRS do
					if inside(s + d) then rocks[key(s + d)] = nil end
				end
			end
			if connected(rocks) then return rocks, rich end
		end
		self.layout = "Clover garden"
		return rocks_for()
	end

	function self.start(roster: { any }, options: { [string]: any }, seed_value: number)
		local settings = table.clone(M.DEFAULTS)
		for k, v in options do settings[k] = v end
		self.settings = settings
		rng = Rng.new(seed_value)
		self.seed_value = seed_value
		table.clear(self.cells)
		table.clear(self.bugs)
		table.clear(self.bombs)
		table.clear(self.flames)
		table.clear(self.pickups)
		table.clear(self.events)
		self.ended, self.winner, self.age, self.next_bomb = false, -2, 0.0, 0
		local size = M.SIZES[settings.size]
		if not size then
			local choices = M.AUTO_SIZES[clamp(#roster, 2, 4)]
			size = choices[rng.int(1, #choices)]
		end
		self.w, self.h = size.x, size.y
		-- A surprise is a shaped garden three times out of four.
		local pool = if rng.float() < 0.75 then M.SHAPES else M.CLASSICS
		self.layout = if table.find(M.LAYOUTS, settings.arena) then settings.arena else pool[rng.int(1, #pool)]
		local rocks, rich = rocks_for()
		-- Less loose sand round a shape, so it reads.
		local cover = settings.crates / 100 * (if table.find(M.SHAPES, self.layout) then 0.7 else 1)
		for y = 0, self.h - 1 do
			for x = 0, self.w - 1 do
				local k = key(cell(x, y))
				self.cells[k] = rocks[k] or (if rng.float() < (if rich[k] then 0.9 else cover) then 2 else 0)
			end
		end
		for _, s in spawns() do
			self.cells[key(s)] = 0
			for _, d in DIRS do
				if inside(s + d) and self.cells[key(s + d)] == 2 then self.cells[key(s + d)] = 0 end
			end
		end
		local spots = spawns()
		for i = 1, min(#roster, 4) do
			local p: any = table.clone(roster[i])
			p.pos = spots[i]
			p.alive = true
			p.range = 2
			p.capacity = 1
			p.speed = 0
			p.kick, p.ghost, p.remote, p.pierce, p.square, p.line = false, false, false, false, false, false
			p.curse = ""
			p.curse_time = 0.0
			p.team = if settings.teams == "Teams" then (i - 1) % 2 else i - 1
			p.heading = 0.0
			p.moving = false
			p.target = spots[i]
			table.insert(self.bugs, p)
		end
	end

	function self.tile(pos: vector): vector
		return cell(roundi(pos.x), roundi(pos.y))
	end
	local tile = self.tile

	function self.bomb_at(c: vector): number
		for i, b in self.bombs do
			if b.cell == c then return i end
		end
		return 0
	end
	local bomb_at = self.bomb_at

	function self.solid(c: vector, who: number): boolean
		local value = get(c, 1)
		-- A ghost bug wanders through sand and bombs; only rock and water stop it.
		local ghost = who >= 1 and who <= #self.bugs and self.bugs[who].ghost
		if value == 1 or value == M.WATER or (value == 2 and not ghost) then return true end
		local bi = bomb_at(c)
		return bi > 0 and not ghost and not self.bombs[bi].passers[who]
	end
	local solid = self.solid

	function self.fits(pos: vector, who: number): boolean
		for y = floor(pos.y - RADIUS + 0.5), floor(pos.y + RADIUS + 0.5) do
			for x = floor(pos.x - RADIUS + 0.5), floor(pos.x + RADIUS + 0.5) do
				if solid(cell(x, y), who) then return false end
			end
		end
		return true
	end
	local fits = self.fits

	local function speed_of(p: any): number
		return self.settings.speed / 10 * (1.0 + 0.18 * p.speed)
	end

	function self.move_bug(who: number, direction: vector, dt: number)
		local p = self.bugs[who]
		local v = limit_length(direction, 1) * speed_of(p) * dt
		if p.curse == "slow" then v *= 0.45 end
		local steps = max(1, ceil(vector.magnitude(v) / 0.07))
		v /= steps
		local old = p.pos
		for _ = 1, steps do
			local pos = p.pos
			if fits(pos + vec(v.x, 0, 0), who) then
				pos = vec(pos.x + v.x, pos.y, 0)
			elseif abs(v.x) > abs(v.y) then
				local center = roundi(pos.y)
				if abs(center - pos.y) < 0.38 then
					local assist = vec(pos.x, move_toward(pos.y, center, abs(v.x)), 0)
					if fits(assist, who) then pos = assist end
				end
			end
			if fits(pos + vec(0, v.y, 0), who) then
				pos = vec(pos.x, pos.y + v.y, 0)
			elseif abs(v.y) > abs(v.x) then
				local center = roundi(pos.x)
				if abs(center - pos.x) < 0.38 then
					local assist = vec(move_toward(pos.x, center, abs(v.y)), pos.y, 0)
					if fits(assist, who) then pos = assist end
				end
			end
			p.pos = pos
		end
		local moved = p.pos - old
		p.moving = vector.magnitude(moved) > 0.001
		if p.moving then p.heading = atan2(moved.x, moved.y) end
		for _, b in self.bombs do
			if abs(p.pos.x - b.cell.x) > 0.5 + RADIUS or abs(p.pos.y - b.cell.y) > 0.5 + RADIUS then b.passers[who] = nil end
		end
	end

	function self.own_bombs(who: number): number
		local count = 0
		for _, b in self.bombs do
			if b.owner == who then count += 1 end
		end
		return count
	end

	function self.place_at(who: number, c: vector): boolean
		local p = self.bugs[who]
		if self.own_bombs(who) >= p.capacity or bomb_at(c) > 0 or get(c, 1) ~= 0 then return false end
		local passers = {}
		for i, q in self.bugs do
			if abs(q.pos.x - c.x) < 0.5 + RADIUS and abs(q.pos.y - c.y) < 0.5 + RADIUS then passers[i] = true end
		end
		table.insert(self.bombs, {
			id = self.next_bomb, cell = c, owner = who, range = p.range, time = self.settings.fuse / 10, full = self.settings.fuse / 10,
			passers = passers, slide = vec(0, 0, 0), glide = 0.0, remote = p.remote, pierce = p.pierce, square = p.square, age = 0.0,
		})
		self.next_bomb += 1
		table.insert(self.events, { type = "plant", cell = c, who = who })
		return true
	end

	function self.heading_dir(heading: number): vector
		local v = vec(sin(heading), cos(heading), 0)
		if abs(v.x) > abs(v.y) then return cell(sign(roundi(v.x)), 0) end
		return cell(0, sign(roundi(v.y)))
	end

	function self.bug_in(c: vector): boolean
		for _, b in self.bugs do
			if b.alive and tile(b.pos) == c then return true end
		end
		return false
	end

	function self.place(who: number): boolean
		if self.ended or not self.bugs[who].alive then return false end
		local p = self.bugs[who]
		local c = tile(p.pos)
		if self.place_at(who, c) then return true end
		-- Line bomb: pressing again on your own bomb lays the rest of your bombs in a row ahead.
		local here = bomb_at(c)
		if not p.line or here == 0 or self.bombs[here].owner ~= who then return false end
		local d = self.heading_dir(p.heading)
		local laid = 0
		local at = c + d
		while not self.bug_in(at) and self.place_at(who, at) do
			laid += 1
			at += d
		end
		if laid > 0 then table.insert(self.events, { type = "line", cell = c, who = who }) end
		return laid > 0
	end

	-- Remote bombs wait for their owner's B press; all of them go off at once.
	function self.detonate(who: number): boolean
		local any = false
		for _, b in self.bombs do
			if b.owner == who and b.remote then
				b.remote = false
				b.time = 0.0
				any = true
			end
		end
		if any then table.insert(self.events, { type = "detonate", cell = tile(self.bugs[who].pos), who = who }) end
		return any
	end

	function self.rays(c: vector, reach: number, pierce: boolean?): { vector }
		local out = { c }
		for _, d in DIRS do
			for n = 1, reach do
				local t = c + d * n
				if get(t, 1) == 1 then break end
				table.insert(out, t)
				-- A pierce blast bores through every mound in its way; only rock and bombs stop it.
				if (get(t, 1) == 2 and not pierce) or bomb_at(t) > 0 then break end
			end
		end
		return out
	end

	-- Every cell a blast burns: the cross, plus the full 3x3 around a square bomb.
	function self.blast(c: vector, reach: number, pierce: boolean, square: boolean): { vector }
		local out = self.rays(c, reach, pierce)
		if square then
			for dy = -1, 1 do
				for dx = -1, 1 do
					local t = c + cell(dx, dy)
					if get(t, 1) ~= 1 and not table.find(out, t) then table.insert(out, t) end
				end
			end
		end
		return out
	end

	function self.bomb_blast(b: any): { vector }
		return self.blast(b.cell, b.range, b.pierce, b.square)
	end

	local function power_kind(): string
		local roll = rng.float()
		for _, entry in M.POWER_ODDS do
			roll -= entry[2]
			if roll < 0 then return entry[1] end
		end
		return "capacity"
	end

	function self.explode(index: number)
		local b = table.remove(self.bombs, index) :: any
		local hit = self.bomb_blast(b)
		table.insert(self.events, { type = "boom", cell = b.cell, cells = hit, owner = b.owner })
		for _, c in hit do
			table.insert(self.flames, { cell = c, owner = b.owner, time = FLAME_TIME })
			local k = key(c)
			self.pickups[k] = nil
			if self.cells[k] == 2 then
				self.cells[k] = 0
				table.insert(self.events, { type = "crack", cell = c })
				if self.settings.pickups and rng.float() < 0.4 then
					-- Reveal it as the fire thins out.
					self.pickups[k] = { kind = power_kind(), wait = 0.35, cell = c }
				end
			end
			local chain = bomb_at(c)
			if chain > 0 then self.bombs[chain].time = 0.0 end
		end
	end

	function self.collect(p: any, kind: string)
		if kind == "capacity" then
			p.capacity = min(p.capacity + 1, M.MAX_CAPACITY)
		elseif kind == "range" then
			if p.range < 5 then p.range = min(p.range + 1, 5) end
		elseif kind == "speed" then
			p.speed = min(p.speed + 1, 3)
		elseif kind == "mega" then
			p.range = M.MAX_RANGE
		elseif kind == "skull" then
			p.curse = M.CURSES[rng.int(1, #M.CURSES)]
			p.curse_time = M.CURSE_TIME
		else
			p[kind] = true -- kick, ghost, remote, pierce, square, line
		end
	end

	-- A kicker walking into a bomb sends it sliding until something stops it.
	function self.kick(who: number, move: vector)
		local p = self.bugs[who]
		if not p.kick or vector.magnitude(move) < 0.5 then return end
		local dir = if abs(move.x) > abs(move.y) then cell(if move.x > 0 then 1 else -1, 0) else cell(0, if move.y > 0 then 1 else -1)
		local ahead = tile(p.pos) + dir
		local bi = bomb_at(ahead)
		if bi == 0 then return end
		local b = self.bombs[bi]
		if b.passers[who] or b.slide ~= vec(0, 0, 0) then return end
		if vector.magnitude(ahead - p.pos) > 0.5 + RADIUS + 0.08 then return end
		b.slide = dir
		b.glide = 0.0
		table.insert(self.events, { type = "kick", cell = ahead, who = who })
	end

	function self.slide_bombs(dt: number)
		for _, b in self.bombs do
			if b.slide == vec(0, 0, 0) then continue end
			local nxt = b.cell + b.slide
			if get(nxt, 1) ~= 0 or bomb_at(nxt) > 0 or self.bug_in(nxt) then
				b.slide = vec(0, 0, 0)
				b.glide = 0.0
				continue
			end
			b.glide += dt * M.KICK_SPEED
			if b.glide >= 1.0 then
				b.cell = nxt
				b.glide -= 1.0
				table.clear(b.passers)
			end
		end
	end

	local function spread_curse(who: number)
		local p = self.bugs[who]
		for i, o in self.bugs do
			if i == who or not o.alive or o.curse ~= "" then continue end
			if vector.magnitude(o.pos - p.pos) < RADIUS * 2.2 then
				o.curse = p.curse
				o.curse_time = p.curse_time
				table.insert(self.events, { type = "cursed", cell = tile(o.pos), who = i })
			end
		end
	end

	function self.step(dt: number, commands: { any })
		table.clear(self.events)
		self.age += dt
		for i, p in self.bugs do
			if not p.alive then continue end
			local cmd = commands[i] or {}
			local move: vector = cmd.move or vec(0, 0, 0)
			if p.curse == "reverse" then move = -move end
			self.move_bug(i, move, dt)
			if cmd.bomb or p.curse == "drop" then self.place(i) end
			if cmd.detonate then self.detonate(i) end
			self.kick(i, move)
			if p.curse ~= "" then
				p.curse_time -= dt
				if p.curse_time <= 0 then
					p.curse = ""
					table.insert(self.events, { type = "cured", cell = tile(p.pos), who = i })
				else
					spread_curse(i)
				end
			end
		end
		self.slide_bombs(dt)
		for _, b in self.bombs do
			b.age += dt
			if not b.remote then b.time -= dt end
		end
		local more = true
		while more do
			more = false
			for i, b in self.bombs do
				if b.time <= 0 then
					self.explode(i)
					more = true
					break
				end
			end
		end
		for _, f in self.flames do f.time -= dt end
		for i = #self.flames, 1, -1 do
			if self.flames[i].time <= 0 then table.remove(self.flames, i) end
		end
		for _, pk in self.pickups do pk.wait -= dt end
		-- Results are locked, but survivors and lingering effects keep moving.
		if self.ended then return end
		for i, p in self.bugs do
			if not p.alive then continue end
			local c = tile(p.pos)
			for _, f in self.flames do
				if f.cell ~= c then continue end
				if f.owner ~= i and self.bugs[f.owner].team == p.team and not self.settings.friendly_fire then continue end
				p.alive = false
				table.insert(self.events, { type = "out", cell = c, who = i })
				break
			end
			local pk = self.pickups[key(c)]
			if p.alive and pk and pk.wait <= 0 then
				self.collect(p, pk.kind)
				self.pickups[key(c)] = nil
				table.insert(self.events, { type = "pickup", cell = c, who = i, kind = pk.kind })
			end
		end
		local teams: { [number]: boolean } = {}
		local count, last = 0, -1
		for _, p in self.bugs do
			if p.alive and not teams[p.team] then
				teams[p.team] = true
				count += 1
				last = p.team
			end
		end
		if #self.bugs >= 2 and count <= 1 then
			self.ended = true
			self.winner = if count == 1 then last else -1
		end
	end

	function self.danger(extra: vector?, reach: number?, who: number?): { [number]: boolean }
		local out: { [number]: boolean } = {}
		for _, b in self.bombs do
			for _, c in self.bomb_blast(b) do out[key(c)] = true end
		end
		for _, f in self.flames do out[key(f.cell)] = true end
		if extra then
			local p = if who then self.bugs[who] else nil
			for _, c in self.blast(extra, reach or 2, p and p.pierce or false, p and p.square or false) do out[key(c)] = true end
		end
		return out
	end

	function self.worthwhile(c: vector, who: number): boolean
		for _, d in DIRS do
			if get(c + d, 1) == 2 then return true end
		end
		local me = self.bugs[who]
		for i, o in self.bugs do
			if i == who or not o.alive or o.team == me.team then continue end
			if table.find(self.rays(c, me.range), tile(o.pos)) then return true end
		end
		return self.pickups[key(c)] ~= nil
	end

	function self.path_to_safe(who: number, hazards: { [number]: boolean }, seek_target: boolean): { vector }
		local start_cell = tile(self.bugs[who].pos)
		local queue = { start_cell }
		local prev: { [number]: vector } = { [key(start_cell)] = start_cell }
		local head = 1
		while head <= #queue do
			local c = queue[head]
			head += 1
			local goal = not hazards[key(c)] and c ~= start_cell
			if seek_target then goal = goal and self.worthwhile(c, who) end
			if goal then
				local path = { c }
				while prev[key(path[1])] ~= start_cell do table.insert(path, 1, prev[key(path[1])]) end
				return path
			end
			for _, d in DIRS do
				local n = c + d
				if prev[key(n)] or get(n, 1) ~= 0 or bomb_at(n) > 0 then continue end
				if seek_target and hazards[key(n)] then continue end
				prev[key(n)] = c
				table.insert(queue, n)
			end
		end
		return {}
	end

	function self.bot(who: number, dt: number): any
		local p = self.bugs[who]
		local c = tile(p.pos)
		local hazards = self.danger()
		local centered = vector.magnitude(p.pos - p.target) < 0.015
		local plant = false
		local speed = self.settings.speed / 10
		if centered then
			p.pos = c
			if not hazards[key(c)] and self.worthwhile(c, who) then
				local escape = self.path_to_safe(who, self.danger(c, p.range, who), false)
				if #escape > 0 and #escape / speed + 0.6 < self.settings.fuse / 10 then
					plant = self.place(who)
					hazards = self.danger()
				end
			end
			local path = self.path_to_safe(who, hazards, not hazards[key(c)])
			p.target = if #path > 0 then path[1] else c
		end
		local delta = p.target - p.pos
		-- Slow the final step to land exactly on a corridor centre.
		local magnitude = min(1.0, vector.magnitude(delta) / max(0.001, speed_of(p) * dt))
		-- Remote bombs: set them off once this bug stands clear of every one of its own blasts.
		local fire = false
		if p.remote then
			local mine: { [number]: boolean } = {}
			local waiting = false
			for _, b in self.bombs do
				if b.owner == who and b.remote then
					waiting = true
					for _, t in self.bomb_blast(b) do mine[key(t)] = true end
				end
			end
			fire = waiting and not mine[key(c)] and not mine[key(tile(p.pos))]
		end
		local len = vector.magnitude(delta)
		local move = if len > 0 then delta / len * magnitude else vec(0, 0, 0)
		-- A cursed bot still knows where it wants to go: it steers against the reversal.
		if p.curse == "reverse" then move = -move end
		return { move = move, bomb = false, planted = plant, detonate = fire }
	end

	return self
end

return M
