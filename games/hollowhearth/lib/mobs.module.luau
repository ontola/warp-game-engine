-- Monsters and the Rootmother. Every attack is told first: a red glow,
-- a wind-up, or a red mark where it will land.

local T = require("content/tiles")
local K = require("content/monsters")
local World = require("lib/world")
local Body = require("lib/body")

local v = vector.create
local floor, abs, min, max = math.floor, math.abs, math.min, math.max

local M = {}
local mobs: { any } = {}
local boss: any = nil
local marks: { any } = {}
local spawn_t: { [number]: number } = {}
local hurt_cb: any = nil
local LOOK = {
	mite = { color = K.mite.color, roughness = 0.6 },
	mite_tell = { color = K.mite.tell_color, emissive = 0.12, roughness = 0.6 },
	eye = { color = "#ffd27a", emissive = 0.1 },
	claw = { color = "#ff3b2f", emissive = 0.15 },
	mark = { color = "#ff2a1a", emissive = 0.15 },
	root = { color = K.rootmother.color, roughness = 0.85 },
	core = { color = K.rootmother.core, emissive = 0.06 },
	core_tell = { color = "#fff2d0", emissive = 0.2 },
}
M.LOOK = LOOK

function M.warm()
	world.warm("sphere", LOOK.mite)
	world.warm("sphere", LOOK.mite_tell)
	world.warm("sphere", LOOK.eye)
	world.warm("sphere", LOOK.claw)
	world.warm("cube", LOOK.mark)
	world.warm("cube", LOOK.root)
	world.warm("sphere", LOOK.root)
	world.warm("sphere", LOOK.core)
	world.warm("sphere", LOOK.core_tell)
	-- Burst pieces (fx.burst cubes, emissive 0.06 unless given).
	for _, c in { "#8a6a4a", K.mite.color, "#6f7d8c", K.rootmother.color, "#7a5233" } do
		world.warm("cube", { color = c, emissive = 0.06 })
	end
	world.warm("cube", { color = K.rootmother.color, emissive = 0.06 })
end

-- After a restart: the engine already removed every entity.
function M.reset(on_hurt: any)
	table.clear(mobs)
	boss = nil
	table.clear(marks)
	table.clear(spawn_t)
	hurt_cb = on_hurt
end

function M.list(): { any }
	return mobs
end
function M.boss(): any
	return boss
end

function M.remove(m: any)
	if m.ent then world.remove(m.ent) end
	if m.eye then world.remove(m.eye) end
	if m.claw then world.remove(m.claw) end
	if m.human then humans.remove(m.human) end
	m.dead = true
end

local function spawn_mite(x: number, y: number): any
	local d = K.mite
	local m = { kind = "mite", body = Body.new(x, y, d.size[1], d.size[2]), hp = d.hp, max = d.hp,
		state = "walk", t = 0.0, cd = 1.0, face = 1 }
	m.ent = world.spawn("sphere", { pos = v(x, y + 0.3, 0), size = v(0.95, 0.62, 0.8), color = LOOK.mite.color, roughness = 0.6, solid = false, tag = "mob" })
	m.eye = world.spawn("sphere", { pos = v(x, y + 0.4, 0.3), size = 0.16, color = LOOK.eye.color, emissive = LOOK.eye.emissive, solid = false, tag = "mob" })
	table.insert(mobs, m)
	return m
end
M.spawn_mite = spawn_mite

local function spawn_hollowed(x: number, y: number): any?
	local h = humans.spawn("hollowed", { pos = v(x, y, 0), yaw = 0 })
	if not h then return nil end
	local d = K.hollowed
	local m = { kind = "hollowed", body = Body.new(x, y, d.size[1], d.size[2]), hp = d.hp, max = d.hp,
		state = "walk", t = 0.0, cd = 0.5, face = 1, human = h }
	m.claw = world.spawn("sphere", { pos = v(x, y - 50, 0), size = 0.3, color = LOOK.claw.color, emissive = LOOK.claw.emissive, solid = false, visible = false, tag = "mob" })
	table.insert(mobs, m)
	return m
end
M.spawn_hollowed = spawn_hollowed

