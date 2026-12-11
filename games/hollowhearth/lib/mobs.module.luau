-- Monsters and the Rootmother. Every attack is told first: a red glow,
-- a wind-up, or a red mark where it will land.

local T = require("content/tiles")
local K = require("content/monsters")
local World = require("lib/world")
local Body = require("lib/body")
local Guardians = require("lib/guardians")
local PaperFX = require("lib/paper-fx")
local Limbs = require("lib/paper-limbs")
local Moth = require("lib/moth-cutouts")

local v = vector.create
local floor, abs, min, max = math.floor, math.abs, math.min, math.max

local M = {}
local mobs: { any } = {}
local boss: any = nil
local marks: { any } = {}
local spawn_t: { [number]: number } = {}
local hurt_cb: any = nil
local spareLimbs: { any } = {}
local hollowedStock = { upper = "#374654", sleeve = "#506776", mitt = "#929a9a",
	thigh = "#505866", shin = "#47505a", boot = "#565261" }
-- A half-metre stroke fills Warp's unit outline, making a solid cut-card
-- prism. Its face lies in XZ and its thin edge runs along local Y.
local TRI, DIAMOND, HEX = "outline3:0.5", "outline4:0.5", "outline6:0.5"
type Stock = { shape: string, color: string, emissive: number? }
local LOOK = {
	mite = { shape = HEX, color = K.mite.color },
	wing = { shape = TRI, color = "#b97349" },
	wing_tell = { shape = TRI, color = K.mite.tell_color, emissive = 0.12 },
	liner = { shape = TRI, color = "#e5bf86" },
	eye = { shape = DIAMOND, color = "#ffda85", emissive = 0.1 },
	mask = { shape = HEX, color = "#858f9e" },
	mantle = { shape = HEX, color = "#374654" },
	lapel = { shape = TRI, color = "#60798a" },
	claw = { shape = DIAMOND, color = "#ff4437", emissive = 0.15 },
	mark = { shape = "cube", color = "#ff3828", emissive = 0.15 },
	root = { shape = HEX, color = K.rootmother.color },
	bark = { shape = TRI, color = "#b27949" },
	root_tip = { shape = DIAMOND, color = "#9d6841" },
	core = { shape = "outline8:0.5", color = K.rootmother.core, emissive = 0.06 },
	core_tell = { shape = "outline8:0.5", color = "#fff2d0", emissive = 0.2 },
	core_fold = { shape = DIAMOND, color = "#ffd991", emissive = 0.06 },
}

local function paper(look: Stock)
	return { surface = 75, roughness = 1, color = look.color, emissive = look.emissive or 0 }
end

local function cut(look: Stock, pos: vector, size: vector, rot: vector, tag: string, parent: number?): number
	local opts: any = paper(look)
	opts.pos, opts.size, opts.rot, opts.tag, opts.solid = pos, size, rot, tag, false
	return world.spawn(look.shape, opts, parent)
end

function M.warm(clock: number?)
	Moth.init(clock or 3)
	for _, look in LOOK do world.warm(look.shape, paper(look)) end
	table.clear(spareLimbs)
	local _, total = humans.room("hollowed")
	for i = 1, total do spareLimbs[i] = Limbs.new(hollowedStock, "hollowed-limbs") end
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
	if m.moth then Moth.release(m.moth) m.moth = nil end
	if m.ent then world.remove(m.ent) end
	if m.eye then world.remove(m.eye) end
	if m.claw then world.remove(m.claw) end
	if m.mask then world.remove(m.mask) end
	if m.mantle then world.remove(m.mantle) end
	if m.limbs then
		Limbs.hide(m.limbs)
		table.insert(spareLimbs, m.limbs)
		m.limbs = nil
	end
	if m.human then humans.remove(m.human) end
	m.dead = true
end

local function mite_body(x: number, y: number): any
	local d = K.mite
	return { kind = "mite", body = Body.new(x, y, d.size[1], d.size[2]), hp = d.hp, max = d.hp,
		state = "walk", t = 0.0, cd = 1.0, face = 1 }
end

