--!strict
-- What moves on and around the island between the turns: villagers and ox
-- carts on the players' roads, smoke from the chimneys, sailing boats, a
-- flock of gulls and now and then dolphins off the coast. Everything is
-- made once in init and moved from island to island, so play never adds a
-- mesh. Purely for show: nothing here touches the rules or `state`.
local Terrain = require("lib/terrain")
local Mk = require("lib/mk")
local Decor = require("lib/decor")
local Pieces = require("lib/pieces")
local v = vector.create

local L = {}

local AWAY = v(0, -500, 0) -- where unused figures wait
local TAU = math.pi * 2
local GULLS, GULL_TRIS = 12, 8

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

-- Make every figure once.
function L.init()
	if flock then return end
	local phone = game.phone()
	for k = 1, if phone then 6 else 14 do
		local body = world.spawn("capsule", { pos = AWAY, size = v(1.0, 0.8, 1.0), color = "#888888", roughness = 0.9, solid = false, tag = "life" })
		world.spawn("sphere", { pos = v(0, 1.0, 0), size = 0.72, color = "#e2b592", roughness = 0.8, solid = false, tag = "life" }, body)
		world.spawn("sphere", { pos = v(0, 1.25, 0), size = v(1.15, 0.3, 1.15), color = if k % 2 == 0 then "#d9b45a" else "#6b4a2e", roughness = 1, solid = false, tag = "life" }, body)
		table.insert(walkers, { id = body, k = k, speed = 2.0 + (k % 4) * 0.35, side = if k % 2 == 0 then 0.8 else -0.8 })
	end
	for k = 1, if phone then 2 else 5 do
		table.insert(carts, { id = cart_mesh():spawn({ pos = AWAY, solid = false, tag = "life" }), k = k, speed = 1.8, side = 0, cart = true })
	end
	for k = 1, 4 do
		local m = Mk.new()
		Decor.boat(m, v(0, 0, 0), 0, 9 + (k % 2) * 2, true, ({ "#f4efe2", "#c8503c", "#e8c860", "#5a8ab0" })[k])
		table.insert(boats, { id = m:spawn({ pos = AWAY, solid = false, tag = "life" }), k = k })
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
		if not w.cart then world.set(w.id, { color = Mk.mix(g.players[g.edges[w.road].owner].color, "#4a3a2c", 0.3) }) end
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

local function boat_tick(isl, t: number)
	local hx, hz = (isl.max_x - isl.min_x) / 2, (isl.max_z - isl.min_z) / 2
	local cx, cz = (isl.max_x + isl.min_x) / 2, (isl.max_z + isl.min_z) / 2
	for _, b in boats do
		local way_round = if b.k % 2 == 0 then 1 else -1
		local a = b.k * TAU / 4 + 0.7 + t * 0.018 * way_round
		local out = 4 + b.k * 7
		local x, z = cx + math.cos(a) * (hx + out), cz + math.sin(a) * (hz + out)
		local yaw = math.atan2(-math.sin(a) * (hx + out) * way_round, math.cos(a) * (hz + out) * way_round)
		world.set(b.id, { pos = isl.at + v(x, 0.1 + math.sin(t * 1.1 + b.k) * 0.15, z),
			rot = v(math.sin(t * 0.9 + b.k * 2) * 0.04, yaw, 0.07 * way_round + math.sin(t * 0.7 + b.k) * 0.04) })
		if (game.tick() + b.k * 3) % 12 == 0 then
			-- Foam left behind on the water.
			fx.particles(isl.at + v(x - math.sin(yaw) * 5, 0.25, z - math.cos(yaw) * 5), { count = 3, color = "#e6f6f6", radius = 0.7,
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

function L.tick(isl, dt: number, t: number)
	if not flock then return end
	local roads = {}
	for _, e in isl.g.edges do
		if e.owner ~= 0 and isl.pieces[`e{e.id}`] then table.insert(roads, e.id) end
	end
	-- One figure for every road or so, so early roads are not crowded.
	for k, w in walkers do travel(isl, w, dt, if k <= #roads + 1 then roads else {}) end
	for k, w in carts do travel(isl, w, dt, if k * 3 <= #roads then roads else {}) end
	boat_tick(isl, t)
	gull_tick(isl, t)
	dolphin_tick(isl, dt)
	smoke_tick(isl, dt)
end

-- Dolphins now (pictures).
function L.dolphins()
	pod.t = -0.01
end

return L
