--!strict
-- The players' pieces on the island: hamlets and towns on the corners,
-- roads along the sides, all in the owner's colour, plus the glowing hints
-- of where a phone player may build, the storm cloud and the dice.
-- Every piece pops up out of the ground when built.
local Terrain = require("lib/terrain")
local Mk = require("lib/mk")
local Flags = require("lib/flags")
local Pool = require("lib/pool")
local v = vector.create

local P = {}

local HEX = Terrain.HEX
local STONE = "#a3968a"
local WALL = "#efe6d2"
local TIMBER = "#6b4a2e"
local GREEN = "#7f9c52"
P.HAMLET_R = 6.2
P.TOWN_R = 8.4

-- A player's colour as painted roofs and paving show it: the pure colour
-- washes out in full sun.
local function paint(color: string): string
	return Mk.mix(color, "#2a1008", 0.3)
end

local function corner_xz(g, id: number): (number, number)
	local c = g.verts[id]
	return c.x * HEX, c.y * HEX
end

-- The highest ground under a disc, so a plinth never hangs in the air.
local function top(isl, x: number, z: number, r: number): number
	local h = Terrain.height(isl.t, x, z)
	for k = 0, 7 do
		local a = k / 8 * math.pi * 2
		h = math.max(h, Terrain.height(isl.t, x + math.cos(a) * r * 0.8, z + math.sin(a) * r * 0.8))
	end
	return math.max(h, 0.4)
end

-- Directions from a corner towards the middles of its fields: houses stand
-- there, between the roads.
local function field_dirs(g, id: number): { number }
	local c = g.verts[id]
	local out = {}
	for _, tid in c.tiles do
		local t = g.tiles[tid]
		table.insert(out, math.atan2(t.x - c.x, t.y - c.y))
	end
	-- A coastal corner has fewer fields: houses go to the sea side too.
	while #out < 3 do table.insert(out, (out[1] or 0) + math.pi * (#out == 1 and 1 or 0.6)) end
	return out
end

-- Where the banner stands: in the gap between two fields' houses that is
-- nearest the camera's side of the island, so nothing hides it.
local function pole_spot(dirs: { number }, r: number): vector
	local best = dirs[1] + math.pi / 3
	for _, a in dirs do
		for s = -1, 1, 2 do
			local b = a + s * math.pi / 3
			if math.cos(b) > math.cos(best) then best = b end
		end
	end
	-- A little beside the road that comes in there.
	best += 0.28
	return v(math.sin(best) * r, 0.55, math.cos(best) * r)
end

local function cottage(m, at: vector, w: number, d: number, h: number, yaw: number, roof: string)
	m:box(at, v(w, h, d), yaw, WALL, Mk.PLASTER)
	m:roof(at + v(0, h, 0), w, d, d * 0.6, yaw, roof, WALL)
	local front = Mk.turn(v(0, 0, d / 2 + 0.03), yaw)
	m:box(at + front + Mk.turn(v(-w * 0.22, 0, 0), yaw), v(0.7, 1.5, 0.06), yaw, TIMBER, Mk.WOOD)
	m:box(at + front + Mk.turn(v(w * 0.2, 0.8, 0), yaw), v(0.7, 0.6, 0.06), yaw, "#ffd890", Mk.WINDOW)
end

-- A plinth: the village green on a stone base, ringed in the owner's colour.
local function plinth(m, r: number, color: string)
	m:cylinder(v(0, -5, 0), r * 1.04, r, 5.25, 10, STONE, Mk.TILES, false)
	m:cylinder(v(0, 0.25, 0), r, r, 0.28, 10, color, Mk.GLOSSY)
	m:cylinder(v(0, 0.53, 0), r * 0.9, r * 0.9, 0.02, 10, GREEN)
end

function P.hamlet(isl, id: number, color: string)
	color = paint(color)
	local g = isl.g
	local x, z = corner_xz(g, id)
	local y = top(isl, x, z, P.HAMLET_R)
	local m = Mk.new()
	plinth(m, P.HAMLET_R, color)
	local dirs = field_dirs(g, id)
	for k, a in dirs do
		local at = v(math.sin(a), 0, math.cos(a)) * 3.2 + v(0, 0.55, 0)
		cottage(m, at, 3.6, 2.8, 2.1 + (k % 2) * 0.5, a + math.pi / 2, color)
	end
	-- A well in the middle; the banner stands beside it.
	m:cylinder(v(0, 0.55, 0), 0.6, 0.6, 0.7, 7, STONE)
	return m, v(x, y, z), pole_spot(dirs, 4.4)
end

