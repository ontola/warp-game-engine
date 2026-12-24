--!strict
-- What grows and stands on each field, so a field says what it gives at a
-- glance: grown trees in the forests, sheep and oaks on the pastures, a
-- windmill and a farmstead on the farms, a brick kiln in the clay pits, a
-- mine at the foot of the mountains, reeds and a rowing boat on the lake,
-- and the harbours' piers. Everything is placed from the island's seed.
-- Each `steps` entry is one tick's work.
local Terrain = require("lib/terrain")
local Mk = require("lib/mk")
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

local function spawn(isl, m, at: vector)
	local id = m:spawn({ pos = isl.at + at })
	if id then table.insert(isl.ids, id) end
	return id
end

-- ------------------------------------------------------------ buildings

local WALL = "#efe6d2"
local TIMBER = "#6b4a2e"
local ROOF = "#9a4a32"

-- A cottage at local (0, 0, 0): w x d walls h high, with a gable roof.
function D.cottage(m, at: vector, w: number, d: number, h: number, yaw: number, roof: string, wall: string?)
	m:box(at, v(w, h, d), yaw, wall or WALL, Mk.PLASTER)
	m:roof(at + v(0, h, 0), w, d, d * 0.55, yaw, roof, wall or WALL)
	-- Door and windows on the long side.
	local front = Mk.turn(v(0, 0, d / 2 + 0.03), yaw)
	m:box(at + front + Mk.turn(v(-w * 0.2, 0, 0), yaw), v(0.9, 1.9, 0.06), yaw, TIMBER, Mk.WOOD)
	for _, x in { w * 0.1, w * 0.32 } do
		m:box(at + front + Mk.turn(v(x, 1.0, 0), yaw), v(0.8, 0.8, 0.06), yaw, "#ffd890", Mk.WINDOW)
	end
	-- A chimney.
	m:box(at + Mk.turn(v(w * 0.3, h, -d * 0.1), yaw), v(0.6, d * 0.55 + 0.9, 0.6), yaw, "#8a7a6a")
end

local function windmill(isl, tile, x: number, z: number, yaw: number)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	m:cylinder(v(0, -0.5, 0), 3.2, 2.1, 10.5, 10, WALL, Mk.PLASTER)
	m:cylinder(v(0, 10, 0), 2.5, 0.2, 3.2, 10, "#5c4632", Mk.WOOD)
	m:box(Mk.turn(v(0, 0, 3.1), yaw), v(1.1, 2.1, 0.3), yaw, TIMBER, Mk.WOOD)
	spawn(isl, m, v(x, y, z))
	-- The sails turn: a separate mesh, spun in tick.
	local s = Mk.new()
	for k = 0, 3 do
		local a = k * math.pi / 2
		local dir = v(math.cos(a), math.sin(a), 0)
		local side = v(-math.sin(a), math.cos(a), 0)
		local p0, p1 = dir * 1.0, dir * 8.5
		s:quad(p0 + side * 0.15, p1 + side * 0.15, p1 - side * 0.15, p0 - side * 0.15, "#4a3828", Mk.WOOD)
		s:quad(p0 * 1.6 + side * 0.2, p1 + side * 0.2, p1 + side * 1.6, p0 * 1.6 + side * 1.4, "#f2ecdc")
	end
	s:box(v(0, -0.5, -0.4), v(1, 1, 1), 0, "#4a3828")
	local hub = Mk.turn(v(0, 0, 2.6), yaw) + v(x, y + 10.6, z)
	local id = s:spawn({ pos = isl.at + hub, rot = v(0, yaw, 0) })
	if id then
		table.insert(isl.ids, id)
		table.insert(isl.spinners, { id = id, yaw = yaw, a = 0, tile = tile.id, speed = 0.6 + (x % 1) * 0.1 })
	end
end

local function farmstead(isl, x: number, z: number, yaw: number, r)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	D.cottage(m, v(0, -0.3, 0), 8, 5.5, 3.4, yaw, ROOF)
	-- A barn with a big door.
	local barn = Mk.turn(v(-11, -0.3, 2), yaw)
	m:box(barn, v(9, 4.5, 7), yaw, "#8b3a2a", Mk.WOOD)
	m:roof(barn + v(0, 4.5, 0), 9, 7, 3.4, yaw, "#5a5048", "#8b3a2a")
	-- Hay bales.
	for k = 1, 5 do
		local p = Mk.turn(v(4 + k * 2.2, -0.2, 7 + r() * 3), yaw)
		m:cylinder(p, 0.8, 0.8, 1.2, 8, "#d9b45a")
	end
	spawn(isl, m, v(x, y, z))
