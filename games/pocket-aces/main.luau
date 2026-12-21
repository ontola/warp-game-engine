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
local rules_test = require("lib/rules_test")
local v = vector.create

-- A phone that briefly leaves never pauses anything: on its owner's turn
-- the clock is this short, then they check or fold.
local AWAY_SECONDS = 20
-- Seconds between hands, and how long a bot thinks.
local BETWEEN = 10
local BOT_THINK = 2.2
local CHIP_H = 0.0036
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
		cards = edge - out * 0.27 + felt, stack = edge - out * 0.13 + side * 0.2 + felt,
		bet = edge - out * 0.42 + felt,
	}
end

local DECK = v(0.32, room.FELT_Y, -room.R + 0.2)
local MUCK = v(-0.3, room.FELT_Y, -room.R + 0.24)
local POT = v(0, room.FELT_Y, 0.2)

-- ------------------------------------------------------------ the world

local CHIP_COLORS = { "black", "green", "red", "white" }
local CHIP_VALUES = { 100, 25, 5, 1 }
local COLUMN = 12

local function new_pile(): { { number } }
	local cols = {}
	for c, name in CHIP_COLORS do
		local ids = {}
		for _ = 1, COLUMN do
			table.insert(ids, world.spawn(`assets/chips/chip_{name}.glb`, { pos = HIDDEN, visible = false, solid = false, tag = "chip" }))
		end
		cols[c] = ids
	end
	return cols
end

local function place_pile(pile, amount: number, at: vector, side: vector, jitter: number, change: boolean?)
	local rest = math.max(0, amount)
	for c, ids in pile do
		local n = 0
		if c < #CHIP_VALUES then
			n = rest // CHIP_VALUES[c]
			-- Leave change on the rail, even at round starting stacks.
			if change then
				if c == 1 and n >= 2 then n -= 2 end
				if c == 2 and n >= 2 then n -= if rest % 25 >= 20 then 1 else 2 end
				if c == 3 and n >= 1 then n -= 1 end
			end
			rest -= n * CHIP_VALUES[c]
		else
			n = rest
		end
		n = math.min(n, COLUMN)
		local base = at + side * ((c - 2.5) * 0.046)
		for i, id in ids do
			if i <= n then
				local wob = math.sin(i * 2.3 + c * 1.7 + jitter) * 0.0012
				world.set(id, { pos = base + v(wob, CHIP_H * (i - 0.5), math.cos(i * 1.9 + c) * 0.0012), rot = v(0, i * 0.7 + c, 0), visible = true })
			else
				world.set(id, { visible = false })
			end
		end
	end
end

local function hide_pile(pile)
	for _, ids in pile do
		for _, id in ids do world.set(id, { visible = false }) end
	end
end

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

local function send_private(id)
	if type(id) ~= "number" or id <= 0 then return end
	local view = R.private_view(state.g, id)
	if not view then return end
	view.you.id = id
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

local function publish()
	for _, s in human_seats() do send_private(s.id) end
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

local function update_cards(noisy: boolean)
	local targets = card_targets()
	local now = game.time()
	local dealt = 0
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
				dealt += 1
			end
		elseif a then
			state.card_anim[c + 1] = nil
			world.set(id, { pos = HIDDEN, visible = false })
		end
	end
	if noisy and dealt > 0 then sound.play("card", { db = -8 }) end
end

