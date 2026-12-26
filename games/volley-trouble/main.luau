-- Volley Trouble: beach volleyball on one screen, one against one up to two
-- against two, with a rotating set of thirteen silly rules. Jump into the
-- ball, smash it, make it land on their side. The rules are sim.module.luau
-- (the LÖVE version's, 1:1); this file seats the players, reads the pads and
-- draws the court.

local S = require("sim")
local face = require("kit/face")

local V = vector.create
local PI = math.pi
local CORAL, MINT, GOLD, CREAM, INK = "#ff664f", "#5ceab8", "#ffcc59", "#f5f2d9", "#0e1622"
local TEAM = { CORAL, MINT }

local OPTIONS = {
	{ id = "arena", label = "Court (next match)", values = { "beach", "scaffolding", "elevator", "lava" }, default = "beach" },
	{ id = "bomb", label = "Exploding ball (next match)", values = { "off", "on" }, default = "off" },
	{ id = "variety", label = "Rotating rules (next match)", values = { "on", "off" }, default = "on" },
	{ id = "target", label = "Points to win (next match)", values = { 3, 5, 7, 10, 15, 21 }, default = 10 },
}
local SETTINGS = {
	{ key = "arena", label = "Court (next match)", kind = "choice", default = "beach", options = { "beach", "scaffolding", "elevator", "lava" } },
	{ key = "bomb", label = "Exploding ball (next match)", kind = "toggle", default = false },
	{ key = "variety", label = "Rotating rules (next match)", kind = "toggle", default = true },
	{ key = "target", label = "Points to win (next match)", kind = "number", default = 10, min = 1, max = 21 },
}

local function setting(key: string, default: any): any
	local s = game.setting(key)
	if s ~= nil then return s end
	local o: any = game.option(key)
	if o == nil then return default end
	if o == "on" then return true end
	if o == "off" then return false end
	return o
end

-- Court units (y down) to metres, the floor at height 0.
local function wx(x: number): number return (x - 640) / 100 end
local function wy(y: number): number return (S.floor - y) / 100 end
local function wp(x: number, y: number, z: number?): vector return V(wx(x), wy(y), z or 0) end

-- ---------------------------------------------------------------------------
-- The scene: built once per match, moved and shown every tick.

local ids = {} -- entity ids by name; rebuilt with the scene

local function box(pos: vector, size: vector, color: any, opts: any?): number
	local o: any = opts or {}
	o.pos, o.size, o.color = pos, size, color
	o.solid = false
	o.tag = o.tag or "scene"
	return world.spawn("cube", o)
end

local function ball_shape(pos: vector, size: any, color: any, opts: any?): number
	local o: any = opts or {}
	o.pos, o.size, o.color = pos, size, color
	o.solid = false
	o.tag = o.tag or "scene"
	return world.spawn("sphere", o)
end

local function ring(sides: number, radius: number, width: number)
	local pts, edges = {}, {}
	for i = 0, sides - 1 do
		local a = i / sides * PI * 2
		table.insert(pts, V(math.cos(a) * radius, math.sin(a) * radius, 0))
		table.insert(edges, i + 1)
		table.insert(edges, (i + 1) % sides + 1)
	end
	return { points = pts, edges = edges, width = width, solid = false, tag = "scene" }
end

local function wire(pos: vector, spec: any, color: any, emissive: number): number
	spec.pos, spec.color, spec.emissive = pos, color, emissive
	return world.spawn("wire", spec)
end

local function build_backdrop(lava: boolean)
	-- The sea and the sand behind the court, and a setting sun.
	box(V(0, -1.3, -14), V(90, 2.4, 0.5), if lava then "#2a1b28" else "#17505c", { roughness = 0.3 })
	for i = 1, 9 do
		box(V(math.sin(i * 2.1) * 4, -0.15 - i * 0.02, -13.6), V(26, 0.03, 0.05), if lava then CORAL else MINT, { emissive = 0.004 })
	end
	ball_shape(V(5.2, 2.2, -13), 3.2, if lava then "#ff8a70" else "#ffce6b", { emissive = 0.05 })
	for i = -7, 7 do
		local h = 1.2 + ((i * 37) % 11) * 0.22
		ball_shape(V(i * 3.1, -0.6, -11 - (i % 3)), V(4.6, h * 2, 1.5), if lava then "#553049" else "#35606c", { roughness = 0.95 })
	end
	-- The court floor, and each team's scoring line.
	box(V(0, -0.8, -0.4), V(13, 1.6, 2.4), if lava then "#5a3a40" else "#d9ad74", { roughness = 0.95 })
	box(V(-3.08, 0.012, 0.82), V(6.08, 0.05, 0.14), CORAL, { emissive = 0.012 })
	box(V(3.08, 0.012, 0.82), V(6.08, 0.05, 0.14), MINT, { emissive = 0.012 })
	for _, s in { -1, 1 } do
		box(V(s * 6.3, 1.4, -0.4), V(0.14, 2.8, 0.14), "#33465a", { metal = 0.5 })
	end
end

local function build_net()
	ids.post = box(V(0, 1, -0.05), V(0.1, 2, 0.1), "#d8d4bf", {})
	ids.mesh = {}
	for i = 1, 15 do
		table.insert(ids.mesh, box(V(0, i * 0.14, 0), V(0.16, 0.02, 0.6), CREAM, { emissive = 0.003 }))
	end
	ids.rail = box(V(0, 2.16, 0), V(0.18, 0.08, 0.8), CREAM, { emissive = 0.01 })
	ids.knob = ball_shape(V(0, 2.2, 0), 0.14, GOLD, { emissive = 0.03 })
	ids.arrows = {}
	for _, s in { -1, 1 } do
		table.insert(ids.arrows, wire(V(s * 0.3, 1.8, 0.2), { points = { V(-0.1, 0, 0), V(0, 0.14, 0), V(0.1, 0, 0) }, edges = { 1, 2, 2, 3 }, width = 0.05, solid = false, tag = "scene" }, GOLD, 0.03))
	end
end

local function build_extras()
	ids.platforms = {}
	for i = 1, 4 do
		table.insert(ids.platforms, {
			top = box(V(0, -20, 0), V(1, 0.16, 0.8), GOLD, { roughness = 0.45, visible = false }),
			leg = box(V(0, -20, -0.2), V(0.06, 1, 0.06), "#53697a", { visible = false }),
		})
	end
	ids.lava = {}
	for _, patch in S.lavaPatches do
		local flames = {}
		table.insert(ids.lava, { base = box(V(wx(patch.x + patch.w / 2), 0.02, 0.1), V(patch.w / 100, 0.08, 1.2), "#4d1c22", { visible = false }), flames = flames })
		for j = 0, 9 do
			table.insert(flames, box(V(wx(patch.x + 5 + j * patch.w / 10), 0.1, 0.3), V(0.08, 0.2, 0.2), if j % 2 == 0 then GOLD else CORAL, { emissive = 0.05, visible = false }))
		end
	end
	ids.bumpers = {}
	for i, q in S.bumpers do
		local c = if i % 2 == 0 then MINT else CORAL
		table.insert(ids.bumpers, {
			ball = ball_shape(wp(q.x, q.y), q.r / 50, c, { roughness = 0.3, emissive = 0.01, visible = false }),
			rim = wire(wp(q.x, q.y, 0.05), ring(20, q.r / 100 + 0.08, 0.04), c, 0.03),
		})
	end
	ids.ice = box(V(0, 0.03, 0.2), V(12.4, 0.05, 1.3), "#b8ebff", { roughness = 0.05, metal = 0.2, emissive = 0.004, visible = false })
	ids.springs = {}
	for i = 0, 32 do
		table.insert(ids.springs, wire(V(wx(62 + i * 36), 0.08, 0.6), { points = { V(-0.18, -0.06, 0), V(0, 0.06, 0), V(0.18, -0.06, 0) }, edges = { 1, 2, 2, 3 }, width = 0.04, solid = false, tag = "scene" }, GOLD, 0.02))
	end
	ids.streaks = {}
	for i = 1, 26 do
		table.insert(ids.streaks, box(V(0, -20, -0.5), V(0.7, 0.02, 0.02), CREAM, { emissive = 0.006, visible = false }))
	end
end

local function build_balls()
	ids.balls = {}
	for i = 1, 2 do
		local b: any = {}
		b.body = ball_shape(V(0, -20, 0), 0.4, CREAM, { roughness = 0.35, visible = false })
		b.stripe = wire(V(0, -20, 0), ring(16, 0.14, 0.045), CORAL, 0.008)
		b.seam = wire(V(0, -20, 0), { points = { V(-0.1, -0.14, 0), V(0.02, 0, 0), V(0.07, 0.16, 0) }, edges = { 1, 2, 2, 3 }, width = 0.045, solid = false, tag = "scene" }, "#2e8084", 0.008)
		b.fuse = wire(V(0, -20, 0), ring(24, 0.27, 0.03), GOLD, 0.04)
		b.shadow = box(V(0, -20, 0), V(0.4, 0.01, 0.4), "#14181f", { visible = false })
		table.insert(ids.balls, b)
	end
end

local function player_color(p: any): any
	local who = p.id and players.get(p.id)
	return if who then who.color else TEAM[p.team]
end

local function build_players(g: any)
	ids.players = {}
	for i, p in g.players do
		local c = player_color(p)
		local parts: any = {}
		parts.body = ball_shape(V(0, -20, -0.12), 0.54, c, { roughness = 0.5 })
		parts.head = world.mesh({ face.disc(i, 0.6) }, { pos = V(0, -20, 0.22), rot = V(0, PI, 0), tag = "scene", solid = false })
		parts.feet = {}
		for k = 1, 2 do
			table.insert(parts.feet, box(V(0, -20, 0.1), V(0.15, 0.1, 0.3), c, { roughness = 0.6 }))
		end
		parts.shadow = box(V(0, -20, 0), V(0.55, 0.012, 0.4), "#14181f", {})
		parts.aim = wire(V(0, -20, 0.3), { points = { V(0.4, 0, 0), V(0.75, 0, 0), V(0.64, 0.08, 0), V(0.64, -0.08, 0) }, edges = { 1, 2, 2, 3, 2, 4 }, width = 0.04, solid = false, tag = "scene" }, GOLD, 0.03)
		parts.cool = wire(V(0, -20, 0.3), ring(24, 0.4, 0.025), c, 0.015)
		players.show_face(i, p.id or c)
		table.insert(ids.players, parts)
	end
end

local function build_scene()
	for _, id in world.find("scene") do
		world.remove(id)
	end
	local g = state.g
	ids = {}
	build_backdrop(S.lava(g))
	build_net()
	build_extras()
	build_balls()
	build_players(g)
	light.set({ fog_density = 0 })
	post.set({ bloom = 0.45, bloom_radius = 3, bloom_threshold = 0.6, saturation = 1.12, contrast = 1.05, vignette = 0.3 })
	state.cam_aspect = nil
end

-- The whole court, whatever the screen's shape.
local function fit_camera()
	local w, h = hud.size()
	local aspect = if h > 0 then w / h else 16 / 9
	if state.cam_aspect == aspect then return end
	state.cam_aspect = aspect
	local t = math.tan(math.rad(15))
	local dist = math.max(3.1 / t, 6.45 / (t * aspect))
	camera.set(1, { pos = V(0, 2.9, dist), target = V(0, 2.75, 0), fov = 30 })
end

-- ---------------------------------------------------------------------------
-- Matches and seats

-- The first half of the couch plays on the left. Sim slots 1 and 3 are the
-- left team (front, back), 2 and 4 the right one.
local function seats()
	local list = {}
	for i, pl in players.by_couch() do
		if i > 4 then break end
		table.insert(list, pl)
	end
	local left = math.ceil(#list / 2)
	local out = {}
	for i, pl in list do
		local team = if i <= left then 1 else 2
		local slot = if team == 1 then i * 2 - 1 else (i - left) * 2
		table.insert(out, { slot = slot, team = team, name = pl.name, bot = pl.bot, id = pl.id })
	end
	table.sort(out, function(a, b) return a.slot < b.slot end)
	return out
end

local function new_match()
	local list = seats()
	local g = S.new({
		seats = list,
		arena = setting("arena", "beach"),
		bomb = setting("bomb", false),
		target = tonumber(setting("target", 10)) or 10,
		variety = setting("variety", true),
		seed = random.int(1, 2000000000),
	})
	for i, p in g.players do
		p.id = list[i].id
	end
	state.g = g
	state.finished = false
	state.over_clock = 0
	state.toast, state.toast_life = "", 0
	state.bumped = {}
	build_scene()
end

local function init()
	-- Every look that first shows mid-match: bursts, the ball in its moods.
	for _, c in { CORAL, MINT, GOLD } do
		world.warm("cube", { color = c, emissive = 0.06 })
	end
	for _, c in { CREAM, "#2e3640" } do
		world.warm("sphere", { color = c, roughness = 0.35 })
		world.warm("sphere", { color = c, roughness = 0.35, coverage = 0.5 })
	end
	new_match()
end

local function controls(i: any): any
	if not i then return {} end
	local x = i.move_x
	if i.held.left then x = -1 elseif i.held.right then x = 1 end
	local jump = i.held.south or i.held.left_shoulder
	local smash = i.held.west or i.held.right_shoulder or i.held.right_trigger
	-- The sim aims in court units: y down.
	local ax, ay = i.aim_x, -i.aim_y
	if smash and ax == 0 and ay == 0 then
		ax, ay = x, -i.move_y
		if i.held.up then ay = -1 elseif i.held.down then ay = 1 end
	end
	return { move = x, jump = jump, smash = smash, aimX = ax, aimY = ay }
end

local BIG = { explode = true, defeat = true, lava = true, point = true, win = true, smash = true }
local RUMBLE = { smash = { 0.35, 0.1 }, defeat = { 0.7, 0.35 }, explode = { 0.6, 0.3 } }

local function events()
	local g = state.g
	for _, e in g.events do
		local at = wp(e.x, e.y, 0.2)
		local name = if e.kind == "defeat" then "explode" else e.kind
		if e.kind == "bump" then state.bumped[tostring(e.x)] = g.time end
		if name ~= "lava_save" then sound.play(name) else sound.play("lava") end
		local color = if e.extra == 1 then CORAL elseif e.extra == 2 then MINT else GOLD
		fx.burst(at, { color = color, count = if BIG[e.kind] then 30 else 8, speed = if BIG[e.kind] then 3.6 else 1.6, life = 0.6, size = 0.09, gravity = 3.4 })
		if e.kind == "spike" or e.kind == "smash" or e.kind == "explode" then
			fx.ring(at, { color = if e.kind == "explode" then CORAL else GOLD, radius = if e.kind == "explode" then 2.2 else 1.2, life = 0.5, width = 0.06 })
		end
		if e.kind == "spike" then state.toast, state.toast_life = "POWER HIT!", 0.7 end
		if e.kind == "explode" then state.toast, state.toast_life = "BOOM!", 0.8 end
		local r = RUMBLE[e.kind]
		if r then
			for _, p in g.players do
				if not p.bot and p.team == e.extra then players.rumble(p.id, r[1], r[2]) end
			end
		end
	end
	g.events = {}
end

-- ---------------------------------------------------------------------------
-- Showing the state

local function show_court(g: any)
	local t = g.time
	local net = S.netTop(g)
	local top = wy(net)
	world.set(ids.post, { pos = V(0, top / 2, -0.05), size = V(0.1, top, 0.1) })
	world.set(ids.rail, { pos = V(0, top, 0) })
	world.set(ids.knob, { pos = V(0, top + 0.1, 0) })
	for i, id in ids.mesh do
		local y = i * 0.14
		world.set(id, { pos = V(0, y, 0), visible = y < top - 0.05 })
	end
	local up = if math.cos(t * 1.5) < 0 then 1 else -1
	for i, id in ids.arrows do
		local s = if i == 1 then -1 else 1
		world.set(id, { pos = V(s * 0.3, top - 0.3, 0.2), rot = V(0, 0, if up > 0 then 0 else PI), visible = g.rule == "net" })
	end
	local platforms = S.platforms(g)
	for i, v in ids.platforms do
		local r = platforms[i]
		if r then
			local cx, ty = wx(r.x + r.w / 2), wy(r.y)
			world.set(v.top, { pos = V(cx, ty - r.h / 200, 0), size = V(r.w / 100, r.h / 100, 0.8), visible = true })
			world.set(v.leg, { pos = V(cx, ty / 2, -0.3), size = V(0.07, math.max(0.05, ty), 0.07), visible = true })
		else
			world.set(v.top, { visible = false })
			world.set(v.leg, { visible = false })
		end
	end
	local lava = S.lava(g)
	for _, v in ids.lava do
		world.set(v.base, { visible = lava })
		for j, id in v.flames do
			local h = 0.14 + math.sin(t * 6 + j * 2) * 0.08
			local p = world.get(id).pos
			world.set(id, { pos = V(p.x, h / 2, p.z), size = V(0.08, h, 0.2), visible = lava })
		end
	end
	for i, v in ids.bumpers do
		local q = S.bumpers[i]
		local on = g.rule == "pinball"
		local hit = state.bumped[tostring(q.x)]
		local glow = if hit then math.max(0, 1 - (t - hit) * 5) else 0
		world.set(v.ball, { visible = on, emissive = 0.01 + glow * 0.08 })
		world.set(v.rim, { visible = on, size = 1 + glow * 0.3 })
	end
	world.set(ids.ice, { visible = g.rule == "ice" })
	for i, id in ids.springs do
		world.set(id, { visible = g.rule == "bounce", size = 1 + math.sin(t * 9 + i) * 0.15 })
	end
	local drift = -math.cos(t * 0.9) / 0.9 * 700
	local push = S.wind(g) / 430
	for i, id in ids.streaks do
		local x = 32 + (i * 197 + drift * (0.7 + i % 4 * 0.15)) % 1216
		local y = 185 + (i * 83) % 440
		world.set(id, { pos = wp(x, y, -0.5), size = V(math.max(0.05, math.abs(push) * 0.7), 0.02, 0.02), visible = g.rule == "wind" })
	end
end

local function show_ball(g: any, v: any, b: any?)
	local ghost = b and b.ghost > 0
	local seen = if b then S.visible(g, b) else 0
	local shown = b ~= nil and not ghost and seen > 0.02
	local r = if b then b.r / 100 else 0.2
	local at = if b then wp(b.x, b.y) else V(0, -20, 0)
	world.set(v.body, { pos = at, size = r * 2, color = if g.bomb then "#2e3640" else CREAM, coverage = if seen < 1 then seen else false, visible = shown })
	local decor = shown and seen >= 1
	local front = at + V(0, 0, r * 0.92)
	world.set(v.stripe, { pos = front, rot = V(0, 0, -(b and b.angle or 0)), size = r / 0.2, visible = decor })
	world.set(v.seam, { pos = front, rot = V(0, 0, -(b and b.angle or 0)), size = r / 0.2, visible = decor })
	if b and ghost then
		-- The exploded ball reforms overhead.
		world.set(v.fuse, { pos = wp(b.x, 220, 0.1), size = 1 + math.sin(g.time * 15) * 0.15, color = GOLD, visible = true })
	elseif b and g.bomb and shown then
		local hot = b.fuse < 2
		local s = math.max(1, r / 0.2) * (0.4 + 0.6 * math.max(0, b.fuse / 6.5)) * (if hot then 1 + math.sin(g.time * 25) * 0.12 else 1)
		world.set(v.fuse, { pos = front, size = s, color = if hot then CORAL else GOLD, visible = true })
	else
		world.set(v.fuse, { visible = false })
	end
	local h = if b then wy(b.y) else 0
	world.set(v.shadow, { pos = V(at.x, 0.015, 0.1), size = V(r * 2 * math.max(0.35, 1 - h * 0.14), 0.01, r * 1.6), visible = shown })
end

local function show_player(g: any, v: any, p: any)
	local alive = not p.defeated
	local out = p.out > 0
	local x, y = wx(p.x), wy(p.y)
	local stretch = math.clamp(-p.vy / 2600, -0.13, 0.17)
	local shown = alive and not out
	world.set(v.body, { pos = V(x, y, -0.12), size = V(0.54 * (1 - stretch), 0.54 * (1 + stretch), 0.4), visible = shown })
	world.set(v.head, { pos = V(x, y + 0.03, 0.22), visible = shown })
	for k, id in v.feet do
		local s = if k == 1 then -1 else 1
		local swing = if p.grounded then math.sin(g.time * 14 + k * PI) * math.min(0.06, math.abs(p.vx) / 6000) else 0
		world.set(id, { pos = V(x + s * 0.14 + swing, y - 0.3 * (1 + stretch), 0.25), visible = shown })
	end
	world.set(v.shadow, { pos = V(x, 0.02, 0.1), size = V(math.max(0.2, 0.55 - y * 0.07), 0.012, 0.4), visible = shown })
	local aiming = shown and (p.aimDisplay or 0) > 0
	world.set(v.aim, { pos = V(x, y, 0.35), rot = V(0, 0, math.atan2(-p.aimY, p.aimX)), size = if (p.swing or 0) > 0 then 1.2 else 1, visible = aiming })
	local cd = p.smashCooldown or 0
	world.set(v.cool, { pos = V(x, y, 0.3), size = 1 - 0.3 * (1 - cd / 0.85), visible = shown and cd > 0 })
end

local function show()
	local g = state.g
	show_court(g)
	for i, v in ids.balls do
		show_ball(g, v, g.balls[i])
	end
	for i, v in ids.players do
		local p = g.players[i]
		if p then show_player(g, v, p) end
	end
	local list = {}
	for _, b in g.balls do
		if b.ghost <= 0 then
			table.insert(list, { pos = wp(b.x, b.y, 0.8), color = if g.bomb then CORAL else "#fff2cc", intensity = 25, range = 3 })
		end
	end
	if S.lava(g) then
		for _, patch in S.lavaPatches do
			table.insert(list, { pos = V(wx(patch.x + patch.w / 2), 0.5, 0.6), color = CORAL, intensity = 90, range = 3 })
		end
	end
	lights.set(list)
end

local function tick(dt: number, input: any)
	fit_camera()
	local g = state.g
	-- The LÖVE game stepped at 120 Hz: two half steps keep its feel.
	for _ = 1, 2 do
		if g.phase == "finished" then break end
		local by_slot = {}
		for _, p in g.players do
			if not p.bot then by_slot[p.slot] = controls(input[p.id]) end
		end
		S.step(g, by_slot, dt / 2)
		events()
	end
	state.toast_life = math.max(0, state.toast_life - dt)
	if g.winner and not state.finished then
		state.finished = true
		local names = {}
		for _, p in g.players do
			if p.team == g.winner then table.insert(names, (players.get(p.id) or { name = "?" }).name) end
		end
		game.log(table.concat(names, " + ") .. " won " .. g.score[g.winner] .. " to " .. g.score[3 - g.winner])
		game.finish()
	end
	if g.phase == "finished" then
		state.over_clock += dt
		if state.over_clock > 1 then
			for _, p in g.players do
				local i = not p.bot and input[p.id]
				if i and i.pressed.south then
					new_match()
					return
				end
			end
		end
		if state.over_clock > 8 then
			new_match()
			return
		end
	end
	show()
end

local function draw()
	local g = state.g
	local w, h = hud.size()
	local u = hud.unit()
	local function text(s: any, y: number, size: number, color: any)
		hud.text(s, 0, y * u, { size = size * u, color = color, align = "center", width = w, outline = math.max(1, 2 * u), font = "title" })
	end
	-- Only match state over the court: score and a brief serve countdown.
	for team = 1, 2 do
		hud.text(tostring(g.score[team]), w / 2 + (if team == 1 then -150 else 50) * u, 24 * u, { size = 58 * u, color = TEAM[team], align = "center", width = 100 * u, outline = 3 * u, font = "title" })
	end
	if g.phase == "serve" then
		local rule = g.rule or "classic"
		text(S.ruleNames[rule], 96, 34, GOLD)
		text(S.ruleHints[rule], 140, 20, CREAM)
		text(math.ceil(g.timer), 172, 40, TEAM[g.serveTeam])
	elseif g.phase ~= "finished" and (g.rule or "classic") ~= "classic" then
		text(S.ruleNames[g.rule], 96, 18, "#a9c0c9")
	end
	if state.toast_life > 0 then text(state.toast, 220, 32, GOLD) end
	if g.phase == "finished" then
		hud.box(0, 0, w, h, "#0e162288")
		local names = {}
		for _, p in g.players do
			if p.team == g.winner then table.insert(names, (players.get(p.id) or { name = "?" }).name) end
		end
		text(table.concat(names, " + "), 230, 62, CREAM)
		text(if #names == 1 then "WINS!" else "WIN!", 310, 36, GOLD)
		text(g.score[1] .. "  :  " .. g.score[2], 370, 100, TEAM[g.winner])
	end
end

-- Someone joins mid-match: a person takes over a bot's place, else start over.
local function player_joined(pl: any)
	if pl.bot then return end
	for i, p in state.g.players do
		if p.bot then
			p.id, p.bot, p.name = pl.id, false, pl.name
			players.show_face(i, pl.id)
			build_scene()
			return
		end
	end
	if #state.g.players < 4 then new_match() end
end

-- Someone leaves: a bot plays their place on.
local function player_left(pl: any)
	for _, p in state.g.players do
		if p.id == pl.id then p.bot = true end
	end
end

return {
	init = init,
	reload = build_scene,
	tick = tick,
	draw = draw,
	options = OPTIONS,
	settings = SETTINGS,
	controls = { { "move", "Move" }, { "A", "Jump" }, { "X", "Smash" } },
	player_joined = player_joined,
	player_left = player_left,
	players_changed = build_scene,
}
