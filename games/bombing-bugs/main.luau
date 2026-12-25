--!strict
-- Bombing Bugs: up to four clay insects in a sandy garden pit. Plant bombs,
-- blow open the sand mounds, collect power-ups and be the last bug (or team)
-- standing. Bombs explode in cardinal crosses only; no timer decides the
-- winner. The winner gloats in a close-up, then the next round starts.
--
-- A port of the Godot game (ontola/gamenight-games, bombing-bugs). The rules
-- (lib/match), the bugs (lib/bug) and the garden (lib/garden) are the same
-- line for line; this file is the round around them, the camera and the HUD.

local Match = require("lib/match")
local Garden = require("lib/garden")
local Bug = require("lib/bug")
local Clay = require("lib/clay")
local Icons = require("lib/icons")

local abs, min, max, sin, cos, floor, sqrt, tan, atan, rad, deg, log = math.abs, math.min, math.max, math.sin, math.cos, math.floor, math.sqrt, math.tan, math.atan, math.rad, math.deg, math.log
local clamp = math.clamp
local vec = vector.create
local normalize, magnitude, dot, cross = vector.normalize, vector.magnitude, vector.dot, vector.cross
local hex = Clay.hex

-- @knobs
local CAMERA_DISTANCE = 60.0 -- The Godot camera was orthographic: a long lens from far away looks the same.
local RESULTS = 6.0 -- Seconds the result shows before the next round (A skips after RESULTS_SKIP).
local RESULTS_SKIP = 0.7
local CLOSEUP_AFTER = 0.8 -- Seconds into the result before the camera cuts to the winner.
local POPUP_LIFE = 1.3
-- @end

local PALETTE = { hex("ef7056"), hex("6fc4d1"), hex("f7cd52"), hex("b6a1e6") }
local BOT_NAMES = { "Pip · AI", "Nibbles · AI", "Buzz · AI", "Bean · AI" }
local POWER_TEXT: { [string]: string } = {
	capacity = "+1 bomb", range = "Bigger blasts", speed = "Speed up!", kick = "Kick bombs!", ghost = "Ghost: through sand",
	mega = "MEGA blasts!", remote = "Remote bombs", pierce = "Blasts pierce sand", square = "Square blasts", line = "Bomb line!",
}
local CURSE_TEXT: { [string]: string } = { slow = "Cursed: slow!", reverse = "Cursed: reversed!", drop = "Cursed: leaky bombs!" }
local CURSE_NAMES: { [string]: string } = { slow = "Slow", reverse = "Reversed", drop = "Leaky" }
local FLAGS = { "kick", "ghost", "remote", "pierce", "square", "line" }

-- The start menu's own options (the engine draws and steps them). Computer
-- players are the engine's own menu line. All apply from the next round.
local OPTIONS = {
	{ id = "teams", label = "Teams", values = { "Free-for-all", "Teams" }, default = "Free-for-all" },
	{ id = "arena", label = "Garden", values = { "Surprise me", "Clover garden", "Seed crossroads", "Pebble islands", "Scattered stones", "Boulder field", "Pond island", "Winding stream", "Twin ponds", "Stone fort", "Four gardens", "Diamond", "Whirlwind", "Heart pond", "Smiley garden" }, default = "Surprise me" },
	{ id = "size", label = "Garden size", values = { "Auto", "Small", "Medium", "Large" }, default = "Auto" },
	{ id = "friendly_fire", label = "Friendly fire", values = { "off", "on" }, default = "off" },
	{ id = "fuse", label = "Fuse (s)", values = { "1.5", "2", "2.4", "3", "4" }, default = "2.4" },
	{ id = "speed", label = "Speed (tiles/s)", values = { "2", "2.6", "3.2", "4", "5" }, default = "3.2" },
	{ id = "crates", label = "Sand cover", values = { "20%", "35%", "55%", "75%" }, default = "55%" },
	{ id = "pickups", label = "Power-ups", values = { "on", "off" }, default = "on" },
}
local function opt(id: string): string
	local chosen = game.option(id)
	if chosen then return chosen end
	for _, o in OPTIONS do
		if o.id == id then return o.default end
	end
	return ""
