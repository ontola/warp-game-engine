--!strict
-- Goose Trail: the old goose game on a spiral of stepping stones round an
-- island, for the whole family. Throw the two dice from your phone (or A on
-- a controller); your goose, in a scarf of your lobby colour, hops along, flies on
-- from the goose stones, rests at the inn, falls in the well, gets lost in
-- the maze and fears the skeleton. First exactly on 63 wins.
local R = require("lib/rules")
local T = require("lib/trail")
local P = require("lib/pieces")
local Show = require("lib/show")
local Tv = require("lib/tv")
local rules_test = require("lib/rules_test")
local v = vector.create

local BOT_THINK = 1.1
-- A person whose phone is gone gets this long, then their goose throws by itself.
local AWAY_SECONDS = 20

local function key(id): string return tostring(id) end
local function hex(c: vector): string
	local function b(x: number) return math.clamp(math.floor(x * 255 + 0.5), 0, 255) end
	return string.format("#%02x%02x%02x", b(c.x), b(c.y), b(c.z))
end

local function seat_of(id): number?
	for i, p in state.g.players do
		if p.id == id then return i end
	end
	return nil
end

local function is_bot(i: number): boolean
	if state.autoplay then return true end
	local p = players.get(state.g.players[i].id)
	return p == nil or p.bot
end

-- Where every square lies on the phone's map (phone/art/map.webp, a picture
-- from above, MAP_WIDTH metres across, made with scripts/map.json), in percent.
local MAP_WIDTH = 34
local function trail(): { number }
	local out = {}
	for q = 0, R.LAST do
		local at = T.spot(q)
		for _, x in { at.x, at.z } do table.insert(out, math.floor((x / MAP_WIDTH + 0.5) * 10000 + 0.5) / 100) end
	end
	return out
end
local function view(p): any
	local g = state.g
	local me = seat_of(p.id)
	local list = {}
	for i, q in g.players do
		table.insert(list, { name = state.names[i], color = state.colors[i], pos = q.pos, rest = q.rest, stuck = q.stuck, bot = is_bot(i), you = i == me })
	end
	local last: any = nil
	if g.last then
		local e = g.last
		last = { player = e.player, dice = e.dice, from = e.from, to = e.to, note = e.note, freed = e.freed, steps = e.steps }
	end
	return {
		type = "state", revision = g.revision, phase = g.phase, you = me or 0, turn = g.turn, busy = state.show.busy,
		-- The dice lie still on the TV: the phone may show them too.
		landed = not state.show.busy or game.time() - state.show.t0 >= Show.dice_time(state) * 0.9,
		yours = me ~= nil and me == g.turn and g.phase == "play" and not state.show.busy,
		players = list, last = last, winner = g.winner, trail = trail(),
	}
end

local function publish()
	for _, p in players.list() do
		if not p.bot and phone.connected(p.id) then phone.send(p.id, view(p)) end
	end
end

-- The same company plays on with the geese it has: making them again would
-- stall the picture.
local function hatch(colors: { string })
	local flock = table.concat(colors, " ")
	if state.flock == flock then return end
	for _, id in world.find("goose") do world.remove(id) end
	state.geese, state.flock = {}, flock
	for i, c in colors do state.geese[i] = P.goose(c, i) end
end

local function new_game()
	local ids, names, colors = {}, {}, {}
	for _, p in players.list() do
		if #ids >= 6 then break end
		table.insert(ids, p.id)
		table.insert(names, p.name)
		table.insert(colors, hex(p.color))
	end
	state.g = R.new(ids)
	state.names, state.colors = names, colors
	state.show = Show.new()
	hatch(colors)
	state.bot_at = 0
	state.turn_at = game.time()
	state.over_at = 0
	publish()
end

-- Picture slots: 1..6 each goose's medal, 7 the leader on the pavilion.
local LEADER = 7
local function show_faces()
	local best, lead = 0, nil
	for i = 1, LEADER - 1 do
		local p = state.g.players[i]
		players.show_face(i, if p and players.get(p.id) then p.id else nil)
		if p then
			local pos = Show.shown(state, i)
			if pos > best then best, lead = pos, p.id end
		end
	end
	players.show_face(LEADER, if lead and players.get(lead) then lead else nil)
end

-- `power` 0..1 and `aim` -1..1 are how the dice were flicked: they move the
-- dice on the TV, never what they show.
local function throw(i: number, power: number?, aim: number?): string?
	local g = state.g
	if g.phase ~= "play" then return "The game is over." end
	if g.turn ~= i then return "It is not your turn." end
	if state.show.busy then return "Wait for the goose." end
	local a, b = random.int(1, 6), random.int(1, 6)
	local ev = R.throw(g, a, b)
	Show.play(state, ev, power or random.range(0.25, 0.7), aim or random.range(-0.6, 0.6))
	if g.phase == "over" then game.log(`{state.names[ev.player]} won Goose Trail`) end
	publish()
	return nil
end

local function init()
	sky.set("afternoon:clear")
	light.set({ sun = T.SUN, exposure = 13.65, fog_start = 26, fog_end = 190, fog_density = 0.0020 })
	post.set({ bloom = 0.3, vignette = 0.28, saturation = 1.08, contrast = 1.12 })
	T.build(11)
	T.medallions(LEADER)
	P.warm()
	fx.warm_explosions()
	state.dice = { P.die(), P.die() }
	state.cage = world.spawn("assets/isle/cage.glb", { visible = false, solid = false, tag = "scenery" })
	state.skeleton = world.spawn("assets/isle/skeleton.glb", { visible = false, solid = false, tag = "scenery" })
	camera.warm_lens()
	new_game()