local function animate_cards()
	local now = game.time()
	local wrists = {}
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
		-- Hand props have a back printed on BOTH sides. Even an over-the-
		-- shoulder shot cannot see a private card while it is being lifted.
		local k = a.holder
		if k and humans.at_table and state.actors[k] then
			local hand = wrists[k] or humans.joint(state.actors[k], "hand_r")
			wrists[k] = hand
			if hand then
				local geo = seat_geo(k)
				local amount = state.stage.people[k].lift
				local offset = a.slot - 1.5
				local grip = hand - geo.dir * (0.09 - 0.036 * amount + offset * 0.01)
					+ geo.side * (offset * 0.041 - 0.038) + v(0, 0.067 + 0.089 * amount, 0)
				local pull = math.clamp((now - a.t0 - a.len) / 0.46, 0, 1)
				pull = pull * pull * (3 - 2 * pull)
				local pos = v(p[1], p[2], p[3])
				pos += (grip - pos) * pull
				p[1], p[2], p[3] = pos.x, pos.y + math.sin(pull * math.pi) * 0.045, pos.z
				p[4] += offset * 0.12 * pull
				pitch += (0.84 + 0.50 * amount) * pull
			end
		end
		a.pitch = pitch
		a.now = p
		world.set(a.mask or state.cards[c + 1], { pos = v(p[1], p[2] + lift, p[3]), rot = v(pitch, p[4], p[5]), visible = true })
	end
end

