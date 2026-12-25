--!strict
-- Downhill Rush: everyone rides the same mountain on one screen. The camera
-- follows the leader. Crashes and falling behind cost a life; riders rejoin
-- the pack until their lives run out. Last rider or first finisher wins the
-- mountain, and a new one is waiting behind it.
--
-- A port of the Godot game (ontola/gamenight-games, downhill-rush). The
-- mountain (lib/course), the bike (lib/bike) and the bots (lib/bot) are the
-- same rules line for line; this file is the race around them.

local Course = require("lib/course")
local Bike = require("lib/bike")
local Bot = require("lib/bot")
local Mountain = require("lib/mountain")
local Rider = require("lib/rider")
local Traffic = require("lib/traffic")
local Marks = require("lib/marks")
local Landing = require("lib/landing")
local Audio = require("lib/audio")
local Hud = require("lib/hud")
local LowPoly = require("lib/lowpoly")

local abs, min, max, sin, cos, exp, floor, atan2, sqrt, tan, pi = math.abs, math.min, math.max, math.sin, math.cos, math.exp, math.floor, math.atan2, math.sqrt, math.tan, math.pi
local clamp = math.clamp
local huge = math.huge
local vec = vector.create
local cross, dot, normalize, magnitude = vector.cross, vector.dot, vector.normalize, vector.magnitude
local hex = LowPoly.hex
local UP = vec(0, 1, 0)

-- @knobs
local COUNTDOWN = 2.0 -- Seconds on the grid before the gate drops.
local RESPAWN_DELAY = 1.4 -- Seconds out after losing a life.
local ROUND_OVER = 2.0 -- Seconds the winner is celebrated.
local MATCH_OVER = 5.0
local CAMERA_FOV = 52.0
local CAMERA_BACK = 26.0 -- The camera sits this far up the slope from what it looks at,
local CAMERA_UP = 27.0 -- and this far above it.
local BUILD_BUDGET = 15 -- Mountain work per tick while racing (a chunk is about 900).
local LOAD_BUDGET = 70 -- And while the next mountain's card is up.
-- @end

local MAX_RIDERS = 8
local PHYSICS_DT = 1.0 / 120.0
local SUBSTEPS = 2
local DEADZONE = 0.2
local PALETTE = { "ff7547", "4cb5f5", "ffd23f", "7bd389", "c77dff", "ff5d8f", "f2efe4", "3ddbd9" }
local BOT_NAMES = { "Gnarly Gus", "Mudpie", "Turbo Tess", "Sir Skid", "Wobbles", "Dusty", "Bonk", "Pebble" }
local LENGTHS = { short = 600.0, medium = 800.0, long = 1200.0 }
local SKILL = { easy = { 0.45, 0.75 }, normal = { 0.62, 0.95 }, hard = { 0.75, 1.0 }, extreme = { 0.85, 1.0 } }

-- The start menu's own options (the engine draws and steps them); read with
-- `opt`. They apply from the next mountain on.
local OPTIONS = {
	{ id = "difficulty", label = "Difficulty", values = { "easy", "normal", "hard", "extreme" }, default = "normal" },
	{ id = "landscape", label = "Landscape", values = { "random", "alpine", "forest", "autumn", "desert", "snow" }, default = "random" },
	{ id = "weather", label = "Weather", values = { "random", "clear", "fog", "rain", "dusk" }, default = "random" },
	{ id = "mountain", label = "Mountain", values = { "short", "medium", "long" }, default = "medium" },
	{ id = "rounds", label = "Rounds to win", values = { "1", "2", "3", "4", "5", "7", "9" }, default = "3" },
	{ id = "lives", label = "Lives per rider", values = { "1", "2", "3", "4", "5" }, default = "3" },
}
local function opt(id: string): string
	local chosen = game.option(id)
	if chosen then return chosen end
	for _, o in OPTIONS do
		if o.id == id then return o.default end
	end
	return ""
end

-- Everything the game owns. `G` is also what the HUD reads.
local G: any = {
	COUNTDOWN = COUNTDOWN,
	phase = "loading", phase_time = 0.0, race_time = 0.0,
	riders = {}, course = nil,
	round_number = 0, rounds_to_win = 3, lives = 3,
	round_winner = nil, match_winner = nil,
}
local landing: any
local mountain: any, traffic: any, marks: any, audio: any, hud_: any
local views: { any } = {} -- Rider models, a pool of MAX_RIDERS.
local job: any = nil -- The mountain being put together: the next one, or the first.
local load: any = nil -- While its card is up: what is left to do.
local out_order = 0
local focus_s, focus_d, cam_yaw, ahead = 0.0, 0.0, 0.0, 0.0
local cam_pos, cam_target = vec(0, 30, 0), vec(0, 0, 0)
local aspect = 16 / 9
local dust_look: any = nil
local weather = "clear"
local SKIES = { clear = "afternoon:clear", fog = "morning:mist", rain = "afternoon:mist", dusk = "sunset:clear" }
local RAIN_GRIP = 0.82 -- What is left of every surface's grip in the rain (asphalt aside).
local LAMP_LUX = 9000.0
local tick_n = 0

