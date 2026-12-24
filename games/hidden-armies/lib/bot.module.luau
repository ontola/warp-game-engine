--!strict
-- The house general. It plays from what its side may know (rules.view), never
-- from the other side's hidden ranks: it remembers which enemy pieces have
-- moved (so cannot be a Crown or a trap) and what battles revealed.
local R = require("lib/rules")

local M = {}

-- A setup that plays well enough and differs each game: the Crown on the
-- back row, a trap or two beside it, scouts and soldiers up front.
-- `roll(lo, hi)` is an inclusive integer random source.
function M.layout(roll: (number, number) -> number): { string }
	local slots: { string? } = {}
	for i = 1, R.SIZE do slots[i] = nil end
	-- Back row is slots 9..16 (front row 1..8).
	local crown = 8 + roll(1, 8)
	slots[crown] = "crown"
	local guard = {}
	for _, d in { -1, 1, -8 } do
		local s = crown + d
		local col = (crown - 9) % 8 + d
		if d == -8 or (col >= 0 and col < 8) then table.insert(guard, s) end
	end
	-- Shuffle the guard cells and put both traps there.
	for i = #guard, 2, -1 do
		local j = roll(1, i)
		guard[i], guard[j] = guard[j], guard[i]
	end
	local traps = 0
	for _, s in guard do
		if traps < 2 and slots[s] == nil then
			slots[s] = "trap"
			traps += 1
		end
	end
	local rest = {}
	for _, k in R.army() do
		if k ~= "crown" and k ~= "trap" then table.insert(rest, k) end
	end
	for _ = traps + 1, 2 do table.insert(rest, "trap") end
	-- Front-row favourites first.
	local function weight(k: string): number
		if k == "scout" or k == "soldier" then return 3 end
		if k == "knight" or k == "sapper" then return 2 end
		if k == "dragon" or k == "captain" then return 1 end
		return 0
	end
	for i = #rest, 2, -1 do
		local j = roll(1, i)
		rest[i], rest[j] = rest[j], rest[i]
	end
	table.sort(rest, function(a, b) return weight(a) > weight(b) end)
	-- Mix the order a little so the front is not always the same.
	for i = 1, #rest - 1 do
		if roll(1, 3) == 1 then rest[i], rest[i + 1] = rest[i + 1], rest[i] end
	end
	local k = 1
	for i = 1, R.SIZE do
		if slots[i] == nil then
			slots[i] = rest[k]
			k += 1
		end
	end
	return slots :: { string }
end

local VALUE = { crown = 100, dragon = 9, wizard = 7, captain = 6, knight = 5, soldier = 4, sapper = 4.5, scout = 2, spy = 4, trap = 1 }

-- Pick a move for `team`: returns piece id, x, y (or nil when stuck).
function M.choose(g, team: number, roll: (number, number) -> number): (number?, number?, number?)
	local view = R.view(g, team)
	local enemy: { [string]: any } = {}
	for _, p in view do
		if p.team ~= team then enemy[p.x .. "," .. p.y] = p end
	end
	local forward = if team == 1 then 1 else -1
	-- The longer nothing happens, the bolder the general gets.
	local urge = 1 + g.calm / 15
	local function nearest(x: number, y: number): number
		local best = 99
		for _, e in enemy do
			local d = math.abs(e.x - x) + math.abs(e.y - y)
			if d < best then best = d end
		end
		return best
	end
	local best, bestScore = nil :: any, -math.huge
	for _, p in g.pieces do
		if p.alive and p.team == team then
			for _, m in R.moves(g, p) do
				local x, y, attack = m[1], m[2], m[3]
				local score = roll(0, 100) / 100
				local mine = VALUE[p.kind]
				if attack then
					local e = enemy[x .. "," .. y]
					if e.kind then
						local who = R.fight(p.kind, e.kind)
						if who == "attacker" then
							score += 10 + VALUE[e.kind]
						elseif who == "both" then
							score += VALUE[e.kind] - mine + 1
						else
							score -= 8 + mine
						end
					else
						-- Unknown: an unmoved piece near their back may be a trap (Sappers love those);
						-- cheap pieces probe, precious ones wait.
						local back = if team == 1 then y >= 6 else y <= 1
						if not e.moved and back then
							score += if p.kind == "sapper" then 6 else if p.kind == "scout" then 2 else -mine * 0.6
						else
							score += (4 - mine * 0.55) * urge
						end
						if p.kind == "dragon" and e.moved then score += 3 end
					end
				else
					-- Walk forward, keep the precious ones back a little, stay out of reach of known bullies.
					local dy = (y - p.y) * forward
					score += (nearest(p.x, p.y) - nearest(x, y)) * 0.6 * urge
					score += dy * (if p.kind == "scout" or p.kind == "soldier" or p.kind == "knight" then 1.2 else 0.5)
					for _, d in { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } } do
						local e = enemy[(x + d[1]) .. "," .. (y + d[2])]
						if e and e.kind and M.danger(e.kind, p.kind) then score -= 5 + mine end
						if e and e.kind and R.fight(p.kind, e.kind) == "attacker" then score += 2 end
					end
					-- Something stronger next to us now? Getting away is worth it.
					for _, d in { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } } do
						local e = enemy[(p.x + d[1]) .. "," .. (p.y + d[2])]
						if e and e.kind and M.danger(e.kind, p.kind) then score += 3 + mine * 0.5 end
					end
					if p.kind == "dragon" or p.kind == "wizard" then score -= 0.6 end
				end
				if score > bestScore then
					bestScore = score
					best = { p.id, x, y }
				end
			end
		end
	end
	if not best then return nil, nil, nil end
	return best[1], best[2], best[3]
end

-- Would a piece of kind `e` beat ours if it attacked?
function M.danger(e: string, mine: string): boolean
	if not R.KINDS[e].moves then return false end
	local who = R.fight(e, mine)
	return who == "attacker"
end

return M