local function update_chips()
	local gg = state.g
	local n = #gg.players
	for k = 1, MAX_SEATS do
		if k <= n then
			local s = gg.players[k]
			local geo = seat_geo(k)
			place_pile(state.stacks[k], s.chips, geo.stack, geo.side, k, true)
			place_pile(state.bets[k], s.paid, geo.bet, geo.side, k + 7)
		else
			hide_pile(state.stacks[k])
			hide_pile(state.bets[k])
		end
	end
	local bets = 0
	for _, s in gg.players do bets += s.paid end
	local pot = if gg.over then 0 else R.pot(gg) - bets
	place_pile(state.pot[1], pot // 2, POT + v(-0.11, 0, 0), v(1, 0, 0), 3)
	place_pile(state.pot[2], pot - pot // 2, POT + v(0.11, 0, 0.03), v(1, 0, 0), 5)
end

-- ------------------------------------------------------------ the table

local function cut_for_turn()
	local gg = state.g
	if gg.turn > 0 then D.cut(state.dir, "close", 7, gg.turn, gg.revision % 3) end
end

-- After any change: clocks, phones, chips, cards, the camera.
local function changed()
	local gg = state.g
	local was = state.seen
	state.turn_time = 0
	state.bot_time = 0
	if gg.over and not was.over then
		state.between = 0
		local hand = if gg.winning_hand ~= "" then ` with {string.lower(gg.winning_hand)}` else ""
		if gg.result ~= "" then game.log(string.sub(gg.result:gsub("  /  .*", "") .. hand, 1, 120)) end
		sound.play("chips", { db = -4 })
		local first = gg.winners and gg.winners[1]
		local k = first and R.seat_of(gg, first) or 0
		if k > 0 and #R.alive(gg) > 1 then D.cut(state.dir, "winner", 6, k) elseif k > 0 then D.cut(state.dir, "close", 6, k, 2) end
	elseif gg.hand ~= was.hand then
		-- A card from the previous board can be dealt into a pocket.
		-- Always start a new hand at the deck, with no old face showing.
		for i, a in state.card_anim do
			world.set(a.mask or state.cards[i], { visible = false })
		end
		state.card_anim = {}
		state.stage.deal = game.time()
		A.event(state.stage, 0, game.time(), "")
		D.cut(state.dir, "wide", 5.5, nil, gg.hand % 3)
		sound.play("shuffle", { db = -6 })
	elseif #gg.board > was.board then
		D.cut(state.dir, "board", 4.5, nil, #gg.board % 2)
	elseif gg.turn ~= was.turn and gg.turn > 0 and (state.dir.kind ~= "board" or D.done(state.dir)) and state.dir.t > 1.5 then
		cut_for_turn()
	end
	if gg.turn > 0 and gg.turn ~= was.turn then
		local s = gg.players[gg.turn]
		if not s.bot and type(s.id) == "number" and s.id > 0 then players.rumble(s.id, 0.35, 0.25) end
	end
	local bets = 0
	for _, s in gg.players do bets += s.paid end
	if bets > (was.bets or 0) and not gg.over then sound.play("chips", { db = -10 }) end
	state.seen = { hand = gg.hand, board = #gg.board, turn = gg.turn, over = gg.over, bets = bets }
	update_cards(true)
	update_chips()
	publish()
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
			table.insert(gg.players, { id = p.id, name = p.name, color = hex(p.color), bot = p.bot, chips = gg.starting_chips,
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
end

local function deal()
	local gg = state.g
	reseat()
	gg.blind = blind()
	R.new_hand(gg)
	changed()
end

local function begin_if_ready()
	if state.phase ~= "ready" then return end
	local n, total = ready_count()
	if n < total then return end
	state.phase = "play"
	deal()
end

local function act(id, data): string
	local gg = state.g
	local who = gg.turn
	local err = R.act(gg, id, data)
	if err == "" then
		A.event(state.stage, who, game.time(), gg.players[who].action)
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
	state.g = {}
	R.setup(state.g, roster_now(), chips(), blind(), random.int(1, 2000000000), false)
	state.phase = "ready"
	state.ready = {}
	state.left = {}
	state.raise = {}
	state.seen = { hand = 0, board = 0, turn = 0, over = true, bets = 0 }
	state.turn_time = 0
	state.bot_time = 0
	state.between = 0
	place_people()
	update_cards(false)
	update_chips()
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
	state.stacks, state.bets, state.chairs, state.actors = {}, {}, {}, {}
	for k = 1, MAX_SEATS do
		state.backs[k] = {}
		for j = 1, 2 do
			state.backs[k][j] = world.spawn("assets/cards/card_back.glb", { pos = HIDDEN, visible = false, solid = false, tag = "pocket" })
		end
		state.stacks[k] = new_pile()
		state.bets[k] = new_pile()
		state.chairs[k] = room.chair()
		state.actors[k] = humans.spawn("player", { pos = HIDDEN, yaw = 0 })
	end
	state.pot = { new_pile(), new_pile() }
	state.dealer_actor = humans.spawn("dealer", { pos = v(0, 0, -room.R - 0.45), yaw = 0 })
	state.had_phone = {}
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
			sound.play("chip", { db = -6 })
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
	if D.done(d) then
		if state.phase == "ready" or gg.over then
			D.cut(d, "wide", 9, nil, (d.count or 0) % 3)
		elseif gg.turn > 0 then
			local pick = (d.count or 0) % 4
			if pick == 0 then
				D.cut(d, "close", 7, gg.turn, gg.revision % 3)
			elseif pick == 1 then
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
		d.partner = if d.kind == "react" then gg.turn elseif last > 0 then last
			elseif d.subject and #seats > 2 then A.neighbour(d.subject, #seats) else nil
	end
	local pos, target, fov = D.frame(d, seats)
	local viewer = players.list()[1]
	if viewer then
		-- Portraits shoot across the table. The camera can pass through
		-- the opposite seat as its occupant leans in during a bet.
		local portrait = d.kind == "close" or d.kind == "react" or d.kind == "winner"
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
		local holding = not gg.over and not s.folded and #s.cards == 2 and t - state.stage.deal > 0.43 + 0.11 * (#seats + k)
		local won = gg.over and gg.winners and table.find(gg.winners, s.id) ~= nil
		A.play(state.stage, actor, k, seats, focus, holding, s.folded, won, t, dt)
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
	animate_people(dt)
	animate_cards()
	direct(dt)
end

-- ------------------------------------------------------------ phones

local function phone_message(p, data)
	if type(data) ~= "table" then return end
	local id = p.id
	if data.action == "sync" then send_private(id) return end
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
	if on then
		state.had_phone[key(p.id)] = true
		send_private(p.id)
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
			s.name = string.sub(p.name, 1, 32)
			s.color = hex(p.color)
			if state.actors[k] then humans.set(state.actors[k], { shirt = s.color }) end
		end
	end
	publish()
end

local function player_joined(p)
	if state.phase == "ready" then
		reseat()
		update_chips()
		publish()
	end
end

local function player_left(p)
	state.left[key(p.id)] = true
	state.ready[key(p.id)] = nil
	if state.phase == "ready" then
		reseat()
		update_chips()
		publish()
		begin_if_ready()
	end
end

local function setting_changed(name: string, value)
	if name == "turn_seconds" then publish() end
end

-- ------------------------------------------------------------ the TV

local function caption(): (string, string?)
	local gg = state.g
	if state.phase == "ready" then
		local n, total = ready_count()
		return `Ready to deal?  {n} / {total}`, "Tap Ready on your phone, or press A"
	end
	if gg.over then
		return gg.result, `Next hand in {math.max(0, math.ceil(BETWEEN - state.between))}`
	end
	if gg.turn > 0 then
		local s = gg.players[gg.turn]
		local secs = math.max(0, turn_limit() - math.floor(state.turn_time))
		local sub = if is_away(s.id) then "phone away" else nil
		return `{s.name}'s turn  ·  {secs}s`, sub
	end
	return "", nil
end

local function draw()
	local sw, sh = hud.size()
	H.s = sh / 1080
	local s = H.s
	local gg = state.g
	local view = R.public_view(gg)
	if state.phase == "ready" then view.street = "" end
	-- Brand, top left.
	hud.text("POCKET ACES", 48 * s, 36 * s, { size = 30 * s, color = "#f4dcb0", outline = 2 * s })
	hud.text(`Hand {math.max(1, gg.hand)}  ·  blinds {gg.blind // 2}/{gg.blind}`, 50 * s, 72 * s, { size = 18 * s, color = "#c9c3b4", outline = 1.5 * s })
	-- Caption, top centre.
	local title, sub = caption()
	if title ~= "" then
		local w = math.max(hud.measure(title, 30 * s) + 64 * s, 420 * s)
		H.panel(sw / 2 - w / 2, 28 * s, w, (if sub then 86 else 60) * s)
		H.center(title, sw / 2, 40 * s, { size = 30 * s, color = "#eef0fc" })
		if sub then H.center(sub, sw / 2, 78 * s, { size = 20 * s, color = "#f2b84b" }) end
	end
	-- Seat plates: the dealer's left (screen right in the wide shot) top down, then the left side bottom up.
	local n = #gg.players
	local right_n = math.ceil(n / 2)
	local pw = 245 * s
	for k, seat in view.players do
		local right = k <= right_n
		local row = if right then k else n - k + 1
		local x = if right then sw - pw - 32 * s else 32 * s
		local y = 113 * s + (row - 1) * 94 * s
		local info = {
			player = if type(seat.id) == "number" and seat.id > 0 then seat.id else nil,
			away = is_away(seat.id), waiting = state.phase == "ready", ready = seat.bot or state.ready[key(seat.id)] == true,
			peek = if state.peek and state.peek[key(seat.id)] and not gg.over then gg.players[k].cards else nil,
			seconds = if seat.turn then math.max(0, turn_limit() - state.turn_time) else nil, limit = turn_limit(),
		}
		H.plate(seat, info, x, y, pw, right, view)
	end
	H.board(view, sw, sh)
	-- Controller prompts for whoever acts without a phone in hand.
	if state.phase == "play" and gg.turn > 0 and not gg.over then
		local seat = gg.players[gg.turn]
		if not seat.bot and not connected(seat.id) then
			local options = R.legal(gg, gg.turn)
			local raising = state.raise[key(seat.id)]
			local y = sh - (if #view.board == 0 then 161 else 251) * s
			local w = (if raising then 620 else 535) * s
			H.panel(sw / 2 - w / 2, y, w, 54 * s)
			local x = sw / 2 - w / 2 + 24 * s
			local function prompt(button: string, label: string)
				hud.button(seat.id, button, x, y + 11 * s, 32 * s)
				hud.text(label, x + 40 * s, y + 14 * s, { size = 22 * s, color = "#eef0fc" })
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