local function spawn_mite(x: number, y: number): any
	local m = mite_body(x, y)
	-- Two overlapping cover folds and their pale reverse rise off the belly.
	m.ent = cut(LOOK.mite, v(x, y + 0.24, 0), v(0.95, 0.30, 0.68), v(0, 0, 0), "mob")
	cut(LOOK.liner, v(-0.02, 0.10, 0.04), v(1.05, 0.075, 0.50), v(1.02, 0, 0.1), "mob", m.ent)
	m.wing = cut(LOOK.wing, v(-0.04, 0.13, 0.10), v(1.02, 0.065, 0.47), v(1.04, 0, 0.12), "mob", m.ent)
	m.eye = cut(LOOK.eye, v(x, y + 0.4, 0.32), v(0.18, 0.045, 0.14), v(1.4, 0, 0), "mob")
	table.insert(mobs, m)
	return m
end
M.spawn_mite = spawn_mite

-- Raid moths use the same physical body as a mite and a distinct puppet.
function M.spawn_raider(x: number, y: number, raid: any): any
	local m = mite_body(x, y)
	m.raid = raid
	m.hp, m.max = raid.hp, raid.hp
	m.moth = Moth.take()
	if not m.moth then
		-- A weapon may have finished a moth before this tick's corpse pass.
		for _, other in mobs do
			if other.moth and other.hp <= 0 then
				m.moth, other.moth = other.moth, nil
				break
			end
		end
	end
	assert(m.moth, "raid exceeded its seven-moth cap")
	table.insert(mobs, m)
	Moth.pose(m.moth,x,y,m.face,raid.age,raid.offset,false,false)
	return m
end

function M.pose_raider(m: any, telling: boolean)
	local b, r = m.body, m.raid
	Moth.pose(m.moth,b.x,b.y,m.face,r.age,r.offset,telling,r.stolen)
end

local function spawn_hollowed(x: number, y: number): any?
	local h = humans.spawn("hollowed", { pos = v(x, y, 0), yaw = 0 })
	if not h then return nil end
	humans.set(h, { visible = false })
	local d = K.hollowed
	local m = { kind = "hollowed", body = Body.new(x, y, d.size[1], d.size[2]), hp = d.hp, max = d.hp,
		state = "walk", t = 0.0, cd = 0.5, face = 1, human = h, limbs = assert(table.remove(spareLimbs)) }
	-- These cutouts follow the actual animated head and chest. The lapels
	-- and eye slits are local to their parent so hits and wind-ups carry them.
	m.mask = cut(LOOK.mask, v(x, y + 1.55, 0), v(0.42, 0.34, 0.47), v(1.45, 0, 0), "mob")
	for _, side in { -1, 1 } do
		cut(LOOK.eye, v(side * 0.092, 0.174, -0.035), v(0.10, 0.025, 0.043), v(0, side * 0.22, 0), "mob", m.mask)
	end
	m.mantle = cut(LOOK.mantle, v(x, y + 1.18, 0), v(0.54, 0.36, 0.73), v(1.38, 0, 0), "mob")
	for _, side in { -1, 1 } do
		cut(LOOK.lapel, v(side * 0.09, 0.185, -0.075), v(0.33, 0.06, 0.44), v(0, side * 0.40, side * 0.17), "mob", m.mantle)
	end
	m.claw = cut(LOOK.claw, v(x, y - 50, 0), v(0.40, 0.09, 0.32), v(1.36, 0, 0), "mob")
	world.set(m.claw, { visible = false })
	table.insert(mobs, m)
	return m
end
M.spawn_hollowed = spawn_hollowed

-- A red mark on the ground for `t` seconds; f runs when it is up.
local function mark(x0: number, y: number, w: number, t: number, f: () -> ())
	local id = cut(LOOK.mark, v(x0 + w / 2, y + 0.06, 0.1), v(w, 0.12, 1.25), v(0, 0, 0), "mark")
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

-- A telegraphed raid bite uses the same local damage route as wild mobs.
function M.raider_swipe(m: any, keepers: any)
	local b = m.body
	hurt_box(keepers, b.x - 1.10, b.y - 0.20, b.x + 1.10, b.y + 1.05, 8, b.x)
end