local function lerp(a: number, b: number, t: number): number
	return a + (b - a) * t
end
local function wrap(a: number): number
	return (a + pi) % (2 * pi) - pi
end

-- ── Mountains ───────────────────────────────────────────────────────────────

local function course_key(): string
	return opt("mountain") .. "|" .. opt("difficulty") .. "|" .. opt("landscape") .. "|" .. opt("weather")
end

local function mountain_name(c: any): string
	local a = { "Pine", "Granite", "Fox", "Misty", "Larch", "Eagle", "Bramble", "Echo", "Juniper", "Marmot", "Cloud", "Ember" }
	local b = { "Ridge", "Peak", "Hollow", "Run", "Gully", "Spur", "Crest", "Couloir", "Bluff", "Saddle" }
	if c.biome == "forest" then
		a = { "Oak", "Mossy", "Fern", "Badger", "Elder", "Hazel", "Owl", "Thicket" }
	elseif c.biome == "autumn" then
		a = { "Amber", "Maple", "Rusty", "Copper", "Harvest", "Hollow", "Ember", "Russet" }
	elseif c.biome == "snow" then
		a = { "Frosty", "Glacier", "Polar", "Icicle", "Blizzard", "Yeti", "Avalanche", "Powder" }
	elseif c.biome == "desert" then
		a = { "Cactus", "Rattlesnake", "Sunburnt", "Coyote", "Dusty", "Red Rock", "Vulture", "Mesa" }
		b = { "Canyon", "Gulch", "Butte", "Wash", "Ridge", "Gorge" }
	end
	return a[c.seed % #a + 1] .. " " .. b[floor(c.seed / 13) % #b + 1]
end

-- Start putting a mountain together. Making the course takes one tick's
-- worth of work; its obstacles are then scattered a few rows a tick.
local function start_job()
	local seed = random.int(1, 999999)
	local level = (table.find(Course.DIFFICULTIES, opt("difficulty")) or 2) - 1
	local landscape = opt("landscape")
	local c = Course.new(seed, LENGTHS[opt("mountain")] or 800.0, level, if landscape == "random" then nil else landscape)
	-- The weather of the run: mostly a clear afternoon. It never rains on
	-- the snow or in the desert.
	local weather = opt("weather")
	if weather == "random" then
		local roll = random.float()
		weather = if roll < 0.46 then "clear" elseif roll < 0.64 then "fog" elseif roll < 0.82 then "rain" else "dusk"
		if weather == "rain" and (c.biome == "snow" or c.biome == "desert") then weather = if c.biome == "snow" then "fog" else "dusk" end
	end
	c.weather = weather
	if weather == "rain" then c.set_slick(RAIN_GRIP) end
	sky.warm(SKIES[weather]) -- Baked beside the game, so the switch costs no frame.
	job = { key = course_key(), course = c, name = mountain_name(c) }
end

-- The next mountain, a little every tick while this one is raced.
local function prepare_next()
	if job and job.key ~= course_key() then job = nil end -- The settings changed.
	if not job then
		start_job()
	elseif not job.course.ready then
		job.course.step(2)
	end
end

local function set_weather(c: any)
	local snow = c.biome == "snow"
	local w = c.weather or "clear"
	weather = w
	-- Towards the sun: high over the camera's shoulder by day; at dusk low
	-- and from the side, so everything throws a long shadow across the slope.
	local yaw = c.view_heading(Course.START_LINE) + math.rad(if w == "dusk" then 235.0 else 140.0)
	-- The desert's canyon walls would put half the course in shade, so its sun stands higher.
	local pitch = math.rad(if w == "dusk" then 24.0 elseif c.biome == "desert" then 54.0 else 46.0)
	sky.set(SKIES[w])
	light.reset()
	lights.clear()
	local look: any = {
		reflections = false, -- Matte ground and leaves; water and ice still mirror the sky.
		low_shadows = 70.0, -- Phones: as far as the race camera shows riders and trees.
		sun = vec(sin(yaw) * cos(pitch), sin(pitch), cos(yaw) * cos(pitch)),
		fog_density = if w == "fog" then 0.015 elseif w == "rain" then 0.007 elseif snow then 0.0018 else 0.0011,
	}
	if w == "fog" then look.fog_start = 6.0 end
	if w == "rain" then look.sun_lux = 22000 end
	-- Late enough that a lamp on a bike shows on the ground.
	if w == "dusk" then look.sun_lux, look.sky_lux = 5000, 2000 end
	light.set(look)
	if w == "rain" then
		post.set({ saturation = 0.92, contrast = 1.03, bloom = 0.1, vignette = 0.2 })
	elseif w == "fog" then
		post.set({ saturation = 1.05, contrast = 1.0, bloom = 0.2 })
	elseif w == "dusk" then
		post.set({ saturation = 1.08, contrast = 1.04, bloom = 0.3 })
	else
		post.set({ saturation = 1.08, contrast = 1.08, bloom = 0.12, vignette = 0.18 })
	end
	hud_.rain = w == "rain"
	dust_look = { color = if snow then "#e8eef2" elseif c.biome == "desert" then "#c9a36e" else "#a58a66", roughness = 1.0 }
	if w == "rain" then dust_look.color = "#8a8478" end
	audio.set_biome(c.biome, w)
end

-- What the weather does every tick: drops that land around the pack in the
-- rain, a lamp on every bike at dusk.
local lamps: { any } = {}
-- Dust and water in the air are soft particles: `size` metres across at
-- first, thrown out at up to `speed`. A phone gets a third of them.
local FEW = if game.phone() then 0.34 else 1.0
local function dust(at: vector, count: number, speed: number, size: number, along: vector?)
	fx.particles(at, { preset = "dust", count = math.ceil(count * FEW), speed = { speed * 0.2, speed }, life = { 0.5, 1.2 }, size = { size * 0.5, size }, direction = UP, spread = 1.4, radius = size, velocity = along or vec(0, 0, 0), gravity = 0.6, drag = 2.6, turbulence = 1.0, color = `{dust_look.color}48`, color_end = `{dust_look.color}00` })
end

local function drops(at: vector, count: number, speed: number, along: vector?)
	fx.particles(at, { preset = "dust", count = math.ceil(count * FEW), speed = { 0.8, speed }, life = { 0.3, 0.75 }, size = { 0.03, 0.09 }, direction = UP, spread = 0.9, radius = 0.12, velocity = along or vec(0, 0, 0), gravity = 9.8, drag = 0.4, turbulence = 0, stretch = 0.03, color = "#dbe8eee0", color_end = "#c4d6de80" })
end

local function weather_tick()
	if weather == "rain" then
		for _ = 1, 2 do
			local a, r = random.float() * 6.283, sqrt(random.float()) * 26.0
			local s, d = focus_s + 4.0 + cos(a) * r, focus_d + sin(a) * r
			local c = G.course
			local x, _, z = c.world(s, d)
			fx.burst(vec(x, c.height(s, d) + 0.05, z), { color = "#cfe0ea", roughness = 0.3, emissive = 0, count = 3, speed = 1.3, life = 0.28, size = 0.07, flat = true })
		end
	elseif weather == "dusk" then
		table.clear(lamps)
		for _, r in G.riders do
			if not r.out and r.respawn_left <= 0.0 then
				table.insert(lamps, { pos = r.at + vec(0, 1.1, 0), color = "#ffd9a0", intensity = LAMP_LUX, range = 9.0 })
			end
		end
		lights.set(lamps)
	end
end

local function color_of(p: any, index: number): vector
	local function taken(c: vector): boolean
		for _, r in G.riders do
			if magnitude(r.color - c) < 0.2 then return true end
		end
		return false
	end
	if p.human and p.color and not taken(p.color) then return p.color end
	for i = 0, #PALETTE - 1 do
		local c = hex(PALETTE[(index - 1 + i) % #PALETTE + 1])
		if not taken(c) then return c end
	end
	return hex(PALETTE[(index - 1) % #PALETTE + 1])
end

local function bot_skill(): number
	local range = SKILL[opt("difficulty")] or SKILL.normal
	return random.range(range[1], range[2])
end

local function reset_rider(r: any, s: number, d: number, v: number)
	local id = if r.bike then r.bike.placement_id else 0
	r.bike = Bike.new()
	r.bike.placement_id = id
	Bike.place(r.bike, G.course, s, d, v)
	r.offscreen = 0.0
	r.respawn_left = 0.0
	r.seen_crashes = 0
	r.was_wet = false
	r.view.reset()
	if r.bot then r.bot.start_at(d) end
end

local function add_rider(p: any): any
	if #G.riders >= MAX_RIDERS then return nil end
	local slot = 1
	local used: { [number]: boolean } = {}
	for _, r in G.riders do used[r.slot] = true end
	while used[slot] do slot += 1 end
	local index = #G.riders + 1
	local r: any = {
		id = p.id, human = not p.bot, slot = slot, view = views[slot],
		name = if p.bot then BOT_NAMES[(slot - 1) % #BOT_NAMES + 1] else p.name,
		color = color_of(p, slot),
		bot = if p.bot then Bot.new(random.int(1, 999999), bot_skill()) else nil,
		bike = Bike.new(), wins = 0, out = false, finished = false, out_rank = 0,
		lives = G.lives, respawn_left = 0.0, offscreen = 0.0, seen_crashes = 0,
		keys = false, hop_held = true, was_wet = false, tag = true, danger = 0.0, at = vec(0, 0, 0), dust = 0,
	}
	r.view.dress(r.color, index)
	r.view.splat = function(s: number, y: number, d: number, size: number)
		marks.splat(G.course, s, y, d, size)
		local x, _, z = G.course.world(s, d)
		audio.play("thud", vec(x, y, z), clamp(size, 0.4, 1.2))
	end
	table.insert(G.riders, r)
	return r
end

-- Riders line up on the grid in rows of three.
local function spawn_riders()
	local n = #G.riders
	for i, r in G.riders do
		local row = floor((i - 1) / 3)
		local col = (i - 1) % 3
		local across = min(n - row * 3, 3)
		local d = (col - (across - 1) * 0.5) * 2.4
		reset_rider(r, Course.START_LINE - 2.0 - row * 3.2, d, 0.0)
		r.out, r.finished, r.out_rank = false, false, 0
		r.lives = G.lives
		r.hop_held = true
		r.view.pose(r.bike, G.course, 0.0)
	end
end

-- Someone picked up a controller mid-race: in they go, just behind the lead.
local function spawn_mid_race(r: any)
	local lead = Course.START_LINE
	for _, q in G.riders do
		if not q.out and q ~= r then lead = max(lead, q.bike.s) end
	end
	local s = max(Course.START_LINE, lead - 4.0)
	local cs, cd = Bike.clear_spot(G.course, s, G.course.trail_d(s), false)
	reset_rider(r, cs, cd, 5.0)
	r.bike.invulnerable = Bike.INVULNERABLE * 1.5
end

-- Make the riders match the engine's players: people and computer players.
local function sync_roster()
	local list = players.list()
	local seen: { [number]: boolean } = {}
	for _, p in list do
		seen[p.id] = true
		local mine = nil
		for _, r in G.riders do
			if r.id == p.id then mine = r end
		end
		if mine then
			if mine.human then mine.name = p.name end
		else
			local r = add_rider(p)
			if r and G.course and G.phase ~= "loading" then
				if G.phase == "countdown" then
					spawn_riders()
				else
					spawn_mid_race(r)
				end
				hud_.toast(string.upper(r.name) .. " IS IN", r.color)
				audio.play("join")
			end
		end
	end
	for i = #G.riders, 1, -1 do
		local r = G.riders[i]
		if not seen[r.id] then
			r.view.hide()
			table.remove(G.riders, i)
		end
	end
end

-- ── Rounds ──────────────────────────────────────────────────────────────────

local function enter(phase: string)
	G.phase = phase
	G.phase_time = 0.0
end

local function start_round()
	G.round_number += 1
	G.lives = tonumber(opt("lives")) or 3
	G.rounds_to_win = tonumber(opt("rounds")) or 3
	spawn_riders()
	focus_s = Course.START_LINE - 4.0
	G.race_time = 0.0
	G.round_winner = nil
	out_order = 0
	hud_.shout("", Hud.SUN, 150)
	enter("countdown")
	audio.play("count")
end

-- Show the card and put the next mountain behind it.
local function start_loading(kicker: string)
	for _, r in G.riders do r.view.hide() end
	load = { stage = "course", time = 0.0 }
	hud_.loading = { kicker = kicker, title = if job then job.name else "Downhill Rush", sub = "LAST ONE ON SCREEN WINS", progress = 0.0 }
	hud_.shout("", Hud.SUN, 150)
	enter("loading")
end

local function loading(dt: number)
	load.time += dt
	local card = hud_.loading
	if load.stage == "course" then
		if job and job.key ~= course_key() then job = nil end
		if not job then
			start_job()
			return
		end
		card.title = job.name
		card.progress = job.course.progress() * 0.3
		if job.course.step(24) then load.stage = "swap" end
	elseif load.stage == "swap" then
		local c = job.course
		G.course = c
		hud_.mountain = job.name
		job = nil
		audio.silence()
		mountain.set_course(c)
		traffic.set_course(c)
		marks.clear()
		landing.clear()
		set_weather(c)
		focus_s = Course.START_LINE + 2.0
		focus_d = 0.0
		ahead = 0.0
		cam_yaw = c.view_heading(10.0)
		load.stage = "chunks"
	else
		local done = mountain.update(focus_s, LOAD_BUDGET)
		card.progress = 0.3 + mountain.progress(focus_s) * 0.7
		if done and load.time > 1.0 then
			load = nil
			hud_.loading = nil
			start_round()
		end
	end
end

local function end_round(winner: any)
	G.round_winner = winner
	G.match_winner = nil
	if winner then
		winner.wins += 1
		if winner.wins >= G.rounds_to_win then G.match_winner = winner end
	end
	if G.match_winner then
		local ranked = table.clone(G.riders)
		table.sort(ranked, function(a, b) return a.wins > b.wins end)
		local lines = {}
		for _, r in ranked do table.insert(lines, string.upper(r.name) .. "   " .. r.wins) end
		hud_.shout(string.upper(winner.name) .. "\nWINS IT ALL!", winner.color, 110, table.concat(lines, "\n"))
		audio.play("match")
		audio.play("cowbell")
		game.finish()
		enter("match_over")
	else
		if winner then
			hud_.shout(hud_.win_line(winner.name), winner.color, 96, "NEXT MOUNTAIN INCOMING")
			audio.play("win")
			audio.play("cowbell")
		end
		enter("round_over")
	end
	game.log(string.format("Round %d on %s after %.1fs: %s", G.round_number, hud_.mountain, G.race_time, if winner then winner.name else "nobody"))
end

local function lose_life(r: any)
	if r.out or r.respawn_left > 0.0 then return end
	r.lives = max(0, r.lives - 1)
	r.offscreen = 0.0
	if r.lives == 0 then
		r.out = true
		out_order += 1
		r.out_rank = out_order
		hud_.eliminated(r.name, r.color)
		audio.play("out")
		if r.human then players.rumble(r.id, 0.9, 0.5) end
	else
		r.respawn_left = RESPAWN_DELAY
		audio.play("life")
		if r.human then players.rumble(r.id, 0.6, 0.25) end
	end
end

local function respawn_rider(r: any)
	local c = G.course
	local at = clamp(focus_s - 2.0, Course.START_LINE, c.length - 35.0)
	local s, d = Bike.clear_spot(c, at, c.trail_d(at), true)
	reset_rider(r, s, d, 5.0)
	r.bike.invulnerable = Bike.INVULNERABLE * 1.5
	local x, y, z = c.world(s, d)
	audio.play("respawn", vec(x, y, z))
end

-- ── Camera ──────────────────────────────────────────────────────────────────

local function update_camera(dt: number)
	local c = G.course
	local lead, last, sum_d, count = -huge, huge, 0.0, 0
	for _, r in G.riders do
		if not r.out then
			lead = max(lead, r.bike.s)
			last = min(last, r.bike.s)
			sum_d += r.bike.d
			count += 1
		end
	end
	local riding = G.phase == "race" or G.phase == "round_over" or G.phase == "match_over"
	local want_ahead = 0.0
	if riding and count > 0 then
		want_ahead = if count == 1 then 14.0 else clamp(10.0 - (lead - last) * 0.5, 2.0, 10.0)
	elseif riding then
		want_ahead = ahead -- Everyone's out: hold the shot.
	end
	ahead = lerp(ahead, want_ahead, 1.0 - exp(-dt * 1.2))
	if not riding then
		focus_s = lerp(focus_s, Course.START_LINE + 2.0, 1.0 - exp(-dt * 3.0))
	elseif count > 0 then
		local follow = lerp(focus_s, lead, 1.0 - exp(-dt * 4.0))
		if G.phase == "race" then
			-- The camera never dawdles: it sets a pace, and the pace picks up.
			local pace = min(c.pace[1] + G.race_time * c.pace[2], c.pace[3])
			focus_s = max(focus_s + pace * dt, follow)
		else
			focus_s = max(focus_s, follow)
		end
	end
	if count > 0 then focus_d = lerp(focus_d, clamp(sum_d / count, -14.0, 14.0), 1.0 - exp(-dt * 1.5)) end
	focus_s = min(focus_s, c.total - 30.0)
	cam_yaw += wrap(c.view_heading(focus_s) - cam_yaw) * (1.0 - exp(-dt * 1.8))
	local at = if riding then focus_s - 4.0 + ahead else focus_s
	local x, y, z = c.world(at, focus_d, c.base_height(at))
	local centre = vec(x, y, z)
	-- Up the screen is down the mountain, turned an eighth so the slope runs
	-- from the top left to the bottom right.
	local a = cam_yaw - math.rad(45.0)
	local up_dir = -vec(sin(a), 0, cos(a))
	cam_target = centre
	cam_pos = centre - up_dir * CAMERA_BACK + UP * CAMERA_UP
end

-- Where a world point shows on screen, 0..1 from the top left; nil behind
-- the camera. Our own sums, so the referee does not depend on a frame.
local function on_screen(p: vector): (number?, number?)
	local f = normalize(cam_target - cam_pos)
	local r = normalize(cross(f, UP))
	local u = cross(r, f)
	local v = p - cam_pos
	local depth = dot(v, f)
	if depth < 0.5 then return nil, nil end
	local t = tan(math.rad(CAMERA_FOV) * 0.5) * depth
	return 0.5 + dot(v, r) / (t * aspect) * 0.5, 0.5 - dot(v, u) / t * 0.5
end

-- ── Controls ────────────────────────────────────────────────────────────────

-- The stick as a direction on screen, turned into steering: point where you
-- want to go and the bike turns that way.
local function aim_steer(b: any, x: number, y: number): number
	local len = sqrt(x * x + y * y)
	if len < DEADZONE then return 0.0 end
	local f = normalize(cam_target - cam_pos)
	local right = normalize(cross(f, UP))
	local up = cross(right, f)
	local screen_up = vec(up.x, 0, up.z)
	local want = right * x + screen_up * y / max(dot(screen_up, screen_up), 0.01)
	local facing = G.course.heading(b.s) - b.psi - b.yaw
	local err = wrap(atan2(want.x, want.z) - facing)
	return clamp(-err * 3.5, -1.0, 1.0) * min(1.0, len * 1.3)
end

local function rider_input(r: any, input: any): (number, number, number, boolean)
	local i = input[r.id]
	if not i then return 0, 0, 0, false end
	local held = i.held
	local x, y = i.move_x, i.move_y
	if held.left then x = -1.0 end
	if held.right then x = 1.0 end
	if abs(x) < DEADZONE then x = 0.0 end
	if abs(y) < DEADZONE then y = 0.0 end
	local pedal = held.right_trigger or held.west or held.right_shoulder or held.up
	local brake = held.left_trigger or held.east or held.left_shoulder or held.down
	local steer
	if r.keys then
		-- Keys: left and right turn the bars, up pedals, down brakes.
		steer = x
		pedal = pedal or y > 0.5
		brake = brake or y < -0.5
	else
		steer = aim_steer(r.bike, x, y)
	end
	local hop = held.south and not r.hop_held
	r.hop_held = held.south
	return steer, if pedal then 1.0 else 0.0, if brake then 1.0 else 0.0, hop
end

-- ── A tick ──────────────────────────────────────────────────────────────────

local function rider_pos(r: any): vector
	local x, y, z = G.course.world(r.bike.s, r.bike.d, r.bike.y + 0.8)
	return vec(x, y, z)
end

-- What a rider's last physics step did that can be heard or seen.
local function rider_events(r: any)
	local b = r.bike
	if b.hopped then audio.play("hop", r.at) end
	if b.landed then
		audio.play("land", r.at, clamp(b.impact / 6.0, 0.3, 1.5), { hard = if b.hard_landing then 1 else 0 })
		if dust_look and b.impact > 3.0 then
			dust(r.at - vec(0, 0.7, 0), 16, 3.0, 0.4)
		end
		if r.human and b.hard_landing then players.rumble(r.id, 0.5, 0.15) end
	end
	if b.knocked > 0.5 then audio.play("knock", r.at, clamp(b.knocked / 4.0, 0.4, 1.4)) end
	if b.scrape > 0.3 then audio.play("scrape", r.at, clamp(b.scrape / 3.0, 0.4, 1.3)) end
	if b.wet and not r.was_wet and b.v > 2.0 then
		audio.play("splash", r.at, clamp(b.v / 8.0, 0.4, 1.3))
		drops(r.at - vec(0, 0.6, 0), 60, 4.5, r.view.going * (b.v * 0.4))
	end
	r.was_wet = b.wet
	if b.crashes > r.seen_crashes then
		r.seen_crashes = b.crashes
		audio.play("crash", r.at)
		audio.play("ouch", r.at)
		if r.human then players.rumble(r.id, 1.0, 0.35) end
		if G.phase == "race" then lose_life(r) end
	end
end

local function referee()
	local c = G.course
	local alive = {}
	for _, r in G.riders do
		if r.out then continue end
		local b = r.bike
		if r.respawn_left > 0.0 then
			table.insert(alive, r)
			continue
		end
		if b.s >= c.length and not r.finished and not b.crashed then
			r.finished = true
			end_round(r)
			return
		end
		local x, y = on_screen(r.at)
		local off = not x or not y or y < -0.013 or y > 1.013 or x < -0.008 or x > 1.008
		local gone = off and b.s < focus_s
		r.offscreen = if gone then r.offscreen + PHYSICS_DT else 0.0
		if r.offscreen > 0.2 and b.invulnerable <= 0.0 then
			lose_life(r)
			hud_.poof(clamp(x or 0.5, 0.03, 0.97), clamp(y or 0.03, 0.03, 0.93), r.color)
			audio.play("poof")
			if r.out then continue end
		end
		table.insert(alive, r)
	end
	if #G.riders > 1 and #alive <= 1 then
		local winner = alive[1]
		if not winner then
			-- Everyone went at once: the last one out takes it.
			for _, r in G.riders do
				if not winner or r.out_rank > winner.out_rank then winner = r end
			end
		end
		end_round(winner)
	elseif #G.riders == 1 and #alive == 0 then
		end_round(nil)
	end
end

local function physics(input: any)
	local c = G.course
	local racing = G.phase == "race"
	-- Controls and bots think once a tick; the bikes step twice.
	for _, r in G.riders do
		r.steer, r.pedal, r.brake, r.hop = 0, 0, 0, false
		if r.out or r.respawn_left > 0.0 then continue end
		if r.bot then
			r.steer, r.pedal, r.brake, r.hop = r.bot.think(r.bike, c, PHYSICS_DT * SUBSTEPS)
		else
			r.steer, r.pedal, r.brake, r.hop = rider_input(r, input)
		end
	end
	local bikes = {}
	for _ = 1, SUBSTEPS do
		if racing then G.race_time += PHYSICS_DT end
		local lead = Course.START_LINE
		table.clear(bikes)
		for _, r in G.riders do
			if r.out then continue end
			local b = r.bike
			if racing and r.respawn_left > 0.0 then
				Bike.step(b, c, 0, 0, 0, false, PHYSICS_DT)
				r.respawn_left -= PHYSICS_DT
				if r.respawn_left <= 0.0 then respawn_rider(r) end
				continue
			end
			Bike.step(b, c, r.steer, r.pedal, r.brake, r.hop, PHYSICS_DT)
			r.hop = false
			r.at = rider_pos(r)
			rider_events(r)
			if not r.out and r.respawn_left <= 0.0 then
				table.insert(bikes, b)
				lead = max(lead, b.s)
			end
		end
		-- Riders bump each other.
		for i, a in G.riders do
			if a.out or a.bike.crashed or a.respawn_left > 0.0 then continue end
			for j = i + 1, #G.riders do
				local o = G.riders[j]
				if o.out or o.bike.crashed or o.respawn_left > 0.0 then continue end
				Bike.collide(a.bike, o.bike)
			end
		end
		traffic.step(bikes, lead, PHYSICS_DT)
		-- A car or a bear may have knocked someone off in that step.
		for _, r in G.riders do
			if not r.out and r.bike.crashes > r.seen_crashes then rider_events(r) end
		end
		if racing then referee() end
		if G.phase ~= "race" then racing = false end
	end
end

-- Tyres on screen, for the one rolling sound they share, and the dust they
-- kick up.
local tyres = { speed = 0.0, slip = 0.0, loose = 0.0, soft = 0.0, wet = 0.0, coast = 0.0, count = 0 }
local function ride_feel()
	local c = G.course
	local t = tyres
	t.speed, t.slip, t.loose, t.soft, t.wet, t.coast, t.count = 0, 0, 0, 0, 0, 0, 0
	local snow = c.biome == "snow"
	for _, r in G.riders do
		local b = r.bike
		if r.out or r.respawn_left > 0.0 or b.crashed or not b.grounded then continue end
		t.count += 1
		t.speed += b.v
		t.slip = max(t.slip, b.skid)
		local sf = b.surface
		t.loose += if sf == Course.SCREE then 1.0 elseif sf == Course.DIRT or sf == Course.TRAIL then 0.6 elseif sf == Course.GRASS then 0.3 else 0.05
		t.soft += if snow then 1.0 elseif sf == Course.GRASS then 0.7 elseif sf == Course.ROCK or sf == Course.ASPHALT then 0.0 else 0.25
		if b.wet then t.wet += 1 end
		if b.pedaling < 0.1 and b.v > 2.0 then t.coast += 1 end
		-- Wheels through water leave a wake and throw spray.
		for w = 1, 2 do
			local at = r.view.wet[w]
			if at and b.v > 0.5 then
				fx.water(r.slot * 2 + w, at, clamp(b.v / 13.0, 0.15, 0.75))
				if b.v > 3.0 and tick_n % 3 == w then
					drops(at, 24, 2.0 + b.v * 0.35, r.view.going * (b.v * 0.35))
				end
			end
		end
		-- Dust off a sliding tyre.
		if b.skid > 0.45 and b.v > 3.0 and dust_look and not b.wet then
			r.dust += 1
			if r.dust % 5 == 0 then
				dust(r.at - vec(0, 0.75, 0), 4, 1.6, 0.35, r.view.going * (b.v * 0.25))
			end
		end
	end
	if t.count > 0 then
		local n = t.count
		t.speed, t.loose, t.soft, t.wet, t.coast = t.speed / n, t.loose / n, t.soft / n, t.wet / n, t.coast / n
	end
end

local function nearest_car(): vector?
	local best, pos = huge, nil
	for _, car in traffic.cars do
		if car.pos then
			local d = magnitude(car.pos - cam_target)
			if d < best then
				best, pos = d, car.pos
			end
		end
	end
	return pos
end

-- The closest stream to the middle of the picture, for the sound of it.
local water_near: vector? = nil
local function nearest_water()
	local c = G.course
	local best, near = 60.0, nil
	for _, st in c.streams do
		if abs(st.s - focus_s) < 70.0 then
			local x, y, z = c.world(c.stream_line(st, focus_d), focus_d)
			local at = vec(x, y, z)
			local far = magnitude(at - cam_target)
			if far < best then best, near = far, at end
		end
	end
	water_near = near
end

local function init()
	mountain = Mountain.new()
	traffic = Traffic.new()
	marks = Marks.new()
	landing = Landing.new()
	audio = Audio.new()
	hud_ = Hud.new()
	for i = 1, MAX_RIDERS do views[i] = Rider.new(i) end
	for _, color in { "#a58a66", "#e8eef2", "#c9a36e" } do world.warm("cube", { color = color, roughness = 1.0, emissive = 0 }) end
	world.warm("cube", { color = "#cfe6f2", roughness = 0.3, emissive = 0 })
	-- What the mountain's animals and people sound like.
	traffic.on = function(event: string, s: number, d: number, kind: string?)
		local x, y, z = G.course.world(s, d)
		local at = vec(x, y + 1, z)
		if event == "spook" then
			audio.play(kind or "sheep", at)
		elseif event == "animal_hit" then
			audio.play(kind or "sheep", at, 1.4)
		elseif event == "boulder" then
			audio.play("thud", at, 1.3)
		elseif event == "boulder_hit" then
			audio.play("car_hit", at)
		elseif event ~= "car" then
			audio.play(event, at)
		end
	end
	table.clear(G.riders)
	G.round_number = 0
	G.course = nil
	job = nil
	sync_roster()
	for _, r in G.riders do r.keys = r.human and hud.key(r.id, "A") ~= nil end
	start_loading("DOWNHILL RUSH")
	hud_.loading.title = "Downhill Rush"
end

local function tick(dt: number, input: any)
	tick_n += 1
	G.phase_time += dt
	if G.phase == "loading" then
		loading(dt)
		if G.course then
			update_camera(dt)
			camera.set(1, { pos = cam_pos, target = cam_target, fov = CAMERA_FOV })
		end
		hud_.tick(dt, G)
		state.phase = G.phase
		return
	end
	local c = G.course
	if G.phase == "countdown" then
		for _, r in G.riders do
			-- Track the button so a held A doesn't hop at "go".
			local i = input[r.id]
			if i then r.hop_held = i.held.south end
			r.at = rider_pos(r)
		end
		-- The ground the bots will read as soon as they set off.
		c.warm_rough(Course.START_LINE, Course.START_LINE + 70.0, 2)
		if G.phase_time >= COUNTDOWN then
			enter("race")
			audio.play("go")
			audio.play("gate")
		elseif G.phase_time >= COUNTDOWN - 1.0 and G.phase_time - dt < COUNTDOWN - 1.0 then
			audio.play("count")
		end
	else
		physics(input)
		if G.phase == "round_over" and G.phase_time >= (if G.round_winner then ROUND_OVER else 0.0) then
			start_loading("NEXT MOUNTAIN")
			return
		elseif G.phase == "match_over" and G.phase_time >= MATCH_OVER then
			for _, r in G.riders do r.wins = 0 end
			G.round_number = 0
			start_loading("NEW MATCH")
			return
		end
	end
	-- Not in the first moments of a race, when every bot is choosing its line.
	if G.phase ~= "countdown" and not (G.phase == "race" and G.phase_time < 1.5) then prepare_next() end
	-- Show everything where the physics left it.
	local names = G.phase ~= "race" or G.phase_time < 4.0
	for _, r in G.riders do
		if r.out or (r.respawn_left > 0.0 and not r.bike.crashed) then
			r.view.hide()
			continue
		end
		r.view.pose(r.bike, c, dt)
		marks.sample(r.slot, r.bike, c)
		local x, y = on_screen(r.at)
		r.danger = 0.0
		r.tag = names
		if x and y and G.phase == "race" then
			-- Falling off the back (the top and the left of the picture).
			r.danger = max(clamp((0.2 - y) / 0.2, 0.0, 1.0), clamp((0.14 - x) / 0.14, 0.0, 1.0))
			if not names then r.tag = y > 0.75 or x < 0.08 or x > 0.92 end
		end
	end
	traffic.pose(focus_s, dt)
	ride_feel()
	weather_tick()
	-- Rolling boulders kick up dust each time they land.
	if dust_look and tick_n % 5 == 0 then
		for _, bo in traffic.boulders do
			dust(bo.pos - vec(0, 0.9, 0), 8, 2.4, 0.6)
		end
	end
	update_camera(dt)
	camera.set(1, { pos = cam_pos, target = cam_target, fov = CAMERA_FOV })
	-- A look at one rider from close by, for checking how things look
	-- (console: `lua state.look_cam = {rider, yaw, distance, height}`, the
	-- height as a part of the distance).
	local lc = state.look_cam
	if type(lc) == "table" and views[lc[1]] and views[lc[1]].shown then
		local at = views[lc[1]].head_at - vec(0, 1.6, 0)
		local a = lc[2] or 0.0
		local dist = lc[3] or 5.0
		camera.set(1, { pos = at + vec(sin(a) * dist, dist * (lc[4] or 0.45), cos(a) * dist), target = at, fov = 40 })
	end
	mountain.update(focus_s, BUILD_BUDGET)
	marks.update(dt, cam_target)
	landing.update(G.riders, c, cam_target)
	-- A wheel spins on in the air, so a jump rattles too.
	for _, r in G.riders do
		local b = r.bike
		local free = not (r.out or r.respawn_left > 0.0 or b.crashed) and b.pedaling < 0.1 and b.v > 1.0
		audio.hub(r.slot, if free then b.v else nil, r.at, r.human ~= nil and r.human ~= false, dt)
	end
	if tick_n % 12 == 0 then nearest_water() end
	audio.update(dt, cam_pos, cam_target, tyres, nearest_car(), water_near)
	hud_.tick(dt, G)
	if tick_n % 30 == 0 then
		for _, r in G.riders do r.keys = r.human and hud.key(r.id, "A") ~= nil end
	end
	state.phase = G.phase
	state.round = G.round_number
	state.mountain = hud_.mountain
	state.riders = #G.riders
	state.lead = floor(focus_s)
	state.weather = weather
	state.side = if G.course then floor(math.deg(G.course.screen_side(focus_s)) + 0.5) else 45
	for _, r in G.riders do
		if r.human then
			state.me = { s = floor(r.bike.s), lives = r.lives, out = r.out, crashes = r.bike.crashes }
			break
		end
	end
end

local function draw()
	local w, h = hud.size()
	if h > 0 then aspect = w / h end
	-- Store pictures show the mountain only (`lua state.no_hud = true`).
	if not state.no_hud then hud_.draw(G) end
end

return {
	init = init,
	tick = tick,
	draw = draw,
	player_joined = sync_roster,
	player_left = sync_roster,
	players_changed = sync_roster,
	options = OPTIONS,
	controls = { { "move", "Steer" }, { "RT", "Pedal" }, { "LT", "Brake" }, { "A", "Hop" } },
}
