--!strict
-- What grows and stands on each field, so a field says what it gives at a
-- glance: grown trees in the forests, sheep and oaks on the pastures, a
-- windmill and a farmstead on the farms, a brick kiln in the clay pits, a
-- mine at the foot of the mountains, reeds and a rowing boat on the lake,
-- and the harbours' piers. Everything is placed from the island's seed.
-- Each `steps` entry is one tick's work.
local Terrain = require("lib/terrain")
local Mk = require("lib/mk")
local House = require("lib/house")
local v = vector.create

local D = {}

local INNER = Terrain.INNER
local SQRT3 = math.sqrt(3)

-- A small seeded generator per island.
local function rng(seed: number)
	local x = math.max(1, seed % 2147483646)
	return function(lo: number?, hi: number?): number
		x = (x * 48271) % 2147483647
		local f = x / 2147483647
		if lo and hi then return lo + f * (hi - lo) end
		return f
	end
end

-- Trees are Warp Vegetation: grown trees baked to meshes (assets/trees,
-- tools/tree_forms.py), six forms per species, placed as entities. Each
-- names its model and the height it is drawn to before the spread.
local TREES = {
	spruce = { "spruce-a", 12.2, 13 }, pine = { "pine-a", 10.95, 12 },
	birch = { "birch-a", 9.77, 9.5 }, oak = { "broadleaf-a", 6.2, 8.5 },
}
local FORMS = 6
-- Phones draw the light versions (decided in D.warm, at init).
local LOD = ""

function D.warm()
	LOD = if game.phone() then "-low" else ""
	for _, t in TREES do
		for f = 0, FORMS - 1 do world.warm(`assets/trees/{t[1]}{LOD}-{f}.gltf`) end
	end
end

-- Corners keep a clearing: a village may be built there later.
local function near_corner(isl, x: number, z: number, r: number): boolean
	for _, c in isl.corners do
		if (c.x - x) ^ 2 + (c.z - z) ^ 2 < r * r then return true end
	end
	return false
end

-- A direction towards the middle of one of a field's sides: buildings
-- stand there, away from the corners where villages go.
local function side_dir(r): number
	return math.floor(r() * 6) * math.pi / 3
end

local function grow(isl, name: string, x: number, z: number, r, scale: number?)
	local t = TREES[name]
	if near_corner(isl, x, z, 9.5) then
		r()
		return
	end
	local form = math.floor(r() * FORMS)
	local y = Terrain.height(isl.t, x, z) - 0.2
	local size = t[3] / t[2] * (scale or (0.8 + r() * 0.4))
	local id = world.spawn(`assets/trees/{t[1]}{LOD}-{form}.gltf`, { pos = isl.at + v(x, y, z), rot = v(0, r() * math.pi * 2, 0), size = size, solid = false, tag = "tree" })
	table.insert(isl.ids, id)
end

-- Points in a field, at least `margin` metres from its border, on a
-- jittered grid `spacing` apart.
local function scatter(tile, spacing: number, margin: number, r)
	local cx, cz = Terrain.center(tile.q, tile.r)
	local out = {}
	local n = math.ceil(INNER * 2 / spacing)
	for j = -n, n do
		for i = -n, n do
			local x = cx + (i + (j % 2) * 0.5 + (r() - 0.5) * 0.8) * spacing
			local z = cz + (j * 0.866 + (r() - 0.5) * 0.8) * spacing
			if -Terrain.hex_sdf(x, z, cx, cz) > margin then table.insert(out, v(x, 0, z)) end
		end
	end
	return out
end

-- `room` (faces) for what is not always as large: every island must be able
-- to use the last one's meshes.
local function spawn(isl, m, at: vector, far: boolean?, room: number?)
	local id = m:spawn({ pos = isl.at + at }, room, far)
	table.insert(isl.ids, id)
	return id
end

-- ------------------------------------------------------------ buildings

local WALL = House.WALL
local TIMBER = "#6b4a2e"
local ROOF = "#8f3f28"
local THATCH = "#a98a4e"