function P.town(isl, id: number, color: string)
	color = paint(color)
	local g = isl.g
	local x, z = corner_xz(g, id)
	local y = top(isl, x, z, P.TOWN_R)
	local m = Mk.new()
	plinth(m, P.TOWN_R, color)
	local dirs = field_dirs(g, id)
	local base = v(0, 0.55, 0)
	-- The hall with its tower and spire in the owner's colour.
	m:box(base, v(5.2, 4.2, 4), dirs[1] + math.pi / 2, "#e8dcc4", Mk.PLASTER)
	m:roof(base + v(0, 4.2, 0), 5.2, 4, 2.6, dirs[1] + math.pi / 2, color, "#e8dcc4")
	local tower = base + Mk.turn(v(3.2, 0, 0), dirs[1] + math.pi / 2)
	m:box(tower, v(2.4, 9, 2.4), dirs[1], "#d6c8ae", Mk.TILES)
	m:box(tower + v(0, 7.2, 0), v(2.5, 0.8, 2.5), dirs[1], "#ffd890", Mk.WINDOW)
	m:cylinder(tower + v(0, 9, 0), 1.9, 0, 5.5, 4, color, Mk.TILES)
	-- Houses round the green, two per field.
	for k, a in dirs do
		for s = -1, 1, 2 do
			local b = a + s * 0.42
			local at = v(math.sin(b), 0, math.cos(b)) * 6.0 + base
			cottage(m, at, 3.4, 2.6, 2.4 + ((k + s) % 3) * 0.5, b + math.pi / 2, Mk.mix(color, "#3a2a20", 0.18 * ((k + s) % 2)))
		end
	end
	return m, v(x, y, z), pole_spot(dirs, 7)
end

local ROAD_W = 1.9 -- half a road's width
-- Triangles kept for a village (a town is the largest) and for a road.
P.VILLAGE_ROOM, P.ROAD_ROOM = 560, 96

-- Points along the middle of road `id`'s surface, corner to corner.
function P.road_points(isl, id: number): { vector }
	local e = isl.g.edges[id]
	local ax, az = corner_xz(isl.g, e.a)
	local bx, bz = corner_xz(isl.g, e.b)
	local dir = vector.normalize(v(bx - ax, 0, bz - az))
	local side = v(dir.z, 0, -dir.x) * ROAD_W
	local out = {}
	local n = 20
	for k = 0, n do
		local t = k / n
		local x, z = ax + (bx - ax) * t, az + (bz - az) * t
		local h = math.max(Terrain.height(isl.t, x, z), Terrain.height(isl.t, x + side.x, z + side.z), Terrain.height(isl.t, x - side.x, z - side.z), 0.3)
		-- Slightly arched along its length, so it reads as a raised causeway.
		table.insert(out, v(x, h + 0.35 + math.sin(t * math.pi) * 0.15, z))
	end
	return out
end

-- A road along side `id`: a cobbled ribbon in the owner's colour that
-- follows the ground between the two villages' plinths.
function P.road(isl, id: number, color: string)
	color = paint(color)
	local g = isl.g
	local e = g.edges[id]
	local ax, az = corner_xz(g, e.a)
	local bx, bz = corner_xz(g, e.b)
	local mid = v((ax + bx) / 2, 0, (az + bz) / 2)
	local dir = vector.normalize(v(bx - ax, 0, bz - az))
	local side = v(dir.z, 0, -dir.x)
	local m = Mk.new()
	local w = ROAD_W
	local top_c = Mk.mix(color, "#d9ccb0", 0.22)
	local side_c = Mk.mix(color, "#3a2a20", 0.45)
	-- From plinth to plinth: the first and last tenth lie under them.
	local points = P.road_points(isl, id)
	local prev_l, prev_r
	for k = 3, #points - 2 do
		local c = points[k]
		local l = c + side * w - mid
		local r = c - side * w - mid
		if prev_l then
			m:quad(prev_l, prev_r, r, l, top_c, Mk.TILES)
			-- Skirts down into the ground.
			m:quad(prev_r, prev_r - v(0, 2.2, 0), r - v(0, 2.2, 0), r, side_c)
			m:quad(l, l - v(0, 2.2, 0), prev_l - v(0, 2.2, 0), prev_l, side_c)
		end
		prev_l, prev_r = l, r
	end
	return m, mid
end

-- ------------------------------------------------------------ spawning

-- Pieces rise out of the ground with a little overshoot.
function P.spawn(isl, m, at: vector, kind: string, owner: number, key: string, animate: boolean)
	local id = m:spawn({ pos = isl.at + at - v(0, if animate then 6 else 0, 0), tag = "piece" }, if kind == "road" then P.ROAD_ROOM else P.VILLAGE_ROOM)
	local piece = { id = id, at = isl.at + at, t = if animate then 0 else 10, kind = kind, owner = owner }
	if isl.pieces[key] then P.remove(isl.pieces[key]) end
	isl.pieces[key] = piece
	if animate then
		fx.particles(isl.at + at + v(0, 1, 0), { preset = "dust", count = 40, radius = if kind == "road" then 6 else 5, color = "#cbb994" })
	end
	return piece
end

-- Take a piece off the island, with its banner.
function P.remove(piece)
	if piece.flag then Flags.unhang(piece) end
	Pool.remove(piece.id)
end

