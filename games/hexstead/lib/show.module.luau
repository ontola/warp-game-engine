--!strict
-- What happens on the island, shown big: two giant dice tumble onto the
-- beach, cards rise from the fields and fly to the villages that earn them, the
-- storm cloud drifts to its field with rain and lightning, and festivals
-- and wins end in fireworks.
local Terrain = require("lib/terrain")
local Mk = require("lib/mk")
local Die = require("lib/die")
local Decor = require("lib/decor")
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

-- The two dice stay in the scene for the whole game (hidden between
-- islands), so a throw never adds a mesh.
local dice: { number } = {}
local bolts: { number } = {}
-- The storm cloud's greys, all seen before the first cloud.
local BASE = { "#3a404c", "#474e5b", "#555c6a" }
local BILLOW = { "#7a8290", "#8f96a3", "#a4abb6", "#b9c0ca" }
function S.init()
	if dice[1] then return end
	for res in GOODS do world.warm(`assets/cards/{res}.glb`) end
	for k = 1, 2 do dice[k] = Die.spawn(DIE) end
	for _, c in GOODS do world.warm("cube", { color = c, emissive = 1.5 }) end
	for _, c in BASE do world.warm("sphere", { color = c, roughness = 1 }) end
	for _, c in BILLOW do world.warm("sphere", { color = c, roughness = 1 }) end
	-- Three bolts, one metre high; a strike stretches one from cloud to field.
	for k = 1, 3 do
		local pts, edges = {}, {}
		for j = 0, 9 do
			local loose = if j == 0 or j == 9 then 0 else 1
			table.insert(pts, v(math.sin(k * 31 + j * 7.1) * 2.5 * loose, -j / 9, math.cos(k * 17 + j * 5.7) * 2.5 * loose))
			if j > 0 then table.insert(edges, j); table.insert(edges, j + 1) end
		end
		bolts[k] = world.spawn("wire", { pos = v(0, -500, 0), points = pts, edges = edges, width = 0.35, color = "#dfe8ff", emissive = 30, solid = false, visible = false, tag = "bolt" })
	end
end

function S.new(isl)
	local fx_state: any = { isl = isl, fly = {}, rain = 0, bolts = {}, fireworks = {}, roll = nil, cloud = nil }
	return fx_state
end

-- Where the dice land: on the spit of sand in front of the island.
function S.dice_spot(isl): vector
	return isl.at + v(isl.t.spit.x, Terrain.SPIT, isl.t.spit.z)
end

-- Throw the dice: they land showing `d1` and `d2` after S.ROLL_TIME.
function S.roll(st, d1: number, d2: number, seed: number)
	local isl = st.isl
	local land = S.dice_spot(isl)
	local throws = {}
	for k, n in { d1, d2 } do
		local side = (k - 1.5) * DIE * 1.6
		local final = land + v(side, DIE / 2, (k - 1.5) * 1.2)
		local start = final + v(-side * 0.6 - 14, 26, -30)
		local id = dice[k]
		world.set(id, { pos = start, visible = true })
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

-- Every producing field deals its card to each village that earns it: the
-- card rises out of the field, turns its face to the table, hangs there a
-- moment and flies to the village.
local RISE, HOLD, FLY = 0.5, 0.75, 0.85 -- seconds
local CARD = 15 -- metres tall while it hangs over the field
local TILT = math.rad(52) -- leans back to face the camera above the table

