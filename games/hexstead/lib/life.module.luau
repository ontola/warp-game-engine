--!strict
-- What moves on and around the island between the turns: villagers and ox
-- carts on the players' roads, smoke from the chimneys, the players' ships, a
-- flock of gulls and now and then dolphins off the coast. Everything is
-- made once and moved about (the ships: once per island), so play never
-- adds a mesh. Purely for show: nothing here touches the rules or `state`.
local Terrain = require("lib/terrain")
local Mk = require("lib/mk")
local Pieces = require("lib/pieces")
local Pool = require("lib/pool")
local Flags = require("lib/flags")
local v = vector.create

local L = {}

local AWAY = v(0, -500, 0) -- where unused figures wait
local TAU = math.pi * 2
local GULLS, GULL_TRIS = 12, 8
local SEATS = 6 -- players at a full table
L.SEATS = SEATS

local walkers: { any } = {}
local carts: { any } = {}
local boats: { any } = {}
local dolphins: { number } = {}
local flock: any = nil
local pod = { t = -6, at = v(0, 0, 0), yaw = 0, splashed = {} :: { [string]: boolean } }
local smoke = { clock = 0, k = 0 }

-- ------------------------------------------------------------ models

-- A spoked wheel standing along z, seen from both sides.
local function wheel(m, at: vector, r: number)
	local n = 10
	for k = 0, n - 1 do
		local a, b = k / n * TAU, (k + 1) / n * TAU
		local p = at + v(0, math.sin(a) * r, math.cos(a) * r)
		local q = at + v(0, math.sin(b) * r, math.cos(b) * r)
		local color = if k % 2 == 0 then "#5a4028" else "#8a6a44"
		m:tri(at + v(0.1, 0, 0), q + v(0.1, 0, 0), p + v(0.1, 0, 0), color, Mk.WOOD)
		m:tri(at - v(0.1, 0, 0), p - v(0.1, 0, 0), q - v(0.1, 0, 0), color, Mk.WOOD)
	end
end

-- An ox pulling a cart full of sacks and hay, 7 m long, driving to +z.
local function cart_mesh()
	local m = Mk.new()
	m:box(v(0, 0.9, -1.6), v(2, 0.25, 3.4), 0, "#8a6a44", Mk.WOOD)
	for _, x in { -1, 1 } do
		m:box(v(x, 1.1, -1.6), v(0.12, 0.7, 3.4), 0, "#6b4a2e", Mk.WOOD)
		wheel(m, v(x * 1.15, 0.85, -2.4), 0.85)
		wheel(m, v(x * 1.15, 0.7, -0.6), 0.7)
		m:box(v(x * 0.45, 1.0, 1.2), v(0.12, 0.12, 3), 0, "#6b4a2e", Mk.WOOD)
	end
	m:ball(v(-0.35, 1.0, -2.3), 0.75, 0.8, "#e0b850", 3)
	m:ball(v(0.35, 1.0, -1.4), 0.8, 0.8, "#d8c49a", 5)
	m:ball(v(-0.2, 1.0, -0.6), 0.65, 0.8, "#c2643a", 8)
	-- The ox.
	m:box(v(0, 0.85, 2.1), v(1.05, 1.15, 2.2), 0, "#8a5a38")
	m:box(v(0, 1.35, 3.4), v(0.65, 0.7, 0.9), 0, "#7a4c2e")
	m:box(v(0, 1.35, 3.88), v(0.5, 0.4, 0.2), 0, "#d9b99a")
	m:box(v(0, 2.05, 3.35), v(1.5, 0.12, 0.14), 0, "#f0e8d8")
	for _, x in { -0.35, 0.35 } do
		for _, z in { 1.3, 2.9 } do m:box(v(x, 0, z), v(0.28, 0.9, 0.28), 0, "#6a4228") end
	end
	return m
end