function P.sync(isl, animate: boolean)
	local g = isl.g
	for _, c in g.verts do
		if c.owner ~= 0 then
			local key = `v{c.id}`
			local have = isl.pieces[key]
			if not have or have.kind ~= c.kind then
				local color = g.players[c.owner].color
				local m, at, pole = (if c.kind == "town" then P.town else P.hamlet)(isl, c.id, color)
				local piece = P.spawn(isl, m, at, c.kind, c.owner, key, animate)
				if piece then Flags.village(isl, piece, c.owner, pole, c.kind == "town") end
			end
		end
	end
	for _, e in g.edges do
		if e.owner ~= 0 and not isl.pieces[`e{e.id}`] then
			local m, at = P.road(isl, e.id, g.players[e.owner].color)
			P.spawn(isl, m, at, "road", e.owner, `e{e.id}`, animate)
		end
	end
end

-- The rise: 0.7 s, ease out with a small bounce.
function P.tick(isl, dt: number)
	for _, p in isl.pieces do
		if p.t < 1 then
			p.t = math.min(1, p.t + dt / 0.7)
			local t = p.t
			local s = 1 - (1 - t) ^ 3
			local bounce = math.sin(t * math.pi) * 0.6
			world.place(p.id, p.at - v(0, 6 * (1 - s) - bounce, 0))
		end
	end
end

-- ------------------------------------------------------------ hints

-- The three hints as packed glowing meshes, by kind, colour and whether it
-- is the one pointed at. One mesh serves them all.
local HINT_ROOM = 56
local hint_data: { [string]: buffer } = {}
local function hint(kind: string, color: string, on: boolean): buffer
	local key = `{kind}{color}{on}`
	local data = hint_data[key]
	if not data then
		local m = Mk.new()
		if not on then color = Mk.mix(color, "#201810", 0.25) end
		if kind == "road" then
			m:box(v(0, 0, 0), if on then v(1.6, 1.0, 13) else v(0.8, 0.5, 11), 0, color, Mk.GLOW)
		elseif kind == "storm" then
			-- A hexagon laid over the field.
			local r = HEX * (if on then 0.98 else 0.84)
			for k = 0, 5 do
				local a = (k + 0.5) * math.pi / 3
				local width = if on then 1.4 else 0.8
				m:box(v(math.sin(a), 0, math.cos(a)) * (r * 0.866), v(r, 0.4, width), a, if on then "#e8f0ff" else "#8a9ab8", Mk.GLOW)
			end
		else
			m:ball(v(0, 0, 0), if on then 2.1 else 1.1, 1, color, 1, Mk.GLOW)
		end
		data = m:pack_mesh(HINT_ROOM * 2)
		hint_data[key] = data
	end
	return data
end

-- Glowing hints of the spots a phone player may pick; `chosen` is bigger.
function P.targets(isl, kind: string, ids: { number }, chosen: number, color: string)
	local key = `{kind}:{table.concat(ids, ",")}:{chosen}:{color}`
	if isl.hint_key == key then return end
	P.clear_targets(isl)
	isl.hint_key = key
	local g = isl.g
	for _, id in ids do
		local on = id == chosen
		local at, yaw = v(0, 0, 0), 0
		if kind == "road" then
			local e = g.edges[id]
			local ax, az = corner_xz(g, e.a)
			local bx, bz = corner_xz(g, e.b)
			local mx, mz = (ax + bx) / 2, (az + bz) / 2
			at = v(mx, math.max(Terrain.height(isl.t, mx, mz), 0.3) + 0.9, mz)
			yaw = math.atan2(bx - ax, bz - az)
		elseif kind == "storm" then
			local t = g.tiles[id]
			local x, z = t.x * HEX, t.y * HEX
			at = v(x, math.max(Terrain.height(isl.t, x, z), 0.5) + 1.5, z)
		else
			local x, z = corner_xz(g, id)
			at = v(x, top(isl, x, z, 3) + 1.5, z)
		end
		at += isl.at
		local ent = Mk.show(hint(kind, color, on), { pos = at, rot = v(0, yaw, 0), solid = false, tag = "hint" })
		table.insert(isl.hints, { id = ent, on = on, base = at })
	end
end

function P.clear_targets(isl)
	for _, h in isl.hints do Pool.remove(h.id) end
	isl.hints = {}
	isl.hint_key = nil
end

-- Meshes for a whole game: no two villages touch, so 27 at most.
function P.reserve()
	for _, k in { { P.VILLAGE_ROOM, 27 }, { P.ROAD_ROOM, 72 }, { HINT_ROOM * 2, 72 } } do
		local data = buffer.create(k[1] * 96)
		-- One is made and given back, so the pool knows the kind.
		Pool.remove(Mk.show(data, { pos = v(0, -500, 0), visible = false }))
		Pool.reserve(Mk.key(data), k[2])
	end
end

-- The hints bob gently.
function P.tick_targets(isl, t: number)
	for k, h in isl.hints do
		world.place(h.id, h.base + v(0, math.sin(t * 3 + k) * 0.4, 0))
	end
end

return P
