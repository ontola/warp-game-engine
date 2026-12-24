--!strict
-- What happens on the island, shown big: two giant dice tumble onto the
-- beach, goods fly from the fields to the villages that earn them, the
-- storm cloud drifts to its field with rain and lightning, and festivals
-- and wins end in fireworks.
local Terrain = require("lib/terrain")
local Mk = require("lib/mk")
local v = vector.create

local S = {}

local function lerp(a: vector, b: vector, t: number): vector
	return a + (b - a) * t
end

local HEX = Terrain.HEX
local DIE = 4.2
S.ROLL_TIME = 1.9
local GOODS = { timber = "#3f7a2e", clay = "#c2643a", wool = "#f1ede2", grain = "#e8b84a", ore = "#8d8aa0" }

-- Euler angles that put face n up (surface.wgsl kind 4: +y 1, -y 6,
-- +x 2, -x 5, +z 3, -z 4).
local UP = {
	[1] = v(0, 0, 0), [6] = v(math.pi, 0, 0), [2] = v(0, 0, math.pi / 2), [5] = v(0, 0, -math.pi / 2),
	[3] = v(-math.pi / 2, 0, 0), [4] = v(math.pi / 2, 0, 0),
}

-- One die: a cube with rounded edges and corners, 1 m across, smooth
-- normals (surface.wgsl kind 4 paints the pips from the local position).
local die_parts: any = nil
local function die_mesh()
	if die_parts then return die_parts end
	local N, R = 7, 0.12
	local verts = {}
	local function at(face: number, i: number, j: number): (vector, vector)
		local u, w = -0.5 + i / N, -0.5 + j / N
		local p = if face == 1 then v(0.5, u, w) elseif face == 2 then v(-0.5, w, u) elseif face == 3 then v(w, 0.5, u)
			elseif face == 4 then v(u, -0.5, w) elseif face == 5 then v(u, w, 0.5) else v(w, u, -0.5)
		local q = vector.clamp(p, v(-0.5 + R, -0.5 + R, -0.5 + R), v(0.5 - R, 0.5 - R, 0.5 - R))
		local n = vector.normalize(p - q)
		return q + n * R, n
	end
	local tris = {}
	for face = 1, 6 do
		for j = 0, N - 1 do
			for i = 0, N - 1 do
				local a, na = at(face, i, j)
				local b, nb = at(face, i + 1, j)
				local c, nc = at(face, i + 1, j + 1)
				local d, nd = at(face, i, j + 1)
				-- Wind each triangle to face outwards.
				local function tri(p1, n1, p2, n2, p3, n3)
					if vector.dot(vector.cross(p2 - p1, p3 - p1), n1 + n2 + n3) < 0 then p2, n2, p3, n3 = p3, n3, p2, n2 end
					table.insert(tris, { p1, n1, p2, n2, p3, n3 })
				end
				tri(a, na, b, nb, c, nc)
				tri(a, na, c, nc, d, nd)
			end
		end
	end
	local buf = buffer.create(#tris * 3 * 32)
	local o = 0
	for _, t in tris do
		for k = 0, 2 do
			local p, n = t[k * 2 + 1], t[k * 2 + 2]
			buffer.writef32(buf, o, p.x); buffer.writef32(buf, o + 4, p.y); buffer.writef32(buf, o + 8, p.z)
			buffer.writef32(buf, o + 12, n.x); buffer.writef32(buf, o + 16, n.y); buffer.writef32(buf, o + 20, n.z)
			buffer.writef32(buf, o + 24, 0); buffer.writef32(buf, o + 28, 0)
			o += 32
		end
	end
	die_parts = { { data = buf, surface = 4, roughness = 0.25 } }
	return die_parts
end

function S.new(isl)
	local fx_state: any = { isl = isl, dice = {}, fly = {}, rain = 0, bolts = {}, fireworks = {}, roll = nil, cloud = nil }
	return fx_state
end

-- Where the dice land: on the beach in front of the island (towards +z,
-- where the camera usually looks from), or at `spot`.
function S.dice_spot(isl): vector
	if isl.dice_spot then return isl.dice_spot end
	-- The front tile nearest the middle, then down its slope onto the sand.
	local best, at = -math.huge, v(0, 0, 0)
	for _, t in isl.g.tiles do
		local x, z = t.x * HEX, t.y * HEX
		local score = z - math.abs(x) * 0.6
		if score > best then best, at = score, v(x, 0, z) end
	end
	local z = at.z + HEX * 0.8
	while z < at.z + HEX * 2.5 and Terrain.height(isl.t, at.x, z) > Terrain.BASE * 0.55 do z += 1 end
	z += DIE * 0.6
	isl.dice_spot = isl.at + v(at.x, math.max(Terrain.height(isl.t, at.x, z), 0.2), z)
	return isl.dice_spot
end

-- Throw the dice: they land showing `d1` and `d2` after S.ROLL_TIME.
function S.roll(st, d1: number, d2: number, seed: number)
	local isl = st.isl
	local land = S.dice_spot(isl)
	for k, id in st.dice do world.remove(id) end
	st.dice = {}
	local throws = {}
	for k, n in { d1, d2 } do
		local side = (k - 1.5) * DIE * 1.6
		local final = land + v(side, DIE / 2, (k - 1.5) * 1.2)
		local start = final + v(-side * 0.6 - 14, 26, -30)
		local id = world.mesh(die_mesh(), { pos = start, size = DIE, solid = false, tag = "die" }) :: number
		table.insert(st.dice, id)
		local spin = v(7 + (seed % 5), 4 + k * 2, 9 - (seed % 3)) * (if k == 1 then 1 else -1)
		table.insert(throws, { id = id, start = start, final = final, up = UP[n], spin = spin, yaw = (seed * 0.37 + k) % (math.pi * 2) })
	end
	st.roll = { t = 0, throws = throws, landed = false }
	sound.play("dice", { db = -7 })
end

-- Number of seconds the dice have been still, or -1 while they roll.
function S.dice_still(st): number
	if not st.roll then return 99 end
	return if st.roll.t >= S.ROLL_TIME then st.roll.t - S.ROLL_TIME else -1
end

local function dice_tick(st, dt: number)
	local r = st.roll
	if not r then return end
	r.t += dt
	local T = S.ROLL_TIME
	for _, th in r.throws do
		local t = math.min(r.t / T, 1)
		-- Fly in, then bounce twice and settle.
		local pos
		if t < 0.45 then
			local u = t / 0.45
			pos = lerp(th.start, th.final, u) + v(0, 8 * math.sin(u * math.pi) * (1 - u), 0)
		else
			local u = (t - 0.45) / 0.55
			local hop = math.abs(math.sin(u * math.pi * 2.5)) * (1 - u) ^ 2 * 4
			pos = th.final + v(0, hop, 0) + v(1, 0, 0.6) * (1 - u) ^ 2 * 3
		end
		local left = (1 - t) ^ 2
		local rot = th.up + v(0, th.yaw, 0) + th.spin * left * 1.6
		world.set(th.id, { pos = pos, rot = rot })
	end
	if r.t >= T * 0.5 and not r.thud then
		r.thud = true
		for _, th in r.throws do fx.particles(th.final - v(0, DIE / 2 - 0.2, 0), { preset = "dust", count = 30, radius = 2.5, color = "#e3d3a8" }) end
	end
	if r.t >= T and not r.landed then r.landed = true end
end

-- ------------------------------------------------------------ harvest

-- Goods fly from each producing field to the village that earns them.
function S.harvest(st, got)
	local isl = st.isl
	local g = isl.g
	local delay = 0
	for _, item in got do
		local t = g.tiles[item.tile]
		local c = g.verts[item.vert]
		local from = isl.at + v(t.x * HEX, math.max(Terrain.height(isl.t, t.x * HEX, t.y * HEX), 0) + 3, t.y * HEX)
		local to = isl.at + v(c.x * HEX, math.max(Terrain.height(isl.t, c.x * HEX, c.y * HEX), 0.4) + 2.5, c.y * HEX)
		for n = 1, item.count do
			local id = world.spawn("cube", { pos = from, size = 1.4, color = GOODS[item.res] or "#ffffff", emissive = 0.35, solid = false, tag = "good" })
			table.insert(st.fly, { id = id, from = from + v((n - 1) * 1.6, 0, 0), to = to, t = -delay - (n - 1) * 0.15, res = item.res, color = GOODS[item.res] })
		end
		delay += 0.12
		fx.particles(from, { preset = "dust", count = 18, radius = 4, color = GOODS[item.res] })
	end
end

local function fly_tick(st, dt: number)
	local keep = {}
	for _, f in st.fly do
		f.t += dt
		if f.t < 0 then
			table.insert(keep, f)
			continue
		end
		local u = math.min(f.t / 1.1, 1)
		local e = u * u * (3 - 2 * u)
		local pos = lerp(f.from, f.to, e) + v(0, math.sin(u * math.pi) * 14, 0)
		world.set(f.id, { pos = pos, rot = v(u * 6, u * 9, 0) })
		if u >= 1 then
			world.remove(f.id)
			fx.burst(f.to, { color = f.color, emissive = 1.5, count = 10, speed = 5, life = 0.5, size = 0.35 })
			sound.play("pop", { db = -12 })
		else
			table.insert(keep, f)
		end
	end
	st.fly = keep
end

-- ------------------------------------------------------------ storm

-- A storm cloud: a dark flat base and paler billows, smooth spheres under
-- one root entity.
local function cloud(seed: number, at: vector): number
	local x = seed
	local function r(): number
		x = (x * 48271) % 2147483647
		return x / 2147483647
	end
	local root = world.spawn("cube", { pos = at, size = 0.01, visible = false, solid = false, tag = "storm" })
	for k = 1, 22 do
		local base = k <= 9
		local a = r() * math.pi * 2
		local d = r() * (if base then 11 else 8)
		local s = if base then 9 + r() * 6 else 7 + r() * 6
		local y = if base then -1 - r() else 1 + r() * 3.5
		local c = if base then Mk.mix("#3a404c", "#555c6a", r()) else Mk.mix("#7a8290", "#b9c0ca", r())
		world.spawn("sphere", { pos = v(math.cos(a) * d, y, math.sin(a) * d * 0.8), size = v(s, s * (if base then 0.45 else 0.7), s),
			color = c, roughness = 1, solid = false, tag = "storm" }, root)
	end
	return root
end

-- The storm cloud over field `tile`; it drifts there when moved.
function S.storm_to(st, tile: number, instant: boolean)
	local isl = st.isl
	local t = isl.g.tiles[tile]
	local x, z = t.x * HEX, t.y * HEX
	local to = isl.at + v(x, math.max(Terrain.height(isl.t, x, z), 0) + 26, z)
	if not st.cloud then
		local id = cloud(isl.seed, to)
		st.cloud = { id = id, pos = to, from = to, to = to, t = 1 }
	end
	local c = st.cloud
	c.from, c.to, c.t = c.pos, to, if instant then 1 else 0
	c.tile = tile
end

function S.lightning(st, at: vector?)
	local c = st.cloud
	if not c then return end
	local base = at or c.to
	local ground = st.isl.at + v(base.x - st.isl.at.x, 0, base.z - st.isl.at.z)
	local h = Terrain.height(st.isl.t, ground.x - st.isl.at.x, ground.z - st.isl.at.z)
	local pts = {}
	local top = c.pos - v(0, 4, 0)
	local n = 9
	local seed = game.tick()
	for k = 0, n do
		local u = k / n
		local p = lerp(top, v(ground.x + 3, math.max(h, 0), ground.z - 2), u)
		local j = if k == 0 or k == n then 0 else 1
		p += v(math.sin(seed + k * 7.1) * 2.5 * j, 0, math.cos(seed * 1.3 + k * 5.7) * 2.5 * j)
		table.insert(pts, p - top)
	end
	local edges = {}
	for k = 1, n do table.insert(edges, k); table.insert(edges, k + 1) end
	local id = world.spawn("wire", { pos = top, points = pts, edges = edges, width = 0.35, color = "#dfe8ff", emissive = 30, solid = false, tag = "bolt" })
	table.insert(st.bolts, { id = id, t = 0, at = pts[#pts] + top })
	fx.particles(pts[#pts] + top, { preset = "sparks", count = 40, color = "#cfe0ff" })
	sound.play("thunder", { db = -6 })
end

local function storm_tick(st, dt: number, t: number)
	local c = st.cloud
	if c then
		if c.t < 1 then
			c.t = math.min(1, c.t + dt / 2.2)
			local u = c.t * c.t * (3 - 2 * c.t)
			c.pos = lerp(c.from, c.to, u) + v(0, math.sin(u * math.pi) * 10, 0)
		else
			c.pos = c.to + v(math.sin(t * 0.4) * 1.5, math.sin(t * 0.7) * 0.6, math.cos(t * 0.3) * 1.5)
		end
		world.place(c.id, c.pos, t * 0.05)
		-- Rain.
		st.rain += dt
		if st.rain > 0.12 then
			st.rain = 0
			fx.particles(c.pos - v(0, 3, 0), { count = if game.phone() then 10 else 26, radius = 10, direction = v(0, -1, 0), spread = 0.08,
				speed = { 18, 24 }, life = { 1.2, 1.5 }, size = { 0.05, 0.08 }, stretch = 0.06, color = "#b8c8dc", gravity = 2 })
		end
	end
	local keep = {}
	for _, b in st.bolts do
		b.t += dt
		world.set(b.id, { visible = b.t < 0.09 or (b.t > 0.16 and b.t < 0.26) })
		if b.t < 0.3 then
			lights.set({ { pos = b.at + v(0, 12, 0), color = "#cfdcff", intensity = 9000, range = 160 } })
			table.insert(keep, b)
		else
			world.remove(b.id)
			lights.set({})
		end
	end
	st.bolts = keep
end

-- ------------------------------------------------------------ fireworks

function S.fireworks(st, points: { vector }, color: string, seconds: number)
	for _, p in points do
		table.insert(st.fireworks, { at = p, color = color, left = seconds, next = random.float() * 0.5 })
	end
end

local function fireworks_tick(st, dt: number)
	local keep = {}
	for _, f in st.fireworks do
		f.left -= dt
		f.next -= dt
		if f.next <= 0 then
			f.next = 0.55 + random.float() * 0.5
			local burst = f.at + v(random.float() * 16 - 8, 30 + random.float() * 14, random.float() * 16 - 8)
			local col = if random.float() < 0.6 then f.color else "#fff2c0"
			fx.particles(burst, { preset = "sparks", count = if game.phone() then 60 else 160, color = col, glow = 12, additive = 1,
				speed = { 9, 15 }, spread = math.pi, life = { 1.0, 1.8 }, gravity = 5, drag = 0.8 })
			sound.play("firework", { db = -10 })
		end
		if f.left > 0 then table.insert(keep, f) end
	end
	st.fireworks = keep
end

function S.tick(st, dt: number, t: number)
	dice_tick(st, dt)
	fly_tick(st, dt)
	storm_tick(st, dt, t)
	fireworks_tick(st, dt)
end

function S.remove(st)
	for _, id in st.dice do world.remove(id) end
	for _, f in st.fly do world.remove(f.id) end
	for _, b in st.bolts do world.remove(b.id) end
	if st.cloud then world.remove(st.cloud.id) end
	st.dice, st.fly, st.bolts, st.cloud, st.fireworks = {}, {}, {}, nil, {}
end

return S