-- A post-and-rail fence from a to b (local x, z), standing on the ground.
local function fence(isl, m, at: vector, ax: number, az: number, bx: number, bz: number)
	local len = math.sqrt((bx - ax) ^ 2 + (bz - az) ^ 2)
	local n = math.max(1, math.floor(len / 2.4 + 0.5))
	local yaw = math.atan2(bx - ax, bz - az)
	local last
	for k = 0, n do
		local x, z = ax + (bx - ax) * k / n, az + (bz - az) * k / n
		local p = v(x, Terrain.height(isl.t, at.x + x, at.z + z) - at.y, z)
		m:box(p - v(0, 0.3, 0), v(0.18, 1.45, 0.18), yaw, TIMBER, Mk.WOOD)
		if last then
			for _, h in { 0.45, 0.9 } do
				local side = v(math.cos(yaw), 0, -math.sin(yaw)) * 0.05
				local lo, hi = v(0, h, 0), v(0, h + 0.14, 0)
				m:quad(last + lo + side, p + lo + side, p + hi + side, last + hi + side, "#8a6a48", Mk.WOOD)
				m:quad(p + lo - side, last + lo - side, last + hi - side, p + hi - side, "#8a6a48", Mk.WOOD)
			end
		end
		last = p
	end
end

local function windmill(isl, tile, x: number, z: number, yaw: number)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	-- A stone base with a gallery, a white tower, a thatched cap.
	m:cylinder(v(0, -0.8, 0), 3.6, 3.15, 4.1, 18, House.STONE, Mk.STONE)
	m:cylinder(v(0, 3.3, 0), 4.3, 4.3, 0.22, 18, "#8a6a48", Mk.WOOD)
	for k = 0, 17 do
		local a = k / 18 * math.pi * 2
		local p = v(math.sin(a), 0, math.cos(a)) * 4.15
		m:box(p + v(0, 3.5, 0), v(0.12, 0.95, 0.12), a, TIMBER, Mk.WOOD)
		m:box(p + v(0, 4.35, 0), v(1.5, 0.12, 0.12), a, "#8a6a48", Mk.WOOD)
	end
	m:cylinder(v(0, 3.5, 0), 2.85, 2.05, 6.9, 18, WALL, Mk.PLASTER)
	m:cylinder(v(0, 10.3, 0), 2.45, 2.35, 0.5, 18, TIMBER, Mk.WOOD)
	m:cylinder(v(0, 10.8, 0), 2.4, 1.9, 1.3, 18, THATCH, Mk.TILES, false)
	m:cylinder(v(0, 12.1, 0), 1.9, 0.15, 1.5, 18, THATCH, Mk.TILES)
	House.panel(m, v(0, 0, 0), yaw, 3.52, -0.65, -0.4, 0.65, 2.1, TIMBER, Mk.WOOD)
	for side = 0, 3 do
		local a = yaw + math.pi / 4 + side * math.pi / 2
		House.panel(m, v(0, 0, 0), a, 2.62, -0.45, 6.0, 0.45, 7.2, TIMBER, Mk.WOOD)
		House.panel(m, v(0, 0, 0), a, 2.66, -0.32, 6.12, 0.32, 7.08, "#ffd890", Mk.WINDOW)
	end
	spawn(isl, m, v(x, y, z))
	-- The sails turn: a separate mesh, spun in tick. Each is a lattice of
	-- laths with canvas spread over it, seen from both sides.
	local s = Mk.new()
	for k = 0, 3 do
		local a = k * math.pi / 2
		local dir = v(math.cos(a), math.sin(a), 0)
		local side = v(-math.sin(a), math.cos(a), 0)
		local function strip(r0: number, r1: number, s0: number, s1: number, depth: number, color: string, finish: number?)
			local o = v(0, 0, depth)
			local p, q, r, t = dir * r0 + side * s0 + o, dir * r1 + side * s0 + o, dir * r1 + side * s1 + o, dir * r0 + side * s1 + o
			s:quad(p, q, r, t, color, finish)
			s:quad(t, r, q, p, color, finish)
		end
		strip(0.4, 8.9, -0.16, 0.16, 0.1, "#4a3828", Mk.WOOD)
		strip(1.6, 8.7, 0.16, 1.55, 0, "#efe6d0", Mk.CLOTH)
		strip(1.6, 8.7, 1.5, 1.62, 0.05, "#6b4a2e", Mk.WOOD)
		for j = 0, 6 do
			local r = 1.6 + j * 1.18
			strip(r, r + 0.12, -0.45, 1.6, 0.05, "#6b4a2e", Mk.WOOD)
		end
	end
	s:box(v(0, -0.5, -0.4), v(1, 1, 1), 0, "#4a3828", Mk.WOOD)
	local hub = Mk.turn(v(0, 0, 2.75), yaw) + v(x, y + 10.9, z)
	local id = s:spawn({ pos = isl.at + hub, rot = v(0, yaw, 0) })
	if id then
		table.insert(isl.ids, id)
		table.insert(isl.spinners, { id = id, yaw = yaw, a = 0, tile = tile.id, speed = 0.6 + (x % 1) * 0.1 })
	end
