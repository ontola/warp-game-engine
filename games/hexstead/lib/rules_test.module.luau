--!strict
-- The Godot game's rule checks (tests/rules_test.gd), ported, plus checks
-- for what the Warp version added: trades between players, harbours, the
-- Long Road and the storm's victim. `run()` returns the number of checks
-- and the turns played; a failure raises an error naming the check.
-- Run: cargo test -p warp --test game hexstead, or the console:
-- lua return debug.selftest()
local R = require("lib/rules")
local B = require("lib/bot")

local T = {}

local function roster(n: number)
	local out = {}
	for i = 1, n do table.insert(out, { id = i, name = `P{i}`, bot = true }) end
	return out
end

-- One move of a table of bots: answers to an open offer first, then the
-- player on turn. Returns the action and why it was refused ("" if not).
function T.step(g, memo)
	if g.offer then
		for _, p in g.players do
			if p.index ~= g.offer.from and not R.contains(g.offer.declined, p.index) then
				local answer = B.answer(g, p.index)
				if answer then return answer, R.act(g, p.index, answer) end
			end
		end
	end
	local choice = B.choose(g, g.turn, memo) or { a = "end" }
	return choice, R.act(g, g.turn, choice)
end

function T.run(): (number, number)
	local checks = 0
	local function check(ok: boolean, label: string)
		checks += 1
		if not ok then error("FAIL: " .. label, 2) end
	end

	-- Boards: 19 connected fields, one lake, no touching 6s and 8s.
	for seed = 1, 60 do
		local b = R.create(roster(3), seed)
		check(#b.tiles == 19, "19 tiles")
		local lakes, nums = 0, 0
		for _, t in b.tiles do
			if t.res == "" then
				lakes += 1
				check(b.storm == t.id, "the storm starts on the lake")
			else
				nums += 1
			end
			check(#t.verts == 6, "every field has six corners")
		end
		check(lakes == 1 and nums == 18, "one lake, 18 numbered fields")
		for _, t in b.tiles do
			for _, u in b.tiles do
				if t.id < u.id and R.hex_distance(t.q, t.r, u.q, u.r) == 1 and t.num > 0 then
					check(not (R.pips(t.num) == 5 and R.pips(u.num) == 5), `6s and 8s never touch (seed {seed})`)
				end
			end
		end
		for _, e in b.edges do check(e.a ~= e.b, "edges join two corners") end
		check(#b.harbours >= 7, `harbours on the coast (seed {seed}: {#b.harbours})`)
		for _, h in b.harbours do check(#b.edges[h.edge].tiles == 1, "harbours lie on the coast") end
	end

	-- Rules: turn order, refusals and the opening.
	local s = R.create(roster(3), 7)
	check(s.phase == "setup_hamlet" and s.turn == 1, "player 1 opens")
	check(R.act(s, 2, { a = "hamlet", id = 1 }) ~= "", "out of turn is refused")
	check(R.act(s, 1, { a = "roll" }) ~= "", "no rolling during setup")
	local spot = R.hamlet_spots(s, 1)[1]
	check(R.act(s, 1, { a = "hamlet", id = spot }) == "", "first hamlet")
	check(R.act(s, 1, { a = "road", id = -1 }) ~= "", "bad road refused")
	for _, n in s.verts[spot].adj do
		check(not R.contains(R.hamlet_spots(s, 2), n), "neighbouring corners stay free")
	end
	check(R.act(s, 1, { a = "road", id = R.road_spots(s, 1)[1] }) == "", "first road")
	check(s.turn == 2, "setup moves on")
	local order = {}
	while string.sub(s.phase, 1, 5) == "setup" do
		if s.phase == "setup_hamlet" then table.insert(order, s.turn) end
		check(R.act(s, s.turn, B.choose(s, s.turn)) == "", "bot setup move")
	end
	check(table.concat(order, ",") == "2,3,3,2,1", "snake order, got " .. table.concat(order, ","))
	for _, p in s.players do
		check(p.built.hamlet == 2 and p.built.road == 2, "two hamlets and roads each")
		check(R.cards(p) >= 1, "second hamlet pays out")
	end
	check(s.phase == "roll" and s.turn == 1, "player 1 rolls first")
	check(R.act(s, 1, { a = "end" }) ~= "", "roll before ending")

	-- Trading with the table.
	local t = R.create(roster(3), 11)
	while t.phase ~= "roll" do R.act(t, t.turn, B.choose(t, t.turn)) end
	R.act(t, 1, { a = "roll" })
	if t.phase == "storm" then R.act(t, 1, { a = "storm", id = R.storm_spots(t)[1] }) end
	local p1, p2 = t.players[1], t.players[2]
	for _, res in R.RESOURCES do p1.hand[res] = 2; p2.hand[res] = 2 end
	check(R.act(t, 1, { a = "offer", give = { wool = 3 }, get = { ore = 1 } }) ~= "", "cannot offer cards you lack")
	check(R.act(t, 1, { a = "offer", give = { wool = 1 }, get = { wool = 1 } }) ~= "", "cannot swap a good for itself")
	check(R.act(t, 2, { a = "offer", give = { wool = 1 }, get = { ore = 1 } }) ~= "", "only the player on turn offers")
	check(R.act(t, 1, { a = "offer", give = { wool = 2 }, get = { ore = 1 } }) == "", "an offer to the table")
	check(R.act(t, 1, { a = "accept" }) ~= "", "you cannot take your own offer")
	check(R.act(t, 3, { a = "decline" }) == "", "a decline")
	check(t.offer ~= false, "the offer stays while someone may still take it")
	check(R.act(t, 2, { a = "accept" }) == "", "an accept")
	check(p1.hand.wool == 0 and p1.hand.ore == 3 and p2.hand.wool == 4 and p2.hand.ore == 1, "the cards change hands")
	check(t.offer == false, "the offer is gone after the trade")
	check(R.act(t, 1, { a = "offer", give = { grain = 1 }, get = { clay = 1 } }) == "", "a second offer")
	R.act(t, 2, { a = "decline" })
	R.act(t, 3, { a = "decline" })
	check(t.offer == false, "everyone declined: the offer is gone")
	check(R.act(t, 1, { a = "offer", give = { grain = 1 }, get = { clay = 1 } }) == "", "a third offer")
	check(R.act(t, 1, { a = "end" }) == "" and t.offer == false, "ending the turn withdraws the offer")

	-- Harbours: a hamlet on one lowers that player's bank rate.
	local h = R.create(roster(2), 5)
	local hv
	for _, v in h.verts do
		if v.harbour and v.harbour ~= "any" then hv = v break end
	end
	check(hv ~= nil, "a goods harbour exists")
	check(R.rate(h, 1, hv.harbour) == (if h.market == hv.harbour then 2 else 4), "no harbour, no discount")
	check(R.act(h, 1, { a = "hamlet", id = hv.id }) == "", "a hamlet on the harbour")
	check(R.rate(h, 1, hv.harbour) == 2, "harbour trades at 2 for 1")
	check(R.rate(h, 2, hv.harbour) == (if h.market == hv.harbour then 2 else 4), "only for its owner")

	-- The Long Road: a chain of five, broken by a hamlet in the middle.
	local l = R.create(roster(2), 3)
	-- Find a simple path of six sides through corners.
	local path
	for _, start in l.verts do
		local seen, chain = { [start.id] = true }, {}
		local function dfs(vid)
			if #chain == 6 then return true end
			for _, eid in l.verts[vid].edges do
				local e = l.edges[eid]
				local nxt = if e.a == vid then e.b else e.a
				if not seen[nxt] then
					seen[nxt] = true
					table.insert(chain, { edge = eid, to = nxt })
					if dfs(nxt) then return true end
					table.remove(chain)
					seen[nxt] = nil
				end
			end
			return false
		end
		if dfs(start.id) then path = chain break end
	end
	check(path ~= nil, "a path of six sides")
	for k = 1, 4 do l.edges[path[k].edge].owner = 1 end
	check(R.road_length(l, 1) == 4, "four sides in a row")
	l.phase, l.turn = "build", 1
	local p = l.players[1]
	p.hand.timber, p.hand.clay = 5, 5
	-- The road needs a reached end: its last corner touches road 4.
	check(R.act(l, 1, { a = "road", id = path[5].edge }) == "", "fifth road")
	check(l.long_road == 1 and R.vp(l, p) == 2, "the Long Road is worth 2")
	l.verts[path[2].to].owner = 2
	l.verts[path[2].to].kind = "hamlet"
	check(R.road_length(l, 1) == 3, "a hamlet on the road breaks it")
	check(R.act(l, 1, { a = "road", id = path[6].edge }) == "", "sixth road")
	check(l.long_road == 0, "a broken road loses the Long Road")

	-- The storm takes from the neighbour with the most cards.
	local st = R.create(roster(3), 9)
	local field
	for _, tile in st.tiles do
		if tile.res ~= "" then field = tile break end
	end
	st.verts[field.verts[1]].owner = 2
	st.verts[field.verts[4]].owner = 3
	st.players[2].hand.wool = 1
	st.players[3].hand.ore = 5
	st.phase, st.turn = "storm", 1
	check(not R.contains(R.storm_spots(st), st.lake), "the storm never returns to the lake")
	check(R.act(st, 1, { a = "storm", id = field.id }) == "", "storm moved")
	check(st.players[3].hand.ore == 4 and st.players[1].hand.ore == 1, "the richest neighbour loses a card")

	-- Whole games: bots always finish (with trades), and views stay small.
	local turns, trades = 0, 0
	for seed = 1, 25 do
		local g = R.create(roster(3 + seed % 3), seed * 31)
		local memo = {}
		local steps = 0
		while g.phase ~= "over" and steps < 30000 do
			steps += 1
			local choice, why = T.step(g, memo)
			if why ~= "" then
				check(false, `bot move refused: {why} {choice.a}`)
				break
			end
			if choice.a == "end" then turns += 1 end
			if choice.a == "accept" then trades += 1 end
			for _, q in g.players do
				for _, res in R.RESOURCES do check(q.hand[res] >= 0, "no negative cards") end
			end
		end
		check(g.phase == "over", `game {seed} ended`)
		check(R.vp(g, g.players[g.winner]) >= R.GOAL, "the winner reached the goal")
		for _, v in g.verts do
			if v.owner ~= 0 then
				for _, n in v.adj do check(g.verts[n].owner == 0, "hamlets keep their distance") end
			end
		end
		check(R.act(g, g.turn, { a = "roll" }) ~= "", "nothing after the end")
	end
	check(trades > 0, "bots trade with each other")
	return checks, turns
end

return T