-- A red mark on the ground for `t` seconds; f runs when it is up.
local function mark(x0: number, y: number, w: number, t: number, f: () -> ())
	local id = world.spawn("cube", { pos = v(x0 + w / 2, y + 0.06, 0.1), size = v(w, 0.12, 1.25), color = LOOK.mark.color, emissive = LOOK.mark.emissive, solid = false, tag = "mark" })
	table.insert(marks, { id = id, t = t, total = t, f = f, x = x0 + w / 2, y = y, w = w })
end

local function nearest(keepers: { any }, x: number, y: number): (any?, number)
	local best, bd = nil, math.huge
	for _, k in keepers do
		if not k.alive then continue end
		local dx, dy = k.body.x - x, (k.body.y - y) * 1.5
		local d = dx * dx + dy * dy
		if d < bd then best, bd = k, d end
	end
	return best, math.sqrt(bd)
end

-- Damage everyone in a box.
local function hurt_box(keepers: { any }, x0: number, y0: number, x1: number, y1: number, dmg: number, from_x: number)
	for _, k in keepers do
		if k.alive and Body.overlaps(k.body, x0, y0, x1, y1) then
			hurt_cb(k, dmg, if k.body.x >= from_x then 1 else -1)
		end
	end
end

-- Players hit monsters in a box. Returns how many were hit.
function M.hit_box(x0: number, y0: number, x1: number, y1: number, dmg: number, dir: number): number
	local n = 0
	for _, m in mobs do
		if not m.dead and Body.overlaps(m.body, x0, y0, x1, y1) then
			m.hp -= dmg
			m.flash = 0.15
			m.body.vx = dir * 6
			m.body.vy = 4
			if m.state == "tell" then m.state = "walk" m.cd = 0.6 end -- a hit interrupts the wind-up
			if m.human then humans.hit(m.human, v(dir * 0.8, 0, 0)) end
			n += 1
		end
	end
	if boss and not boss.dead then
		local b = boss
		if b.x + 2.2 > x0 and b.x - 2.2 < x1 and b.y + 3.4 > y0 and b.y < y1 then
			b.hp -= dmg
			b.flash = 0.12
			n += 1
		end
	end
	return n
end

-- Is (x, y) a fine place for a monster to stand: air for its body, ground
-- under it, not inside a module.
local function standable(x: number, y: number, h: number): boolean
	if not T.solid(World.get(x, y - 1)) then return false end
	for dy = 0, math.ceil(h) - 1 do
		local t = World.get(x, y + dy)
		if T.solid(t) or T.def(t).door then return false end
		if World.wall(x, y + dy) == T.PLANKS then return false end
	end
	return true
end

local function try_spawn(k: any, night: boolean, hearths: { any }, crowd: number)
	local ring = if night then K.night_ring else K.day_ring
	local side = if World.hash(floor(k.body.x * 7), floor(game.time() * 10), 61) < 0.5 then -1 else 1
	local dist = random.range(ring[1], ring[2])
	local x = floor(k.body.x + side * dist)
	if x < 2 or x > World.W - 3 then return end
	for _, h in hearths do
		if abs(x - h.x) < K.hearth_safe and abs(k.body.y - h.y) < 20 then return end
	end
	-- Look for ground in this column near the person's height.
	local y0 = floor(k.body.y)
	for dy = 0, 14 do
		for _, sy in { y0 + dy, y0 - dy } do
			if standable(x, sy, 2) then
				local deep = sy < World.surface(x) - 10
				local glow = World.biome(x).night
				if (night or deep or glow) and random.chance(0.55) then
					spawn_hollowed(x + 0.5, sy)
				else
					spawn_mite(x + 0.5, sy)
				end
				return
			end
		end
	end
end

-- Spawning, per person: more and closer by night.
function M.spawn(dt: number, keepers: { any }, night: boolean, hearths: { any })
	local people = 0
	for _, k in keepers do if k.alive then people += 1 end end
	local alive = 0
	for _, m in mobs do if not m.dead then alive += 1 end end
	local cap = (if night then K.cap_night else K.cap_day) * max(1, people)
	for _, k in keepers do
		if not k.alive then continue end
		spawn_t[k.id] = (spawn_t[k.id] or random.range(0, K.spawn_every)) - dt
		if spawn_t[k.id] <= 0 then
			spawn_t[k.id] = K.spawn_every * random.range(0.7, 1.3)
			local underground = k.body.y < World.surface(k.body.x) - 10
			local is_night = night or underground or World.biome(k.body.x).night
			if alive < cap then try_spawn(k, is_night, hearths, alive) end
		end
	end
