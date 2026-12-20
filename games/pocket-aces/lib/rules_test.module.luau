--!strict
-- The Godot game's rule checks (tests/rules.gd), ported: hand ranking,
-- kickers, wheel straights, heads-up order, short and cumulative raises,
-- side pots, odd chips and 400 seeded complete hands. `run()` returns the
-- number of checks; a failure raises an error naming the check.
-- Run: cargo test -p warp --test game pocket_aces, or the console:
-- lua return debug.selftest()
local R = require("lib/rules")

local T = {}

function T.run(): (number, number)
	local checks = 0
	local function check(ok: boolean, label: string)
		checks += 1
		if not ok then error("FAIL: " .. label, 2) end
	end
	local function roster(count: number)
		local out = {}
		for i = 0, count - 1 do table.insert(out, { id = tostring(i), name = `Player {i}` }) end
		return out
	end
	local function action(g, kind: string, amount: number?): string
		return R.act(g, g.players[g.turn].id, { action = kind, amount = amount or 0, revision = g.revision })
	end
	-- Encodings: clubs 0..12, diamonds 13..25, hearts 26..38, spades 39..51.
	local hands = {
		{ 0, 3, 7, 22, 37 }, { 12, 25, 3, 7, 34 }, { 12, 25, 11, 24, 3 }, { 12, 25, 38, 3, 7 },
		{ 12, 0, 14, 28, 42 }, { 0, 3, 7, 9, 12 }, { 12, 25, 38, 3, 16 }, { 12, 25, 38, 51, 0 }, { 8, 9, 10, 11, 12 } }
	for i, h in hands do
		check(R.score(h) // 759375 == i - 1, `hand class {i - 1}`)
		if i > 1 then check(R.score(h) > R.score(hands[i - 1]), "hand ranking") end
	end
	check(R.score({ 12, 0, 14, 28, 42 }) < R.score({ 0, 14, 28, 42, 4 }), "wheel is five high")
	check(R.score({ 12, 25, 11, 7, 3 }) > R.score({ 12, 25, 10, 7, 3 }), "pair kicker")
	check(R.score({ 8, 9, 10, 11, 12, 25, 38 }) == R.score(hands[9]), "best five from seven")
	local g: any = {}
	R.setup(g, roster(2), 1000, 20, 1)
	check(g.turn == g.dealer, "heads up dealer acts first")
	check(R.pot(g) == 30, "blinds")
	check(R.act(g, "stranger", { action = "fold", revision = g.revision }) ~= "", "reject unknown player")
	check(action(g, "check") ~= "", "cannot check facing blind")
	check(action(g, "raise", 21) ~= "", "minimum raise")
	check(action(g, "raise", 1001) ~= "", "insufficient chips")
	check(R.act(g, g.players[g.turn].id, { action = "raise", amount = 40.5, revision = g.revision }) ~= "", "fractional chips")
	local old = g.revision
	check(action(g, "call") == "", "call")
	check(R.act(g, g.players[g.turn].id, { action = "check", revision = old }) ~= "", "replayed action rejected")
	check(action(g, "check") == "", "big blind option")
	check(#g.board == 3 and g.turn ~= g.dealer, "flop and heads up order")
	for _, p in R.public_view(g).players do check(#p.cards == 0, "public hand hidden") end
	local private = R.private_view(g, "0")
	check(private.you.cards[1] == g.players[1].cards[1] and private.you.cards[2] == g.players[1].cards[2], "own private hand")
	for _, p in private.players do check(p.cards == nil, "no opponent cards on phone") end
	check(R.private_view(g, "outsider") == nil, "no outsider view")
	-- Short all-in raises don't reopen betting for a player who already acted.
	R.setup(g, roster(3), 1000, 20, 2)
	g.players[3].chips = 45 -- BB already contributed 20, total cap 65.
	check(action(g, "raise", 60) == "", "full raise")
	check(action(g, "call") == "", "caller")
	check(action(g, "raise", 65) == "", "short all-in raise")
	check(not R.legal(g, g.turn).raise, "short raise does not reopen original raiser")
	check(action(g, "call") == "", "short raise call")
	check(not R.legal(g, g.turn).raise, "short raise does not reopen caller")
	R.setup(g, roster(4), 1000, 20, 2)
	g.players[2].chips = 70
	g.players[3].chips = 80
	check(action(g, "raise", 60) == "", "raise before cumulative short raises")
	check(action(g, "call") == "", "caller before cumulative short raises")
	check(action(g, "raise", 80) == "", "first short raise")
	check(action(g, "raise", 100) == "", "second short raise")
	check(R.legal(g, g.turn).raise, "cumulative full raise reopens betting")
	-- Side pots: short stack wins main, medium stack wins side, unmatched returned.
	R.setup(g, roster(3), 1000, 20, 3)
	g.board = { 0, 14, 28, 46, 9 }
	g.players[1].cards = { 12, 25 }
	g.players[2].cards = { 11, 24 }
	g.players[3].cards = { 10, 23 }
	for i = 1, 3 do
		g.players[i].total = ({ 100, 200, 300 })[i]
		g.players[i].chips = 1000 - g.players[i].total
	end
	R.settle(g)
	check(g.players[1].chips == 1200, "main pot winner")
	check(g.players[2].chips == 1000, "side pot winner")
	check(g.players[3].chips == 800, "uncalled excess returned")
	-- Board plays: ties split, odd chip left of dealer.
	R.setup(g, roster(3), 1000, 20, 4)
	g.board = { 8, 9, 10, 11, 12 }
	for i = 1, 3 do
		g.players[i].cards = { 13 + (i - 1) * 2, 14 + (i - 1) * 2 }
		g.players[i].chips = 999
		g.players[i].total = 1
	end
	g.players[3].folded = true
	-- Same seat order as the Godot test: the dealer of that deal sits at seat 1.
	g.dealer = 1
	R.settle(g)
	check(g.players[1].chips == 1000 and g.players[2].chips == 1001, "odd chip ordering")
	-- Fast fold ends without exposing the winner's cards.
	R.setup(g, roster(2), 1000, 20, 5)
	action(g, "fold")
	check(g.over, "uncontested pot ends hand")
	for _, p in R.public_view(g).players do check(#p.cards == 0, "uncontested hand stays hidden") end
	R.new_hand(g)
	check(g.hand == 2 and not g.over, "continuous play")
	-- Hundreds of full random hands: legal choices terminate, chips conserved.
	local dice: any = { rng = 87 }
	local hands_played = 0
	for n = 2, 6 do
		for seed = 1, 80 do
			R.setup(g, roster(n), 1000, 20, seed)
			local used = {}
			for _, p in g.players do
				for _, c in p.cards do table.insert(used, c) end
			end
			local moves = 0
			while not g.over and moves < 400 do
				local options = R.legal(g, g.turn)
				local kind = if options.check then "check" else "call"
				local roll = R.rand_float(dice)
				if roll < 0.15 then
					kind = "fold"
				elseif roll < 0.4 and options.raise then
					kind = "raise"
				end
				local amount = if roll < 0.2 then options.max else options.min
				check(action(g, kind, amount) == "", "generated legal move")
				moves += 1
			end
			check(g.over, "hand terminates")
			local total = 0
			for _, p in g.players do
				total += p.chips
				check(p.chips >= 0, "nonnegative chips")
			end
			check(total == n * 1000, "chip conservation")
			for _, c in g.board do table.insert(used, c) end
			local unique, count = {}, 0
			for _, c in used do
				if not unique[c] then count += 1 end
				unique[c] = true
			end
			check(count == #used, "no duplicate cards")
			hands_played += 1
		end
	end
	return checks, hands_played
end

return T