-- Players hit monsters in a box. Returns how many were hit.
function M.hit_box(x0: number, y0: number, x1: number, y1: number, dmg: number, dir: number): number
	local n = if Guardians.hit_box(x0,y0,x1,y1,dmg) then 1 else 0
	for _, m in mobs do
		if not m.dead and Body.overlaps(m.body, x0, y0, x1, y1) then
			m.hp -= dmg
			if m.raid and dmg > 0 then m.raid.stun = 0.34 end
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
			world.set(m.wing, paper(LOOK.wing_tell))
		end
	elseif m.state == "tell" then
		b.vx = 0
		m.t -= dt
		if m.t <= 0 then
			m.state = "leap"
			m.t = 0.9
			b.vx = m.face * d.leap[1]
			b.vy = d.leap[2]
			world.set(m.wing, paper(LOOK.wing))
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
		if m.told then world.set(m.wing, paper(LOOK.wing)) m.told = false end
	else
		m.told = true
	end
	b.vy -= 32 * dt
	b.vx *= if b.grounded and m.state == "leap" then 0.85 else 1
	Body.move(b, dt, { monster = true })
	local shake = if m.state == "tell" then math.sin(game.time() * 70) * 0.06 else 0
	local squash = if m.state == "leap" then 0.1 else 0
	world.place(m.ent, v(b.x + shake, b.y + 0.24 + squash, 0), if m.face > 0 then 0 else math.pi)
	world.place(m.eye, v(b.x + m.face * 0.38 + shake, b.y + 0.38 + squash, 0.32), 0)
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
	local yaw = m.face * 1.2
	humans.set(m.human, { pos = v(b.x, b.y, -0.05), yaw = yaw, pose = pose, t = t, coil = coil })
	local head, chest = humans.joint(m.human, "head"), humans.joint(m.human, "chest")
	if head and chest then
		local forward = v(math.sin(yaw), 0, math.cos(yaw))
		world.place(m.mask, head + forward * 0.035 + v(0, 0.04, 0), yaw)
		world.place(m.mantle, chest - v(0, 0.13, 0), yaw)
	end
	local hips = humans.joint(m.human, "hips")
	if hips then Limbs.show(m.limbs, m.human, hips, yaw) end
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
	-- Layered kraft plates, pointed root folds and a stamped vermilion core.
	local hidden = v(x, y - 4, 0)
	for i = 1, 9 do
		local id = cut(LOOK.root, hidden, v(1.65, 0.58, 1.4), v(1.16, 0, 0), "boss")
		cut(LOOK.bark, v(0, 0.30, 0), v(1.43, 0.10, 1.16), v(0, i * 0.66, 0.10), "boss", id)
		table.insert(b.parts, id)
	end
	for i = 1, 6 do
		local id = cut(LOOK.root_tip, hidden, v(0.56, 0.27, 2.64), v(1.42, 0, 0), "boss")
		table.insert(b.parts, id)
	end
	b.core = cut(LOOK.core, hidden, v(1.4, 0.22, 1.4), v(1.47, 0, 0), "boss")
	cut(LOOK.core_fold, v(0, 0.13, 0), v(0.89, 0.075, 1.04), v(0, 0.18, 0.16), "boss", b.core)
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
						PaperFX.scatter(v(sx, sy + 0.5, 0), "kraft", 14, 7, 0.25)
						local id = cut(LOOK.root_tip, v(sx, sy + d.spike.height / 2 - 0.3, 0), v(0.85, 0.29, d.spike.height), v(math.pi / 2, 0, 0), "spike")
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
			PaperFX.ring(v(b.x, b.y + 0.1, 0), d.slam.radius, 0.4)
			PaperFX.scatter(v(b.x, b.y + 0.3, 0), "kraft", 24, 9, 0.3)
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
		world.set(b.core, paper(if telling then LOOK.core_tell else LOOK.core))
		b.telling = telling
	end
	if b.hp <= 0 then
		b.dead = true
		PaperFX.blast(v(b.x, b.y + 1.5, 0), 3.0)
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
		if not m.raid then
			if m.kind == "mite" then tick_mite(m, dt, keepers) else tick_hollowed(m, dt, keepers, night) end
		end
		m.flash = max(0, (m.flash or 0) - dt)
		-- Fire and magma burn monsters too.
		if bit32.band(Body.flags(m.body), Body.HURT) ~= 0 then
			m.hp -= 30 * dt
			m.flash = 0.1
		end
		-- Too far from everyone: gone.
		local _, dist = nearest(keepers, m.body.x, m.body.y)
		if m.hp <= 0 then
			PaperFX.scatter(v(m.body.x, m.body.y + 0.5, 0), if m.kind == "mite" then "kraft" else "ash", 14, 5, 0.18)
			sound.play("hit", { at = v(m.body.x, m.body.y, 0), pitch = 0.8 })
			m.killed = true
			M.remove(m)
		elseif (not m.raid and dist > 70) or m.body.y < 0 then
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