function S.harvest(st, got)
	local isl = st.isl
	local g = isl.g
	local delay = 0
	local dealt: { [number]: number } = {} -- cards already over each field
	for _, item in got do
		Decor.excite(isl, item.tile)
		local t = g.tiles[item.tile]
		local c = g.verts[item.vert]
		local from = isl.at + v(t.x * HEX, math.max(Terrain.height(isl.t, t.x * HEX, t.y * HEX), 0) + 3, t.y * HEX)
		local to = isl.at + v(c.x * HEX, math.max(Terrain.height(isl.t, c.x * HEX, c.y * HEX), 0.4) + 5, c.y * HEX)
		for _ = 1, item.count do
			local n = dealt[item.tile] or 0
			dealt[item.tile] = n + 1
			-- Side by side, each a little in front of the last.
			local over = from + v((n % 2 * 2 - 1) * math.ceil(n / 2) * CARD * 0.55, 15, n * 0.6)
			local id = world.spawn(`assets/cards/{item.res}.glb`, { pos = from, size = 0.1, solid = false, visible = false, tag = "card" })
			table.insert(st.fly, { id = id, from = from, over = over, to = to, t = -delay, color = GOODS[item.res] })
			delay += 0.14
		end
		fx.particles(from, { preset = "dust", count = 18, radius = 4, color = GOODS[item.res] })
	end
end

local function ease(u: number): number
	return u * u * (3 - 2 * u)
end

local function fly_tick(st, dt: number)
	local keep = {}
	for _, f in st.fly do
		local before = f.t
		f.t += dt
		if f.t < 0 then
			table.insert(keep, f)
			continue
		end
		if before <= 0 then sound.play("pop", { db = -16 }) end
		if f.t < RISE + HOLD then
			local u = math.min(f.t / RISE, 1)
			-- Overshoots a little, as if flicked up.
			local up = 1 + 2.2 * (u - 1) ^ 3 + 1.2 * (u - 1) ^ 2
			world.set(f.id, { visible = true, pos = lerp(f.from, f.over, up) + v(0, math.sin(f.t * 3) * 0.3, 0),
				rot = v(TILT - (1 - ease(u)) * math.pi, 0, 0), size = CARD * (0.15 + 0.85 * ease(u)) })
			table.insert(keep, f)
			continue
		end
		local u = math.min((f.t - RISE - HOLD) / FLY, 1)
		local e = u * u
		world.set(f.id, { pos = lerp(f.over, f.to, e) + v(0, math.sin(u * math.pi) * 7, 0),
			rot = v(TILT + u * 0.4, u * u * math.pi * 2, 0), size = CARD * (1 - 0.82 * e) })
		if u >= 1 then
			world.remove(f.id)
			fx.burst(f.to, { color = f.color, emissive = 1.5, count = 14, speed = 6, life = 0.6, size = 0.4 })
			sound.play("pop", { db = -11 })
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
	for k = 1, 46 do
		local base = k <= 16
		local a = r() * math.pi * 2
		local d = r() * (if base then 11 else 8)
		local s = if base then 7 + r() * 4 else 4.5 + r() * 4.5
		local y = if base then -1 - r() else 0.5 + (1 - d / 8) * 4.5 + r() * 1.5
		local greys = if base then BASE else BILLOW
		local c = greys[1 + math.floor(r() * #greys) % #greys]
		world.spawn("sphere", { pos = v(math.cos(a) * d, y, math.sin(a) * d * 0.8), size = v(s, s * (if base then 0.55 else 0.85), s),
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
	-- Straight down out of the cloud, 2 m beside the middle of the field.
	local foot = v(ground.x + 3, math.max(h, 0), ground.z - 2)
	local top = v(foot.x, c.pos.y - 4, foot.z)
	local id = bolts[game.tick() % #bolts + 1]
	world.set(id, { pos = top, size = v(1, math.max(top.y - foot.y, 1), 1), visible = true })
	table.insert(st.bolts, { id = id, t = 0, at = foot })
	fx.particles(foot, { preset = "sparks", count = 40, color = "#cfe0ff" })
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
			world.set(b.id, { visible = false })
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
	for _, id in dice do world.set(id, { visible = false }) end
	for _, f in st.fly do world.remove(f.id) end
	for _, b in st.bolts do world.set(b.id, { visible = false }) end
	if st.cloud then world.remove(st.cloud.id) end
	st.fly, st.bolts, st.cloud, st.fireworks = {}, {}, nil, {}
end

return S
