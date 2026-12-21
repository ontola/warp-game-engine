--!strict
-- Authoritative no-limit Texas Hold'em, ported line for line from the Godot
-- game (github.com/joepio/pocket-aces rules.gd, 9f4a87e). A table is plain
-- data (it lives in `state` and shows in the state JSON); these functions
-- change it. Seat indices start at 1. Cards are 0..51: rank card % 13
-- (0 is a two, 12 an ace), suit card // 13 (clubs, diamonds, hearts, spades).
-- Never send `g.players[i].cards` of another seat to a phone: use
-- public_view and private_view.

local R = {}

R.STREETS = { "Pre-flop", "Flop", "Turn", "River" }
R.HANDS = { "High card", "One pair", "Two pair", "Three of a kind", "Straight", "Flush", "Full house", "Four of a kind", "Straight flush" }
R.RANKS = { "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K", "A" }
R.SUITS = { "♣", "♦", "♥", "♠" }

-- A small seeded generator (xorshift32) so a table replays exactly.
local function rand_int(g, lo: number, hi: number): number
	local x = g.rng
	x = bit32.bxor(x, bit32.lshift(x, 13))
	x = bit32.bxor(x, bit32.rshift(x, 17))
	x = bit32.bxor(x, bit32.lshift(x, 5))
	g.rng = x
	return lo + x % (hi - lo + 1)
end
R.rand_int = rand_int

function R.rand_float(g): number
	return rand_int(g, 0, 999999) / 1000000
end

local function contains(list, v): boolean
	for _, x in list do
		if x == v then return true end
	end
	return false
end
R.contains = contains

local function erase(list, v)
	for i, x in list do
		if x == v then table.remove(list, i) return end
	end
end

local function copy(list)
	return table.clone(list)
end

-- Keep the lobby name valid UTF-8 when limiting it for the table.
function R.player_name(name: string?): string
	local text = if name and name ~= "" then name else "Guest"
	local limit = utf8.offset(text, 33)
	return if limit then string.sub(text, 1, limit - 1) else text
end