end
local function settings(): { [string]: any }
	return {
		teams = opt("teams"), arena = opt("arena"), size = opt("size"), friendly_fire = opt("friendly_fire") == "on",
		fuse = floor((tonumber(opt("fuse")) or 2.4) * 10 + 0.5), speed = floor((tonumber(opt("speed")) or 3.2) * 10 + 0.5),
		crates = tonumber((string.gsub(opt("crates"), "%%", ""))) or 55, pickups = opt("pickups") ~= "off",
	}
end

local sim: any = Match.new()
local probe: any = Match.new() -- The next round, worked out early so its garden can be built in time.
local garden: any
local views: { any } = {}
local G: any = {
	phase = "building", countdown = 0.0, result_time = 0.0, closeup = 0, round_index = 0, intro = true,
	seed_base = 431, gloat_last = 0, popups = {}, flash = {}, banner = "", hint = false, held = {},
}
local aspect = 16 / 9
local cam = { pos = vec(0, 30, 30), target = vec(0, 0, 0), fov = 20.0, half_w = 8.0, half_h = 4.5, tz = -0.35 }
local clock = 0.0
local fire_tick = 0

-- ── The roster ──────────────────────────────────────────────────────────────

local function roster(): { any }
	local out = {}
	for _, p in players.list() do
		if #out >= 4 then break end
		local i = #out + 1
		table.insert(out, {
			id = p.id, bot = p.bot, human = not p.bot,
			name = if p.bot then BOT_NAMES[i] else p.name,
			color = if p.bot or not p.color then PALETTE[i] else p.color,
		})
	end
	-- One person alone still gets a garden to practise in.
	return out
end

-- ── The camera ──────────────────────────────────────────────────────────────

-- Three-quarter view (Garden.CAM_PITCH) sized so the whole pit and its bank
-- fit on screen with the same breathing room for every garden size. The
-- Godot game used an orthographic camera; a narrow lens from far away is
-- the same picture.
local function framing(cols: number, rows: number): any
	local hx, hz = (cols - 2) * 0.5 + 1.2, (rows - 2) * 0.5 + 1.2
	local pitch = rad(Garden.CAM_PITCH)
	local back = vec(0, sin(pitch), cos(pitch))
	-- Nudge the aim down a little so the player badges along the top have room.
	local target = vec(0, 0, -0.35)
	local fwd = -back
	local right = normalize(cross(fwd, vec(0, 1, 0)))
	local up = cross(right, fwd)
	local w, h = 0.0, 0.0
	for _, c in { vec(-hx, 0, -hz), vec(hx, 0, -hz), vec(hx, 0, hz), vec(-hx, 0, hz), vec(-hx, 0.6, -hz), vec(hx, 0.6, -hz) } do
		w = max(w, abs(dot(c, right)))
		h = max(h, abs(dot(c - target, up)))
	end
	local size = max(w * 2.0, h * 2.0 * aspect) * 1.12
	return { half_w = size * 0.5, half_h = size * 0.5 / aspect, tz = target.z, target = target,
		pos = target + back * CAMERA_DISTANCE, right = right, up = up }
end

local function frame_camera(cols: number, rows: number)
	local f = framing(cols, rows)
	cam.half_w, cam.half_h, cam.tz, cam.target, cam.pos = f.half_w, f.half_h, f.tz, f.target, f.pos
	cam.fov = deg(2 * atan(cam.half_h / CAMERA_DISTANCE))
	cam.right, cam.up = f.right, f.up
end

