--!strict
-- Hidden Armies: a hidden-rank battle board game for the big screen. Two
-- armies of sculpted figures face each other on a stone dais between their
-- castles. Your phone
-- shows your own ranks (and is where you set up and move); the TV shows only
-- standard bearers until two pieces meet. Then the camera drops between them, both
-- figures turn face up and fight it out: sparks, dragon fire, wizard bolts,
-- powder traps. Take the enemy Crown to win.
--
-- One person plays the house general; more people split into two teams that
-- share an army and take turns. A person without a phone plays on a
-- controller against the house (then the TV shows their ranks).
local R = require("lib/rules")
local Bot = require("lib/bot")
local F = require("lib/figures")
local B = require("lib/board")
local Show = require("lib/show")
local Tv = require("lib/tv")
local rules_test = require("lib/rules_test")
local v = vector.create

local BOT_THINK = 1.4
-- How long the table waits for someone with no open phone and no controller.
local AWAY_SECONDS = 25
local HIDDEN = v(0, -20, 0)

local function key(id): string return tostring(id) end
local function hex(c: vector): string
	local function b(x: number) return math.clamp(math.floor(x * 255 + 0.5), 0, 255) end
	return string.format("#%02x%02x%02x", b(c.x), b(c.y), b(c.z))
end
local function roll(lo: number, hi: number): number return random.int(lo, hi) end

-- ------------------------------------------------------------ teams

local function members(team: number): { any }
	local out = {}
	for _, id in state.teams[team].members do
		local p = players.get(id)
		if p then table.insert(out, p) end
	end
	return out
end

local function is_bot_team(team: number): boolean
	-- state.autoplay (console) lets the house play both sides: demos and shots.
	if state.autoplay then return true end
	return #members(team) == 0 or (function()
		for _, p in members(team) do
			if not p.bot then return false end
		end
		return true
	end)()
end

local function team_of(id): number?
	for t = 1, 2 do
		for _, m in state.teams[t].members do
			if m == id then return t end
		end
	end
	return nil
end

local function team_label(team: number): string
	local names = {}
	for _, p in members(team) do
		if not p.bot then table.insert(names, p.name) end
	end
	if #names == 0 then return "House" end
	return table.concat(names, " & ")
end

