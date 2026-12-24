--!strict
-- Hidden Armies rules: plain data, no engine calls, so the tests and the bot
-- can play whole games in a blink.
--
-- Two armies of 16 face each other on an 8 x 8 field with two lakes. Each
-- side knows its own ranks; the other side sees only banners until a battle
-- turns both pieces face up. Take the enemy Crown, or leave the enemy with
-- no piece that can move, to win.
--
-- Board: x 0..7 left to right, y 0..7 from team 1's back row. Team 1 sets up
-- on rows 0 and 1, team 2 on rows 6 and 7. Lakes at x 2 and 5, rows 3 and 4.

local M = {}

M.W = 8
M.H = 8
M.SIZE = 16

export type Kind = "crown" | "trap" | "spy" | "scout" | "sapper" | "soldier" | "knight" | "captain" | "wizard" | "dragon"

-- Rank 0 never moves or attacks (crown), traps neither; the rest by strength.
M.KINDS = {
	crown = { rank = 0, name = "Crown", count = 1, moves = false, note = "Lose it and you lose" },
	trap = { rank = 0, name = "Powder trap", count = 2, moves = false, note = "Blows up any attacker but a Sapper" },
	spy = { rank = 1, name = "Spy", count = 1, moves = true, note = "Slays the Dragon when the Spy attacks" },
	scout = { rank = 2, name = "Scout", count = 3, moves = true, note = "Runs any distance in a straight line" },
	sapper = { rank = 3, name = "Sapper", count = 2, moves = true, note = "Defuses powder traps" },
	soldier = { rank = 4, name = "Soldier", count = 2, moves = true, note = "" },
	knight = { rank = 5, name = "Knight", count = 2, moves = true, note = "" },
	captain = { rank = 6, name = "Captain", count = 1, moves = true, note = "" },
	wizard = { rank = 7, name = "Wizard", count = 1, moves = true, note = "" },
	dragon = { rank = 8, name = "Dragon", count = 1, moves = true, note = "Beats everyone, but fears the Spy" },
}
-- The order the army is listed in (and the default setup fills).
M.ORDER = { "dragon", "wizard", "captain", "knight", "soldier", "sapper", "scout", "spy", "trap", "crown" }

function M.army(): { string }
	local out = {}
	for _, k in M.ORDER do
		for _ = 1, M.KINDS[k].count do table.insert(out, k) end
	end
	return out
end

function M.lake(x: number, y: number): boolean
	return (x == 2 or x == 5) and (y == 3 or y == 4)
end

function M.inside(x: number, y: number): boolean
	return x >= 0 and x < M.W and y >= 0 and y < M.H
end

-- The 16 home cells of a team, front row first, left to right as that team
-- sees the board (so slot 1 is the front-left cell for both teams).
function M.home(team: number): { { number } }
	local out = {}
	for row = 0, 1 do
		for col = 0, M.W - 1 do
			if team == 1 then
				table.insert(out, { col, 1 - row })
			else
				table.insert(out, { M.W - 1 - col, 6 + row })
			end
		end
	end
	return out
end

-- A fresh game: no pieces yet; each team places a layout (16 kinds in home order).
function M.new()
	return {
		phase = "setup", -- setup, play, over
		pieces = {} :: { any },
		turn = 1,
		moves = 0,
		winner = 0,
		reason = "",
		revision = 0,
		history = { {}, {} } :: { { any } },
		last = nil :: any,
		calm = 0, -- moves since the last battle
	}
end

function M.place(g, team: number, layout: { string })
	-- Remove what this team had placed before.
	local keep = {}
	for _, p in g.pieces do
		if p.team ~= team then table.insert(keep, p) end
	end
	g.pieces = keep
	local home = M.home(team)
	for i, kind in layout do
		local c = home[i]
		table.insert(g.pieces, {
			id = team * 100 + i, team = team, kind = kind, x = c[1], y = c[2],
			alive = true, revealed = false, moved = false,
		})
	end
	table.sort(g.pieces, function(a, b) return a.id < b.id end)
	g.revision += 1
end

-- Is this a valid layout: exactly the army, in any order?
function M.valid_layout(layout: any): boolean
	if type(layout) ~= "table" or #layout ~= M.SIZE then return false end
	local want: { [string]: number } = {}
	for _, k in M.army() do want[k] = (want[k] or 0) + 1 end
	for _, k in layout do
		if type(k) ~= "string" or not want[k] or want[k] == 0 then return false end
		want[k] -= 1
	end
	return true
end

function M.piece(g, id: number): any
	for _, p in g.pieces do
		if p.id == id then return p end
	end
	return nil
end

function M.at(g, x: number, y: number): any
	for _, p in g.pieces do
		if p.alive and p.x == x and p.y == y then return p end
	end
	return nil
end

local DIRS = { { 0, 1 }, { 0, -1 }, { 1, 0 }, { -1, 0 } }