end

local function kiln(isl, x: number, z: number, yaw: number, r)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	m:cylinder(v(0, -0.4, 0), 4.2, 2.6, 4.2, 12, "#a4533a", Mk.PLASTER)
	m:cylinder(v(0, 3.8, 0), 2.6, 0.6, 1.8, 12, "#8f4632")
	m:cylinder(v(1.6, 3.5, 0), 0.55, 0.45, 6.5, 6, "#7a3d2b")
	-- Stacks of fresh bricks drying beside it.
	for k = 0, 5 do
		local p = Mk.turn(v(-7 + (k % 3) * 2.6, -0.2, 5 + (k // 3) * 2.6), yaw)
		m:box(p, v(1.8, 1.0 + r() * 0.6, 1.8), yaw + 0.05, "#b5603f")
	end
	-- A shed.
	D.cottage(m, Mk.turn(v(9, -0.3, -3), yaw), 6, 4, 2.8, yaw, "#5e5a52", "#cfc2a8")
	spawn(isl, m, v(x, y, z))
	table.insert(isl.smokers, isl.at + v(x + math.cos(yaw) * 1.6, y + 10.5, z - math.sin(yaw) * 1.6))
end

local function mine(isl, x: number, z: number, yaw: number)
	local y = Terrain.height(isl.t, x, z)
	local m = Mk.new()
	-- A timbered adit into the slope, rails and an ore cart.
	m:box(v(0, -0.5, 0), v(4.2, 4.2, 1.2), yaw, "#3a2c20", Mk.WOOD)
	m:box(Mk.turn(v(0, 0, 0.62), yaw), v(2.6, 3, 0.05), yaw, "#0c0a08")
	m:box(Mk.turn(v(0, -0.1, 4), yaw), v(1.6, 0.1, 7), yaw, "#5a4a3a", Mk.WOOD)
	m:box(Mk.turn(v(0, 0.1, 5), yaw), v(1.6, 1.0, 2.2), yaw, "#4a4a50", Mk.GLOSSY, "#7a7a86")
	D.cottage(m, Mk.turn(v(7, -0.4, 6), yaw), 5, 4, 2.6, yaw, "#4f4a44", "#d8d0c0")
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
	D.cottage(m, v(0, -0.3, 0), 5.5, 4.2, 2.8, r() * 6, "#5b4a3a", "#b89a74")
	for k = 0, 2 do m:box(v(4 + k * 0.1, -0.1, 3 + k * 0.9), v(3.6, 0.8, 0.8), 1.2, "#7a5a3a", Mk.WOOD) end
	spawn(isl, m, v(cx + 6, Terrain.height(isl.t, cx + 6, cz + 4), cz + 4))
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
	for k = 1, 9 do
		local x, z = fx + (r() - 0.5) * 12, fz + (r() - 0.5) * 12
		local body = world.spawn("sphere", { pos = isl.at + v(x, Terrain.height(isl.t, x, z) + 0.6, z), size = v(0.95, 0.8, 1.45), color = "#eee8da", roughness = 1, solid = false })
		local head = world.spawn("sphere", { pos = v(0, 0.2, 0.75), size = v(0.38, 0.42, 0.5), color = "#2a2522", solid = false }, body)
		table.insert(isl.ids, body)
		table.insert(isl.sheep, { id = body, head = head, x = x, z = z, yaw = r() * 6.28, home = v(cx, 0, cz), tile = tile.id, t = r() * 10 })
	end
	-- A stone sheepfold.
	local m = Mk.new()
	local yaw = r() * 6
	for k = 0, 9 do
		local a = k / 10 * math.pi * 2
		m:box(v(math.cos(a) * 4, -0.2, math.sin(a) * 4), v(2.6, 1, 0.7), -a + math.pi / 2, "#9a948a")
	end
	local hx, hz = cx - math.cos(fa) * 9, cz - math.sin(fa) * 9
	spawn(isl, m, v(hx, Terrain.height(isl.t, hx, hz), hz))
	local _ = yaw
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
	local id = reeds:spawn({ pos = isl.at })
	if id then table.insert(isl.ids, id) end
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
	spawn(isl, m, v(0, 0, 0))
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
			world.place(s.id, isl.at + v(s.x, y + 0.62 + math.abs(math.sin(joy * 7 + k)) * math.min(joy, 1) * 2.2, s.z), s.yaw)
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
		world.place(s.id, isl.at + v(s.x, y + 0.62, s.z), s.yaw)
		world.set(s.head, { pos = v(0, if walk then 0.25 else -0.05, 0.75) })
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
