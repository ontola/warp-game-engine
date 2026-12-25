--!strict
-- Goose Trail rules: the traditional goose game (public domain, centuries
-- old), as plain data. Throw two dice, walk your goose along 63 squares,
-- land exactly on 63 to win.
--
--  goose squares   fly on by the same throw again; not when you bounced
--                  back onto one (59 and a throw of 8 would never end)
--  6 bridge        cross to 12
--  19 inn          rest: miss one turn
--  31 well         stuck until another goose falls in and takes your place
--  42 maze         lost: back to 39
--  52 prison       stuck until another goose is locked up in your place
--  58 skeleton     back to the start
--  63              exactly; any extra steps bounce back from 63
-- First throw 6 + 3 jumps to 26, 5 + 4 to 53.

local M = {}

M.LAST = 63
M.GEESE = { [5] = true, [9] = true, [14] = true, [18] = true, [23] = true, [27] = true, [32] = true, [36] = true, [41] = true, [45] = true, [50] = true, [54] = true, [59] = true }
M.SPECIAL = {
	[6] = "bridge", [19] = "inn", [31] = "well", [42] = "maze", [52] = "prison", [58] = "skeleton", [63] = "finish",
}

function M.kind(square: number): string
	if M.GEESE[square] then return "goose" end
	return M.SPECIAL[square] or "plain"
end

function M.new(ids: { any })
	local players = {}
	for i, id in ids do
		table.insert(players, { id = id, pos = 0, rest = 0, stuck = "", throws = 0 })
	end
	return { players = players, turn = 1, phase = "play", winner = 0, revision = 0, last = nil :: any, round = 1 }
end

-- Throw for the player whose turn it is, with dice a and b (1..6). Returns
-- the event: { player, dice = {a, b}, steps = { {square, why} ... }, note }
-- where steps are the squares the goose visits in order with the reason
-- ("walk", "bounce", "goose", "bridge", "maze", "skeleton", "jump"), and
-- note is where it ends ("inn", "well", "prison", "win", ...).
function M.throw(g, a: number, b: number): any
	assert(g.phase == "play", "the game is over")
	local p = g.players[g.turn]
	local ev: any = { player = g.turn, id = p.id, dice = { a, b }, from = p.pos, steps = {}, note = "", freed = 0 }
	local bounced = false
	local function walk(n: number, why: string)
		local dir = 1
		for _ = 1, n do
			if p.pos == M.LAST then dir, bounced = -1, true end
			p.pos += dir
			table.insert(ev.steps, { p.pos, if dir < 0 then "bounce" else why })
		end
	end
	local total = a + b
	p.throws += 1
	if p.throws == 1 and p.pos == 0 and ((a == 6 and b == 3) or (a == 3 and b == 6)) then
		p.pos = 26
		table.insert(ev.steps, { 26, "jump" })
	elseif p.throws == 1 and p.pos == 0 and ((a == 5 and b == 4) or (a == 4 and b == 5)) then
		p.pos = 53
		table.insert(ev.steps, { 53, "jump" })
	else
		walk(total, "walk")
	end
	-- Follow the board until the goose rests.
	while true do
		local k = M.kind(p.pos)
		if k == "goose" and not bounced then
			walk(total, "goose")
		elseif k == "bridge" then
			p.pos = 12
			table.insert(ev.steps, { 12, "bridge" })
		elseif k == "maze" then
			p.pos = 39
			table.insert(ev.steps, { 39, "maze" })
		elseif k == "skeleton" then
			p.pos = 0
			table.insert(ev.steps, { 0, "skeleton" })
		else
			break
		end
	end
	local k = M.kind(p.pos)
	if k == "inn" then
		p.rest = 1
		ev.note = "inn"
	elseif k == "well" or k == "prison" then
		-- Whoever was stuck here is freed; now this goose waits.
		for i, o in g.players do
			if i ~= g.turn and o.pos == p.pos and o.stuck == k then
				o.stuck = ""
				ev.freed = i
			end
		end
		p.stuck = k
		ev.note = k
	elseif p.pos == M.LAST then
		ev.note = "win"
		g.phase = "over"
		g.winner = g.turn
	end
	ev.to = p.pos
	g.last = ev
	g.revision += 1
	if g.phase == "play" then M.advance(g) end
	return ev
end

-- Pass the turn to the next goose that may throw. Resting geese use up
-- their rest; stuck geese are passed over. If every goose is stuck, the
-- next one is let go and throws.
function M.advance(g)
	local n = #g.players
	for _ = 1, n * 2 do
		g.turn = g.turn % n + 1
		if g.turn == 1 then g.round += 1 end
		local p = g.players[g.turn]
		if p.rest > 0 then
			p.rest -= 1
		elseif p.stuck == "" then
			return
		end
	end
	-- Everyone is stuck: the well and the prison let the next one go.
	g.players[g.turn].stuck = ""
end

function M.whose(g): any
	return g.players[g.turn]
end

return M