end

local function tick_mite(m: any, dt: number, keepers: { any })
	local d = K.mite
	local b = m.body
	local k, dist = nearest(keepers, b.x, b.y)
	m.cd -= dt
	if m.state == "walk" then
		local want = 0
		if k and dist < 30 then want = if k.body.x > b.x then 1 else -1 end
		if want ~= 0 then m.face = want end
		b.vx = want * d.speed
		if b.wall ~= 0 and b.grounded then b.vy = 9 end
		if k and dist < d.range and m.cd <= 0 and b.grounded then
			m.state = "tell"
			m.t = d.tell
			world.set(m.ent, { color = LOOK.mite_tell.color, emissive = LOOK.mite_tell.emissive })
		end
	elseif m.state == "tell" then
		b.vx = 0
		m.t -= dt
		if m.t <= 0 then
			m.state = "leap"
			m.t = 0.9
			b.vx = m.face * d.leap[1]
			b.vy = d.leap[2]
			world.set(m.ent, { color = LOOK.mite.color, emissive = 0 })
		end
	elseif m.state == "leap" then
		m.t -= dt
		hurt_box(keepers, b.x - 0.5, b.y, b.x + 0.5, b.y + 0.7, d.damage, b.x)
		if (b.grounded and m.t < 0.7) or m.t <= 0 then
			m.state = "walk"
			m.cd = d.cooldown
		end
	end
	if m.state ~= "tell" then
		-- The colour comes back after a tell interrupted by a hit.
		if m.told then world.set(m.ent, { color = LOOK.mite.color, emissive = 0 }) m.told = false end
	else
		m.told = true
	end
	b.vy -= 32 * dt
	b.vx *= if b.grounded and m.state == "leap" then 0.85 else 1
	Body.move(b, dt, { monster = true })
	local shake = if m.state == "tell" then math.sin(game.time() * 70) * 0.06 else 0
	local squash = if m.state == "leap" then 0.1 else 0
	world.place(m.ent, v(b.x + shake, b.y + 0.3 + squash, 0), 0)
	world.place(m.eye, v(b.x + m.face * 0.38 + shake, b.y + 0.42, 0.2), 0)
end

local function tick_hollowed(m: any, dt: number, keepers: { any }, night: boolean)
	local d = K.hollowed
	local b = m.body
	local k, dist = nearest(keepers, b.x, b.y)
	m.cd -= dt
	local pose, t, coil = "walk", 0.0, 0.0
	if m.state == "walk" then
		local want = 0
		if k and dist < 40 then want = if k.body.x > b.x + 0.2 then 1 elseif k.body.x < b.x - 0.2 then -1 else 0 end
		if want ~= 0 then m.face = want end
		b.vx = want * (if night then d.night_speed else d.speed)
		if b.wall ~= 0 and b.grounded then b.vy = 11 end
		if k and abs(k.body.x - b.x) < d.reach and abs(k.body.y - b.y) < 1.5 and m.cd <= 0 then
			m.state = "tell"
			m.t = d.tell
			world.set(m.claw, { visible = true })
		end
	elseif m.state == "tell" then
		b.vx = 0
		m.t -= dt
		coil = 1 - m.t / d.tell
		if m.t <= 0 then
			m.state = "strike"
			m.t = 0.35
			world.set(m.claw, { visible = false })
			local x0 = if m.face > 0 then b.x else b.x - d.reach - 0.3
			hurt_box(keepers, x0, b.y, x0 + d.reach + 0.3, b.y + 1.8, d.damage, b.x)
		end
	elseif m.state == "strike" then
		b.vx = 0
		m.t -= dt
		pose, t = "strike", 1 - m.t / 0.35
		if m.t <= 0 then
			m.state = "walk"
			m.cd = d.cooldown
		end
	end
	if m.state ~= "tell" and m.claw then world.set(m.claw, { visible = false }) end
	b.vy -= 32 * dt
	Body.move(b, dt, { monster = true })
	humans.set(m.human, { pos = v(b.x, b.y, -0.05), yaw = m.face * 1.2, pose = pose, t = t, coil = coil })
	if m.state == "tell" then
		local hand = humans.joint(m.human, "hand_r")
		if hand then world.place(m.claw, hand, 0) end
	end