end

local function tick(dt: number, input)
	local g = state.g
	for _, p in players.list() do
		local inp = input[p.id]
		if not p.bot and inp and inp.pressed.south then
			state.pads = state.pads or {}
			state.pads[key(p.id)] = true
			local i = seat_of(p.id)
			if g.phase == "over" then
				if game.time() - state.over_at > 3 then new_game() end
			elseif i then
				throw(i)
			end
		end
	end
	g = state.g
	if g.phase == "play" and not state.show.busy then
		local i = g.turn
		if is_bot(i) then
			if state.bot_at == 0 then state.bot_at = game.time() + BOT_THINK end
			if game.time() >= state.bot_at then
				state.bot_at = 0
				throw(i)
			end
		else
			-- Someone without an open phone never holds up the table; with a
			-- controller in hand they take their time.
			local id = g.players[i].id
			if not (state.pads and state.pads[key(id)]) and not phone.connected(id) and game.time() - state.turn_at > AWAY_SECONDS then
				throw(i)
			end
		end
	end
	local was = state.show.busy
	Show.tick(state, dt)
	show_faces()
	if state.show.busy and not state.show.told and game.time() - state.show.t0 >= Show.dice_time(state) * 0.9 then
		state.show.told = true
		publish()
	end
	if was and not state.show.busy then
		state.turn_at = game.time()
		if g.phase == "over" then state.over_at = game.time() end
		publish()
	end
end

local function whose(i: number): string
	if is_bot(i) then return `{state.names[i]} is throwing…` end
	local p = players.get(state.g.players[i].id)
	if p and phone.connected(p.id) then return `{state.names[i]}: throw on your phone` end
	return `{state.names[i]}: open the game on your phone, or press A`
end

-- A number from a phone, or nil: kept between `low` and `high`.
local function within(x: any, low: number, high: number): number?
	return if type(x) == "number" and x == x then math.clamp(x, low, high) else nil
end

local function phone_message(p, data)
	if type(data) ~= "table" then return end
	if data.action == "sync" then
		phone.send(p.id, view(p))
		return
	end
	local i = seat_of(p.id)
	if data.action == "throw" and i then
		local err = throw(i, within(data.power, 0, 1), within(data.aim, -1, 1))
		if err then
			phone.send(p.id, { type = "error", text = err })
			return
		end
	elseif data.action == "again" and state.g.phase == "over" and not state.show.busy then
		new_game()
		return
	end
	publish()
end

local function phone_changed(p, on: boolean)
	if on then phone.send(p.id, view(p)) end
end

local function players_changed()
	-- Before the first throw the table is rebuilt for the new party; later
	-- joiners watch this game and play the next.
	local thrown = false
	for _, q in state.g.players do
		if q.throws > 0 then thrown = true end
	end
	if not thrown then new_game() else publish() end
end

return {
	init = init,
	-- After an edit during a match: geese as the new code makes them.
	reload = function()
		state.flock = nil
		hatch(state.colors)
		-- A throw begun by the code before.
		state.show.yaw = state.show.yaw or { 0, 0 }
		state.show.power = state.show.power or 0.5
	end,
	tick = tick,
	draw = function()
		if not state.plain then Tv.draw(state, whose) end
	end,
	phone_message = phone_message,
	phone_changed = phone_changed,
	players_changed = players_changed,
	controls = { { "A", "Throw the dice" } },
	debug = {
	-- The camera for scripts/map.json: straight down, no geese, no overlay.
	map = function()
		local high = 160
		for _, id in world.find("goose") do world.set(id, { visible = false }) end
		state.look = { pos = v(0, high, 0.02), target = v(0, 0, 0), fov = math.deg(2 * math.atan(MAP_WIDTH / 2 / high)) }
		light.set({ sun = T.SUN, exposure = 13.2, fog_start = 900, fog_end = 1000, fog_density = 0 })
		state.plain = true
	end,
	trail = function() return trail() end,
		new_game = new_game,
		hidden = T.hidden,
		rolls = Show.rolls,
		selftest = rules_test.run,
		-- A fixed shot at a square: metres out from the middle, up and along
		-- the trail for the eye, then for what it looks at.
		look = function(square: number, eye: { number }, at: { number }, fov: number?)
			local function off(o: { number }): vector return T.spot(square) + T.out(square) * o[1] + v(0, o[2], 0) + T.dir(square) * (o[3] or 0) end
			state.look = { pos = off(eye), target = off(at), fov = fov or 45 }
		end,
		-- Force a throw for shots: debug.throw(a, b, from, power, aim) for whoever's turn it is.
		throw = function(a: number, b: number, at: number?, power: number?, aim: number?)
			local g = state.g
			if at then g.players[g.turn].pos = at end
			g.players[g.turn].throws = math.max(1, g.players[g.turn].throws)
			local ev = R.throw(g, a, b)
			Show.play(state, ev, power or 0.5, aim or 0)
			publish()
			return ev.note
		end,
	},
}