-- roster: { {id, name, color, bot}, ... } (two to six seats).
function R.setup(g, roster, chips: number?, big_blind: number?, seed: number?, deal_now: boolean?)
	g.players = {}
	g.board = {}
	g.deck = {}
	g.dealer = 0
	g.turn = 0
	g.street = 1
	g.hand = 0
	g.revision = 0
	g.bet = 0
	g.blind = big_blind or 20
	g.min_raise = g.blind
	g.starting_chips = chips or 1000
	g.pending = {}
	g.may_raise = {}
	g.acted_at = {}
	g.over = true
	g.result = ""
	g.payouts = {}
	g.rng = bit32.bor((seed or 1) % 2147483647, 1)
	for i, p in roster do
		if i > 6 then break end
		table.insert(g.players, { id = p.id, name = R.player_name(p.name), color = p.color, bot = p.bot == true,
			chips = g.starting_chips, cards = {}, folded = false, paid = 0, total = 0, action = "" })
	end
	assert(#g.players >= 2, "two players at least")
	if deal_now ~= false then R.new_hand(g) end
end

local function pay(g, i: number, amount: number)
	local p = g.players[i]
	p.chips -= amount
	p.paid += amount
	p.total += amount
end

-- Seats still in the hand with chips to bet.
function R.actionable(g)
	local out = {}
	for i, p in g.players do
		if not p.folded and p.chips > 0 then table.insert(out, i) end
	end
	return out
end

function R.alive(g)
	local out = {}
	for i, p in g.players do
		if not p.folded then table.insert(out, i) end
	end
	return out
end

-- The first seat after `after` (clockwise) that is in `choices`, or 0.
function R.next_in(g, after: number, choices): number
	local n = #g.players
	for d = 1, n do
		local i = (after - 1 + d) % n + 1
		if contains(choices, i) then return i end
	end
	return 0
end

function R.new_hand(g)
	if not g.over then return end
	g.hand += 1
	g.revision += 1
	local n = #g.players
	g.dealer = g.dealer % n + 1
	g.board = {}
	local deck = {}
	for c = 0, 51 do deck[c + 1] = c end
	for i = 52, 2, -1 do
		local j = rand_int(g, 1, i)
		deck[i], deck[j] = deck[j], deck[i]
	end
	g.deck = deck
	for _, p in g.players do
		-- Casual table: busted players buy back in with free, fictional chips.
		if p.chips == 0 then p.chips = g.starting_chips end
		p.cards = { table.remove(g.deck) :: number, table.remove(g.deck) :: number }
		p.folded = false
		p.paid = 0
		p.total = 0
		p.action = ""
	end
	g.street = 1
	g.over = false
	g.result = ""
	g.payouts = {}
	g.min_raise = g.blind
	g.acted_at = {}
	local sb = if n == 2 then g.dealer else g.dealer % n + 1
	local bb = sb % n + 1
	pay(g, sb, math.min(g.blind // 2, g.players[sb].chips))
	pay(g, bb, math.min(g.blind, g.players[bb].chips))
	g.players[sb].action = "Small blind"
	g.players[bb].action = "Big blind"
	g.bet = g.blind
	g.pending = R.actionable(g)
	g.may_raise = copy(g.pending)
	g.turn = R.next_in(g, bb, g.pending)
	R.advance_if_done(g)
end

-- What seat i may do now: {} when it is not their turn.
function R.legal(g, i: number)
	if g.over or i ~= g.turn or i == 0 then return {} end
	local p = g.players[i]
	local cost = math.max(0, g.bet - p.paid)
	local opponents = R.actionable(g)
	erase(opponents, i)
	local acted = g.acted_at[tostring(i)]
	local reopened = contains(g.may_raise, i) or g.bet - (acted or g.bet) >= g.min_raise
	local can_raise = reopened and #opponents > 0 and p.chips > cost
	local maximum = p.paid + p.chips
	return { fold = true, check = cost == 0, call = math.min(cost, p.chips), raise = can_raise, min = math.min(g.bet + g.min_raise, maximum), max = maximum }
end

local function seat_of(g, id): number
	for i, p in g.players do
		if p.id == id then return i end
	end
	return 0
end
R.seat_of = seat_of

-- Seat `id` acts: data = {action = "fold"|"check"|"call"|"raise", amount, revision}.
-- Returns "" or why it was refused (nothing changes then).
function R.act(g, id, data): string
	if type(data) ~= "table" then return "Invalid action." end
	if g.over then return "Wait for the next hand." end
	if g.turn == 0 or g.players[g.turn].id ~= id then return "It is not your turn." end
	if data.revision ~= g.revision then return "The table changed. Try again." end
	local a = tostring(data.action or "")
	local i = g.turn
	local p = g.players[i]
	local options = R.legal(g, i)
	if a == "fold" then
		p.folded = true
		p.action = "Fold"
	elseif a == "check" then
		if not options.check then return "You must call or fold." end
		p.action = "Check"
	elseif a == "call" then
		if options.call <= 0 then return "There is nothing to call." end
		pay(g, i, options.call)
		p.action = `Call {options.call}`
	elseif a == "raise" then
		local amount = data.amount
		if type(amount) ~= "number" or amount ~= amount or amount == math.huge or amount == -math.huge or amount ~= math.floor(amount) then
			return "Choose a whole chip amount."
		end
		if not options.raise or amount < options.min or amount > options.max then return "That raise is not allowed." end
		local increment = amount - g.bet
		if increment >= g.min_raise then
			g.min_raise = increment
			g.may_raise = R.actionable(g)
			erase(g.may_raise, i)
		end
		pay(g, i, amount - p.paid)
		g.bet = amount
		g.pending = R.actionable(g)
		p.action = `Raise to {g.bet}`
	else
		return "Unknown action."
	end
	if p.chips == 0 and not p.folded then p.action = "All in" end
	erase(g.pending, i)
	erase(g.may_raise, i)
	g.acted_at[tostring(i)] = g.bet
	g.revision += 1
	g.turn = R.next_in(g, i, g.pending)
	R.advance_if_done(g)
	return ""
end

function R.advance_if_done(g)
	if #R.alive(g) == 1 then
		R.settle(g)
		return
	end
	local active = R.actionable(g)
	-- Nobody can bet against an all-in player. Only an outstanding call remains.
	if #active <= 1 then
		local actual = 0
		for _, p in g.players do actual = math.max(actual, p.paid) end
		g.bet = actual
		if #active == 1 and g.players[active[1]].paid < g.bet and contains(g.pending, active[1]) then
			g.turn = active[1]
			return
		end
		while #g.board < 5 do table.insert(g.board, table.remove(g.deck) :: number) end
		R.settle(g)
		return
	end
	if #g.pending > 0 then return end
	if g.street == 4 then
		R.settle(g)
		return
	end
	g.street += 1
	for _ = 1, (if g.street == 2 then 3 else 1) do table.insert(g.board, table.remove(g.deck) :: number) end
	for _, p in g.players do
		p.paid = 0
		p.action = if p.chips == 0 then "All in" elseif p.folded then "Fold" else ""
	end
	g.bet = 0
	g.min_raise = g.blind
	g.acted_at = {}
	g.pending = R.actionable(g)
	g.may_raise = copy(g.pending)
	g.turn = R.next_in(g, g.dealer, g.pending)
end

function R.pot(g): number
	local total = 0
	for _, p in g.players do total += p.total end
	return total
end

local function concat(a, b)
	local out = table.clone(a)
	for _, v in b do table.insert(out, v) end
	return out
end

function R.settle(g)
	-- Layered contribution caps cover side pots and return unmatched overbets.
	local levels = {}
	for _, p in g.players do
		if p.total > 0 and not contains(levels, p.total) then table.insert(levels, p.total) end
	end
	table.sort(levels)
	local prev = 0
	local winners = {}
	local n = #g.players
	for _, level in levels do
		local contributors, eligible = {}, {}
		for i, p in g.players do
			if p.total >= level then
				table.insert(contributors, i)
				if not p.folded then table.insert(eligible, i) end
			end
		end
		local amount = (level - prev) * #contributors
		prev = level
		if #contributors == 1 then
			g.players[contributors[1]].chips += amount
			continue
		end
		local best, tied = -1, {}
		for _, i in eligible do
			local rank = if #eligible > 1 then R.score(concat(g.players[i].cards, g.board)) else 0
			if rank > best then
				best = rank
				tied = { i }
			elseif rank == best then
				table.insert(tied, i)
			end
		end
		assert(#tied > 0, "a pot always has a winner")
		local share = amount // #tied
		local extra = amount % #tied
		-- Odd chips go clockwise from the dealer.
		for d = 1, n do
			local i = (g.dealer - 1 + d) % n + 1
			if not contains(tied, i) then continue end
			local award = share + (if extra > 0 then 1 else 0)
			extra = math.max(0, extra - 1)
			local p = g.players[i]
			p.chips += award
			local key = tostring(p.id)
			g.payouts[key] = (g.payouts[key] or 0) + award
			if not contains(winners, i) then table.insert(winners, i) end
		end
	end
	local lines = {}
	for _, i in winners do
		local p = g.players[i]
		table.insert(lines, `{p.name} +{g.payouts[tostring(p.id)]}`)
	end
	g.result = table.concat(lines, " · ")
	g.winners = {}
	for _, i in winners do table.insert(g.winners, g.players[i].id) end
	g.winning_hand = ""
	if #R.alive(g) > 1 and #winners == 1 then
		g.winning_hand = R.hand_name(concat(g.players[winners[1]].cards, g.board))
		g.result ..= "  /  " .. g.winning_hand
	end
	g.over = true
	g.turn = 0
	g.revision += 1
end

-- What every phone and the TV may know: hands only at a contested showdown.
function R.public_view(g)
	local seats = {}
	local contested = g.over and #R.alive(g) > 1
	for i, p in g.players do
		local reveal = contested and not p.folded
		table.insert(seats, { id = p.id, name = p.name, color = p.color, bot = p.bot, chips = p.chips, paid = p.paid, folded = p.folded, action = p.action,
			cards = if reveal then copy(p.cards) else {}, dealer = i == g.dealer, turn = i == g.turn })
	end
	return { type = "state", revision = g.revision, hand = g.hand, street = if g.over then "Showdown" else R.STREETS[g.street],
		players = seats, board = copy(g.board), pot = R.pot(g), over = g.over, result = g.result,
		turn = if g.turn > 0 then g.players[g.turn].name else "", blind = g.blind }
end

-- One phone's view: its own hand and legal actions, nobody else's cards.
function R.private_view(g, id)
	local view = R.public_view(g)
	for _, p in view.players do p.cards = nil end
	local i = seat_of(g, id)
	if i == 0 then return nil end
	local p = g.players[i]
	view.you = { name = p.name, color = p.color, chips = p.chips, cards = copy(p.cards), folded = p.folded }
	view.actions = R.legal(g, i)
	return view
end

function R.card_text(card: number): string
	return R.RANKS[card % 13 + 1] .. R.SUITS[card // 13 + 1]
end

function R.hand_name(cards): string
	return R.HANDS[R.score(cards) // 759375 + 1]
end

function R.score_five(cards): number
	local counts = {}
	local ranks = {}
	local flush = true
	local distinct = 0
	for _, c in cards do
		local rank = c % 13 + 2
		if not counts[rank] then distinct += 1 end
		counts[rank] = (counts[rank] or 0) + 1
		table.insert(ranks, rank)
		if c // 13 ~= cards[1] // 13 then flush = false end
	end
	table.sort(ranks, function(a, b) return a > b end)
	local straight = 0
	if distinct == 5 then
		if ranks[1] - ranks[5] == 4 then
			straight = ranks[1]
		elseif ranks[1] == 14 and ranks[2] == 5 and ranks[3] == 4 and ranks[4] == 3 and ranks[5] == 2 then
			straight = 5
		end
	end
	local groups = {}
	for rank in counts do table.insert(groups, rank) end
	table.sort(groups, function(a, b)
		if counts[a] ~= counts[b] then return counts[a] > counts[b] end
		return a > b
	end)
	local category = 0
	local tie = ranks
	if flush and straight > 0 then
		category = 8
		tie = { straight }
	elseif counts[groups[1]] == 4 then
		category = 7
		tie = groups
	elseif counts[groups[1]] == 3 and counts[groups[2]] == 2 then
		category = 6
		tie = groups
	elseif flush then
		category = 5
	elseif straight > 0 then
		category = 4
		tie = { straight }
	elseif counts[groups[1]] == 3 then
		category = 3
		tie = groups
	elseif counts[groups[1]] == 2 then
		category = if counts[groups[2]] == 2 then 2 else 1
		tie = groups
	end
	local value = category
	for i = 1, 5 do value = value * 15 + (tie[i] or 0) end
	return value
end

-- The best five of five to seven cards.
function R.score(cards): number
	local best = -1
	local n = #cards
	local five = table.create(5, 0)
	for a = 1, n - 4 do
		for b = a + 1, n - 3 do
			for c = b + 1, n - 2 do
				for d = c + 1, n - 1 do
					for e = d + 1, n do
						five[1], five[2], five[3], five[4], five[5] = cards[a], cards[b], cards[c], cards[d], cards[e]
						best = math.max(best, R.score_five(five))
					end
				end
			end
		end
	end
	return best
end

return R