-- What the camera will frame for a garden of this size (the garden plants
-- its grass out to those edges, built before the round's camera moves).
local function view(cols: number, rows: number): any
	local f = framing(cols, rows)
	return { half_w = f.half_w, half_h = f.half_h, tz = f.tz }
end

-- ── Rounds ──────────────────────────────────────────────────────────────────

local function next_seed(): number
	return G.seed_base + (G.round_index + 1) * 71
end

-- Work out the next round and start building its garden.
local function prepare_next()
	local r = roster()
	if #r == 0 then return end
	local seed = next_seed()
	probe.start(r, settings(), seed)
	garden.prepare(probe.w, probe.h, probe.seed_value, view(probe.w, probe.h))
	G.next_key = { w = probe.w, h = probe.h, seed = seed }
end

local function new_round()
	local r = roster()
	if #r == 0 then
		G.banner = "Connect a controller to join"
		return
	end
	G.round_index += 1
	sim.start(r, settings(), G.seed_base + G.round_index * 71)
	frame_camera(sim.w, sim.h)
	if not garden.ready_for(sim.w, sim.h, sim.seed_value) then
		garden.prepare(sim.w, sim.h, sim.seed_value, view(sim.w, sim.h))
		G.phase = "building"
		return
	end
	garden.reset(sim)
	for i, v in views do
		if i <= #sim.bugs then
			local p = sim.bugs[i]
			v.reset(p.color)
			v.place(garden.world(p.pos))
		else
			v.hide()
		end
	end
	G.phase = "countdown"
	G.countdown = if G.intro then 3.0 else 2.0
	G.result_time = 0.0
	G.closeup = 0
	G.banner = ""
	G.hint = false
	table.clear(G.popups)
	table.clear(G.flash)
	state.round = G.round_index
	state.garden = sim.layout
	state.size = `{sim.w}x{sim.h}`
end

local function winner_name(): string
	if sim.settings.teams == "Teams" then return `Team {sim.winner + 1}` end
	for _, p in sim.bugs do
		if p.team == sim.winner then return p.name end
	end
	return "Bug"
end

-- Once a winner is known, a hard cut to a tight shot of its gloating face.
local function cut_to_winner()
	for i, p in sim.bugs do
		if p.alive and p.team == sim.winner then
			G.closeup = i
			break
		end
	end
	if G.closeup == 0 then return end
	local n = #Bug.GLOATS
	local style = random.int(1, n)
	if style == G.gloat_last then style = (style + random.int(0, n - 2)) % n + 1 end
	-- With music on, the winner mostly dances.
	if music.groove().amount > 0.5 and random.chance(0.7) then style = table.find(Bug.GLOATS, "disco") or style end
	if G.force_gloat then style = G.force_gloat end
	G.gloat_last = style
	local v = views[G.closeup]
	v.gloat_style = style
	v.gloating = true
	state.gloat = Bug.GLOATS[style]
end

-- ── Sound ───────────────────────────────────────────────────────────────────

local last_cue: { [string]: number } = {}
local function cue(name: string, db: number?)
	-- The same cue in one tick plays once.
	if last_cue[name] == game.tick() then return end
	last_cue[name] = game.tick()
	sound.play(name, { db = db or -10, pitch = random.range(0.95, 1.05) })
end

-- Chained bombs in one tick are one bigger bang: louder and deeper with every burning cell.
local function boom(cells: number)
	local radius = 3.0 + sqrt(max(cells, 1)) * 2.2
	local loud = -9.0 + 9.0 * clamp(log(max(cells, 1)) / log(45.0), 0.0, 1.0)
	local pitch = random.range(0.96, 1.04)
	sound.play("boom_bang", { radius = floor(clamp(radius, 2, 24) + 0.5), db = -16 + loud, pitch = pitch })
	sound.play("boom_rumble", { radius = floor(clamp(radius, 2, 24) + 0.5), db = -18 + loud, pitch = pitch })
end

-- ── Popups over a bug's head ────────────────────────────────────────────────

local function popup(who: number, kind: string)
	local text = if kind == "skull" then (CURSE_TEXT[sim.bugs[who].curse] or "Cursed!") else (POWER_TEXT[kind] or "")
	if text == "" then return end
	-- One at a time per bug: a new pickup replaces the last one's text.
	for i = #G.popups, 1, -1 do
		if G.popups[i].who == who then table.remove(G.popups, i) end
	end
	table.insert(G.popups, { who = who, text = text, age = 0.0, skull = kind == "skull" })
end

-- ── Init ────────────────────────────────────────────────────────────────────

local function init()
	G.seed_base = random.int(1, 99999)
	Bug.warm()
	for _, c in PALETTE do world.warm("outline24:0.081", { color = c, roughness = 0.8 }) end
	for _, p in players.list() do
		if p.color then world.warm("outline24:0.081", { color = p.color, roughness = 0.8 }) end
	end
	fx.warm_explosions()
	world.warm("cube", { color = "#ffb050", emissive = 4 })
	-- A sprinkle of clay crumbs for cracking mounds and blasted bugs.
	for _, c in { "#b99561", "#3a302a" } do world.warm("sphere", { color = c, roughness = 0.9, emissive = 0 }) end
	garden = Garden.new()
	for i = 1, 4 do views[i] = Bug.new(i) end
	sky.set("afternoon:clear")
	-- Clay, earth and leaves are all matte: no reflections to trace.
	light.set({ sun = Garden.sun_dir(), exposure = 13.8, low_shadows = CAMERA_DISTANCE + 15, reflections = false })
	-- The Godot garden used a linear tonemap and only let HDR fire bloom.
	post.set({ bloom = 0.6, bloom_threshold = 3.0, saturation = 1.15, contrast = 1.05 })
	frame_camera(13, 11)
	-- The first garden is built now, while the game loads.
	prepare_next()
	garden.finish_now()
	new_round()
	camera.set(1, { pos = cam.pos, target = cam.target, fov = cam.fov })
end

-- ── Tick ────────────────────────────────────────────────────────────────────

local function human_input(p: any, input: any): any
	local i = input[p.id]
	if not i then return {} end
	local move = vec(i.move_x, -i.move_y, 0)
	if i.held.left then move = vec(-1, move.y, 0) end
	if i.held.right then move = vec(1, move.y, 0) end
	if i.held.up then move = vec(move.x, -1, 0) end
	if i.held.down then move = vec(move.x, 1, 0) end
	if magnitude(move) < 0.2 then move = vec(0, 0, 0) end
	if magnitude(move) > 1 then move = normalize(move) end
	return { move = move, bomb = i.pressed.south, detonate = i.pressed.east }
end

local function any_confirm(input: any): boolean
	for _, p in sim.bugs do
		local i = input[p.id]
		if p.human and i and i.pressed.south then return true end
	end
	return false
end

local function step_sim(dt: number, input: any)
	local cmds = {}
	for i, p in sim.bugs do
		if p.bot then
			cmds[i] = if p.alive then sim.bot(i, dt) else {}
		else
			cmds[i] = human_input(p, input)
		end
	end
	sim.step(dt, cmds)
	garden.sync(sim, dt)
end

local function round_events()
	local blasted = 0
	for _, e in sim.events do
		if e.type == "boom" then
			blasted += #e.cells
			continue
		end
		if (e.type == "plant" or e.type == "line") and views[e.who] then
			views[e.who].lay()
			cue("lay", -8)
		elseif e.type == "pickup" then
			cue("pickup_" .. e.kind, -9)
			popup(e.who, e.kind)
			G.flash[e.who] = 0.35
		elseif e.type == "cursed" then
			cue("cursed", -9)
			popup(e.who, "skull")
		elseif e.type == "out" then
			cue("out", -6)
			local p = sim.bugs[e.who]
			if p.human then players.rumble(p.id, 0.8, 0.3) end
		elseif e.type == "kick" then
			cue("kick", -8)
		elseif e.type == "detonate" then
			cue("detonate", -9)
		end
	end
	if blasted > 0 then boom(blasted) end
end

-- The upturned bellies of blasted bugs burn: flame puffs, embers and smoke.
local function burning()
	fire_tick += 1
	local glow = {}
	for i, v in views do
		if i > #sim.bugs or sim.bugs[i].alive then continue end
		local f = v.fire_left or 0
		if f > 0 then
			local at = v.fire_at
			if fire_tick % 5 == i % 5 then
				fx.flame(at + vec(random.range(-0.15, 0.15), 0, random.range(-0.18, 0.15)), 0.22 + 0.25 * f, 0.35 + 0.5 * f, 0.45)
			end
			if fire_tick % 11 == i then
				fx.burst(at + vec(0, 0.2, 0), { color = "#ffb050", emissive = 4, count = 2, speed = 0.8, life = 0.9, size = 0.05, gravity = -1.5 })
			end
			table.insert(glow, { pos = at + vec(0, 0.4, 0), color = "#ff8a32", intensity = 1200 * f * (0.8 + 0.2 * sin(clock * 23) * sin(clock * 13 + 1)), range = 2.5 })
		end
		local s = v.smoke_left or 0
		if s > 0 and fire_tick % 14 == i then fx.exhaust_smoke(v.fire_at + vec(0, 0.7, 0), 0.18 + 0.2 * s) end
	end
	lights.set(glow)
end

local function tick(dt: number, input: any)
	clock += dt
	if G.phase == "building" then
		garden.step(6)
		if garden.ready_for(sim.w, sim.h, sim.seed_value) then
			G.round_index -= 1
			new_round()
		end
	elseif G.phase == "countdown" then
		if not G.posing then G.countdown -= dt end
		G.banner = if G.posing then "" elseif G.countdown > 0.4 then `{sim.layout}  ·  {math.ceil(G.countdown)}` else "SCUTTLE!"
		if G.countdown <= 0 then
			G.phase = "play"
			G.intro = false
			G.banner = ""
		end
		garden.sync(sim, dt)
	elseif G.phase == "play" then
		step_sim(dt, input)
		round_events()
		-- The next garden builds quietly while this round plays.
		garden.step(1)
		if sim.ended then
			G.phase = "results"
			G.result_time = 0.0
			G.banner = if sim.winner == -1 then "A garden-sized draw!" else winner_name() .. " wins!"
			G.hint = true
			game.log(if sim.winner == -1 then `A draw in {sim.layout}` else `{winner_name()} won in {sim.layout}`)
			prepare_next()
		end
	elseif G.phase == "results" then
		G.result_time += dt
		garden.step(4)
		if (any_confirm(input) and G.result_time > RESULTS_SKIP) or G.result_time > RESULTS then
			new_round()
		else
			-- Surviving bugs can keep moving; the winner is locked.
			step_sim(dt, input)
			round_events()
			if sim.winner >= 0 and G.result_time > CLOSEUP_AFTER and G.closeup == 0 then cut_to_winner() end
		end
	end
	-- The bugs.
	local playing = G.phase == "play" or G.phase == "results"
	local groove = music.groove()
	for i, v in views do
		local p = sim.bugs[i]
		if not p then continue end
		v.place(garden.world(p.pos))
		v.cursed = p.curse ~= ""
		local moving = p.moving and playing and i ~= G.closeup
		v.animate(dt, moving, if i == G.closeup then 0.0 else p.heading, p.alive, groove, i)
		v.flush(G.phase ~= "building")
	end
	burning()
	garden.sway(clock)
	for i = #G.popups, 1, -1 do
		local pp = G.popups[i]
		pp.age += dt
		if pp.age >= POPUP_LIFE or G.closeup > 0 then table.remove(G.popups, i) end
	end
	for k, t in G.flash do G.flash[k] = if t - dt > 0 then t - dt else nil end
	-- The camera: the garden, or the winner's face.
	garden.shake = max(garden.shake - dt * 1.4, 0.0)
	local pos, target, fov, near = cam.pos, cam.target, cam.fov, 0.5
	if G.closeup > 0 then
		-- Everything nearer than the bug's own cell is clipped, so grass never blocks the shot.
		near = 2.2
		local head = views[G.closeup].root.pos + vec(0, 0.5, 0.3)
		pos = head + vec(0, 1.25, 2.9)
		target = head + vec(0, 0.05, 0)
		fov = 31
	else
		-- Blasts jolt the camera, harder for bigger ones; clock-driven so takes stay reproducible.
		local jolt = garden.shake * garden.shake * cam.half_w * 2 * 0.04
		local off = cam.right * sin(clock * 71.0) * jolt + cam.up * cos(clock * 57.0) * jolt
		pos += off
		target += off
	end
	camera.set(1, { pos = pos, target = target, fov = fov, near = near })
	state.phase = G.phase
	local alive = 0
	for _, p in sim.bugs do
		if p.alive then alive += 1 end
	end
	state.alive = alive
	state.bugs = #sim.bugs
	state.bombs = #sim.bombs
	state.winner = sim.winner
end

-- ── HUD ─────────────────────────────────────────────────────────────────────

local function outlined(text: string, x: number, y: number, size: number, color: any, outline: any, width: number, align: string?)
	-- Centred text centres on x: hud.text centres in a box that starts there.
	local box = if align == "center" then hud.size() * 2 else nil
	hud.text(text, if box then x - box * 0.5 else x, y, { size = size, color = color, align = align or "left", width = box, outline = width, outline_color = outline })
end

-- Bare text on the garden: the player's colour, a dark outline, no card,
-- and the power-ups collected so far.
local function badges(u: number)
	local w, _ = hud.size()
	local n = #sim.bugs
	if n == 0 then return end
	local left, right, top = 40 * u, w - 40 * u, 18 * u
	local gap = 24 * u
	local col_w = (right - left - gap * (n - 1)) / n
	for i, p in sim.bugs do
		local x = left + (i - 1) * (col_w + gap)
		local alpha = if p.alive then 1.0 else 0.35
		local flash = G.flash[i]
		local name = p.name
		if sim.settings.teams == "Teams" then name ..= ` · T{p.team + 1}` end
		local nx = x
		if p.human then
			if hud.face(p.id, x, top, 34 * u) then nx = x + 40 * u end
		end
		local c = Clay.lightened(p.color, 0.25)
		if flash then c = Clay.lightened(c, 0.6 * flash / 0.35) end
		outlined(name, nx, top + 4 * u, floor(20 * u + 0.5), vec(c.x, c.y, c.z), { 0.184, 0.165, 0.11, alpha }, floor(7 * u * 0.6 + 0.5))
		-- Wraps onto a second row once a bug has collected a whole garden of power-ups.
		local ix, iy = x, top + 40 * u
		local size = 13 * u
		local function icon(kind: string, value: string?)
			if ix + size * 2 > x + col_w then
				ix = x
				iy += size * 2 + 4 * u
			end
			Icons.draw(kind, ix + size, iy + size, size)
			ix += size * 2 + 5 * u
			if value then
				outlined(value, ix, iy + 2 * u, floor(20 * u * 0.9 + 0.5), "#fff3ce", "#2f2a1c", floor(4 * u + 0.5))
				local tw, _ = hud.measure(value, floor(20 * u * 0.9 + 0.5))
				ix += tw + 8 * u
			end
		end
		icon("capacity", tostring(p.capacity))
		if p.range >= Match.MAX_RANGE then icon("mega", "MAX") else icon("range", tostring(p.range)) end
		if p.speed > 0 then icon("speed", tostring(p.speed)) end
		for _, f in FLAGS do
			if p[f] then icon(f) end
		end
		if p.curse ~= "" then icon("skull", CURSE_NAMES[p.curse]) end
	end
end

local function title_card(u: number, alpha: number)
	local w, h = hud.size()
	local text = "Bombing Bugs"
	local size = floor(96 * u + 0.5)
	local tw, _ = hud.measure(text, size)
	local x = w * 0.5 - tw * 0.5
	local y = h * 0.36
	-- A subtle wave through the letters.
	for i = 1, #text do
		local ch = string.sub(text, i, i)
		local cw, _ = hud.measure(ch, size)
		local dy = sin(clock * 3 + i * 0.6) * 6 * u
		local col = if i <= 7 then "#ef7056" else "#f7cd52"
		hud.text(ch, x, y + dy, { size = size, color = col, outline = floor(9 * u + 0.5), outline_color = { 0.29, 0.26, 0.16, alpha } })
		x += cw
	end
end

local function draw()
	local w, h = hud.size()
	if h > 0 then
		local a = w / h
		if abs(a - aspect) > 0.01 then
			aspect = a
			if sim.w > 0 then frame_camera(sim.w, sim.h) end
		end
	end
	if G.no_hud then return end
	local u = hud.unit() * 0.8
	if G.phase == "building" then
		outlined("Planting the garden…", w * 0.5, h * 0.5, floor(36 * u), "#fff0bb", "#4b4328", floor(6 * u), "center")
		return
	end
	if G.closeup == 0 then badges(u) end
	-- The game's name over the garden while the first round counts down.
	if G.phase == "countdown" and G.intro then title_card(u, clamp(G.countdown / 0.5, 0, 1)) end
	if G.banner ~= "" then
		local size = floor(44 * u + 0.5)
		local y = 112 * u
		if sim.ended then
			-- A little hand-cut wobble on the celebration, never on names or stats.
			hud.tilt(w * 0.5, y + size * 0.5, deg(sin(clock * 2.6) * 0.012), 1.0 + sin(clock * 3) * 0.015)
		end
		outlined(G.banner, w * 0.5, y, size, "#fff0bb", "#4b4328", floor(8 * u * 0.7 + 0.5), "center")
		hud.tilt()
	end
	if G.hint then
		-- A / Space · Another round.
		local first = nil
		for _, p in sim.bugs do
			if p.human then
				first = p
				break
			end
		end
		if first then
			local size = floor(18 * u + 0.5)
			local label = "  Another round"
			local tw, _ = hud.measure(label, size)
			local bw = 26 * u
			local x = w * 0.5 - (bw + tw) * 0.5
			local y = h - 45 * u
			local used = hud.button(first.id, "A", x, y, bw)
			outlined(label, x + used, y + 2 * u, size, "#fff3ce", "#3d3928", floor(4 * u + 0.5))
		end
	end
	-- Over every remote bomb, the button that sets it off: its owner's own (a pad's
	-- B or their key) with their face beside it, so nobody presses for another's.
	if G.phase == "play" then
		for _, b in sim.bombs do
			local p = sim.bugs[b.owner]
			local v = garden.bombs[b.id]
			if not (b.remote and v and p and p.human and p.alive) then continue end
			local px, py = hud.project(v.root.pos + vec(0, 0.95, 0))
			if not px or not py then continue end
			local size = 24 * u
			local grown = clamp(b.age / 0.18, 0, 1)
			local y = py - size - (4 + 3 * sin(clock * 5)) * u
			hud.tilt(px, y + size * 0.5, 0, max(grown, 0.01))
			local faced = hud.face(p.id, px - size - 1 * u, y, size)
			hud.button(p.id, "B", if faced then px + 1 * u else px - size * 0.5, y, size)
			hud.tilt()
		end
	end
	-- Pops up with a little overshoot, drifts up over the bug's head, then fades.
	for _, pp in G.popups do
		local v = views[pp.who]
		local px, py = hud.project(v.root.pos + vec(0, 1.1, 0))
		if not px or not py then continue end
		local t = pp.age
		local pop = clamp(t / 0.22, 0, 1)
		local scale = (1.0 + 0.35 * sin(pop * math.pi) * (1.0 - pop * 0.4)) * min(pop * 2.5, 1.0)
		local alpha = clamp((POPUP_LIFE - t) / 0.35, 0, 1)
		local y = py - (24.0 + t * 38.0) * u
		hud.tilt(px, y, deg(sin(t * 9.0) * 0.04 * (1.0 - pop * 0.6)), max(scale, 0.01))
		local col = if pp.skull then { 0.79, 0.65, 1.0, alpha } else { 1.0, 0.94, 0.73, alpha }
		local line = if pp.skull then { 0.23, 0.16, 0.29, alpha } else { 0.29, 0.26, 0.16, alpha }
		-- (Centred in a box round the bug: without a width the box runs to the screen edge.)
		hud.text(pp.text, px - 200 * u, y - 15 * u, { size = floor(30 * u * 0.8 + 0.5), color = col, align = "center", width = 400 * u, outline = floor(5 * u + 0.5), outline_color = line })
		hud.tilt()
	end