-- A dolphin, 5 m long, nose to +z: rings along a curved spine, two flukes
-- and a fin.
local function dolphin_mesh()
	local m = Mk.new()
	local sides, rings = 9, 12
	local pts = {}
	for i = 0, rings do
		local u = i / rings
		local z = -2.5 + 5 * u
		local r = 0.62 * math.sin(math.pi * u ^ 0.75) ^ 0.8 * (if u > 0.86 then 0.75 else 1) + 0.04
		local y = 0.35 * math.sin(math.pi * u)
		pts[i] = {}
		for k = 0, sides - 1 do
			local a = k / sides * TAU
			pts[i][k] = v(math.cos(a) * r, y + math.sin(a) * r, z)
		end
	end
	for i = 0, rings - 1 do
		for k = 0, sides - 1 do
			local k2 = (k + 1) % sides
			local under = math.sin((k + 0.5) / sides * TAU) < -0.35
			m:quad(pts[i][k], pts[i][k2], pts[i + 1][k2], pts[i + 1][k], if under then "#c4d0d8" else "#4f6a80", Mk.GLOSSY)
		end
	end
	local function fin(a: vector, b: vector, c: vector)
		m:tri(a, b, c, "#425a6e", Mk.GLOSSY)
		m:tri(a, c, b, "#425a6e", Mk.GLOSSY)
	end
	fin(v(0, 0.9, 0.3), v(0, 0.8, -0.7), v(0, 1.6, -0.8))
	for _, x in { -1, 1 } do
		fin(v(0, 0, -2.3), v(x * 1.1, 0, -3.1), v(0, 0, -2.75))
		fin(v(x * 0.5, 0.1, 1.0), v(x * 1.2, -0.3, 0.2), v(x * 0.5, 0.1, 0.4))
	end
	return m
end

-- A villager in the owner's colour, as packed vertices: a coat, a head and
-- a straw or felt hat.
local coats: { [string]: buffer } = {}
local function villager(color: string, straw: boolean): buffer
	local key = `{color}{straw}`
	if not coats[key] then
		local m = Mk.new()
		m:cylinder(v(0, -0.8, 0), 0.62, 0.34, 1.6, 9, color)
		m:ball(v(0, 0.68, 0), 0.36, 1, "#e2b592", 1)
		m:cylinder(v(0, 1.2, 0), 0.6, 0.56, 0.08, 9, if straw then "#d9b45a" else "#6b4a2e")
		m:cylinder(v(0, 1.28, 0), 0.34, 0.28, 0.28, 9, if straw then "#d9b45a" else "#6b4a2e")
		coats[key] = m:pack_mesh()
	end
	return coats[key]
end

-- Make every figure once.
-- The world was cleared: `init` makes everything anew.
function L.reset()
	for _, t in { walkers, carts, boats, dolphins } do table.clear(t :: any) end
	flock = nil
end

function L.init()
	if flock then return end
	local phone = game.phone()
	for k = 1, if phone then 6 else 14 do
		local body = Mk.show(villager("#888888", k % 2 == 0), { pos = AWAY, solid = false, tag = "life" })
		table.insert(walkers, { id = body, k = k, speed = 2.0 + (k % 4) * 0.35, side = if k % 2 == 0 then 0.8 else -0.8 })
	end
	for k = 1, if phone then 2 else 5 do
		table.insert(carts, { id = cart_mesh():spawn({ pos = AWAY, solid = false, tag = "life" }), k = k, speed = 1.8, side = 0, cart = true })
	end
	for k = 1, 3 do dolphins[k] = dolphin_mesh():spawn({ pos = AWAY, solid = false, tag = "life" }) :: number end
	-- The gulls share one mesh whose wings are rewritten every tick.
	local buf = buffer.create(GULLS * GULL_TRIS * 3 * 32)
	for k = 0, GULLS * GULL_TRIS * 3 - 1 do buffer.writef32(buf, k * 32 + 16, 1) end
	local id = world.mesh({ { data = buf, surface = 3, roughness = 0.9 } }, { pos = AWAY, reshape = 60, solid = false, tag = "life" })
	flock = { id = id, buf = buf }
end

-- ------------------------------------------------------------ roads

-- The way along road `id`: points from corner a to corner b.
local function way(isl, id: number)
	isl.ways = isl.ways or {}
	local w = isl.ways[id]
	if not w then
		w = Pieces.road_points(isl, id)
		isl.ways[id] = w
	end
	return w
end

local function corner_roads(isl, corner: number, owner: number, except: number): { number }
	local out = {}
	for _, e in isl.g.edges do
		if e.owner == owner and e.id ~= except and (e.a == corner or e.b == corner) then table.insert(out, e.id) end
	end
	return out
end