-- Who of a team moves now (members take turns, one move each).
local function mover(team: number): any
	local ms = {}
	for _, p in members(team) do
		if not p.bot then table.insert(ms, p) end
	end
	if #ms == 0 then return nil end
	return ms[(state.teams[team].turns % #ms) + 1]
end

-- A team's ranks may show on the TV only when the other side has nobody
-- who could peek: a person who plays on a controller against the house. A
-- phone that drops out for a moment shows nothing.
local function tv_team(): number
	for t = 1, 2 do
		local other = 3 - t
		if not is_bot_team(t) and is_bot_team(other) then
			for _, p in members(t) do
				if not p.bot and state.pads and state.pads[key(p.id)] and not phone.connected(p.id) then return t end
			end
		end
	end
	return 0
end

-- Whether this person is at the table: their phone page is open, or they
-- have used a controller this game. With neither, nobody can move for them.
local function here(id: number): boolean
	return phone.connected(id) or (state.pads ~= nil and state.pads[key(id)] == true)
end

-- Who the table waits for while nobody can act for them: the mover, or in
-- setup a team that is not ready and has nobody here. 0: nobody.
local function waiting_for(): number
	local g = state.g
	if state.show.busy then return 0 end
	if g.phase == "play" then
		local p = mover(g.turn)
		return if p and not here(p.id) then g.turn else 0
	elseif g.phase == "setup" then
		local anyone, missing = false, 0
		for t = 1, 2 do
			local present = false
			for _, p in members(t) do
				if not p.bot and here(p.id) then present = true end
			end
			anyone = anyone or present
			if not present and not state.teams[t].ready then missing = t end
		end
		-- With nobody here at all the armies wait: the phones are still loading.
		return if anyone then missing else 0
	end
	return 0
end

local function assign_teams()
	local people, bots = {}, {}
	for _, p in players.list() do
		if p.bot then table.insert(bots, p.id) else table.insert(people, p.id) end
	end
	local teams = { { members = {}, ready = false, turns = 0 }, { members = {}, ready = false, turns = 0 } }
	for i, id in people do table.insert(teams[((i - 1) % 2) + 1].members, id) end
	-- Bots fill a team nobody sits on.
	for t = 1, 2 do
		if #teams[t].members == 0 and #bots > 0 then table.insert(teams[t].members, table.remove(bots, 1)) end
	end
	state.teams = teams
end

-- ------------------------------------------------------------ phones

local function layout_of(team: number): { string }
	local home = R.home(team)
	local out = {}
	for i, c in home do
		local p = R.at(state.g, c[1], c[2])
		out[i] = if p then p.kind else "soldier"
	end
	return out
end

local function phone_view(p): any
	local g = state.g
	local team = team_of(p.id) or 0
	local you = { id = p.id, name = p.name, color = hex(p.color), team = team }
	local teams = {}
	for t = 1, 2 do
		local list = {}
		for _, m in members(t) do
			table.insert(list, { id = m.id, name = m.name, bot = m.bot, phone = m.bot or phone.connected(m.id) })
		end
		teams[t] = { name = F.TEAMS[t].name, label = team_label(t), ready = state.teams[t].ready, members = list, color = F.TEAMS[t].text, left = #R.view(g, 0) }
	end
	local alive = { 0, 0 }
	for _, q in g.pieces do
		if q.alive then alive[q.team] += 1 end
	end
	local moves: any = nil
	local active = mover(g.turn)
	local yours = g.phase == "play" and team == g.turn and active ~= nil and active.id == p.id and not state.show.busy
	if yours then
		moves = {}
		for _, q in g.pieces do
			if q.alive and q.team == team then
				local m = R.moves(g, q)
				if #m > 0 then moves[key(q.id)] = m end
			end
		end
	end
	local last: any = nil
	if g.last then
		local e = g.last
		last = { kind = e.kind, team = e.team, fx = e.fx, fy = e.fy, tx = e.tx, ty = e.ty, akind = e.akind, dkind = e.dkind, outcome = e.outcome, why = e.why }
	end
	return {
		type = "state", revision = g.revision, phase = g.phase, you = you, teams = teams,
		turn = g.turn, mover = if active then active.name else team_label(g.turn), yours = yours, busy = state.show.busy,
		board = R.view(g, team), moves = moves, last = last, alive = alive,
		fallen = { R.fallen(g, 1), R.fallen(g, 2) },
		layout = if g.phase == "setup" and team > 0 then layout_of(team) else nil,
		winner = g.winner, reason = g.reason,
	}
end

local function publish()
	for _, p in players.list() do
		if not p.bot and phone.connected(p.id) then phone.send(p.id, phone_view(p)) end
	end
end

-- ------------------------------------------------------------ figures

-- Picture slots: SEATS for each army's flag bearers, then one for each
-- army's great standards, which show whoever moves for it.
local SEATS = 4
local function slot_of(team: number, i: number): number return (team - 1) * SEATS + (i - 1) % SEATS + 1 end

local function show_faces()
	for t = 1, 2 do
		local m = members(t)
		for i = 1, SEATS do
			local p = m[(i - 1) % math.max(1, #m) + 1]
			players.show_face(slot_of(t, i), if p then p.id else nil)
		end
		-- The house has no seat: a bot's head in its army's colour.
		local p = mover(t) or m[1]
		players.show_face(2 * SEATS + t, if p then p.id else F.TEAMS[t].main)
	end
end

-- The standards fly harder for the army whose move it is.
local function fly(dt: number)
	for i, f in state.standards do
		local t = f.team
		f.wind += ((if state.g.phase == "play" and state.g.turn ~= t then 0.55 else 1.25) - f.wind) * math.min(1, dt * 1.5)
		f.at += dt * (0.55 + 0.45 * f.wind)
		f.flag.wave(f.at + i * 1.7, f.wind)
	end
end

local function spawn_figures()
	-- Every piece has both looks; only one shows.
	for _, id in world.find("figure") do world.remove(id) end
	state.figs = {}
	-- The bearers stay for good: their pictures are meshes, and a new mesh
	-- would stall a running game. A slot goes with a home square, never a rank.
	if not state.bearers then
		state.bearers = {}
		for i, p in state.g.pieces do
			local id, patch = F.bearer(p.team, slot_of(p.team, i))
			state.bearers[key(p.id)] = { id = id, patch = patch }
		end
	end
	for _, p in state.g.pieces do
		state.figs[key(p.id)] = { hidden = state.bearers[key(p.id)].id, patch = state.bearers[key(p.id)].patch, shown = F.spawn(p.kind, p.team), open = false, kind = p.kind }
	end
end

-- After a new setup the kinds of a team's pieces moved; rebuild their shown looks.
local function refit_figures()
	for _, p in state.g.pieces do
		local f = state.figs[key(p.id)]
		if f and f.kind ~= p.kind then
			world.remove(f.shown)
			f.shown = F.spawn(p.kind, p.team)
			f.kind = p.kind
		end
	end
	Show.settle(state)
end

local function new_game()
	state.g = R.new()
	assign_teams()
	for t = 1, 2 do
		R.place(state.g, t, Bot.layout(roll))
		state.teams[t].ready = is_bot_team(t)
	end
	for _, tag in { "mark", "rubble" } do
		for _, id in world.find(tag) do world.remove(id) end
	end
	state.show = Show.new()
	state.bot_at = 0
	state.away = 0
	state.cursor = { x = 3, y = 1, sel = 0 }
	state.over_at = 0
	state.again = {}
	spawn_figures()
	Show.settle(state)
	publish()
end

local function begin_if_ready()
	local g = state.g
	if g.phase ~= "setup" then return end
	if state.teams[1].ready and state.teams[2].ready then
		R.start(g)
		Show.intro(state)
		publish()
	end
end

local function apply(team: number, id: number, x: number, y: number): string?
	local g = state.g
	if state.show.busy then return "Wait for the battle to finish." end
	local ev, err = R.move(g, team, id, x, y)
	if not ev then return err end
	state.teams[team].turns += 1
	Show.play(state, ev)
	if g.phase == "over" then
		local w = g.winner
		game.log(if w == 0 then "Hidden Armies ended in a draw" else `{team_label(w)} ({F.TEAMS[w].name}) won Hidden Armies`)
	end
	publish()
	return nil
end

-- ------------------------------------------------------------ hooks

local function init()
	sky.set("afternoon:clear")
	light.set({ sun = B.SUN, exposure = 13.65 })
	post.set({ bloom = 0.3, vignette = 0.34, saturation = 1.08, contrast = 1.14 })
	world.warm("sphere", { color = "#bfe6ff", emissive = 6, surface = false })
	world.warm("cube", { color = "#bfe6ff", emissive = 6, surface = false })
	for _, m in { "shard_a", "shard_b", "shard_gold", "shard_silver" } do world.warm(`assets/court/{m}.glb`, {}) end
	Show.warm()
	fx.warm_explosions()
	F.warm()
	B.build(7)
	-- All face the big screen's camera.
	state.standards = {}
	for t = 1, 2 do
		for _, side in { -1, 1 } do
			local z = if t == 1 then 3.6 else -4.6
			table.insert(state.standards, { flag = F.standard(t, 2 * SEATS + t, v(side * 5.05, 0, z), math.pi), team = t, wind = 1, at = 0 })
		end
	end
	new_game()
end

local function controller(p, inp)
	if not inp then return end
	for _, down in inp.pressed do
		if down == true then
			state.pads = state.pads or {}
			-- The first button only sits down; then the TV says what they do.
			local new = not state.pads[key(p.id)] and state.g.phase == "setup"
			state.pads[key(p.id)] = true
			if new then return end
		end
	end
	if phone.connected(p.id) then return end
	local g = state.g
	local team = team_of(p.id)
	if not team then return end
	local pr = inp.pressed
	if g.phase == "setup" then
		if pr.south and not state.teams[team].ready then
			state.teams[team].ready = true
			begin_if_ready()
			publish()
		elseif pr.north and not state.teams[team].ready then
			R.place(g, team, Bot.layout(roll))
			refit_figures()
			publish()
		end
		return
	end
	if g.phase == "over" then
		if pr.south and game.time() - state.over_at > 3 then new_game() end
		return
	end
	local active = mover(g.turn)
	if g.turn ~= team or not active or active.id ~= p.id or state.show.busy then return end
	local c = state.cursor
	-- The camera sits behind the Sun army: up the screen is up the board for it.
	local s = if team == 1 then 1 else -1
	if pr.up then c.y = math.clamp(c.y + s, 0, 7) end
	if pr.down then c.y = math.clamp(c.y - s, 0, 7) end
	if pr.right then c.x = math.clamp(c.x + s, 0, 7) end
	if pr.left then c.x = math.clamp(c.x - s, 0, 7) end
	if pr.east then c.sel = 0 end
	if pr.south then
		local q = R.at(g, c.x, c.y)
		if q and q.team == team and #R.moves(g, q) > 0 then
			c.sel = q.id
		elseif c.sel ~= 0 then
			if apply(team, c.sel, c.x, c.y) == nil then c.sel = 0 end
		end
	end
end

local function tick(dt: number, input)
	local g = state.g
	for _, p in players.list() do
		if not p.bot then controller(p, input[p.id]) end
	end
	-- The house moves after a short think, once the board is calm.
	if g.phase == "play" and not state.show.busy and is_bot_team(g.turn) then
		if state.bot_at == 0 then state.bot_at = game.time() + BOT_THINK end
		if game.time() >= state.bot_at then
			state.bot_at = 0
			local id, x, y = Bot.choose(g, g.turn, roll)
			if id then apply(g.turn, id, x :: number, y :: number) end
		end
	else
		state.bot_at = 0
	end
	-- A person without an open phone or a controller never holds up the table:
	-- the house sets up or moves for them, one move at a time.
	local missing = waiting_for()
	state.away = if missing == 0 then 0 else (state.away or 0) + dt
	if state.away >= AWAY_SECONDS then
		state.away = 0
		if g.phase == "setup" then
			state.teams[missing].ready = true
			begin_if_ready()
			publish()
		else
			local id, x, y = Bot.choose(g, missing, roll)
			if id then apply(missing, id, x :: number, y :: number) end
		end
	end
	local was = state.show.busy
	Show.tick(state, dt)
	Show.marks(state, tv_team())
	show_faces()
	fly(dt)
	local lit = B.burn(game.time(), game.tick())
	for _, l in Show.lights(state) do table.insert(lit, l) end
	lights.set(lit)
	if was and not state.show.busy then
		if g.phase == "over" and state.over_at == 0 then state.over_at = game.time() end
		publish()
	end
end

local function phone_message(p, data)
	if type(data) ~= "table" then return end
	local g = state.g
	local team = team_of(p.id)
	local action = data.action
	if action == "sync" then
		phone.send(p.id, phone_view(p))
		return
	end
	if not team then
		phone.send(p.id, { type = "error", text = "You are watching this battle." })
		return
	end
	if action == "swap" and g.phase == "setup" and not state.teams[team].ready then
		local a, b = tonumber(data.a), tonumber(data.b)
		local l = layout_of(team)
		if a and b and l[a] and l[b] then
			l[a], l[b] = l[b], l[a]
			R.place(g, team, l)
			Show.settle(state)
		end
	elseif action == "shuffle" and g.phase == "setup" and not state.teams[team].ready then
		R.place(g, team, Bot.layout(roll))
		Show.settle(state)
	elseif action == "ready" and g.phase == "setup" then
		state.teams[team].ready = data.ready == true
		begin_if_ready()
	elseif action == "move" then
		local active = mover(g.turn)
		if g.turn ~= team or not active or active.id ~= p.id then
			phone.send(p.id, { type = "error", text = "It is not your move." })
			return
		elseif data.revision ~= g.revision then
			phone.send(p.id, { type = "error", text = "The board changed. Try again." })
			phone.send(p.id, phone_view(p))
			return
		else
			local err = apply(team, tonumber(data.piece) or 0, tonumber(data.x) or -1, tonumber(data.y) or -1)
			if err then
				phone.send(p.id, { type = "error", text = err })
				return
			end
		end
	elseif action == "again" and g.phase == "over" and not state.show.busy then
		new_game()
		return
	end
	-- Pieces may have been re-placed: the figures follow.
	if g.phase == "setup" then refit_figures() end
	publish()
end

local function phone_changed(p, on: boolean)
	if on then
		state.phones = true
		phone.send(p.id, phone_view(p))
	end
	publish()
end

local function players_changed()
	if state.g.phase == "setup" then
		new_game()
	else
		publish()
	end
end

return {
	init = init,
	tick = tick,
	draw = function()
		local missing = waiting_for()
		Tv.draw(state, tv_team(), mover, if missing > 0 then AWAY_SECONDS - (state.away or 0) else nil)
	end,
	phone_message = phone_message,
	phone_changed = phone_changed,
	players_changed = players_changed,
	controls = { { "move", "Move the cursor (no phone)" }, { "A", "Select, move, ready" }, { "B", "Drop the selection" }, { "Y", "New setup" } },
	debug = {
		selftest = rules_test.run, apply = apply, new_game = new_game, go = begin_if_ready,
		-- Stage a battle in mid-field for shots: team 1's `a` attacks team 2's `b`.
		duel = function(a: string, b: string, x: number?)
			local g = state.g
			if g.phase == "setup" then
				state.teams[1].ready, state.teams[2].ready = true, true
				begin_if_ready()
				state.show.busy = false
			end
			local cx = x or 3
			local pa, pb
			for _, p in g.pieces do
				if p.alive and p.team == 1 and p.kind == a and not pa then pa = p end
				if p.alive and p.team == 2 and p.kind == b and not pb then pb = p end
			end
			assert(pa and pb, "no such pieces")
			for _, p in g.pieces do
				if p.alive and p ~= pa and p ~= pb and p.x == cx and (p.y == 3 or p.y == 4) then p.alive = false end
			end
			pa.x, pa.y, pb.x, pb.y = cx, 3, cx, 4
			g.turn = 1
			Show.settle(state)
			return apply(1, pa.id, cx, 4) or "ok"
		end,
	},
}
