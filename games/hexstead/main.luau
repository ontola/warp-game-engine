--!strict
-- Hexstead on Warp: settle a new hex island every game. The TV shows the
-- island big, in 3D: forests, pastures with sheep, farms with windmills,
-- clay pits with kilns, mountains with mines, harbours with boats, and the
-- players' villages and roads in their colours. Giant dice tumble onto the
-- beach, goods fly from the fields to the villages that earn them, and the
-- storm cloud rains on the field it blocks. Each player's phone holds their
-- cards and, on their turn, what they can do. Bots fill the table up to
-- three, and a player whose phone is away is played by a bot after 15 s.
-- The rules are lib/rules (a port of the Godot game's rules.gd, with trades
-- between players, harbours and the Long Road added).
local R = require("lib/rules")
local B = require("lib/bot")
local I = require("lib/island")
local Decor = require("lib/decor")
local Pieces = require("lib/pieces")
local Pool = require("lib/pool")
local Flags = require("lib/flags")
local Show = require("lib/show")
local Life = require("lib/life")
local Tv = require("lib/tv")
local rules_test = require("lib/rules_test")
local v = vector.create

local AWAY_GRACE = 15 -- seconds before a bot plays for a player without phone
local OFFER_SECONDS = 25 -- an offer nobody answers is taken back
local NEXT_ISLAND = 14 -- seconds of celebration before a new island
local BOT_NAMES = { "Bramble", "Cobble", "Thistle", "Juniper", "Marigold" }
local FAR = 30000 -- metres to where the next island is built, its sea out of sight

local SETTINGS = {
	{ key = "bot_seconds", label = "Seconds a bot thinks", kind = "number", default = 1.1, min = 0.2, max = 4 },
}
local OPTIONS = {
	{ id = "bots", label = "Bot speed", values = { "calm", "normal", "quick" }, default = "normal" },
}

-- Live islands and their effects; rebuilt from state.g after a reload.
local isl: any = nil
local show: any = nil
local next_isl: any = nil
local next_show: any = nil
local next_job: any = nil

local function bot_seconds(): number
	local s = game.setting("bot_seconds")
	if type(s) == "number" then return math.clamp(s, 0.2, 4) end
	local o = game.option("bots")
	return if o == "calm" then 1.8 elseif o == "quick" then 0.6 else 1.1
end

local function hex(c: vector): string
	return string.format("#%02x%02x%02x", math.floor(math.clamp(c.x, 0, 1) * 255 + 0.5),
		math.floor(math.clamp(c.y, 0, 1) * 255 + 0.5), math.floor(math.clamp(c.z, 0, 1) * 255 + 0.5))
end

local function key(id): string return tostring(id) end

