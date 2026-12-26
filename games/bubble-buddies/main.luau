-- Bubble Buddies: two to four people against the bubbles. Shoot a rope
-- straight up, big bubbles split in two, the smallest pop away; clear twenty
-- waves together on shared hearts. The rules are sim.module.luau (the LÖVE
-- version's, 1:1). The world draws the night, the bubbles, ropes and
-- players; the HUD draws the icons. No words on screen.

local B = require("sim")
local face = require("kit/face")

local V = vector.create
local PI = math.pi
local INK, MINT, GOLD, CORAL, ICE = "#f2f5e6", "#5ce6ba", "#ffcf66", "#f7707d", "#99e0ff"
local SIZES = { "#5edca8", "#57c9e8", "#b880e8", "#ff9e52" }
local SLOTS = { "#ff945c", "#5ce6ba", "#ffcf66", "#9c87ff" }
local ICON = { multi = GOLD, ghost = ICE, rapid = "#ff945c", speed = MINT, shield = "#73b3ff", freeze = ICE, dynamite = CORAL, heart = CORAL }
local MAX = 4

local OPTIONS = {
	{ id = "hearts", label = "Team hearts (next round)", values = { 3, 6, 9, 12 }, default = 6 },
	{ id = "waves", label = "Waves to clear (next round)", values = { 5, 10, 20, 30, 40 }, default = 20 },
	{ id = "seconds", label = "Seconds per wave (next round)", values = { 50, 80, 110, 150 }, default = 80 },
	{ id = "powerups", label = "Power-ups", values = { "on", "off" }, default = "on" },
}
local SETTINGS = {
	{ key = "hearts", label = "Team hearts (next round)", kind = "number", default = 6, min = 2, max = 12 },
	{ key = "waves", label = "Waves to clear (next round)", kind = "number", default = 20, min = 1, max = 40 },
	{ key = "wave_seconds", label = "Seconds per wave (next round)", kind = "number", default = 80, min = 30, max = 150 },
	{ key = "powerups", label = "Power-ups", kind = "toggle", default = true },
}

local function number(key: string, option: string, default: number): number
	local s = game.setting(key)
	return if type(s) == "number" then s else tonumber(game.option(option) or "") or default
end

local function powerups(): boolean
	local s = game.setting("powerups")
	if type(s) == "boolean" then return s end
	return game.option("powerups") ~= "off"
end

-- The arena is as wide as the screen, 8 m (800 units) high; the floor at 0.
local function wx(x: number): number return (x - state.g.width / 2) / 100 end
local function wy(y: number): number return (B.floor - y) / 100 end
local function wp(x: number, y: number, z: number?): vector return V(wx(x), wy(y), z or 0) end

-- ---------------------------------------------------------------------------
-- The scene

local ids = {}

local function box(pos: vector, size: vector, color: any, opts: any?): number
	local o: any = opts or {}
	o.pos, o.size, o.color = pos, size, color
	o.solid = false
	o.tag = o.tag or "scene"
	return world.spawn("cube", o)
end

local function ball(pos: vector, size: any, color: any, opts: any?): number
	local o: any = opts or {}
	o.pos, o.size, o.color = pos, size, color
	o.solid = false
	o.tag = o.tag or "scene"
	return world.spawn("sphere", o)
end

local function ring(sides: number, radius: number, width: number, color: any, emissive: number): number
	local pts, edges = {}, {}
	for i = 0, sides - 1 do
		local a = i / sides * PI * 2
		table.insert(pts, V(math.cos(a) * radius, math.sin(a) * radius, 0))
		table.insert(edges, i + 1)
		table.insert(edges, (i + 1) % sides + 1)
	end
	return world.spawn("wire", { points = pts, edges = edges, width = width, pos = V(0, -30, 0), color = color, emissive = emissive, solid = false, tag = "scene" })
end

local function player_color(p: any): any
	local who = p.id and players.get(p.id)
	return if who then who.color else SLOTS[(p.slot - 1) % 4 + 1]
end

local function build_backdrop()
	-- A big moon, three rows of hills darker towards the front, stars.
	ball(V(4.6, 5.9, -9), 1.4, "#f7e8ea", { emissive = 0.035 })
	for i = 1, 60 do
		local x = ((i * 211) % 1500) / 75 - 10
		local y = 8.6 - ((i * 97) % 430) / 90
		box(V(x, y, -11), V(0.035, 0.035, 0.02), INK, { emissive = 0.02 + (i % 3) * 0.015 })
	end
	local hills = { "#3d2a5c", "#2a2150", "#1a1d42" }
	for k = 1, 3 do
		for i = -6, 6 do
			local h = 2.6 - k * 0.55 + ((i * 29 + k * 13) % 7) * 0.14
			ball(V(i * 2.6 + k * 0.9, -0.5, -8 + k * 1.6), V(3.8, h * 2, 0.8), hills[k], { roughness = 0.95, emissive = 0.012 - k * 0.002 })
		end
	end
	box(V(0, -0.45, -0.3), V(40, 0.9, 2.2), "#14203a", { roughness = 0.9, emissive = 0.004 })
	box(V(0, -0.02, 0.7), V(40, 0.05, 0.2), MINT, { emissive = 0.015 })
	for i = 0, 130 do
		box(V(-13 + i * 0.2 + (i % 5) * 0.02, 0.05, 0.75), V(0.05, 0.08 + (i % 4) * 0.02, 0.03), MINT, { rot = V(0, 0, math.sin(i) * 0.3), emissive = 0.006 })
	end
end

local function build_players(g: any)
	ids.players = {}
	for i, p in g.players do
		local c = player_color(p)
		local v: any = {}
		v.body = ball(V(0, -30, -0.1), 0.46, c, { roughness = 0.5 })
		v.head = world.mesh({ face.disc(i, 0.54) }, { pos = V(0, -30, 0.18), rot = V(0, PI, 0), tag = "scene", solid = false })
		v.rim = ring(28, 0.3, 0.035, c, 0.02)
		v.feet = { box(V(0, -30, 0.1), V(0.16, 0.1, 0.3), c), box(V(0, -30, 0.1), V(0.16, 0.1, 0.3), c) }
		v.shield = ring(32, 0.42, 0.035, ICON.shield, 0.04)
		players.show_face(i, p.id or c)
		table.insert(ids.players, v)
	end
end

local function build_scene()
	for _, id in world.find("scene") do
		world.remove(id)
	end
	local g = state.g
	ids = { bubbles = {}, ropes = {}, ledges = {} }
	build_backdrop()
	for i = 1, 3 do
		table.insert(ids.ledges, { top = box(V(0, -30, 0), V(2.6, 0.18, 0.8), GOLD, { roughness = 0.5, visible = false }), under = box(V(0, -30, 0), V(2.5, 0.08, 0.7), "#9e614d", { visible = false }) })
	end
	build_players(g)
	light.set({ fog_density = 0, sky_lux = 1.2 })
	post.set({ bloom = 0.6, bloom_radius = 3, bloom_threshold = 0.45, saturation = 1.15, contrast = 1.05, vignette = 0.3 })
	state.cam_aspect = nil
end

-- A bubble's look at index i of the pool: made the first time it is needed.
local function bubble_look(i: number): any
	local v = ids.bubbles[i]
	if v then return v end
	v = {
		rim = ring(36, 1, 0.045, SIZES[1], 0.03),
		film = ball(V(0, -30, 0), 1, SIZES[1], { roughness = 0.1, coverage = 0.22, emissive = 0.01 }),
		glint = ball(V(0, -30, 0), 0.08, "#ffffff", { emissive = 0.05 }),
		size = 0,
	}
	ids.bubbles[i] = v
	return v
end

local function rope_look(i: number): any
	local v = ids.ropes[i]
	if v then return v end
	v = { line = box(V(0, -30, 0), V(0.04, 1, 0.04), GOLD, { emissive = 0.03 }), tip = box(V(0, -30, 0), V(0.14, 0.14, 0.04), GOLD, { rot = V(0, 0, PI / 4), emissive = 0.04 }), glow = box(V(0, -30, -0.05), V(0.24, 1, 0.02), GOLD, { coverage = 0.3, emissive = 0.02, visible = false }) }
	ids.ropes[i] = v
	return v
end

local function fit_camera()
	local w, h = hud.size()
	local aspect = if h > 0 then math.clamp(w / h, 1.2, 2.4) else 16 / 9
	B.resize(state.g, aspect * 800, 800)
	if state.cam_aspect == aspect then return end
	state.cam_aspect = aspect
	-- Exactly 8 m high at the players' plane: the floor's 52 units included.
	local dist = 4 / math.tan(math.rad(15))
	camera.set(1, { pos = V(0, 3.48, dist), target = V(0, 3.48, 0), fov = 30 })
end

-- ---------------------------------------------------------------------------
-- Rounds and seats

local function seats()
	local out = {}
	for i, pl in players.by_couch() do
		if i > MAX then break end
		table.insert(out, { slot = i, name = pl.name, bot = pl.bot, id = pl.id })
	end
	return out
end

local function new_round()
	local list = seats()
	local width = if state.g then state.g.width else 1280
	local g = B.new(list, {
		hearts = number("hearts", "hearts", 6),
		waves = number("waves", "waves", 20),
		wave_seconds = number("wave_seconds", "seconds", 80),
		powerups = powerups(),
	})
	B.resize(g, width, 800)
	for i, p in g.players do
		p.id = list[i].id
	end
	state.g = g
	state.finished = false
	state.over_clock = 0
	build_scene()
end

local function init()
	for _, c in SIZES do
		world.warm("sphere", { color = c, emissive = 0.01, roughness = 0.1, coverage = 0.22 })
		world.warm("wire", { color = c, emissive = 0.03 })
		world.warm("cube", { color = c, emissive = 0.06 })
	end
	-- The freeze pickup turns every bubble ice blue.
	world.warm("sphere", { color = ICE, emissive = 0.01, roughness = 0.1, coverage = 0.22 })
	world.warm("wire", { color = ICE, emissive = 0.03 })
	new_round()
end

local function controls(i: any): any
	if not i then return {} end
	local x = i.move_x
	if i.held.left then x = -1 elseif i.held.right then x = 1 end
	return { move = if x < -0.35 then -1 elseif x > 0.35 then 1 else 0, fire = i.held.south }
end

local SOUND = { fire = "fire", pop = "hit", pickup = "pickup", hit = "shield", hurt = "hurt", clear = "point" }

local function events()
	local g = state.g
	for _, e in g.events do
		if SOUND[e] then sound.play(SOUND[e]) end
		if e == "hurt" then
			for _, p in g.players do
				if not p.bot and p.out > 1.1 then players.rumble(p.id, 0.8, 0.3) end
			end
		end
	end
	g.events = {}
end

-- ---------------------------------------------------------------------------
-- Showing the state

local function show()
	local g = state.g
	for i = 1, math.max(#g.bubbles, #ids.bubbles) do
		local b = g.bubbles[i]
		if b then
			local v = bubble_look(i)
			local r = b.r / 100
			local c = if g.freeze > 0 then ICE else SIZES[b.size]
			local wob = if g.freeze > 0 then 0 else math.sin(b.x * 0.02 + b.y * 0.013) * 0.035
			local at = wp(b.x, b.y)
			local key = c .. b.size
			if v.key ~= key then
				v.key = key
				world.set(v.rim, { color = c, visible = true })
				world.set(v.film, { color = c, visible = true })
				world.set(v.glint, { visible = true })
			end
			world.set(v.rim, { pos = at + V(0, 0, 0.02), size = V(r * (1 + wob), r * (1 - wob), r), visible = true })
			world.set(v.film, { pos = at, size = V(r * 2, r * 2, r * 0.6), visible = true })
			world.set(v.glint, { pos = at + V(-r * 0.4, r * 0.45, r * 0.35), size = 0.05 + r * 0.14, visible = true })
		else
			local v = ids.bubbles[i]
			if v and v.key then
				v.key = nil
				world.set(v.rim, { visible = false })
				world.set(v.film, { visible = false })
				world.set(v.glint, { visible = false })
			end
		end
	end
	local colors = {}
	for _, p in g.players do colors[p.slot] = player_color(p) end
	local ropes = {}
	for _, r in g.ropes do table.insert(ropes, { r, 1 }) end
	for _, r in g.spent do table.insert(ropes, { r, 1 - r.t / B.SPENT }) end
	for i = 1, math.max(#ropes, #ids.ropes) do
		local item = ropes[i]
		if item then
			local r, thin = item[1], item[2]
			local v = rope_look(i)
			local c = colors[r.slot] or GOLD
			local top = wy(r.y)
			world.set(v.line, { pos = V(wx(r.x), top / 2, 0), size = V(0.015 + 0.03 * thin, math.max(0.02, top), 0.03), color = c, visible = true })
			world.set(v.tip, { pos = V(wx(r.x), top, 0), size = 0.14 * thin + 0.001, color = c, visible = true })
			world.set(v.glow, { pos = V(wx(r.x), top / 2, -0.05), size = V(0.24 * thin + 0.001, math.max(0.02, top), 0.02), color = c, visible = r.ghost == true })
		else
			local v = ids.ropes[i]
			if v then
				world.set(v.line, { visible = false })
				world.set(v.tip, { visible = false })
				world.set(v.glow, { visible = false })
			end
		end
	end
	local blocks = B.obstacles(g)
	for i, v in ids.ledges do
		local r = blocks[i]
		if r then
			world.set(v.top, { pos = V(wx(r.x + r.w / 2), wy(r.y) - 0.07, 0), size = V(r.w / 100, 0.14, 0.8), visible = true })
			world.set(v.under, { pos = V(wx(r.x + r.w / 2), wy(r.y) - 0.18, 0), size = V(r.w / 100 - 0.1, 0.1, 0.7), visible = true })
		else
			world.set(v.top, { visible = false })
			world.set(v.under, { visible = false })
		end
	end
	local lamps = {}
	for i, v in ids.players do
		local p = g.players[i]
		if p then
			local x, y = wx(p.x), wy(B.floor - 30)
			local out = p.out > 0
			local hop = math.abs(math.sin(g.time * 12)) * 0.03
			world.set(v.body, { pos = V(x, y, -0.1), visible = not out })
			world.set(v.head, { pos = V(x, y + 0.02 + hop, 0.18), visible = not out })
			world.set(v.rim, { pos = V(x, y + 0.02 + hop, 0.2), visible = not out })
			for k, id in v.feet do
				world.set(id, { pos = V(x + (if k == 1 then -0.14 else 0.14), 0.06, 0.1), visible = not out })
			end
			world.set(v.shield, { pos = V(x, y, 0.22), visible = p.shield == true and not out })
			table.insert(lamps, { pos = V(x + 0.15, y + 0.35, 0.9), color = "#fff4e6", intensity = 110, range = 2.2 })
		end
	end
	for _, b in g.bubbles do
		if #lamps >= 30 then break end
		table.insert(lamps, { pos = wp(b.x, b.y, 0.8), color = SIZES[b.size], intensity = 6 * b.size, range = 1.5 })
	end
	lights.set(lamps)
end

local function tick(dt: number, input: any)
	fit_camera()
	local g = state.g
	local over = g.phase == "won" or g.phase == "lost"
	if not over then
		-- Two half steps: the LÖVE game ran its sim at 120 Hz.
		for _ = 1, 2 do
			local by_slot = {}
			for _, p in g.players do
				if not p.bot then by_slot[p.slot] = controls(input[p.id]) end
			end
			B.step(g, by_slot, dt / 2)
			events()
		end
		if (g.phase == "won" or g.phase == "lost") and not state.finished then
			state.finished = true
			game.log(if g.phase == "won" then "Cleared all " .. g.wave .. " waves" else "Popped " .. g.popped .. " bubbles, reached wave " .. g.wave)
			sound.play(g.phase)
			game.finish()
		end
	else
		state.over_clock += dt
		g.time += dt
		if state.over_clock > 1 then
			for _, p in g.players do
				local i = not p.bot and input[p.id]
				if i and i.pressed.south then
					new_round()
					return
				end
			end
		end
		if state.over_clock > 8 then
			new_round()
			return
		end
	end
	show()
end

-- ---------------------------------------------------------------------------
-- The HUD: the LÖVE view's icons, drawn in the arena's units (800 high).

local K, OFF = 1, 0 -- pixels per unit, and the left edge when clamped

local function px(x: number): number return OFF + x * K end

local function alpha(color: string, a: number): any
	return color .. string.format("%02x", math.clamp(math.floor(a * 255), 0, 255))
end

local function circle(x: number, y: number, r: number, color: any)
	hud.circle(px(x), y * K, r * K, color)
end

local function rect(x: number, y: number, w: number, h: number, color: any, radius: number?)
	hud.box(px(x), y * K, w * K, h * K, color, (radius or 0) * K)
end

local function poly(points: { number }, color: any)
	local out = {}
	for i = 1, #points, 2 do
		table.insert(out, px(points[i]))
		table.insert(out, points[i + 1] * K)
	end
	hud.polygon(out, color)
end

local function outline(x: number, y: number, r: number, width: number, color: any, from: number?, to: number?)
	local a0, a1 = from or 0, to or PI * 2
	local n = math.max(2, math.ceil((a1 - a0) / (PI * 2) * 40))
	for i = 0, n - 1 do
		local a, b = a0 + (a1 - a0) * i / n, a0 + (a1 - a0) * (i + 1) / n
		local o, q = r + width / 2, r - width / 2
		poly({ x + math.cos(a) * o, y + math.sin(a) * o, x + math.cos(b) * o, y + math.sin(b) * o, x + math.cos(b) * q, y + math.sin(b) * q, x + math.cos(a) * q, y + math.sin(a) * q }, color)
	end
end

local function heart(x: number, y: number, s: number, color: any)
	local pts = {}
	for i = 0, 31 do
		local t = i / 32 * PI * 2
		table.insert(pts, x + math.sin(t) ^ 3 * s * 1.05)
		table.insert(pts, y - (13 * math.cos(t) - 5 * math.cos(2 * t) - 2 * math.cos(3 * t) - math.cos(4 * t)) / 16 * s * 1.05)
	end
	hud.polygon((function()
		local out = {}
		for i = 1, #pts, 2 do
			table.insert(out, px(pts[i]))
			table.insert(out, pts[i + 1] * K)
		end
		return out
	end)(), color)
end

local function star(x: number, y: number, r: number, color: any, turn: number)
	local pts = {}
	for i = 0, 9 do
		local a = -PI / 2 + i * PI / 5 + turn
		local d = if i % 2 == 0 then r else r * 0.52
		table.insert(pts, x + math.cos(a) * d)
		table.insert(pts, y + math.sin(a) * d)
	end
	poly(pts, color)
end

-- One small glyph per power, in a pickup or above a player.
local function glyph(kind: string, x: number, y: number, s: number, a: number)
	local c = alpha(ICON[kind], a)
	if kind == "multi" then
		for i = -1, 1 do
			rect(x + i * s * 0.42 - s * 0.07, y - s * 0.55, s * 0.14, s * 1.1, c)
			poly({ x + i * s * 0.42, y - s * 0.8, x + i * s * 0.42 - s * 0.17, y - s * 0.5, x + i * s * 0.42 + s * 0.17, y - s * 0.5 }, c)
		end
	elseif kind == "ghost" then
		rect(x - s * 0.24, y - s * 0.8, s * 0.48, s * 1.5, alpha(ICON.ghost, a * 0.5), s * 0.15)
		rect(x - s * 0.1, y - s * 0.66, s * 0.2, s * 1.22, c, s * 0.1)
	elseif kind == "rapid" then
		for i = 0, 2 do
			local yy = y - s * 0.6 + i * s * 0.45
			poly({ x - s * 0.55, yy + s * 0.35, x, yy, x + s * 0.55, yy + s * 0.35 }, c)
		end
	elseif kind == "speed" then
		for i = 0, 1 do
			local xx = x - s * 0.45 + i * s * 0.5
			poly({ xx, y - s * 0.6, xx + s * 0.5, y, xx, y + s * 0.6 }, c)
		end
	elseif kind == "shield" then
		poly({ x - s * 0.6, y - s * 0.6, x + s * 0.6, y - s * 0.6, x + s * 0.55, y + s * 0.05, x, y + s * 0.75, x - s * 0.55, y + s * 0.05 }, c)
	elseif kind == "freeze" then
		for i = 0, 2 do
			local ang = i * PI / 3
			local dx, dy = math.cos(ang) * s * 0.75, math.sin(ang) * s * 0.75
			local nx, ny = -math.sin(ang) * s * 0.1, math.cos(ang) * s * 0.1
			poly({ x - dx + nx, y - dy + ny, x + dx + nx, y + dy + ny, x + dx - nx, y + dy - ny, x - dx - nx, y - dy - ny }, c)
		end
	elseif kind == "dynamite" then
		rect(x - s * 0.3, y - s * 0.4, s * 0.6, s * 1.05, c, s * 0.1)
		star(x + s * 0.3, y - s * 0.75, s * 0.3, alpha(GOLD, a), 0)
	else
		heart(x, y - s * 0.15, s * 0.6, c)
	end
end

local function draw()
	local g = state.g
	local w, h = hud.size()
	K = h / 800
	OFF = (w - g.width * K) / 2
	local W = g.width
	-- Time bar along the top edge.
	local t = math.max(0, g.clock / B.seconds(g))
	rect(0, 0, W, 7, alpha(INK, 0.1))
	rect(0, 0, W * t, 7, alpha(if t < 0.2 then CORAL else MINT, 0.85))
	local healed = if g.healed and g.time - g.healed.at < 0.9 then g.healed else nil
	for i = 1, g.settings.hearts do
		local hx, full = 34 + (i - 1) * 34, i <= g.hearts
		if healed and healed.slot == i then
			local q = (g.time - healed.at) / 0.9
			outline(hx, 36, 12 + q * 22, 2, alpha(CORAL, (1 - q) * 0.6))
			heart(hx, 38, 11 * (1 + 0.45 * math.sin(math.min(1, q * 1.6) * PI)), CORAL)
		else
			heart(hx, 38, 11, if full then CORAL else alpha(INK, 0.16))
		end
	end
	local gap = math.min(24, (W * 0.4) / math.max(1, g.settings.waves))
	local dot = math.min(7, gap * 0.32)
	for i = 1, g.settings.waves do
		local x = W - 30 - (g.settings.waves - i) * gap
		if i == g.wave then
			outline(x, 36, dot + 1.5, 3, GOLD)
		else
			circle(x, 36, dot, alpha(GOLD, if i < g.wave then 0.95 else 0.18))
		end
	end
	-- A popped bubble's skin breaks into droplets; a pickup flashes a ring.
	for _, f in g.bursts do
		local q = f.t / 0.6
		if f.kind then
			outline(f.x, f.y, f.r * (1 + q * 1.5), 3, alpha(ICON[f.kind], 1 - q))
		else
			local n = math.floor(f.r * 0.4) + 6
			local radius = f.r * (1 + q * 0.45)
			local c = alpha(SIZES[f.size], (1 - q) * 0.95)
			for i = 0, n - 1 do
				local ang = i * 2 * PI / n + f.size * 0.7
				circle(f.x + math.cos(ang) * radius, f.y + q * q * 60 + math.sin(ang) * radius, 1.5 + 3 * (1 - q), c)
			end
		end
	end
	for _, k in g.pickups do
		local bob = math.sin(g.time * 5 + k.x) * 3
		local a = math.min(1, k.life / 1.5)
		local r = 18 * (0.6 + 0.4 * a)
		circle(k.x, k.y + bob, r, alpha(ICON[k.kind], 0.22 * a))
		outline(k.x, k.y + bob, r, 2.5, alpha(ICON[k.kind], 0.9 * a))
		glyph(k.kind, k.x, k.y + bob, 12 * (0.6 + 0.4 * a), a)
	end
	for _, p in g.players do
		local x, y = p.x, B.floor - 27
		if p.out > 0 then
			-- Knocked out: a ring that fills until they are back.
			circle(x, y, 27, alpha("#8890a0", 0.3))
			outline(x, y, 33, 4, GOLD, -PI / 2, -PI / 2 + PI * 2 * (1 - p.out / 1.2))
		else
			if p.invuln > 0 and not p.shield then
				circle(x, y, 37, alpha(INK, 0.08 * math.min(1, p.invuln)))
				outline(x, y, 37, 2, alpha(INK, 0.45 * math.min(1, p.invuln)))
			end
			local list = {}
			for _, kind in B.kinds do
				if p.power[kind] then table.insert(list, kind) end
			end
			for i, kind in list do
				local ix = x + (i - (#list + 1) / 2) * 30
				local left = p.power[kind] / B.duration[kind]
				glyph(kind, ix, y - 56, 11, if left < 0.25 then math.min(1, 0.35 + 2.6 * left) else 1)
				rect(ix - 11, y - 40, 22 * left, 3, alpha(ICON[kind], 0.85))
			end
		end
	end
	if g.freeze > 0 then rect(0, 0, W, B.floor, alpha(ICE, 0.06 + 0.04 * math.sin(g.time * 5))) end
	if g.phase == "ready" then
		-- Wave intro: the wave as dots in the middle of the screen.
		local q = 1 - g.timer / 1.5
		local step = math.min(40, W * 0.8 / math.max(1, g.wave))
		for i = 1, g.wave do
			circle(W / 2 + (i - (g.wave + 1) / 2) * step, 330, math.min(12, step * 0.3), alpha(GOLD, math.sin(q * PI) * 0.9))
		end
	elseif g.phase == "won" then
		rect(0, 0, W, 800, "#0d142988")
		local now = g.time
		for i = 1, 60 do
			local ang = i * 2.4
			local d = 90 + (now * 90 + i * 23) % 400
			star(W / 2 + math.cos(ang) * d, 370 + math.sin(ang) * d * 0.75, 7 + (i % 4) * 4, alpha(SIZES[i % 4 + 1], 1 - (d - 90) / 400), now * (if i % 2 == 0 then 1 else -1) + i)
		end
		local beat = 1 + 0.04 * math.sin(now * 3)
		star(W / 2, 376, 118 * beat, "#cc7329", math.sin(now * 1.5) * 0.08)
		star(W / 2, 370, 112 * beat, GOLD, math.sin(now * 1.5) * 0.08)
		for i = 1, g.hearts do heart(W / 2 + (i - (g.hearts + 1) / 2) * 46, 540, 17, CORAL) end
	elseif g.phase == "lost" then
		rect(0, 0, W, 800, "#24081a99")
		local open = 1 - (1 - math.min(1, state.over_clock / 0.5)) ^ 3
		-- A broken heart: two halves coming apart.
		local crack = { { 0, -0.31 }, { 0.13, -0.08 }, { -0.12, 0.16 }, { 0.12, 0.42 }, { -0.06, 0.66 }, { 0, 1.06 } }
		for _, side in { -1, 1 } do
			local pts = {}
			local s, dx = 108, side * open * 15
			for i = 0, 20 do
				local q = i / 20 * PI
				table.insert(pts, W / 2 + dx + side * math.sin(q) ^ 3 * s)
				table.insert(pts, 368 + open * 5 - (13 * math.cos(q) - 5 * math.cos(2 * q) - 2 * math.cos(3 * q) - math.cos(4 * q)) / 16 * s)
			end
			for i = #crack, 1, -1 do
				table.insert(pts, W / 2 + dx + crack[i][1] * s)
				table.insert(pts, 368 + open * 5 + crack[i][2] * s)
			end
			poly(pts, CORAL)
		end
	end
	if g.flash > 0 then rect(0, 0, W, 800, alpha(CORAL, g.flash * 0.45)) end
end

-- Someone joins mid-round: a person takes over a bot, or joins the crew.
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
	local g = state.g
	if #g.players < MAX then
		local n = #g.players + 1
		table.insert(g.players, { slot = n, name = pl.name, bot = false, id = pl.id, power = {}, facing = 1, x = g.width / 2, out = 0, invuln = 2, cooldown = 0 })
		build_scene()
	end
end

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
	controls = { { "move", "Move" }, { "A", "Shoot" } },
	player_joined = player_joined,
	player_left = player_left,
	players_changed = build_scene,
}