-- Would this move repeat a back-and-forth the two-square rule forbids? A
-- piece may shuttle between the same two cells for four moves in a row,
-- not five.
local function shuttles(g, p, x: number, y: number): boolean
	local h = g.history[p.team]
	local n = #h
	if n < 4 then return false end
	for i = n - 3, n do
		if h[i].id ~= p.id then return false end
	end
	local a, b = h[n - 3], h[n - 2]
	-- Same two squares all along: a.from -> a.to, b back, and now again a.
	local function same(m, fx, fy, tx, ty) return m.fx == fx and m.fy == fy and m.tx == tx and m.ty == ty end
	if not same(h[n - 1], a.fx, a.fy, a.tx, a.ty) or not same(h[n], b.fx, b.fy, b.tx, b.ty) then return false end
	return p.x == a.fx and p.y == a.fy and x == a.tx and y == a.ty
end

-- Every cell this piece may go to now: { {x, y, attack} }.
function M.moves(g, p): { { any } }
	local out = {}
	if not p.alive or not M.KINDS[p.kind].moves then return out end
	local reach = if p.kind == "scout" then M.W else 1
	for _, d in DIRS do
		local x, y = p.x, p.y
		for _ = 1, reach do
			x += d[1]
			y += d[2]
			if not M.inside(x, y) or M.lake(x, y) then break end
			local o = M.at(g, x, y)
			if o and o.team == p.team then break end
			if not shuttles(g, p, x, y) then
				table.insert(out, { x, y, o ~= nil })
			end
			if o then break end
		end
	end
	return out
end

function M.can_move(g, team: number): boolean
	for _, p in g.pieces do
		if p.alive and p.team == team and #M.moves(g, p) > 0 then return true end
	end
	return false
end

-- Who wins when a attacks d: "attacker", "defender" or "both", and a word for the show.
function M.fight(a: string, d: string): (string, string)
	if d == "crown" then return "attacker", "crown" end
	if d == "trap" then
		if a == "sapper" then return "attacker", "defuse" end
		return "defender", "trap"
	end
	if a == "spy" and d == "dragon" then return "attacker", "spy" end
	local ra, rd = M.KINDS[a].rank, M.KINDS[d].rank
	if ra > rd then return "attacker", "rank" end
	if rd > ra then return "defender", "rank" end
	return "both", "tie"
end

local function finish(g, winner: number, reason: string)
	g.phase = "over"
	g.winner = winner
	g.reason = reason
end

-- Move piece `id` of `team` to (x, y). Returns the event (nil, error) on a bad move.
-- The event: { kind = "move" | "battle", id, fx, fy, tx, ty, defender?,
-- outcome?, why? }. A battle turns both pieces face up.
function M.move(g, team: number, id: number, x: number, y: number): (any, string?)
	if g.phase ~= "play" then return nil, "The battle has not started." end
	if g.turn ~= team then return nil, "Not your turn." end
	local p = M.piece(g, id)
	if not p or p.team ~= team or not p.alive then return nil, "That is not one of your pieces." end
	local ok = false
	for _, m in M.moves(g, p) do
		if m[1] == x and m[2] == y then ok = true end
	end
	if not ok then return nil, "That piece cannot go there." end
	local ev: any = { kind = "move", id = p.id, team = team, fx = p.x, fy = p.y, tx = x, ty = y }
	local h = g.history[team]
	table.insert(h, { id = p.id, fx = p.x, fy = p.y, tx = x, ty = y })
	if #h > 8 then table.remove(h, 1) end
	p.moved = true
	-- A scout that runs more than one cell gives itself away.
	if p.kind == "scout" and math.abs(x - p.x) + math.abs(y - p.y) > 1 then
		p.revealed = true
		ev.dash = true
	end
	local d = M.at(g, x, y)
	if d then
		ev.kind = "battle"
		ev.defender = d.id
		ev.akind, ev.dkind = p.kind, d.kind
		local who, why = M.fight(p.kind, d.kind)
		ev.outcome, ev.why = who, why
		p.revealed, d.revealed = true, true
		if who == "attacker" then
			d.alive = false
			p.x, p.y = x, y
		elseif who == "defender" then
			p.alive = false
			-- A trap goes off once and is gone too.
			if d.kind == "trap" then d.alive = false end
		else
			p.alive, d.alive = false, false
		end
		g.calm = 0
		if why == "crown" then finish(g, team, "crown") end
	else
		p.x, p.y = x, y
		g.calm += 1
	end
	g.moves += 1
	g.last = ev
	g.revision += 1
	if g.phase == "play" then
		local other = 3 - team
		if not M.can_move(g, other) then
			if M.can_move(g, team) then
				finish(g, team, "stuck")
			else
				finish(g, 0, "stuck")
			end
		elseif g.calm >= 120 then
			finish(g, 0, "calm")
		else
			g.turn = other
		end
	end
	return ev, nil
end

function M.start(g)
	g.phase = "play"
	g.turn = 1
	g.revision += 1
end

-- What one team may know: its own pieces in full, the other's only where
-- revealed. team 0 is the TV: only what everyone knows.
function M.view(g, team: number): { any }
	local out = {}
	for _, p in g.pieces do
		if p.alive then
			local known = p.team == team or p.revealed
			table.insert(out, {
				id = p.id, team = p.team, x = p.x, y = p.y,
				kind = if known then p.kind else nil, revealed = p.revealed, moved = p.moved,
			})
		end
	end
	return out
end

-- Fallen pieces per team, by kind (public: every battle is seen).
function M.fallen(g, team: number): { string }
	local out = {}
	for _, p in g.pieces do
		if not p.alive and p.team == team then table.insert(out, p.kind) end
	end
	return out
end

return M
