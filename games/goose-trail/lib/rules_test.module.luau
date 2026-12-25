--!strict
-- Checks for the goose game rules and 200 seeded games that must all end.
-- Console: lua return debug.selftest()
local R = require("lib/rules")
local Rng = require("lib/rng")

local T = {}

function T.run(): (number, number)
	local checks = 0
	local function check(ok: boolean, label: string)
		checks += 1
		if not ok then error("FAIL: " .. label, 2) end
	end
	local function at(pos: number, a: number, b: number, throws: number?)
		local g = R.new({ 1, 2 })
		g.players[1].pos = pos
		g.players[1].throws = throws or 1
		return g, R.throw(g, a, b)
	end
	local g, ev = at(0, 6, 3, 0)
	check(g.players[1].pos == 26, "first 6+3 goes to 26")
	g, ev = at(0, 4, 5, 0)
	check(g.players[1].pos == 53, "first 4+5 goes to 53")
	g, ev = at(0, 3, 2)
	check(g.players[1].pos == 10, "goose on 5 flies on by 5 to 10")
	g, ev = at(1, 3, 2)
	check(g.players[1].pos == 12, "bridge at 6 goes to 12")
	g, ev = at(16, 2, 1)
	check(g.players[1].pos == 19 and g.players[1].rest == 1 and ev.note == "inn", "the inn")
	check(g.turn == 2, "turn passes")
	R.throw(g, 1, 1)
	check(g.turn == 2 or g.players[1].rest == 0, "the rest is used up")
	g, ev = at(37, 3, 2)
	check(g.players[1].pos == 39, "maze sends back to 39")
	g, ev = at(55, 2, 1)
	check(g.players[1].pos == 0, "skeleton sends home")
	g, ev = at(60, 2, 1)
	check(g.phase == "over" and g.winner == 1, "exactly 63 wins")
	g, ev = at(60, 3, 2)
	check(g.players[1].pos == 61, "bounce back from 63")
	g, ev = at(59, 5, 3)
	check(g.players[1].pos == 59 and #ev.steps == 8, "bounced back onto a goose: stay")
	-- Every throw from every stone comes to rest: at most five flights.
	for pos = 0, R.LAST - 1 do
		for a = 1, 6 do
			for b = 1, 6 do
				g, ev = at(pos, a, b)
				check(#ev.steps <= R.LAST + 12, `{pos} + {a} + {b} takes {#ev.steps} steps`)
			end
		end
	end
	-- The well: stuck until someone else falls in.
	g = R.new({ 1, 2 })
	g.players[1].pos, g.players[1].throws = 29, 1
	R.throw(g, 1, 1)
	check(g.players[1].stuck == "well", "in the well")
	g.players[2].pos, g.players[2].throws = 28, 1
	R.throw(g, 2, 1)
	check(g.players[2].stuck == "well" and g.players[1].stuck == "", "freed by the next goose")
	-- Every game ends.
	local turns = 0
	for seed = 1, 200 do
		local rng = Rng.new(seed)
		local n = 2 + seed % 5
		local ids = {}
		for i = 1, n do ids[i] = i end
		local game = R.new(ids)
		local guard = 0
		while game.phase == "play" and guard < 4000 do
			R.throw(game, rng.int(1, 6), rng.int(1, 6))
			guard += 1
		end
		check(game.phase == "over", "game " .. seed .. " ends")
		for _, p in game.players do check(p.pos >= 0 and p.pos <= R.LAST, "on the board") end
		turns += guard
	end
	return checks, turns // 200
end

return T