end

-- Names and colours follow the lobby live; who plays changes next round.
local function players_changed()
	for _, p in players.list() do
		for i, b in sim.bugs do
			if b.id == p.id and not p.bot then
				b.name = p.name
				if p.color then b.color = p.color end
			end
		end
	end
end

-- For agents and scripts: `lua closeup(who, style)` during the countdown
-- holds the round and cuts to bug `who` gloating with `Bug.GLOATS[style]`
-- (scripts/closeups.json films every bug in every gloat).
function closeup(who: number, style: number)
	G.posing = true
	G.intro = false
	G.closeup = who
	local v = views[who]
	v.reset(sim.bugs[who].color)
	v.gloat_style = style
	v.gloating = true
	v.gloat_time = 0
	state.gloat = Bug.GLOATS[style]
end
-- For store captures: `lua hide_hud()` draws the garden only.
function hide_hud()
	G.no_hud = true
end
-- A saved edit shows at once: the garden and bugs live in this module's locals,
-- which a reload empties, so build them again and start a new round.
local function reload()
	world.clear()
	G.intro = false
	init()
end

return {
	init = init,
	tick = tick,
	draw = draw,
	reload = reload,
	players_changed = players_changed,
	player_joined = players_changed,
	player_left = players_changed,
	options = OPTIONS,
	controls = { { "move", "Scuttle" }, { "A", "Plant a bomb" }, { "B", "Set off remote bombs" } },
}
