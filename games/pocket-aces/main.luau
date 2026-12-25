--!strict
-- Pocket Aces on Warp: Texas Hold'em at a lounge table. The TV shows the
-- table in slow close-ups of the people (Warp Humans in their lobby
-- colours); each player's phone holds their two cards and, on their turn,
-- the board, the pot and the actions. A controller works too: A check or
-- call, B fold, X raise, Y (held) peeks at your cards on the TV.
-- The rules are lib/rules (a port of the Godot game's rules.gd).
local R = require("lib/rules")
local room = require("lib/room")
local H = require("lib/hud")
local D = require("lib/director")
local A = require("lib/acting")
local Chips = require("lib/chips")
local rules_test = require("lib/rules_test")
local v = vector.create

-- A phone that briefly leaves never pauses anything: on its owner's turn
-- the clock is this short, then they check or fold.
local AWAY_SECONDS = 20
-- Seconds between hands, and how long a bot thinks.
local BETWEEN = 10
local BOT_THINK = 2.2
local HIDDEN = v(0, -3, 0)
local MAX_SEATS = 6

-- What the host's app and session assistant may change (declare_settings).
local SETTINGS = {
	{ key = "starting_chips", label = "Starting chips (next session)", kind = "number", default = 1000, min = 200, max = 10000 },
	{ key = "big_blind", label = "Big blind (next hand)", kind = "number", default = 20, min = 2, max = 100 },
	{ key = "turn_seconds", label = "Seconds per turn", kind = "number", default = 45, min = 15, max = 120 },
}
-- The same in the start menu, for a table without a host app.
local OPTIONS = {
	{ id = "blind", label = "Big blind", values = { 10, 20, 50, 100 }, default = 20 },
	{ id = "chips", label = "Starting chips", values = { 500, 1000, 2000, 5000 }, default = 1000 },
	{ id = "turn", label = "Seconds per turn", values = { 20, 30, 45, 60, 90 }, default = 45 },
}

local function setting(key: string, option: string, default: number, lo: number, hi: number): number
	local s = game.setting(key)
	local n = if type(s) == "number" then s else tonumber(game.option(option) or "") or default
	return math.clamp(math.floor(n), lo, hi)
end
local function blind(): number return setting("big_blind", "blind", 20, 2, 100) end
local function chips(): number return setting("starting_chips", "chips", 1000, 200, 10000) end
local function turn_seconds(): number return setting("turn_seconds", "turn", 45, 15, 120) end

local function hex(c: vector): string
	local function b(x: number) return math.clamp(math.floor(x * 255 + 0.5), 0, 255) end
	return string.format("#%02x%02x%02x", b(c.x), b(c.y), b(c.z))
end

local function key(id): string return tostring(id) end

-- ------------------------------------------------------------ table seats

-- Where table seat k of n is: chair (floor), outward direction, its spots on the felt.
local function geometry(k: number, n: number)
	local f = room.seat_f(k, n)
	local edge, out = room.edge(f, 0)
	local side = v(out.z, 0, -out.x)
	local felt = v(0, room.FELT_Y, 0)
	return {
		chair = edge + out * 0.43, dir = out, side = side, yaw = room.yaw_to(-out),
		cards = edge - out * 0.19 - side * 0.12 + felt, stack = edge - out * 0.13 + side * 0.2 + felt,
		bet = edge - out * 0.42 + felt,
	}
end

local DECK = v(0.32, room.FELT_Y, -room.R + 0.2)
local MUCK = v(-0.3, room.FELT_Y, -room.R + 0.24)

local function roster_now()
	local out = {}
	for _, p in players.list() do
		if #out >= MAX_SEATS then break end
		table.insert(out, { id = p.id, name = p.name, color = hex(p.color), bot = p.bot })
	end
	-- A table needs two: a house bot sits in.
	while #out < 2 do
		table.insert(out, { id = -#out - 1, name = "House", color = "#c9a36a", bot = true })
	end
	return out
end

-- ------------------------------------------------------------ state

local function g() return state.g end

local function human_seats()
	local out = {}
	for _, s in state.g.players do
		if not s.bot then table.insert(out, s) end
	end
	return out
end

local function connected(id): boolean
	return type(id) == "number" and id > 0 and phone.connected(id)
end

local function is_away(id): boolean
	return state.had_phone[key(id)] == true and not connected(id)
end

local function turn_limit(): number
	local t = turn_seconds()
	local gg = g()
	if gg.turn > 0 and is_away(gg.players[gg.turn].id) then return math.min(t, AWAY_SECONDS) end
	return t
end

local function phone_seats()
	local out = {}
	for _, s in state.g.players do
		table.insert(out, { id = s.id, name = s.name, color = s.color, bot = s.bot, connected = s.bot or connected(s.id),
			ready = s.bot or state.ready[key(s.id)] == true })
	end
	return out
end

local function ready_count(): (number, number)
	local n, total = 0, 0
	for _, s in human_seats() do
		total += 1
		if state.ready[key(s.id)] then n += 1 end
	end
	return n, total
end

-- Only people without an open phone keep the table from its first hand.
-- They keep their seat; their turns pass until they turn up.
local function only_absent(): boolean
	local n = ready_count()
	if n == 0 then return false end
	for _, s in human_seats() do
		if not state.ready[key(s.id)] and connected(s.id) then return false end
	end
	return true
end

-- Send the public portraits on connection and lobby edits, never with
-- every tick of the turn clock. Keys are session ids, not profile ids.
local function portraits()
	local faces = {}
	for _, p in players.list() do
		if not p.bot then faces[key(p.id)] = players.face_png(p.id) end
	end
	return faces
end

local function send_private(id, faces)
	if type(id) ~= "number" or id <= 0 or state.left[key(id)] then return end
	local view = R.private_view(state.g, id)
	if not view then return end
	view.you.id = id
	view.faces = faces
	view.paused = false
	local count, total = ready_count()
	local waiting = state.phase == "ready"
	view.setup = { waiting = waiting, ready = state.ready[key(id)] == true, players = phone_seats(), count = count, total = total }
	view.seconds = math.max(0, turn_limit() - math.floor(state.turn_time))
	if waiting then
		view.actions = {}
		view.seconds = 0
	end
	phone.send(id, view)
end

local function publish(faces)
	for _, s in human_seats() do send_private(s.id, faces) end
end

-- ------------------------------------------------------------ visuals

-- Seat k's geometry for the table as it is now.
local function seat_geo(k: number)
	return geometry(k, #state.g.players)
end

local function place_people()
	local n = #state.g.players
	for k = 1, MAX_SEATS do
		local actor = state.actors[k]
		local chair = state.chairs[k]
		if k <= n then
			local geo = geometry(k, n)
			room.place_chair(chair, geo.chair, geo.yaw, true)
			if actor then
				local s = state.g.players[k]
				humans.set(actor, { pos = geo.chair + geo.dir * 0.02, yaw = geo.yaw, pose = "sit", visible = true, shirt = s.color })
			end
		else
			room.place_chair(chair, HIDDEN, 0, false)
			if actor then humans.set(actor, { pos = HIDDEN, visible = false }) end
		end
	end
	state.placed = n
end

-- Where each dealt card should be now: {pos, yaw, face up, visible}.
local function card_targets()
	local gg = state.g
	local out = {}
	local contested = gg.over and #R.alive(gg) > 1
	for k, s in gg.players do
		local geo = seat_geo(k)
		for j, c in s.cards do
			if s.folded then
				out[c + 1] = { pos = MUCK + v((j - 1.5) * 0.01, 0.001 * k, k * 0.004), yaw = 0.3 * k,
					up = false, back = k, slot = j, order = k }
			else
				out[c + 1] = { pos = geo.cards + geo.side * ((j - 1.5) * 0.088), yaw = geo.yaw, up = contested,
					back = if contested then nil else k, holder = if gg.over then nil else k,
					slot = j, order = (j - 1) * #gg.players + k }
			end
		end
	end
	for k, c in gg.board do
		out[c + 1] = { pos = v((k - 3) * 0.095, room.FELT_Y, -0.08), yaw = 0, up = true, order = 0 }
	end
	return out
end

local function update_cards()
	local targets = card_targets()
	local now = game.time()
	for c = 0, 51 do
		local id = state.cards[c + 1]
		local t = targets[c + 1]
		local a = state.card_anim[c + 1]
		if a and a.mask then world.set(a.mask, { visible = false }) end
		if t then
			local to = { t.pos.x, t.pos.y + 0.0006 + (t.order or 0) * 0.0002, t.pos.z, t.yaw, if t.up then 0 else math.pi }
			if not a or a.to[1] ~= to[1] or a.to[3] ~= to[3] or a.to[5] ~= to[5] or a.holder ~= t.holder or a.order ~= t.order then
				local from = if a then a.now else { DECK.x, DECK.y + 0.02, DECK.z, 0, math.pi }
				local delay = if a then 0 else (t.order or 0) * 0.11
				local mask = if t.back then state.backs[t.back][t.slot] else nil
				if mask then world.set(id, { visible = false }) end
				state.card_anim[c + 1] = { from = from, to = to, now = table.clone(from), t0 = now + delay, len = 0.42,
					holder = t.holder, order = t.order, slot = t.slot, mask = mask, from_pitch = if a then a.pitch or 0 else 0 }
			end
		elseif a then
			state.card_anim[c + 1] = nil
			world.set(id, { pos = HIDDEN, visible = false })
		end
	end
end

local function animate_cards()
	local now = game.time()
	for c = 0, 51 do
		local a = state.card_anim[c + 1]
		if not a then continue end
		local t = math.clamp((now - a.t0) / a.len, 0, 1)
		if now < a.t0 then
			world.set(a.mask or state.cards[c + 1], { visible = false })
			continue
		end
		local e = t * t * (3 - 2 * t)
		local p = {}
		for i = 1, 5 do p[i] = a.from[i] + (a.to[i] - a.from[i]) * e end
		local lift = math.sin(t * math.pi) * 0.05
		local pitch = a.from_pitch * (1 - e)
		-- Pivot the double-backed cards around the far edge. The far
		-- edge stays on the felt even as the player lifts the near edge.
		local k = a.holder
		if k and t == 1 and state.actors[k] then
			local half = 0.056 -- half the card length in make_assets.py
			pitch = state.stage.people[k].lift * 0.92
			local slide = half * (1 - math.cos(pitch))
			p[1] += math.sin(p[4]) * slide
			p[2] += math.sin(pitch) * half
			p[3] += math.cos(p[4]) * slide
		end
		a.pitch = pitch
		a.now = p
		world.set(a.mask or state.cards[c + 1], { pos = v(p[1], p[2] + lift, p[3]), rot = v(pitch, p[4], p[5]), visible = true })
	end
end

-- ------------------------------------------------------------ the table

local function cut_for_turn()
	local gg = state.g
	if gg.turn > 0 then
		local tight = state.stage.nextLook <= game.time() + 1.5
		D.cut(state.dir, if tight then "study" else "close", if tight then 4.25 else 5.2, gg.turn, gg.revision % 3)
	end
end

-- After any change: clocks, phones, chips, cards, the camera.
local function changed(new_seats: boolean?)
	local gg = state.g
	local was = state.seen
	local slide_time = Chips.record(state.felt, gg)
	state.stage.board = #gg.board > was.board
	state.dir.follow_at = nil
	state.turn_time = 0
	state.bot_time = 0
	if gg.over and not was.over then
		state.phone_peek = {}
		state.between = 0
		local hand = if gg.winning_hand ~= "" then ` with {string.lower(gg.winning_hand)}` else ""
		if gg.result ~= "" then game.log(string.sub(gg.result:gsub("  /  .*", "") .. hand, 1, 120)) end
		local first = gg.winners and gg.winners[1]
		local k = first and R.seat_of(gg, first) or 0
		D.cut(state.dir, "chips", slide_time + 0.32, k)
	elseif gg.hand ~= was.hand then
		-- A card from the previous board can be dealt into a pocket.
		-- Always start a new hand at the deck, with no old face showing.
		for i, a in state.card_anim do
			world.set(a.mask or state.cards[i], { visible = false })
		end
		state.card_anim = {}
		state.phone_peek = {}
		state.stage.deal = game.time()
		A.event(state.stage, 0, game.time(), "")
		D.cut(state.dir, "wide", 4.45, nil, gg.hand % 3)
	elseif #gg.board > was.board then
		if slide_time > 0 then D.cut(state.dir, "chips", slide_time + 0.16)
		else D.cut(state.dir, "board", 3.2, nil, #gg.board) end
	elseif state.dir.kind == "board" and state.dir.t > 0.85 and slide_time > 0 and state.stage.last > 0 then
		-- The board shot is too low to see a fresh bet across the rail.
		D.cut(state.dir, "bet", 1.85, state.stage.last)
	elseif gg.turn ~= was.turn and gg.turn > 0 and state.dir.kind ~= "board" and state.dir.kind ~= "chips" and state.dir.t > 1.5 then
		-- Let the push finish in the current shot before showing the reaction.
		state.dir.follow_at = game.time() + slide_time
	end
	if gg.turn > 0 and gg.turn ~= was.turn then
		local s = gg.players[gg.turn]
		if not s.bot and type(s.id) == "number" and s.id > 0 then players.rumble(s.id, 0.35, 0.25) end
	end
	state.seen = { hand = gg.hand, board = #gg.board, turn = gg.turn, over = gg.over }
	update_cards()
	publish(if new_seats then portraits() else nil)
end

-- Seats that left go, people who came sit down: between hands only.
local function reseat()
	local gg = state.g
	local changed_seats = false
	for i = #gg.players, 1, -1 do
		local s = gg.players[i]
		if state.left[key(s.id)] then
			table.remove(gg.players, i)
			if gg.dealer >= i and gg.dealer > 1 then gg.dealer -= 1 end
			changed_seats = true
		end
	end
	state.left = {}
	for _, p in players.list() do
		if #gg.players >= MAX_SEATS then break end
		if R.seat_of(gg, p.id) == 0 then
			table.insert(gg.players, { id = p.id, name = R.player_name(p.name), color = hex(p.color), bot = p.bot, chips = gg.starting_chips,
				cards = {}, folded = false, paid = 0, total = 0, action = "" })
			changed_seats = true
		end
	end
	-- House bots make way for people and fill in when a table runs short.
	for i = #gg.players, 1, -1 do
		local s = gg.players[i]
		if type(s.id) == "number" and s.id < 0 and #gg.players > 2 then
			table.remove(gg.players, i)
			changed_seats = true
		end
	end
	while #gg.players < 2 do
		table.insert(gg.players, { id = -#gg.players - 1, name = "House", color = "#c9a36a", bot = true, chips = gg.starting_chips,
			cards = {}, folded = false, paid = 0, total = 0, action = "" })
		changed_seats = true
	end
	if gg.dealer > #gg.players then gg.dealer = #gg.players end
	if changed_seats then place_people() end
	return changed_seats
end

local function deal()
	local gg = state.g
	local new_seats = reseat()
	gg.blind = blind()
	Chips.reset(state.felt, gg, geometry)
	R.new_hand(gg)
	changed(new_seats)
end

local function begin_if_ready()
	if state.phase ~= "ready" then return end
	local n, total = ready_count()
	if n < total and (state.absent_time or 0) < AWAY_SECONDS then return end
	state.phase = "play"
	deal()
end

local function act(id, data): string
	local gg = state.g
	local who = gg.turn
	local err = R.act(gg, id, data)
	if err == "" then
		if gg.players[who].folded then state.phone_peek[key(id)] = nil end
		-- Advancing a street resets the text action in the rules.
		A.event(state.stage, who, game.time(), if gg.players[who].chips == 0 and not gg.players[who].folded then "all-in" else data.action)
		changed()
	end
	return err
end

local function bot_act()
	local gg = state.g
	local options = R.legal(gg, gg.turn)
	local own = gg.players[gg.turn]
	local action = if options.check then "check" else "call"
	-- A deliberately modest opponent, using only its own hand and public cards.
	local strength = math.max(own.cards[1] % 13, own.cards[2] % 13)
	local roll = random.float()
	if options.raise and roll < (if strength >= 10 then 0.3 else 0.12) then
		action = "raise"
	elseif options.call > own.chips * 0.3 and roll < 0.35 then
		action = "fold"
	end
	act(own.id, { action = action, amount = options.min, revision = gg.revision })
end

local function new_table()
	state.stage = { people = {}, last = 0, since = game.time(), deal = game.time() }
	state.phone_peek = {}
	state.g = {}
	R.setup(state.g, roster_now(), chips(), blind(), random.int(1, 2000000000), false)
	state.phase = "ready"
	state.ready = {}
	state.absent_time = 0
	state.left = {}
	state.raise = {}
	state.seen = { hand = 0, board = 0, turn = 0, over = true }
	state.turn_time = 0
	state.bot_time = 0
	state.between = 0
	place_people()
	update_cards()
	Chips.reset(state.felt, state.g, geometry)
	-- No people at the table (a demo with bots): deal at once.
	local _, total = ready_count()
	if total == 0 then begin_if_ready() end
end

-- ------------------------------------------------------------ hooks

local function init()
	room.build()
	sky.set("night:clear")
	light.set({ sun_lux = 0, sky_lux = 0.02, exposure = 3.65, fog_density = 0 })
	post.set({ bloom = 0.25, bloom_threshold = 2.2, bloom_radius = 3, vignette = 0.42, grain = 0.06, contrast = 1.08, saturation = 1.05 })
	state.cards = {}
	for c = 0, 51 do
		state.cards[c + 1] = world.spawn(string.format("assets/cards/card_%02d.glb", c), { pos = HIDDEN, visible = false, solid = false, tag = "card" })
	end
	world.spawn("assets/cards/card_back.glb", { pos = DECK + v(0, 0.012, 0), size = v(1, 26, 1), rot = v(0, 0.08, 0), solid = false, tag = "deck" })
	state.card_anim = {}
	state.backs = {}
	state.chairs, state.actors = {}, {}
	state.felt = Chips.new(MAX_SEATS)
	for k = 1, MAX_SEATS do
		state.backs[k] = {}
		for j = 1, 2 do
			state.backs[k][j] = world.spawn("assets/cards/card_back.glb", { pos = HIDDEN, visible = false, solid = false, tag = "pocket" })
		end
		state.chairs[k] = room.chair()
		state.actors[k] = humans.spawn("player", { pos = HIDDEN, yaw = 0 })
	end
	state.dealer_actor = humans.spawn("dealer", { pos = v(0, 0, -room.R - 0.45), yaw = 0 })
	state.had_phone = {}
	-- A frame can be drawn before the first tick fills it.
	state.peek = {}
	state.dir = {}
	D.cut(state.dir, "wide", 8, nil, 1)
	new_table()
end

local function controller(id, inp)
	local gg = state.g
	if not inp then return end
	if state.phase == "ready" then
		if inp.pressed.south and not state.ready[key(id)] then
			state.ready[key(id)] = true
			publish()
			begin_if_ready()
		end
		return
	end
	local i = R.seat_of(gg, id)
	if i == 0 or gg.over or gg.turn ~= i then
		state.raise[key(id)] = nil
		return
	end
	local options = R.legal(gg, i)
	local raising = state.raise[key(id)]
	if raising then
		local step = gg.blind
		if inp.pressed.up or inp.pressed.right then raising = math.min(options.max, raising + step) end
		if inp.pressed.down or inp.pressed.left then raising = math.max(options.min, raising - step) end
		if inp.pressed.right_shoulder then raising = options.max end
		if inp.pressed.left_shoulder then raising = options.min end
		state.raise[key(id)] = raising
		if inp.pressed.east then state.raise[key(id)] = nil
		elseif inp.pressed.south then
			state.raise[key(id)] = nil
			act(id, { action = "raise", amount = raising, revision = gg.revision })
		end
		return
	end
	if inp.pressed.south then
		act(id, { action = if options.check then "check" else "call", revision = gg.revision })
	elseif inp.pressed.east then
		act(id, { action = "fold", revision = gg.revision })
	elseif inp.pressed.west and options.raise then
		state.raise[key(id)] = options.min
	end
end

local function seat_view(k: number)
	local geo = seat_geo(k)
	local actor = state.actors[k]
	return { pos = geo.chair, dir = geo.dir, head = actor and humans.head(actor) }
end

local function direct(dt: number)
	local d = state.dir
	local gg = state.g
	D.tick(d, dt)
	if d.follow_at then
		if game.time() >= d.follow_at then
			d.follow_at = nil
			cut_for_turn()
		end
	elseif state.stage.lookAt and game.time() - state.stage.lookAt < 0.3
		and d.t >= 1.8 and d.kind ~= "study" and d.kind ~= "board" and d.kind ~= "chips" then
		-- An occasional long pause deserves a portrait. Never cut twice
		-- in quick succession or interrupt the reveal of community cards.
		D.cut(d, "study", 4.1, gg.turn, gg.revision % 3)
	elseif D.done(d) then
		if d.kind == "wide" and gg.turn > 0 and state.stage.last == 0 and state.turn_time < 6 then
			cut_for_turn()
		elseif d.kind == "bet" then
			cut_for_turn()
		elseif d.kind == "chips" and gg.over and d.subject and d.subject > 0 then
			D.cut(d, "winner", 6, d.subject)
		elseif d.kind == "chips" and not gg.over then
			D.cut(d, "board", 3.2, nil, #gg.board)
		elseif d.kind == "board" then
			cut_for_turn()
		elseif state.phase == "ready" or gg.over then
			D.cut(d, "wide", 9, nil, (d.count or 0) % 3)
		elseif gg.turn > 0 then
			local pick = (d.count or 0) % 4
			if pick == 0 and d.kind ~= "close" then
				D.cut(d, "close", 5.2, gg.turn, gg.revision % 3)
			elseif pick <= 1 then
				D.cut(d, "shoulder", 6, gg.turn)
			elseif pick == 2 then
				-- Someone else at the table, watching.
				local others = {}
				for k, s in gg.players do if k ~= gg.turn and not s.folded then table.insert(others, k) end end
				if #others > 0 then D.cut(d, "react", 6, others[random.int(1, #others)], random.int(0, 2)) else D.cut(d, "dealer", 5) end
			else
				D.cut(d, if random.chance(0.5) then "dealer" else "wide", 6, nil, random.int(0, 2))
			end
		else
			D.cut(d, "wide", 7)
		end
	end
	local seats = {}
	for k = 1, #gg.players do seats[k] = seat_view(k) end
	if d.cut then
		local last = state.stage.last
		d.partner = if d.kind == "react" then gg.turn elseif last > 0 and last ~= d.subject then last
			elseif d.subject and (#seats > 2 or d.kind == "study") then A.neighbour(d.subject, #seats) else nil
	end
	local pos, target, fov = D.frame(d, seats)
	local viewer = players.list()[1]
	if viewer then
		-- Portraits shoot across the table. The camera can pass through
		-- the opposite seat as its occupant leans in during a bet.
		local portrait = d.kind == "study" or d.kind == "close" or d.kind == "react" or d.kind == "winner" or d.kind == "bet"
		camera.set(viewer.id, { pos = pos, target = target, fov = fov, near = if portrait then 0.83 else 0.05 })
		if d.cut then camera.cut(viewer.id) end
	end
	d.cut = false
end

local function animate_people(dt)
	local gg = state.g
	local t = game.time()
	local focus = if gg.turn > 0 then gg.turn else 0
	local seats = {}
	for k = 1, #gg.players do seats[k] = seat_geo(k) end
	for k, s in gg.players do
		local actor = state.actors[k]
		if not actor then continue end
		local live = not gg.over and not s.folded and #s.cards == 2
		local looking = live and (state.phone_peek[key(s.id)] or state.peek[key(s.id)])
		if live and s.bot then looking = A.bot_peek(state.stage, k, #seats, t) end
		-- A tap during the deal takes effect once the second card lands.
		local second = live and state.card_anim[s.cards[2] + 1]
		looking = looking and second and t >= second.t0 + second.len
		local won = gg.over and gg.winners and table.find(gg.winners, s.id) ~= nil
		A.play(state.stage, actor, k, seats, focus, looking, state.felt.seats[k].push, s.folded, won, t, dt)
	end
	local dealing = 0
	for _, a in state.card_anim do
		if t >= a.t0 and t < a.t0 + a.len then dealing = 1 end
	end
	state.deal_t = (state.deal_t or 0) + ((if dealing > 0 then 1 else 0) - (state.deal_t or 0)) * 0.12
	humans.set(state.dealer_actor, { pos = v(0, 0, -room.R - 0.45), yaw = 0, pose = if state.deal_t > 0.05 then "reach" else "idle", t = state.deal_t * 0.6 })
end

local function tick(dt: number, input)
	local gg = state.g
	room.light(game.time())
	state.peek = {}
	for _, s in human_seats() do
		local inp = input[s.id]
		if inp and inp.held.north then state.peek[key(s.id)] = true end
		controller(s.id, inp)
	end
	gg = state.g
	if state.phase == "ready" then
		state.absent_time = if only_absent() then (state.absent_time or 0) + dt else 0
		if state.absent_time >= AWAY_SECONDS then begin_if_ready() end
		gg = state.g
	end
	if state.phase == "play" then
		if gg.over then
			state.between += dt
			if state.between >= BETWEEN then deal() end
		elseif gg.turn > 0 then
			local before = math.floor(state.turn_time)
			state.turn_time += dt
			if math.floor(state.turn_time) ~= before then publish() end
			local s = gg.players[gg.turn]
			if s.bot then
				state.bot_time += dt
				if state.bot_time >= BOT_THINK then bot_act() end
			elseif state.left[key(s.id)] or state.turn_time >= turn_limit() then
				local options = R.legal(gg, gg.turn)
				act(s.id, { action = if options.check then "check" else "fold", revision = gg.revision })
			end
		end
	end
	Chips.tick(state.felt, game.time())
	animate_people(dt)
	animate_cards()
	direct(dt)
end

-- ------------------------------------------------------------ phones

local function phone_message(p, data)
	if type(data) ~= "table" then return end
	local id = p.id
	if data.action == "sync" then
		state.phone_peek[key(id)] = nil
		send_private(id, portraits())
		return
	end
	if data.action == "peek" then
		-- Never put phone gestures into state.peek. That table is the
		-- controller's explicit request to show card values on the TV.
		local gg = state.g
		local seat = gg.players[R.seat_of(gg, id)]
		if data.hand == gg.hand and type(data.open) == "boolean" and state.phase == "play"
			and seat and not seat.bot and not seat.folded and not gg.over and connected(id) then
			state.phone_peek[key(id)] = data.open or nil
		end
		return
	end
	if data.action == "ready" then
		if state.phase == "ready" and R.seat_of(state.g, id) > 0 then
			state.ready[key(id)] = data.ready == true
			publish()
			begin_if_ready()
		end
		return
	end
	if state.phase == "ready" then
		phone.send(id, { type = "error", text = "Waiting for everyone at the table." })
		return
	end
	local err = act(id, data)
	if err ~= "" then
		phone.send(id, { type = "error", text = err })
		send_private(id)
	end
end

local function phone_changed(p, on: boolean)
	state.phone_peek[key(p.id)] = nil
	if on then
		state.had_phone[key(p.id)] = true
		send_private(p.id, portraits())
	elseif state.phase == "ready" then
		-- A phone that leaves before the deal is no longer ready.
		state.ready[key(p.id)] = nil
		publish()
	end
end

-- ------------------------------------------------------------ the party

local function players_changed()
	-- Names and colours follow the lobby live; chips stay with the seat.
	for _, p in players.list() do
		local k = R.seat_of(state.g, p.id)
		if k > 0 then
			local s = state.g.players[k]
			s.name = R.player_name(p.name)
			s.color = hex(p.color)
			if state.actors[k] then humans.set(state.actors[k], { shirt = s.color }) end
		end
	end
	publish(portraits())
end

local function player_joined(p)
	if state.phase == "ready" then
		reseat()
		Chips.reset(state.felt, state.g, geometry)
		publish()
	end
end

local function player_left(p)
	state.phone_peek[key(p.id)] = nil
	state.left[key(p.id)] = true
	state.ready[key(p.id)] = nil
	if state.phase == "ready" then
		reseat()
		Chips.reset(state.felt, state.g, geometry)
		publish()
		begin_if_ready()
	end
end

local function setting_changed(name: string, value)
	if name == "turn_seconds" then publish() end
end

-- ------------------------------------------------------------ the TV

local function draw()
	local sw, sh = hud.size()
	H.s = math.min(sh / 1080, sw / 1440)
	local s = H.s
	local gg = state.g
	local view = R.public_view(gg)
	local waiting = state.phase == "ready"
	local d = state.dir
	local overview = d.kind == "wide" or d.kind == "chips"
	local board = d.kind == "board"
	local secs = math.max(0, turn_limit() - math.floor(state.turn_time))
	local used = {}
	local active = false
	local function plate(k)
		local seat = view.players[k]
		local geo = seat_geo(k)
		local note
		if waiting then
			if seat.bot or state.ready[key(seat.id)] then note = "Ready" else note = "Waiting" end
		elseif is_away(seat.id) and not seat.bot then note = "Away"
		elseif seat.folded then note = "Fold"
		elseif seat.turn and secs <= 10 then note = `{secs}s`
		end
		-- Keep the plates at the ends of the table clear of the two
		-- seated silhouettes in the foreground.
		local offset = if geo.dir.z < -0.6 then geo.side * 0.19 - geo.dir * 0.04
			elseif geo.dir.z > 0.6 then v(-0.235 * math.sign(geo.chair.x), 0, -0.055)
			else v(-0.10 * math.sign(geo.chair.x), 0, -0.02)
		local at = geo.chair - geo.dir * 0.775 + offset + v(0, room.FELT_Y + 0.004, 0)
		return H.plate(used, sw, sh, at, seat, note, secs / turn_limit())
	end
	if overview then
		if gg.turn > 0 then active = plate(gg.turn) end
		for k in view.players do
			if k ~= gg.turn then plate(k) end
		end
		if not waiting then H.pot(used, sw, sh, view) end
	end
	if waiting then
		local n, total = ready_count()
		local left = math.max(0, math.ceil(AWAY_SECONDS - (state.absent_time or 0)))
		H.caption(sw, `Pocket Aces    ·    {n} / {total} ready`,
			if n < total and only_absent() then `The first hand is dealt in {left} s` else "Tap Ready on your phone or press A")
	elseif gg.over then
		local winner = gg.winners and #gg.winners == 1 and gg.players[R.seat_of(gg, gg.winners[1])]
		H.caption(sw, gg.result, `Next hand in {math.max(0, math.ceil(BETWEEN - state.between))}s`, winner)
	elseif board then
		H.caption(sw, `{view.street}    ·    Pot {H.money(view.pot)}`)
	elseif gg.turn > 0 and not active then
		local turn = gg.players[gg.turn]
		local status = if is_away(turn.id) then "Away" else `{secs}s`
		H.caption(sw, `{turn.name}'s turn   ·   {status}   ·   Pot {H.money(view.pot)}`, nil, turn)
	end
	-- Only an explicit controller peek may show private cards here.
	-- Keep it usable when a cut has taken the player's seat off camera.
	local pockets = {}
	for k, seat in view.players do
		if state.peek[key(seat.id)] and not gg.over and #gg.players[k].cards == 2 then
			table.insert(pockets, k)
		end
	end
	for i, k in pockets do
		local x = sw / 2 + (i - (#pockets + 1) / 2) * 195 * s
		local seat = gg.players[k]
		local y = sh - 257 * s
		H.panel(x - 90 * s, y, 180 * s, 154 * s)
		H.center(seat.name, x, y + 6 * s, {size = 23 * s, color = "#f9edd4"})
		for j, c in seat.cards do H.card(c, x + (if j == 1 then -78 else 4) * s, y + 38 * s, 74 * s) end
	end
	-- Controller prompts for whoever acts without a phone in hand.
	if state.phase == "play" and gg.turn > 0 and not gg.over then
		local seat = gg.players[gg.turn]
		if not seat.bot and not connected(seat.id) then
			local options = R.legal(gg, gg.turn)
			local raising = state.raise[key(seat.id)]
			local y = sh - 85 * s
			local w = (if raising then 620 else 535) * s
			H.panel(sw / 2 - w / 2, y, w, 54 * s)
			local x = sw / 2 - w / 2 + 24 * s
			local function prompt(button: string, label: string)
				hud.button(seat.id, button, x, y + 11 * s, 32 * s)
				hud.text(label, x + 40 * s, y + 14 * s, { size = 22 * s, color = "#f9edd4" })
				x += 40 * s + hud.measure(label, 22 * s) + 28 * s
			end
			if raising then
				prompt("A", `Raise to {H.money(raising)}`)
				prompt("RB", "All in")
				prompt("B", "Back")
				hud.text("◂ ▸ change", x, y + 14 * s, { size = 22 * s, color = "#a8adc4" })
			else
				prompt("A", if options.check then "Check" else `Call {H.money(options.call)}`)
				prompt("B", "Fold")
				if options.raise then prompt("X", "Raise") end
				prompt("Y", "Peek")
			end
		end
	end
end

local function restart_table()
	new_table()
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
	setting_changed = setting_changed,
	settings = SETTINGS,
	options = OPTIONS,
	controls = { { "A", "Check / call" }, { "B", "Fold" }, { "X", "Raise" }, { "Y", "Peek at your cards (hold)" }, { "move", "Raise amount" } },
	debug = { deal = deal, new_table = restart_table, act = act, selftest = rules_test.run },
}