end

-- ── The Rootmother ──────────────────────────────────────────────────────

function M.summon(x: number, y: number, people: number)
	if boss and not boss.dead then return false end
	local d = K.rootmother
	local hp = d.hp * (1 + d.per_player * max(0, people - 1))
	local b = { x = x, y = y, hp = hp, max = hp, t = 0.0, spike = 2.0, slam = 4.0, brood = 6.0,
		state = "rise", st = 1.6, flash = 0.0, parts = {}, face = 1, dead = false }
	-- A heap of roots round a glowing core.
	for i = 1, 9 do
		local a = i / 9 * math.pi
		local id = world.spawn("sphere", { pos = v(x, y - 4, 0), size = v(1.6, 1.3, 1.4), color = LOOK.root.color, roughness = 0.85, solid = false, tag = "boss" })
		table.insert(b.parts, id)
	end
	for i = 1, 6 do
		local id = world.spawn("cube", { pos = v(x, y - 4, 0), size = v(0.35, 2.6, 0.35), color = LOOK.root.color, roughness = 0.85, solid = false, tag = "boss" })
		table.insert(b.parts, id)
	end
	b.core = world.spawn("sphere", { pos = v(x, y - 4, 0.6), size = 1.3, color = LOOK.core.color, emissive = LOOK.core.emissive, solid = false, tag = "boss" })
	boss = b
	return true
end

local function tick_boss(dt: number, keepers: { any })
	local b = boss
	local d = K.rootmother
	b.t += dt
	b.flash = max(0, b.flash - dt)
	local k, dist = nearest(keepers, b.x, b.y)
	local rise = 0.0
	if b.state == "rise" then
		b.st -= dt
		rise = -3.5 * max(0, b.st / 1.6)
		if b.st <= 0 then b.state = "fight" end
	elseif b.state == "fight" then
		-- Crawl after the nearest keeper along the ground.
		if k then
			local want = if k.body.x > b.x + 1 then 1 elseif k.body.x < b.x - 1 then -1 else 0
			b.face = if want ~= 0 then want else b.face
			local nx = b.x + want * d.speed * dt
			local gy = World.top(nx)
			if abs(gy + 1 - b.y) <= 3 then
				b.x = nx
				b.y += (gy + 1 - b.y) * min(1, dt * 3)
			end
		end
		b.spike -= dt
		b.slam -= dt
		b.brood -= dt
		if k and b.spike <= 0 then
			-- Roots burst up under someone, after a red mark.
			b.spike = d.spike.every
			local tx = k.body.x
			local ty = World.top(tx) + 1
			for _, kk in keepers do
				if kk.alive and abs(kk.body.x - b.x) < 30 then
					local sx = kk.body.x
					local sy = kk.body.y
					mark(sx - d.spike.width / 2, sy, d.spike.width, d.spike.tell, function()
						hurt_box(keepers, sx - d.spike.width / 2, sy, sx + d.spike.width / 2, sy + d.spike.height, d.spike.damage, sx)
						fx.burst(v(sx, sy + 0.5, 0), { color = d.color, count = 14, speed = 7, life = 0.6, size = 0.25, gravity = 14 })
						local id = world.spawn("cube", { pos = v(sx, sy + d.spike.height / 2 - 0.3, 0), size = v(0.7, d.spike.height, 0.7), color = LOOK.root.color, roughness = 0.85, solid = false, tag = "spike" })
						table.insert(marks, { id = id, t = 0.6, total = 0.6, spike = true })
						sound.play("crack", { at = v(sx, sy, 0) })
					end)
				end
			end
			sound.play("groan", { at = v(b.x, b.y, 0), pitch = 0.6 })
		elseif dist < d.slam.radius and b.slam <= 0 then
			b.state = "rear"
			b.st = d.slam.tell
			b.slam = d.slam.every
		elseif b.brood <= 0 then
			b.state = "brood"
			b.st = d.brood.tell
			b.brood = d.brood.every
		end
	elseif b.state == "rear" then
		-- Rears up, core white hot: then slams.
		b.st -= dt
		rise = 1.6 * (1 - b.st / d.slam.tell)
		if b.st <= 0 then
			hurt_box(keepers, b.x - d.slam.radius, b.y - 0.5, b.x + d.slam.radius, b.y + 2.5, d.slam.damage, b.x)
			fx.ring(v(b.x, b.y + 0.1, 0), { color = d.color, radius = d.slam.radius, life = 0.4, width = 0.2 })
			fx.burst(v(b.x, b.y + 0.3, 0), { color = "#7a5233", count = 24, speed = 9, life = 0.7, size = 0.3, gravity = 18 })
			sound.play("down", { at = v(b.x, b.y, 0), pitch = 0.5 })
			for _, kk in keepers do players.rumble(kk.id, 0.6, 0.3) end
			b.state = "fight"
		end
	elseif b.state == "brood" then
		b.st -= dt
		rise = math.sin(b.t * 40) * 0.12
		if b.st <= 0 then
			for i = 1, d.brood.count do
				local m = spawn_mite(b.x + (i - 1.5) * 2.2, b.y + 1)
				m.body.vy = 7
			end
			b.state = "fight"
		end
	end
	-- Pose the heap.
	local telling = b.state == "rear" or b.state == "brood"
	for i, id in b.parts do
		if i <= 9 then
			local a = (i - 1) / 8 * math.pi
			local px = b.x + math.cos(a) * 1.9
			local py = b.y + rise + math.sin(a) * 2.2 + math.sin(b.t * 2 + i) * 0.12
			world.place(id, v(px, py, -0.2 + (i % 3) * 0.2), 0)
		else
			local j = i - 9
			local px = b.x + (j - 3.5) * 0.9
			local py = b.y + rise + 3.0 + math.sin(b.t * 3 + j) * 0.3
			world.place(id, v(px, py, -0.4), 0)
		end
	end
	world.place(b.core, v(b.x, b.y + rise + 1.4, 0.9), 0)
	if telling ~= b.telling then
		world.set(b.core, if telling then { color = LOOK.core_tell.color, emissive = LOOK.core_tell.emissive } else { color = LOOK.core.color, emissive = LOOK.core.emissive })
		b.telling = telling
	end
	if b.hp <= 0 then
		b.dead = true
		fx.explosion(v(b.x, b.y + 1.5, 0), 3.0, 18)
		for _, id in b.parts do world.remove(id) end
		world.remove(b.core)
		b.parts = {}
	end