local function travel(isl, w, dt: number, roads: { number })
	if #roads == 0 then
		if w.road then world.set(w.id, { pos = AWAY }) end
		w.road = nil
		return
	end
	local g = isl.g
	if not w.road or w.isl ~= isl then
		w.isl = isl
		w.road = roads[(w.k * 7 + (if w.cart then 3 else 0)) % #roads + 1]
		w.t, w.dir = random.float(), if random.float() < 0.5 then 1 else -1
		w.wait = 0
		if not w.cart then Pool.redraw(w.id, villager(Mk.mix(g.players[g.edges[w.road].owner].color, "#4a3a2c", 0.3), w.k % 2 == 0)) end
	end
	if w.wait > 0 then
		w.wait -= dt
		return
	end
	local e = g.edges[w.road]
	local points = way(isl, w.road)
	w.t += w.dir * w.speed * dt / Terrain.HEX
	if w.t <= 0 or w.t >= 1 then
		-- At a corner: on along another of the owner's roads, or back.
		local corner = if w.t <= 0 then e.a else e.b
		local on = corner_roads(isl, corner, e.owner, e.id)
		if #on > 0 then
			w.road = on[random.int(1, #on)]
			local n = g.edges[w.road]
			w.dir = if n.a == corner then 1 else -1
		else
			w.dir = -w.dir
		end
		w.t = if w.dir > 0 then 0 else 1
		w.wait = random.float() * (if w.cart then 3 else 1.2)
		return
	end
	local f = w.t * (#points - 1)
	local i = math.min(math.floor(f), #points - 2)
	local a, b = points[i + 1], points[i + 2]
	local pos = a + (b - a) * (f - i)
	local ahead = (b - a) * w.dir
	local yaw = math.atan2(ahead.x, ahead.z)
	pos += v(math.cos(yaw), 0, -math.sin(yaw)) * w.side
	if w.cart then
		world.set(w.id, { pos = isl.at + pos, rot = v(-math.atan2(ahead.y, math.sqrt(ahead.x ^ 2 + ahead.z ^ 2)), yaw, 0) })
	else
		local step = math.abs(math.sin(w.t * Terrain.HEX * 2.4))
		world.place(w.id, isl.at + pos + v(0, 0.8 + step * 0.22, 0), yaw)
	end
end

-- ------------------------------------------------------------ sea and sky

-- A player's ship: a round-bellied cog, bow to +z. Its square sail is a
-- mesh of its own, so the yard can be braced round.
local function cog(m, color: string)
	local dark, plank, deck = "#4a3020", "#7a5434", "#b8946a"
	-- Half widths and heights of the hull from stern to bow.
	local ribs = { { -7, 1.5, 3.4 }, { -5.4, 2.3, 2.7 }, { -2, 2.8, 2.0 }, { 2, 2.7, 2.0 }, { 5, 1.7, 2.6 }, { 7.6, 0.12, 3.8 } }
	for k = 1, #ribs - 1 do
		local a, b = ribs[k], ribs[k + 1]
		for side = -1, 1, 2 do
			local function P(r, w: number, y: number): vector return v(r[2] * w * side, y, r[1]) end
			local rows = { { 0.45, -0.7, -0.7 }, { 0.88, 0.5, 0.5 }, { 1, a[3] - 0.4, b[3] - 0.4 }, { 1.04, a[3], b[3] } }
			for q = 1, 3 do
				local lo, hi = rows[q], rows[q + 1]
				local c = if q == 3 then color elseif q == 2 then plank else dark
				local p1, p2, p3, p4 = P(a, lo[1], lo[2]), P(b, lo[1], lo[3]), P(b, hi[1], hi[3]), P(a, hi[1], hi[2])
				if side > 0 then m:quad(p1, p4, p3, p2, c, Mk.WOOD) else m:quad(p1, p2, p3, p4, c, Mk.WOOD) end
				-- The inside of the rail.
				if q == 3 then
					if side > 0 then m:quad(p1, p2, p3, p4, dark, Mk.WOOD) else m:quad(p1, p4, p3, p2, dark, Mk.WOOD) end
				end
			end
		end
		local ya, yb = a[3] - 0.5, b[3] - 0.5
		m:quad(v(-a[2], ya, a[1]), v(-b[2], yb, b[1]), v(b[2], yb, b[1]), v(a[2], ya, a[1]), deck, Mk.WOOD)
	end
	local s = ribs[1]
	m:quad(v(-s[2] * 0.45, -0.7, s[1]), v(-s[2], s[3], s[1]), v(s[2], s[3], s[1]), v(s[2] * 0.45, -0.7, s[1]), plank, Mk.WOOD)
	-- The mast stops behind the sail, so it never crosses the face on it.
	m:cylinder(v(0, 1, 0.4), 0.24, 0.22, 3.6, 7, dark, Mk.WOOD)
	m:cylinder(v(0, 12.3, 0.4), 0.18, 0.16, 1.7, 7, dark, Mk.WOOD)
	m:ball(v(0, 14, 0.4), 0.32, 1.2, "#c99a3a", 1, Mk.GLOSSY)
end

-- A ship for everyone at the table, with their colour and emblem on the sail.
function L.fleet(isl)
	for _, b in boats do
		Pool.remove(b.picture)
		Pool.remove(b.sail)
		Pool.remove(b.id)
	end
	table.clear(boats)
	for k, p in isl.g.players do
		local hull = Mk.new()
		cog(hull, Mk.mix(p.color, "#2a1008", 0.3))
		local id = hull:spawn({ pos = AWAY, solid = false, tag = "life" }, nil, false, "hull")
		local sail, picture = Flags.sail(isl, k)
		world.set_parent(sail, id)
		table.insert(boats, { id = id, sail = sail, picture = picture, k = k, n = #isl.g.players })
	end
end

-- Ships for a full table, whoever joins for a later island.
function L.reserve(isl)
	local hull = Mk.new()
	cog(hull, "#808080")
	local data, sail = hull:pack_mesh(), isl.colours[1].sail
	Pool.reserve(Mk.key(data, false, "hull"), SEATS)
	Pool.reserve(Mk.key(sail, false, "sail"), SEATS)
end

-- The ships sail round the island one behind the other. The yard is braced
-- towards the camera, as far as the shrouds let it.
local function boat_tick(isl, t: number, eye: vector)
	local hx, hz = (isl.max_x - isl.min_x) / 2, (isl.max_z - isl.min_z) / 2
	local cx, cz = (isl.max_x + isl.min_x) / 2, (isl.max_z + isl.min_z) / 2
	for _, b in boats do
		local a = b.k * TAU / b.n + 0.7 + t * 0.018
		local rx, rz = hx + 16, hz + 22
		local x, z = cx + math.cos(a) * rx, cz + math.sin(a) * rz
		local yaw = math.atan2(-math.sin(a) * rx, math.cos(a) * rz)
		world.set(b.id, { pos = isl.at + v(x, 0.1 + math.sin(t * 1.1 + b.k) * 0.15, z),
			rot = v(math.sin(t * 0.9 + b.k * 2) * 0.03, yaw, 0.03 + math.sin(t * 0.7 + b.k) * 0.04) })
		local to = math.atan2(eye.x - isl.at.x - x, eye.z - isl.at.z - z) - yaw
		-- Either side of the sail will do: fold into a quarter turn.
		to = (to + math.pi / 2) % math.pi - math.pi / 2
		world.set(b.sail, { pos = v(0, 12.6, 0.75), rot = v(0, math.clamp(to, -0.95, 0.95), 0) })
		if (game.tick() + b.k * 3) % 12 == 0 then
			-- Foam left behind on the water.
			fx.particles(isl.at + v(x - math.sin(yaw) * 7, 0.25, z - math.cos(yaw) * 7), { count = 3, color = "#e6f6f6", radius = 1.1,
				speed = { 0.1, 0.3 }, life = { 2, 3.2 }, size = { 0.2, 0.45 }, gravity = 0 })
		end
	end
end

local function gull_tick(isl, t: number)
	local o = 0
	local buf = flock.buf
	local rg, b = Mk.pack("#f4f4f0")
	local rg2, b2 = Mk.pack("#8c949c")
	local function put(p: vector, tip: boolean)
		buffer.writef32(buf, o, p.x); buffer.writef32(buf, o + 4, p.y); buffer.writef32(buf, o + 8, p.z)
		buffer.writef32(buf, o + 24, if tip then rg2 else rg); buffer.writef32(buf, o + 28, if tip then b2 else b)
		o += 32
	end
	for k = 1, GULLS do
		-- Each circles its own way inside the drifting flock.
		local a = t * (0.35 + (k % 3) * 0.05) + k * 2.4
		local r = 9 + (k % 5) * 4
		local at = v(math.cos(a) * r, math.sin(t * 0.5 + k) * 3 + (k % 4) * 2.2, math.sin(a) * r)
		local fwd = v(-math.sin(a), 0, math.cos(a))
		local side = v(fwd.z, 0.25, -fwd.x) -- banked into the turn
		-- A few beats, then a glide.
		local beat = math.sin(t * 9 + k * 1.7) * math.max(0, math.sin(t * 0.8 + k * 2)) * 0.9 + 0.15
		local nose, tail = at + fwd * 0.9, at - fwd * 0.8
		for _, s in { -1, 1 } do
			local elbow = at + side * (s * 1.1) + v(0, beat * 0.6, 0) + fwd * 0.25
			local tip = at + side * (s * 2.3) + v(0, beat * 0.4, 0) - fwd * 0.35
			local rear = at + side * (s * 1.0) + v(0, beat * 0.5, 0) - fwd * 0.4
			put(nose, false); put(elbow, false); put(tail, false)
			put(nose, false); put(tail, false); put(elbow, false)
			put(elbow, false); put(tip, true); put(rear, false)
			put(elbow, false); put(rear, false); put(tip, true)
		end
	end
	world.reshape(flock.id, 1, buf)
	local a = t * 0.05
	world.place(flock.id, isl.at + v(math.cos(a) * 95, 36, math.sin(a) * 80 + 20), 0)
end

local JUMP, GAP = 1.5, 0.5 -- seconds in the air, and between the dolphins
local function dolphin_tick(isl, dt: number)
	pod.t += dt
	if pod.t < 0 then return end
	if pod.t - dt < 0 then
		-- Off the front coast, where the camera looks.
		local a = math.pi * (0.04 + random.float() * 0.2)
		if random.float() < 0.5 then a = math.pi - a end
		local hx, hz = (isl.max_x - isl.min_x) / 2 + 6, (isl.max_z - isl.min_z) / 2 + 6
		pod.at = v((isl.max_x + isl.min_x) / 2 + math.cos(a) * hx, 0, (isl.max_z + isl.min_z) / 2 + math.sin(a) * hz)
		pod.yaw = if random.float() < 0.5 then math.pi / 2 + 0.2 else -math.pi / 2 - 0.2
		pod.splashed = {}
	end
	local fwd = v(math.sin(pod.yaw), 0, math.cos(pod.yaw))
	local side = v(fwd.z, 0, -fwd.x)
	local done = true
	for k, id in dolphins do
		-- Three leaps each, one dolphin after another.
		local t = pod.t - (k - 1) * GAP
		local leap = math.floor(t / (JUMP * 1.4))
		local u = (t - leap * JUMP * 1.4) / JUMP
		if t < 0 or leap > 2 or u > 1 then
			world.set(id, { pos = AWAY })
			if t < 0 or leap <= 2 then done = false end
			continue
		end
		done = false
		local along = (leap + u) * 13
		local pos = pod.at + fwd * along + side * ((k - 2) * 3.5) + v(0, math.sin(u * math.pi) * 5 - 1.4, 0)
		world.set(id, { pos = isl.at + pos, rot = v(-math.cos(u * math.pi) * 0.95, pod.yaw, 0) })
		for _, edge in { { "up", 0.08 }, { "down", 0.9 } } do
			local key = `{k}{leap}{edge[1]}`
			if u >= (edge[2] :: number) and not pod.splashed[key] then
				pod.splashed[key] = true
				fx.particles(isl.at + v(pos.x, 0.3, pos.z), { count = if game.phone() then 14 else 36, color = "#eefafa", speed = { 3, 6 }, spread = 0.6,
					direction = v(0, 1, 0), life = { 0.5, 0.9 }, size = { 0.12, 0.3 }, gravity = 9, radius = 0.8 })
			end
		end
	end
	if done then pod.t = -14 - random.float() * 14 end
end

-- ------------------------------------------------------------ tick

-- One of the villages' chimneys smokes at a time, in turn.
local function smoke_tick(isl, dt: number)
	smoke.clock += dt
	if smoke.clock < 0.3 then return end
	smoke.clock = 0
	local homes = {}
	for _, c in isl.g.verts do
		if c.owner ~= 0 and isl.pieces[`v{c.id}`] then table.insert(homes, c.id) end
	end
	if #homes == 0 then return end
	table.sort(homes)
	smoke.k = smoke.k % #homes + 1
	local p = isl.pieces[`v{homes[smoke.k]}`]
	if p.t >= 1 then fx.exhaust_smoke(p.at + v(2.6, if p.kind == "town" then 7 else 5, -1.5), 0.8) end
end

function L.tick(isl, dt: number, t: number, eye: vector)
	if not flock then return end
	local roads = {}
	for _, e in isl.g.edges do
		if e.owner ~= 0 and isl.pieces[`e{e.id}`] then table.insert(roads, e.id) end
	end
	-- One figure for every road or so, so early roads are not crowded.
	for k, w in walkers do travel(isl, w, dt, if k <= #roads + 1 then roads else {}) end
	for k, w in carts do travel(isl, w, dt, if k * 3 <= #roads then roads else {}) end
	boat_tick(isl, t, eye)
	gull_tick(isl, t)
	dolphin_tick(isl, dt)
	smoke_tick(isl, dt)
end

-- Where player k's ship is (pictures).
function L.ship(k: number): { number }
	local at = (world.get(boats[k].id) :: any).pos
	return { at.x, at.y, at.z }
end

-- Dolphins now (pictures).
function L.dolphins()
	pod.t = -0.01
end

return L