-- Seats for a new island: everyone in the party, bots up to three.
local function roster_now()
	local out = {}
	for _, p in players.list() do
		if #out >= 6 then break end
		table.insert(out, { id = p.id, name = p.name, color = hex(p.color), bot = p.bot })
	end
	local k = 0
	while #out < 3 do
		k += 1
		table.insert(out, { id = -k, name = BOT_NAMES[(k - 1) % #BOT_NAMES + 1], bot = true })
	end
	-- Colours must differ on the board even when profiles agree.
	local used = {}
	for _, p in out do
		if used[p.color] then
			for _, c in R.COLORS do
				if not used[c] then p.color = c; break end
			end
		end
		used[p.color] = true
	end
	return out
end

local function g() return state.g end

local function viewer(): number?
	local list = players.list()
	return if #list > 0 then list[1].id else nil
end

local function connected(id): boolean
	return type(id) == "number" and id > 0 and phone.connected(id)
end

-- Does a bot play this seat's move now?
local function bot_plays(i: number): boolean
	local p = g().players[i]
	if p.bot or state.left[key(p.id)] then return true end
	if connected(p.id) then return false end
	return state.away >= AWAY_GRACE
end

-- ------------------------------------------------------------ phones

local function send_view(p)
	if connected(p.id) then phone.send(p.id, R.view(state.g, p.index)) end
end

local function broadcast()
	for _, p in g().players do send_view(p) end
end

-- ------------------------------------------------------------ islands

local function seed_for(n: number): number
	return (state.base_seed + n * 7919) % 2147483646 + 1
end

local function attach(new_isl, new_show)
	isl, show = new_isl, new_show
	isl.hints = isl.hints or {}
	Show.storm_to(show, state.g.storm, true)
	Flags.lower()
	Flags.faces(isl, state.left)
	Life.fleet(isl)
	Pieces.sync(isl, false)
	Tv.bind(isl, show)
	-- The whole island and its ships in one sun map, so no shadow changes
	-- as the TV camera zooms.
	light.set({ shadow_area = { at = isl.at, radius = 170 } })
end

-- A whole island at once (the first one, while loading).
local function build_now(gg, at: vector, seed: number)
	local new_isl, job = I.build(gg, at, seed)
	while not job() do end
	return new_isl, Show.new(new_isl)
end

-- The first island, and spares of every mesh a game can need: from here on
-- nothing new is ever made, so the picture never stops.
local function first_island(at: vector, seed: number)
	local new_isl, new_show = build_now(state.g, at, seed)
	attach(new_isl, new_show)
	I.reserve(isl)
	Pieces.reserve()
	Flags.reserve(isl, Life.SEATS, R.LIMIT.hamlet + R.LIMIT.town)
	Life.reserve(isl)
	Pool.start()
end

-- The next island rises far away while everyone still celebrates.
local function start_next()
	state.n += 1
	local seed = seed_for(state.n)
	local gg = R.create(roster_now(), seed)
	local at = v((state.n % 2) * FAR, 0, 0)
	local new_isl, job = I.build(gg, at, seed)
	next_isl, next_job = new_isl, job
	next_show = Show.new(new_isl)
	state.next_g = gg
	state.next_at = { at.x, at.y, at.z }
end

local function switch_to_next()
	local old_isl, old_show = isl, show
	state.g = state.next_g
	state.next_g = nil
	state.phase = "play"
	state.over = 0
	state.away = 0
	state.bot_clock = 0
	state.aim = nil
	Tv.reset()
	attach(next_isl, next_show)
	next_isl, next_show, next_job = nil, nil, nil
	if old_show then Show.remove(old_show) end
	if old_isl then
		Pieces.clear_targets(old_isl)
		for _, p in old_isl.pieces do Pieces.remove(p) end
		I.remove(old_isl)
	end
	Tv.cut()
	broadcast()
end

-- ------------------------------------------------------------ events

local function corner_world(id: number): vector
	local c = state.g.verts[id]
	return I.world(isl, c.x, c.y)
end

-- Show on the TV what just happened.
local function on_event(ev)
	local gg = state.g
	if ev.kind == "hamlet" or ev.kind == "town" or ev.kind == "road" then
		Pieces.sync(isl, true)
		sound.play("build", { db = -8 })
		local at = if ev.kind == "road" then (function()
			local e = gg.edges[ev.id]
			return (corner_world(e.a) + corner_world(e.b)) * 0.5
		end)() else corner_world(ev.id)
		Tv.focus(at, if ev.kind == "road" then 70 else 58, 2.4)
		if ev.kind == "hamlet" and ev.gift and #ev.gift > 0 then
			local got = {}
			for _, item in ev.gift do table.insert(got, { tile = item.tile, vert = ev.id, count = 1, res = item.res }) end
			Show.harvest(show, got)
		end
	elseif ev.kind == "roll" then
		Show.roll(show, ev.dice[1], ev.dice[2], gg.events)
		state.pending_roll = ev
		Tv.dice(Show.dice_spot(isl), Show.ROLL_TIME + 1.0)
	elseif ev.kind == "storm" then
		Show.storm_to(show, ev.id, false)
		local t = gg.tiles[ev.id]
		Tv.focus(I.world(isl, t.x, t.y), 110, 3.2)
	elseif ev.kind == "festival" then
		local pts = {}
		for _, c in gg.verts do
			if c.owner == ev.player then table.insert(pts, corner_world(c.id)) end
		end
		Show.fireworks(show, pts, gg.players[ev.player].color, 4)
		sound.play("fanfare", { db = -10 })
	elseif ev.kind == "win" then
		Pieces.sync(isl, true)
		local pts = {}
		for _, c in gg.verts do
			if c.owner == ev.player then table.insert(pts, corner_world(c.id)) end
		end
		Show.fireworks(show, pts, gg.players[ev.player].color, NEXT_ISLAND)
		sound.play("fanfare", { db = -6 })
		-- Their standard rises over their greatest village.
		local best
		for _, c in gg.verts do
			if c.owner == ev.player and (not best or (c.kind == "town" and best.kind ~= "town")) then best = c end
		end
		if best then
			isl.crown = corner_world(best.id) + v(0, 3, 0)
			Tv.win(isl.crown)
		end
		state.phase = "over"
		state.over = 0
		game.log(`{gg.players[ev.player].name} won Hexstead`)
	elseif ev.kind == "end" then
		sound.play("turn", { db = -12 })
	end
end

-- The dice have landed: the goods fly, or the storm strikes.
local function roll_landed(ev)
	if ev.sum == 7 then
		Show.lightning(show)
		Tv.focus(show.cloud and show.cloud.pos or Show.dice_spot(isl), 120, 2.5)
	elseif #ev.got > 0 then
		Show.harvest(show, ev.got)
		Tv.overview(2.2)
	end
	Tv.flash_number(ev.sum)
end

local function act(i: number, action): string
	local gg = state.g
	local why = R.act(gg, i, action)
	if why == "" then
		state.away = 0
		state.aim = nil
		if action.a == "offer" then state.offer_clock = 0 end
		on_event(gg.last_event)
		broadcast()
	end
	return why
end

-- ------------------------------------------------------------ bots

local function busy(): boolean
	if Show.dice_still(show) < 0.9 then return true end
	return Tv.busy()
end

local function bot_tick(dt: number)
	local gg = state.g
	if state.phase ~= "play" then return end
	state.bot_clock += dt
	state.away += dt
	if gg.offer then
		state.offer_clock += dt
		-- Bots answer after a moment; people without a phone say no.
		if state.offer_clock > 1.6 then
			for _, p in gg.players do
				if p.index ~= gg.offer.from and not R.contains(gg.offer.declined, p.index) then
					if p.bot or state.left[key(p.id)] then
						act(p.index, B.answer(gg, p.index) or { a = "decline" })
						return
					elseif not connected(p.id) and state.offer_clock > 8 then
						act(p.index, { a = "decline" })
						return
					end
				end
			end
		end
		local limit = if bot_plays(gg.offer.from) then 7 else OFFER_SECONDS
		if state.offer_clock > limit then act(gg.offer.from, { a = "cancel" }) end
		return
	end
	if busy() then return end
	if not bot_plays(gg.turn) then return end
	if state.bot_clock < bot_seconds() then return end
	state.bot_clock = 0
	local memo = state.memo[key(gg.turn)] or {}
	state.memo[key(gg.turn)] = memo
	local choice = B.choose(gg, gg.turn, memo) or { a = "end" }
	if choice.a == "end" then memo.offered = nil end
	if act(gg.turn, choice) ~= "" then act(gg.turn, { a = "end" }) end
end

-- ------------------------------------------------------------ hints

-- Show everyone where the phone player on turn may build.
local function update_hints()
	local gg = state.g
	if state.phase ~= "play" or bot_plays(gg.turn) then
		Pieces.clear_targets(isl)
		return
	end
	local legal = R.legal(gg, gg.turn)
	local p = gg.players[gg.turn]
	local aim = state.aim
	local kind = if gg.phase == "setup_hamlet" then "hamlet" elseif gg.phase == "setup_road" then "road"
		elseif gg.phase == "storm" then "storm" elseif aim then aim.kind else nil
	if not kind or type(legal[kind]) ~= "table" then
		Pieces.clear_targets(isl)
		return
	end
	local chosen = if aim and aim.kind == kind then aim.id else 0
	Pieces.targets(isl, kind, legal[kind], chosen, p.color)
	if chosen ~= 0 then
		local at
		if kind == "storm" then
			local t = gg.tiles[chosen]
			at = I.world(isl, t.x, t.y)
		elseif kind == "road" then
			local e = gg.edges[chosen]
			at = (corner_world(e.a) + corner_world(e.b)) * 0.5
		else
			at = corner_world(chosen)
		end
		Tv.aim(at)
	else
		Tv.aim(nil)
	end
end

-- ------------------------------------------------------------ hooks

local function init()
	-- A new match (a party host's `prepare`, New round) clears the world but
	-- keeps the modules' locals: forget every entity they remember.
	isl, show, next_isl, next_show, next_job = nil, nil, nil, nil, nil
	Pool.reset()
	Show.reset()
	Life.reset()
	Flags.reset()
	Decor.warm()
	Show.init()
	Life.init()
	state.base_seed = random.int(1, 2000000000)
	state.n = 0
	state.left = {}
	state.memo = {}
	state.away = 0
	state.bot_clock = 0
	state.offer_clock = 0
	state.phase = "play"
	state.over = 0
	local seed = seed_for(0)
	state.g = R.create(roster_now(), seed)
	first_island(v(0, 0, 0), seed)
	Tv.cut()
end

local function tick(dt: number, input)
	local t = game.time()
	if not isl then
		-- After a reload: build the island of the game in progress.
		Show.init()
		Life.init()
		first_island(v(0, 0, 0), state.g.seed)
	end
	I.tick(isl, dt, t)
	Pieces.tick(isl, dt)
	Pieces.tick_targets(isl, t)
	Show.tick(show, dt, t)
	Life.tick(isl, dt, t, Tv.eye())
	if state.pending_roll and Show.dice_still(show) >= 0 then
		local ev = state.pending_roll
		state.pending_roll = nil
		roll_landed(ev)
	end
	-- A player at a controller without a phone: A lets the bot play now.
	local gg = state.g
	if state.phase == "play" then
		local p = gg.players[gg.turn]
		local inp = input[p.id]
		if inp and inp.pressed.south and not connected(p.id) then state.away = AWAY_GRACE end
	end
	bot_tick(dt)
	update_hints()
	if state.phase == "over" then
		state.over += dt
		if state.over > 2 and not next_job and not state.next_g then start_next() end
		-- A few steps of the next island per tick, so the picture never stops.
		if next_job and next_job() then next_job = false end
		if state.over > NEXT_ISLAND and next_job == false then switch_to_next() end
	end
	Tv.tick(dt, t, viewer())
	Flags.tick(isl, dt, t, Tv.eye(), if gg.winner ~= 0 then gg.winner else gg.turn, isl.crown)
end

local function draw()
	Tv.draw(state, viewer(), bot_plays, connected, AWAY_GRACE)
end

local function phone_message(p, data)
	if type(data) ~= "table" then return end
	local gg = state.g
	local i = 0
	for _, s in gg.players do
		if s.id == p.id then i = s.index end
	end
	if i == 0 then
		phone.send(p.id, { t = "error", text = "You join on the next island." })
		return
	end
	if data.a == "sync" then
		send_view(gg.players[i])
		return
	end
	if data.a == "aim" then
		if i == gg.turn then
			state.aim = if (tonumber(data.id) or 0) ~= 0 or data.kind ~= "" then { kind = tostring(data.kind), id = tonumber(data.id) or 0 } else nil
			state.away = 0
		end
		return
	end
	if state.phase ~= "play" then return end
	local why = act(i, data)
	if why ~= "" then
		phone.send(p.id, { t = "error", text = why })
		send_view(gg.players[i])
	end
end

local function phone_changed(p, on: boolean)
	if on then
		for _, s in state.g.players do
			if s.id == p.id then send_view(s) end
		end
	end
end

-- Names follow the lobby live; colours stay with the seat for this island.
local function players_changed()
	for _, p in players.list() do
		for _, s in state.g.players do
			if s.id == p.id then s.name = p.name end
		end
	end
	if isl then Flags.faces(isl, state.left) end
	broadcast()
end

-- Someone left: a bot plays their colour from here on. Newcomers join on
-- the next island.
local function player_left(p)
	state.left[key(p.id)] = true
	if isl then Flags.faces(isl, state.left) end
end

local function player_joined(p)
	state.left[key(p.id)] = nil
	phone.send(p.id, { t = "error", text = "You join on the next island." })
end

-- Skip ahead: n bot moves at once (for pictures and tests).
local function fast(n: number)
	local memo = {}
	for _ = 1, n do
		if state.g.phase == "over" then break end
		rules_test.step(state.g, memo)
	end
	Pieces.sync(isl, false)
	Show.storm_to(show, state.g.storm, true)
	if state.g.phase == "over" then on_event(state.g.last_event) end
	broadcast()
end

-- Hold the camera still (pictures): look(x, y, z, tx, ty, tz), or look() to let go.
local function look(x: number?, y: number?, z: number?, tx: number?, ty: number?, tz: number?)
	Tv.fixed = if x then { v(x, y or 0, z or 0), v(tx or 0, ty or 0, tz or 0) } else nil
end

-- What the island holds (tests): pieces by kind, and roads in the rules.
local function census()
	local out: any = { road = 0, hamlet = 0, town = 0, rules_roads = 0 }
	for _, p in isl.pieces do
		out[p.kind] += 1
		if p.kind == "road" then out.at = { p.at.x, p.at.y, p.at.z } end
	end
	for _, e in state.g.edges do if e.owner ~= 0 then out.rules_roads += 1 end end
	local m, at = Pieces.road(isl, 1, "#ff0000")
	local id = m:spawn({ pos = at }, Pieces.ROAD_ROOM, false, "road")
	out.try = "ok"
	Pool.remove(id)
	out.late = Pool.late
	out.vertices = Pool.vertices()
	return out
end

-- Throw the dice for show (pictures): they land on a and b.
local function dice(a: number, b: number)
	Show.roll(show, a, b, 3)
	local at = Show.dice_spot(isl)
	return { at.x, at.y, at.z }
end

-- Frame the best example of a field or piece (pictures for the cards,
-- scripts/card-*.json).
local function portrait(what: string)
	local gg = state.g
	local at, best = nil, -math.huge
	local function try(p: vector, score: number)
		if score > best then at, best = p, score end
	end
	if what == "road" then
		for _, e in gg.edges do
			if e.owner ~= 0 then
				local a, b = corner_world(e.a), corner_world(e.b)
				-- One in the open, with no village, forest or farm beside it.
				local clutter = 0
				for _, id in { e.a, e.b } do
					if gg.verts[id].owner ~= 0 then clutter += 1 end
				end
				for _, id in e.tiles do
					local res = gg.tiles[id].res
					if res == "timber" or res == "grain" then clutter += 2 end
				end
				try((a + b) * 0.5, -clutter * 100 + math.abs(a.x - b.x))
			end
		end
	elseif what == "hamlet" or what == "town" or what == "festival" then
		for _, c in gg.verts do
			if c.owner ~= 0 and c.kind == (if what == "hamlet" then "hamlet" else "town") then
				local woods = 0
				for _, id in c.tiles do
					if gg.tiles[id].res == "timber" then woods += 1 end
				end
				try(corner_world(c.id), corner_world(c.id).z - woods * 60)
			end
		end
		if what == "festival" and at then Show.fireworks(show, { at }, "#ff8a5a", 6) end
	else
		for _, t in gg.tiles do
			if t.res == what then try(I.world(isl, t.x, t.y), t.y - math.abs(t.x) * 0.3) end
		end
	end
	if not at then return "none" end
	local p = v(at.x, 3, at.z)
	local d = ({ road = 26, hamlet = 27, town = 34, festival = 62, ore = 62, grain = 50, wool = 34, timber = 46 })[what] or 40
	local aim = p + v(0, ({ ore = 13, town = 5, festival = 17, timber = 6, hamlet = 2 })[what] or 2, 0)
	Tv.fixed = { p + v(d * 0.35, d * (if what == "ore" or what == "festival" then 0.4 elseif what == "road" then 0.95 else 0.62), d), aim }
	return "ok"
end

-- Every village gets a card from each of its fields (pictures).
local function harvest()
	local got = {}
	for _, c in state.g.verts do
		for _, id in c.tiles do
			if c.owner ~= 0 and state.g.tiles[id].res ~= "" and #got < 9 then
				table.insert(got, { tile = id, vert = c.id, count = 1, res = state.g.tiles[id].res })
			end
		end
	end
	Show.harvest(show, got)
end

local function new_island()
	if state.phase ~= "over" then
		state.phase = "over"
		state.over = NEXT_ISLAND - 3
	end
end

return {
	init = init,
	tick = tick,
	draw = draw,
	phone_message = phone_message,
	phone_changed = phone_changed,
	players_changed = players_changed,
	player_joined = player_joined,
	player_left = player_left,
	settings = SETTINGS,
	options = OPTIONS,
	controls = { { "phone", "Your cards and moves are on your phone" }, { "A", "No phone: let a bot play your turn now" } },
	debug = { dice = dice, census = census, fast = fast, look = look, selftest = rules_test.run, new_island = new_island, act = act, portrait = portrait, harvest = harvest, dolphins = Life.dolphins, ship = Life.ship, bare = Tv.bare },
}
