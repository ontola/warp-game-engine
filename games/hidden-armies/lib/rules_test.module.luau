--!strict
-- Checks for the rules and the bot: battles, moves, lakes, scouts, the
-- two-square rule, private views, and 10 (or `games`) seeded bot-against-bot games that
-- must all end. `run()` returns the number of checks; a failure raises an
-- error naming the check. Console: lua return debug.selftest()
local R = require("lib/rules")
local Bot = require("lib/bot")
local Rng = require("lib/rng")

local T = {}

function T.run(games: number?): (number, number)
	local GAMES = games or 10
	local checks = 0
	local function check(ok: boolean, label: string)
		checks += 1
		if not ok then error("FAIL: " .. label, 2) end
	end

	-- Battles.
	check(R.fight("dragon", "wizard") == "attacker", "higher rank wins")
	check(R.fight("scout", "knight") == "defender", "lower rank loses")
	check(R.fight("knight", "knight") == "both", "equal ranks both fall")
	check(R.fight("spy", "dragon") == "attacker", "spy slays the dragon")
	check(R.fight("dragon", "spy") == "attacker", "dragon beats a defending spy")
	check(R.fight("dragon", "trap") == "defender", "trap blows up the dragon")
	check(R.fight("sapper", "trap") == "attacker", "sapper defuses")
	check(R.fight("spy", "crown") == "attacker", "anyone takes the crown")
	check(#R.army() == R.SIZE, "army size")
	check(R.valid_layout(R.army()), "army is a valid layout")
	local bad = R.army()
	bad[1] = "crown"
	check(not R.valid_layout(bad), "two crowns are not")

	-- Homes do not overlap and stay off the lakes.
	local seen = {}
	for team = 1, 2 do
		for _, c in R.home(team) do
			local k = c[1] .. "," .. c[2]
			check(not seen[k] and not R.lake(c[1], c[2]) and R.inside(c[1], c[2]), "home cell " .. k)
			seen[k] = true
		end
	end

	-- A small hand-made position.
	local function empty()
		local g = R.new()
		g.phase = "play"
		return g
	end
	local function put(g, team, kind, x, y)
		local p = { id = #g.pieces + 1 + team * 100, team = team, kind = kind, x = x, y = y, alive = true, revealed = false, moved = false }
		table.insert(g.pieces, p)
		return p
	end
	local g = empty()
	local scout = put(g, 1, "scout", 2, 1)
	put(g, 2, "crown", 7, 7)
	put(g, 2, "knight", 0, 7)
	-- The scout runs up to the lake and no further.
	local ys = {}
	for _, m in R.moves(g, scout) do
		if m[1] == 2 then ys[m[2]] = true end
	end
	check(ys[2] and ys[0] and not ys[3], "scout stops at the lake")
	local crown = R.at(g, 7, 7)
	check(#R.moves(g, crown) == 0, "the crown never moves")
	local ev = R.move(g, 1, scout.id, 2, 0)
	check(ev and ev.kind == "move" and g.turn == 2, "plain move passes the turn")
	check(scout.revealed == false, "a one-step scout stays hidden")
	local _, err = R.move(g, 1, scout.id, 2, 1)
	check(err ~= nil, "not your turn")
	local knight = R.at(g, 0, 7)
	R.move(g, 2, knight.id, 0, 6)
	R.move(g, 1, scout.id, 7, 0)
	check(scout.revealed, "a long run reveals the scout")
	R.move(g, 2, knight.id, 0, 5)
	ev = R.move(g, 1, scout.id, 7, 6)
	R.move(g, 2, knight.id, 0, 4)
	ev = R.move(g, 1, scout.id, 7, 7)
	check(ev.kind == "battle" and ev.why == "crown" and g.phase == "over" and g.winner == 1, "taking the crown wins")

	-- The two-square rule.
	g = empty()
	local a = put(g, 1, "soldier", 0, 0)
	local b = put(g, 2, "soldier", 7, 7)
	put(g, 1, "crown", 4, 0)
	put(g, 2, "crown", 4, 7)
	for i = 1, 4 do
		local y = if i % 2 == 1 then 1 else 0
		check(R.move(g, 1, a.id, 0, y) ~= nil, "shuttle " .. i)
		R.move(g, 2, b.id, 7, if i % 2 == 1 then 6 else 7)
	end
	local blocked = true
	for _, m in R.moves(g, a) do
		if m[1] == 0 and m[2] == 1 then blocked = false end
	end
	check(blocked, "fifth shuttle is refused")

	-- Views keep secrets.
	g = R.new()
	R.place(g, 1, R.army())
	R.place(g, 2, R.army())
	R.start(g)
	local secret = 0
	for _, p in R.view(g, 1) do
		if p.team == 2 and p.kind then secret += 1 end
	end
	check(secret == 0, "team 1 sees no team 2 ranks")
	for _, p in R.view(g, 0) do
		check(p.kind == nil, "the TV sees no ranks before a battle")
	end

	-- Bot layouts are valid, and bot games end.
	local decided = 0
	for seed = 1, GAMES do
		local rng = Rng.new(seed)
		local roll = rng.int
		g = R.new()
		local l1, l2 = Bot.layout(roll), Bot.layout(roll)
		check(R.valid_layout(l1) and R.valid_layout(l2), "bot layout " .. seed)
		R.place(g, 1, l1)
		R.place(g, 2, l2)
		R.start(g)
		local guard = 0
		while g.phase == "play" and guard < 2000 do
			local id, x, y = Bot.choose(g, g.turn, roll)
			check(id ~= nil, "bot finds a move")
			local e, why = R.move(g, g.turn, id :: number, x :: number, y :: number)
			check(e ~= nil, "bot move is legal: " .. tostring(why))
			guard += 1
		end
		check(g.phase == "over", "bot game " .. seed .. " ends")
		if g.winner ~= 0 then decided += 1 end
	end
	check(decided >= GAMES * 0.7, "most bot games have a winner: " .. decided)
	return checks, decided
end

return T
