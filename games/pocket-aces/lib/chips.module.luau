--!strict
-- The rules settle instantly. On the felt each transfer leaves its source
-- once, travels in a dedicated pile, then joins its destination once.
local room = require("lib/room")
local C = {}
local v = vector.create
local HIDDEN = v(0, -3, 0)
local CHIP_H = 0.0036
local POT = v(0, room.FELT_Y, 0.19)
local ACROSS = v(1, 0, 0)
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

local function place_pile(pile, amount: number, at: vector, side: vector, jitter: number, change: boolean?, sliding: boolean?)
	local rest = math.max(0, amount)
	for c, ids in pile do
		local n = 0
		if c < #CHIP_VALUES then
			n = rest // CHIP_VALUES[c]
			-- Keep small denominations in play for visible stacks.
			if c == 1 then
				n = math.max(0, n - (if change then 2 else 1))
			elseif c == 2 then
				n = math.max(0, n - (if rest % 25 >= 15 then 1 else 2))
			elseif change and n > 0 then
				n -= 1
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
			elseif not sliding then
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

function C.new(count)
	local x = { piles = {}, pot = { new_pile(), new_pile() } }
	for k = 1, count do
		x.piles[k] = { stack = new_pile(), bet = new_pile(), moving = new_pile() }
	end
	return x
end

local function draw_pot(x)
	local half = x.center // 2
	place_pile(x.pot[1], half, POT - ACROSS * 0.108, ACROSS, 3)
	place_pile(x.pot[2], x.center - half, POT + ACROSS * 0.108, ACROSS, 5)
end

-- Called before posting blinds, including when a player buys back in.
function C.reset(x, g, geometry)
	x.seats, x.moves, x.center, x.street = {}, {}, 0, 1
	draw_pot(x)
	for k, piles in x.piles do
		hide_pile(piles.moving)
		hide_pile(piles.bet)
		local player = g.players[k]
		if not player then
			hide_pile(piles.stack)
			continue
		end
		local geo = geometry(k, #g.players)
		local bank = if player.chips == 0 then g.starting_chips else player.chips
		x.seats[k] = { stack = bank, bet = 0, start = bank, total = 0, committed = 0, free = 0,
			geo = geo, push = 0 }
		place_pile(piles.stack, bank, geo.stack, geo.side, k, true)
	end
end

local function schedule(x, k, from, to, amount, at, duration)
	local seat = x.seats[k]
	at = math.max(at, seat.free)
	table.insert(x.moves, { k = k, from = from, to = to, amount = amount, at = at, duration = duration })
	seat.free = at + duration
	return seat.free
end

-- Use changes in total contribution, even when the last call clears
-- everyone's street bets in the same tick. Seats can push in parallel.
function C.record(x, g)
	local now = game.time()
	local gather = now
	for k, player in g.players do
		local seat = x.seats[k]
		local added = player.total - seat.total
		if added > 0 then
			seat.total = player.total
			seat.committed += added
			schedule(x, k, "stack", "bet", added, math.max(seat.free, now) + 0.18, 0.44)
		end
		gather = math.max(gather, seat.free)
	end
	if not g.over and g.street == x.street then return gather - now end
	x.street = g.street
	local pay = gather
	for k, seat in x.seats do
		if seat.committed > 0 then
			local finish = schedule(x, k, "bet", "center", seat.committed, gather + 0.06 + k * 0.024, 0.50)
			pay = math.max(pay, finish)
			seat.committed = 0
		end
	end
	local done = pay
	if g.over then
		for k, player in g.players do
			local seat = x.seats[k]
			-- Actual credits include split pots, side pots and unmatched returns.
			local credit = player.chips - (seat.start - player.total)
			if credit > 0 then
				local finish = schedule(x, k, "center", "stack", credit, pay + 0.17 + k * 0.022, 0.72)
				done = math.max(done, finish)
			end
		end
	end
	return done - now
end

local function adjust(x, k, part, delta)
	if part == "center" then
		x.center += delta
		draw_pot(x)
		return
	end
	local seat = x.seats[k]
	seat[part] += delta
	place_pile(x.piles[k][part], seat[part], seat.geo[part], seat.geo.side, k, part == "stack")
end

local function slide(move, seat, pile, t)
	local geo = seat.geo
	local start = geo[move.from] or POT
	local finish = geo[move.to] or POT
	local u = t * t * (3 - 2 * t)
	local pos = start + (finish - start) * u
	local arc = 4 * u * (1 - u)
	-- Sweep around the community cards on the far side of the table.
	if move.from ~= "stack" and math.min(start.z, finish.z) < 0 then
		pos += ACROSS * (if geo.stack.x < 0 then -0.29 else 0.29) * arc
	else
		pos += geo.side * (0.024 * arc)
	end
	-- A small lift at release clears the stack. The chips skid to rest.
	local height = if move.from == "stack" then 0.04 * (1 - math.min(1, t * 3)) else 0
	place_pile(pile, move.amount, pos + v(0, height, 0), geo.side, move.k, false, true)
end

function C.tick(x, now)
	for _, seat in x.seats do seat.push = 0 end
	local i = 1
	while i <= #x.moves do
		local move = x.moves[i]
		local k = move.k
		local t = (now - move.at) / move.duration
		local pile = x.piles[k].moving
		if move.from == "stack" then
			local press = math.clamp((now - move.at + 0.18) / 0.38, 0, 1)
			local release = math.clamp((1 - t) / 0.44, 0, 1)
			x.seats[k].push = math.max(x.seats[k].push, press * release)
		end
		if t >= 0 and not move.started then
			adjust(x, k, move.from, -move.amount)
			move.started = true
			if move.from == "stack" then sound.play("chip", { db = -9 }) end
		end
		if now >= move.at + move.duration then
			hide_pile(pile)
			adjust(x, k, move.to, move.amount)
			sound.play("chips", { db = if move.from == "center" then -5 elseif move.to == "center" then -16 else -11 })
			table.remove(x.moves, i)
		else
			if t >= 0 then slide(move, x.seats[k], pile, t) end
			i += 1
		end
	end
end

return C