end

local function farmstead(isl, x: number, z: number, yaw: number, r)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	House.house(m, v(0, 0, 0), { w = 8, d = 5.2, h = 3.3, yaw = yaw, roof = ROOF, shutter = "#4d6b4a" })
	-- A tarred barn with white trim and a double door with crossed braces.
	local barn = Mk.turn(v(-10.5, 0, 2), yaw)
	local red, trim = "#7a2c20", "#e9dfca"
	m:box(barn - v(0, 0.6, 0), v(9.3, 1.0, 7.3), yaw, House.STONE, Mk.STONE)
	m:box(barn, v(9, 4.3, 7), yaw, red, Mk.WOOD)
	House.roof(m, barn + v(0, 4.3, 0), 9, 7, 4, yaw, "#6a5a4c", red, 0.5)
	for _, a in { yaw, yaw + math.pi } do
		House.panel(m, barn, a, 3.55, -1.75, 0, 1.75, 3.5, trim, Mk.WOOD)
		for s = -1, 1, 2 do
			local x0, x1 = math.min(s * 0.05, s * 1.6), math.max(s * 0.05, s * 1.6)
			House.panel(m, barn, a, 3.6, x0, 0, x1, 3.35, "#8f3526", Mk.WOOD)
			House.beam(m, barn, a, 3.65, x0 + 0.1, 0.1, x1 - 0.1, 3.25, 0.18, trim)
			House.beam(m, barn, a, 3.66, x1 - 0.1, 0.1, x0 + 0.1, 3.25, 0.18, trim)
			House.beam(m, barn, a, 3.55, s * 4.4, 0, s * 4.4, 4.3, 0.24, trim)
		end
	end
	for _, a in { yaw + math.pi / 2, yaw - math.pi / 2 } do
		House.panel(m, barn, a, 4.55, -0.7, 4.3, 0.7, 5.9, trim, Mk.WOOD)
		House.panel(m, barn, a, 4.6, -0.55, 4.42, 0.55, 5.75, "#2a1c14", Mk.WOOD)
	end
	-- Sheaves of wheat standing in stooks, in rows beside the yard.
	for k = 0, 11 do
		local p = Mk.turn(v(-5 + (k % 4) * 3.1 + r() * 0.5, 0, 7.5 + (k // 4) * 2.6 + r() * 0.5), yaw)
		local py = Terrain.height(isl.t, x + p.x, z + p.z) - y
		if Terrain.inside(isl.t, x + p.x, z + p.z) < 3 then continue end
		m:cylinder(p + v(0, py - 0.1, 0), 0.72, 0.24, 1.15, 7, "#d6ac4c", Mk.WOOL, false)
		m:cylinder(p + v(0, py + 1.05, 0), 0.24, 0.55, 0.55, 7, "#e6c468", Mk.WOOL)
	end
	-- A paddock in front of the house.
	local at = v(x, y, z)
	local function F(ax: number, az: number, bx: number, bz: number)
		local a, b = Mk.turn(v(ax, 0, az), yaw), Mk.turn(v(bx, 0, bz), yaw)
		fence(isl, m, at, a.x, a.z, b.x, b.z)
	end
	F(5.5, -2.5, 11, -2.5)
	F(11, -2.5, 11, 4)
	F(11, 4, 5.5, 4)
	spawn(isl, m, at, false, 464)
end

local function kiln(isl, x: number, z: number, yaw: number, r)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	-- A bottle kiln: brick, hooped with iron, its mouth aglow.
	local brick = "#8f4229"
	m:cylinder(v(0, -0.5, 0), 4.3, 3.9, 1.7, 18, brick, Mk.STONE, false)
	m:cylinder(v(0, 1.2, 0), 3.9, 2.5, 3.0, 18, brick, Mk.STONE, false)
	m:cylinder(v(0, 4.2, 0), 2.5, 1.2, 2.4, 18, brick, Mk.STONE, false)
	m:cylinder(v(0, 6.6, 0), 1.2, 0.95, 2.2, 18, brick, Mk.STONE, false)
	m:cylinder(v(0, 8.8, 0), 1.2, 1.2, 0.35, 18, "#6d3220", Mk.STONE)
	m:cylinder(v(0, 1.1, 0), 4.0, 3.95, 0.22, 18, "#38322e", Mk.MATTE, false)
	m:cylinder(v(0, 4.05, 0), 2.62, 2.55, 0.22, 18, "#38322e", Mk.MATTE, false)
	House.panel(m, v(0, 0, 0), yaw, 4.36, -1.1, -0.2, 1.1, 1.9, "#4a2a1e", Mk.STONE)
	House.panel(m, v(0, 0, 0), yaw, 4.42, -0.7, -0.2, 0.7, 1.45, "#ff9a3c", Mk.WINDOW)
	-- Stacks of fresh bricks drying beside it, under boards.
	for k = 0, 5 do
		local p = Mk.turn(v(-7 + (k % 3) * 2.8, 0, 5 + (k // 3) * 2.8), yaw)
		p += v(0, Terrain.height(isl.t, x + p.x, z + p.z) - y - 0.2, 0)
		local h = 1.0 + r() * 0.7
		m:box(p, v(1.9, h, 1.3), yaw + 0.05, "#a65334", Mk.STONE)
		m:box(p + v(0, h, 0), v(2.2, 0.12, 1.6), yaw + 0.05, "#8a6a48", Mk.WOOD)
	end
	-- A shed.
	local shed = Mk.turn(v(9, 0, -3), yaw)
	shed += v(0, Terrain.height(isl.t, x + shed.x, z + shed.z) - y, 0)
	House.house(m, shed, { w = 5.6, d = 3.8, h = 2.6, yaw = yaw, roof = "#5e4a3a", wall = "#cfb892" })
	spawn(isl, m, v(x, y, z))
	table.insert(isl.smokers, isl.at + v(x, y + 9.6, z))
end

local function mine(isl, x: number, z: number, yaw: number)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	local zero = v(0, 0, 0)
	-- A timbered adit into the slope under a stone face, rails and an ore cart.
	m:box(v(0, -0.6, 0) - Mk.turn(v(0, 0, 1.4), yaw), v(6.4, 5.2, 3.4), yaw, "#77716b", Mk.STONE)
	House.panel(m, zero, yaw, 0.34, -1.5, -0.5, 1.5, 3.1, "#0a0807")
	for s = -1, 1, 2 do m:box(Mk.turn(v(s * 1.65, -0.5, 0.45), yaw), v(0.42, 3.9, 0.42), yaw, House.TIMBER, Mk.WOOD) end
	m:box(Mk.turn(v(0, 3.1, 0.5), yaw), v(4.5, 0.5, 0.55), yaw, House.TIMBER, Mk.WOOD)
	for s = -1, 1, 2 do m:box(Mk.turn(v(s * 0.55, 0.02, 4), yaw), v(0.12, 0.14, 7.4), yaw, "#6a6a70", Mk.GLOSSY) end
	for k = 0, 6 do m:box(Mk.turn(v(0, -0.12, 0.9 + k * 1.05), yaw), v(1.9, 0.14, 0.32), yaw, "#5a4430", Mk.WOOD) end
	local cart = Mk.turn(v(0, 0, 5.2), yaw)
	m:box(cart + v(0, 0.35, 0), v(1.5, 0.95, 2.2), yaw, "#5a4430", Mk.WOOD)
	m:box(cart + v(0, 0.75, 0), v(1.6, 0.14, 2.3), yaw, "#3a3a40", Mk.GLOSSY)
	for k = 0, 3 do m:ball(cart + Mk.turn(v((k % 2 - 0.5) * 0.7, 1.05, (k // 2 - 0.5) * 1.0), yaw), 0.45, 0.8, "#8a8a9c", k, Mk.GLOSSY, 0.3) end
	local hut = Mk.turn(v(7, 0, 6), yaw)
	hut += v(0, Terrain.height(isl.t, x + hut.x, z + hut.z) - y, 0)
	House.house(m, hut, { w = 4.8, d = 3.6, h = 2.5, yaw = yaw, roof = "#4f4a44", wall = "#d8d0c0" })
	spawn(isl, m, v(x, y, z))
end

function D.boat(m, at: vector, yaw: number, len: number, sail: boolean, cloth: string?)
	local hw = len * 0.2
	local function P(x: number, y: number, z: number) return at + Mk.turn(v(x, y, z), yaw) end
	local bow, stern = P(0, 0.6, len / 2), P(0, 0.6, -len / 2)
	local l1, r1 = P(-hw, 0.6, 0), P(hw, 0.6, 0)
	local keel = P(0, -0.2, 0)
	m:tri(bow, l1, keel, "#6b4a2e", Mk.WOOD)
	m:tri(bow, keel, r1, "#6b4a2e", Mk.WOOD)
	m:tri(stern, keel, l1, "#6b4a2e", Mk.WOOD)
	m:tri(stern, r1, keel, "#6b4a2e", Mk.WOOD)
	m:tri(bow, r1, l1, "#c8b08a", Mk.WOOD)
	m:tri(stern, l1, r1, "#c8b08a", Mk.WOOD)
	if sail then
		m:box(P(0, 0.6, len * 0.05), v(0.15, len * 0.9, 0.15), yaw, "#4a3828")
		-- Both sides of a mainsail and a jib.
		local a, b, c = P(0, 1.2, len * 0.03), P(0, len * 0.95, len * 0.04), P(len * 0.07, 1.2, -len * 0.42)
		local d, e, f = P(0, 1.0, len * 0.46), P(0, len * 0.82, len * 0.07), P(len * 0.06, 1.1, len * 0.1)
		local color = cloth or "#f4efe2"
		m:tri(a, b, c, color)
		m:tri(a, c, b, color)
		m:tri(d, e, f, "#f4efe2")
		m:tri(d, f, e, "#f4efe2")
	end
end

-- ------------------------------------------------------------ fields

local function forest(isl, tile, r)
	for _, p in scatter(tile, 4.6, 3.2, r) do
		local edge = -Terrain.hex_sdf(p.x, p.z, Terrain.center(tile.q, tile.r))
		local pick = r()
		local name = if edge < 7 and pick < 0.35 then "birch" elseif pick < 0.62 then "spruce" elseif pick < 0.85 then "pine" else "spruce"
		grow(isl, name, p.x, p.z, r)
	end
	-- A woodcutter's hut and log piles in a clearing.
	local cx, cz = Terrain.center(tile.q, tile.r)
	local m = Mk.new()
	House.house(m, v(0, 0, 0), { w = 5, d = 3.8, h = 2.6, yaw = r() * 6, roof = "#5b4a3a", wall = "#b08a5c" })
	for k = 0, 2 do m:box(v(4 + k * 0.1, -0.1, 3 + k * 0.9), v(3.6, 0.8, 0.8), 1.2, "#7a5a3a", Mk.WOOD) end
	spawn(isl, m, v(cx + 6, Terrain.height(isl.t, cx + 6, cz + 4), cz + 4))
end

-- A sheep, nose to +z: a fleece, a dark face with ears, four legs.
local function sheep()
	local m = Mk.new()
	m:ball(v(0, 0.42, 0), v(0.52, 0.47, 0.8), 1, "#e9e1cf", 3, Mk.WOOL, 0.07, 5, 8)
	m:ball(v(0, 0.95, 0.72), v(0.24, 0.27, 0.36), 1, "#2f2823", 1, Mk.WOOL, 0, 4, 6)
	m:ball(v(0, 1.25, 0.6), v(0.25, 0.14, 0.22), 1, "#e9e1cf", 2, Mk.WOOL, 0.1, 3, 6)
	for s = -1, 1, 2 do
		m:box(v(s * 0.3, 1.22, 0.66), v(0.24, 0.08, 0.13), 0, "#2f2823")
		for _, z in { -0.45, 0.42 } do m:box(v(s * 0.24, 0, z), v(0.14, 0.6, 0.14), 0, "#2f2823") end
	end
	return m
end

local function pasture(isl, tile, r)
	local cx, cz = Terrain.center(tile.q, tile.r)
	for _ = 1, 5 do
		local a, d = r() * math.pi * 2, 6 + r() * 11
		grow(isl, if r() < 0.6 then "oak" else "birch", cx + math.cos(a) * d, cz + math.sin(a) * d, r, 0.8 + r() * 0.3)
	end
	-- A flock that grazes and drifts (moved in D.tick).
	local fa = side_dir(r)
	local fx, fz = cx + math.cos(fa) * 7, cz + math.sin(fa) * 7
	for k = 1, 8 do
		local x, z = fx + (r() - 0.5) * 12, fz + (r() - 0.5) * 12
		local body = sheep():spawn({ pos = isl.at + v(x, Terrain.height(isl.t, x, z), z) })
		table.insert(isl.ids, body)
		table.insert(isl.sheep, { id = body, x = x, z = z, yaw = r() * 6.28, home = v(cx, 0, cz), tile = tile.id, t = r() * 10 })
	end
	-- A dry stone sheepfold with a gap for a gate, a trough inside.
	local m = Mk.new()
	for k = 0, 14 do
		local a = k / 16 * math.pi * 2
		m:box(v(math.cos(a) * 4, -0.5, math.sin(a) * 4), v(1.75, 1.4 + (k * 7 % 3) * 0.08, 0.6), math.pi / 2 - a, "#9a948a", Mk.STONE)
	end
	m:box(v(-1, 0, 0), v(0.8, 0.5, 2.4), 0.4, TIMBER, Mk.WOOD)
	local hx, hz = cx - math.cos(fa) * 9, cz - math.sin(fa) * 9
	spawn(isl, m, v(hx, Terrain.height(isl.t, hx, hz), hz))
end

local function farm(isl, tile, r)
	local cx, cz = Terrain.center(tile.q, tile.r)
	local a = side_dir(r)
	windmill(isl, tile, cx + math.cos(a) * 8, cz + math.sin(a) * 8, a + math.pi / 2)
	farmstead(isl, cx - math.cos(a) * 6, cz - math.sin(a) * 6, a + 0.3, r)
	-- A few trees along the field edges.
	for _ = 1, 4 do
		local b, d = r() * math.pi * 2, 12 + r() * 4
		grow(isl, "oak", cx + math.cos(b) * d, cz + math.sin(b) * d, r, 0.7)
	end
end

local function clay(isl, tile, r)
	local cx, cz = Terrain.center(tile.q, tile.r)
	local a = side_dir(r)
	kiln(isl, cx + math.cos(a) * 13, cz + math.sin(a) * 13, a + math.pi / 2, r)
end

local function mountain(isl, tile, r)
	local cx, cz = Terrain.center(tile.q, tile.r)
	local a = side_dir(r)
	-- The mine looks out of the foot of the slope.
	local mx, mz = cx + math.cos(a) * 14, cz + math.sin(a) * 14
	mine(isl, mx, mz, -a + math.pi / 2)
	for _ = 1, 10 do
		local b, d = r() * math.pi * 2, 12 + r() * 6
		grow(isl, "pine", cx + math.cos(b) * d, cz + math.sin(b) * d, r, 0.6 + r() * 0.3)
	end
end

local function lake_field(isl, tile, r)
	local cx, cz = Terrain.center(tile.q, tile.r)
	local level = Terrain.BASE - Terrain.LAKE_DROP
	local m = Mk.new()
	D.boat(m, v(0, 0, 0), r() * 6, 4.5, false)
	spawn(isl, m, v(cx + 3, level - 0.15, cz - 2))
	-- Reeds and birches round the shore.
	local reeds = Mk.new()
	for k = 1, 60 do
		local b = r() * math.pi * 2
		local d = INNER * (0.55 + r() * 0.2)
		reeds:box(v(cx + math.cos(b) * d, level - 0.3, cz + math.sin(b) * d), v(0.08, 1.3 + r(), 0.08), b, "#6f7a3a")
	end
	spawn(isl, reeds, v(0, 0, 0), true)
	for _ = 1, 6 do
		local b = r() * math.pi * 2
		local d = INNER * (0.78 + r() * 0.08)
		grow(isl, "birch", cx + math.cos(b) * d, cz + math.sin(b) * d, r, 0.8)
	end
end

local function harbour(isl, g, h, r)
	local e = g.edges[h.edge]
	local a, b = g.verts[e.a], g.verts[e.b]
	local tile = g.tiles[e.tiles[1]]
	local mx, mz = (a.x + b.x) / 2 * Terrain.HEX, (a.y + b.y) / 2 * Terrain.HEX
	local tx, tz = tile.x * Terrain.HEX, tile.y * Terrain.HEX
	local out = vector.normalize(v(mx - tx, 0, mz - tz))
	local yaw = math.atan2(out.x, out.z)
	local m = Mk.new()
	-- The pier runs out over the beach into the sea.
	local start = v(mx, 0, mz) + out * 3
	m:box(start + out * 9 + v(0, 0.9, 0), v(3, 0.35, 19), yaw, "#8a6a48", Mk.WOOD)
	for k = 0, 4 do
		for _, s in { -1.3, 1.3 } do
			local p = start + out * (k * 4.5 + 1) + Mk.turn(v(s, 0, 0), yaw)
			m:box(p + v(0, -3, 0), v(0.35, 4.2, 0.35), yaw, "#5a4430", Mk.WOOD)
		end
	end
	-- Crates of what the harbour takes (grey for "any").
	local color = ({ timber = "#3f7a2e", clay = "#c2643a", wool = "#e9e4d4", grain = "#e2b04a", ore = "#7f7c90", any = "#c9b48a" })[h.kind]
	for k = 0, 2 do
		m:box(start + out * (15 + k * 1.3) + Mk.turn(v(-0.6 + (k % 2) * 1.2, 1.05, 0), yaw), v(1.1, 1.0, 1.1), yaw + k * 0.3, color, Mk.WOOD)
	end
	D.boat(m, start + out * 13 + Mk.turn(v(3.6, 0, 0), yaw) + v(0, 0.05, 0), yaw + 0.08, 7, true)
	spawn(isl, m, v(0, 0, 0), true)
	h.label_at = isl.at + start + out * 16 + v(0, 4, 0)
end

-- The work to dress island `isl` (from lib/island), one closure per tick.
function D.steps(isl)
	local g = isl.g
	local r = rng(isl.seed * 7919 + 13)
	isl.sheep, isl.spinners, isl.smokers = {}, {}, {}
	isl.corners = {}
	for _, c in g.verts do table.insert(isl.corners, v(c.x * Terrain.HEX, 0, c.y * Terrain.HEX)) end
	local out = {}
	for _, tile in g.tiles do
		local f = if tile.res == "timber" then forest elseif tile.res == "wool" then pasture elseif tile.res == "grain" then farm
			elseif tile.res == "clay" then clay elseif tile.res == "ore" then mountain else lake_field
		table.insert(out, function() f(isl, tile, r) end)
	end
	for _, h in g.harbours do table.insert(out, function() harbour(isl, g, h, r) end) end
	return out
end

-- A field that just gave goods shows it for a moment: its sheep hop and
-- its windmill races.
function D.excite(isl, tile: number)
	isl.excited = isl.excited or {}
	isl.excited[tile] = 2.6
end

-- Sheep graze and drift, the windmills turn, the kilns smoke.
function D.tick(isl, dt: number, t: number)
	if not isl.sheep then return end
	local tick = game.tick()
	local excited = isl.excited or {}
	for id, left in excited do excited[id] = if left > dt then left - dt else nil end
	for k, s in isl.sheep do
		local joy = excited[s.tile]
		if joy then
			local y = Terrain.height(isl.t, s.x, s.z)
			world.place(s.id, isl.at + v(s.x, y + math.abs(math.sin(joy * 7 + k)) * math.min(joy, 1) * 2.2, s.z), s.yaw)
			continue
		end
		if (k + tick) % 4 ~= 0 then continue end
		s.t += dt * 4
		-- Mostly grazing; now and then a few steps.
		local walk = math.sin(s.t * 0.35 + k) > 0.6
		if walk then
			local home = s.home
			local pull = v(home.x - s.x, 0, home.z - s.z)
			local turn = math.sin(s.t * 0.9 + k * 3) * 0.6 + (if vector.magnitude(pull) > 14 then 0.8 else 0)
			s.yaw += turn * dt * 4
			s.x += math.sin(s.yaw) * 0.6 * dt * 4
			s.z += math.cos(s.yaw) * 0.6 * dt * 4
		end
		local y = Terrain.height(isl.t, s.x, s.z)
		world.place(s.id, isl.at + v(s.x, y, s.z), s.yaw)
	end
	for _, sp in isl.spinners do
		sp.a += dt * sp.speed * (1 + 5 * math.min(excited[sp.tile] or 0, 1))
		world.set(sp.id, { rot = v(0, sp.yaw, sp.a) })
	end
	if tick % 40 == 0 then
		for _, p in isl.smokers do fx.exhaust_smoke(p, 1.4) end
	end
end

return D