end

function M.tick(dt: number, keepers: { any }, night: boolean)
	for i = #mobs, 1, -1 do
		local m = mobs[i]
		if m.dead then
			table.remove(mobs, i)
			continue
		end
		if m.kind == "mite" then tick_mite(m, dt, keepers) else tick_hollowed(m, dt, keepers, night) end
		m.flash = max(0, (m.flash or 0) - dt)
		-- Fire and magma burn monsters too.
		if bit32.band(Body.flags(m.body), Body.HURT) ~= 0 then
			m.hp -= 30 * dt
			m.flash = 0.1
		end
		-- Too far from everyone: gone.
		local _, dist = nearest(keepers, m.body.x, m.body.y)
		if m.hp <= 0 then
			fx.burst(v(m.body.x, m.body.y + 0.5, 0), { color = if m.kind == "mite" then K.mite.color else "#6f7d8c", count = 14, speed = 5, life = 0.5, size = 0.18, gravity = 12 })
			sound.play("hit", { at = v(m.body.x, m.body.y, 0), pitch = 0.8 })
			m.killed = true
			M.remove(m)
		elseif dist > 70 or m.body.y < 0 then
			M.remove(m)
		end
	end
	for i = #marks, 1, -1 do
		local mk = marks[i]
		mk.t -= dt
		if not mk.spike then
			-- The mark pulses faster as it comes.
			local p = 1 - mk.t / mk.total
			world.place(mk.id, v(mk.x, mk.y + 0.06 + math.sin(p * p * 30) * 0.03, 0.1), 0)
		end
		if mk.t <= 0 then
			world.remove(mk.id)
			table.remove(marks, i)
			if mk.f then mk.f() end
		end
	end
	if boss and not boss.dead then
		tick_boss(dt, keepers)
		if bit32.band(cells.walk(boss.x - 2, boss.y, boss.x + 2, boss.y + 3), Body.HURT) ~= 0 then
			boss.hp -= 20 * dt
			boss.flash = 0.1
		end
	end
end

return M
