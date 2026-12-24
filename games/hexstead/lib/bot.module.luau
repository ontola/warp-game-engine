--!strict
-- A simple, readable Hexstead player for computer seats and for people
-- whose phone has gone away. One action per call, so the TV can show each
-- step. Ported from the Godot game's bot.gd, plus answers to trade offers,
-- harbours and the Long Road.
local R = require("lib/rules")

local B = {}

function B.corner_value(g, vid: number): number
	local value = 0
	local kinds = {}
	local v = g.verts[vid]
	for _, tid in v.tiles do
		local t = g.tiles[tid]
		if t.res ~= "" then
			value += R.pips(t.num)
			if not kinds[t.res] then
				kinds[t.res] = true
				value += 1
			end
		end
	end
	if v.harbour then value += 1 end
	return value
end

local function best(g, list, score: (number) -> number): number
	local top, top_score = 0, -math.huge
	for _, item in list do
		local value = score(item)
		if value > top_score then top, top_score = item, value end
	end
	return top
end

-- Roads that lead toward good open corners (and make the Long Road).
local function road_value(g, i: number, eid: number): number
	local e = g.edges[eid]
	local value = 0
	for _, end_id in { e.a, e.b } do
		local v = g.verts[end_id]
		if v.owner == 0 then
			local free = true
			for _, other in v.adj do
				if g.verts[other].owner ~= 0 then free = false end
			end
			value = math.max(value, (if free then 3 else 0) + B.corner_value(g, end_id))
		end
	end
	return value + R.roll(g, 0, 2)
end

local function missing(p, kind: string)
	local out = {}
	for _, res in R.RESOURCES do
		local need = R.COST[kind][res] or 0
		if p.hand[res] < need then table.insert(out, res) end
	end
	return out
end

-- What the bot is saving for right now.
local function goal(g, i: number): string
	local p = g.players[i]
	local hamlets = R.hamlet_spots(g, i)
	local towns = R.town_spots(g, i)
	if #towns > 0 and p.built.town < R.LIMIT.town and (p.hand.ore >= 2 or #hamlets == 0) then return "town" end
	if #hamlets > 0 and p.built.hamlet < R.LIMIT.hamlet then return "hamlet" end
	if #towns > 0 then return "town" end
	return "road"
end
B.goal = goal

-- Cards this bot could spare toward `kind`: what it holds beyond the cost.
local function spare(p, kind: string, res: string): number
	return p.hand[res] - (R.COST[kind][res] or 0)
end

-- Swap a surplus with the bank for a card the next build needs.
local function bank_trade(g, i: number, kind: string)
	local p = g.players[i]
	local need = missing(p, kind)
	if #need == 0 then return nil end
	for _, res in R.RESOURCES do
		if spare(p, kind, res) >= R.rate(g, i, res) then return { a = "bank", give = res, get = need[1] } end
	end
	return nil
end

-- One offer to the table per turn: one spare card for one missing card.
local function table_offer(g, i: number, kind: string)
	local p = g.players[i]
	local need = missing(p, kind)
	if #need == 0 then return nil end
	local give, most = nil, 0
	for _, res in R.RESOURCES do
		local s = spare(p, kind, res)
		if s > most and not R.contains(need, res) then give, most = res, s end
	end
	if not give then return nil end
	return { a = "offer", give = { [give] = 1 }, get = { [need[1]] = 1 } }
end

-- Should bot i take the open offer? Only if what it gets helps its next
-- build, what it gives does not, and the offerer is not about to win.
function B.answer(g, i: number)
	local o = g.offer
	if not o or o.from == i then return nil end
	local p = g.players[i]
	for res, c in o.get do
		if p.hand[res] < c then return { a = "decline" } end
	end
	if R.vp(g, g.players[o.from]) >= R.GOAL - 2 then return { a = "decline" } end
	local kind = goal(g, i)
	local need = missing(p, kind)
	local helps = false
	for res in o.give do
		if R.contains(need, res) then helps = true end
	end
	for res, c in o.get do
		if spare(p, kind, res) < c then return { a = "decline" } end
	end
	return if helps then { a = "accept" } else { a = "decline" }
end

function B.choose(g, i: number, state_bot: any?)
	local p = g.players[i]
	local memo = state_bot or {}
	if g.phase == "setup_hamlet" then
		return { a = "hamlet", id = best(g, R.hamlet_spots(g, i), function(v) return B.corner_value(g, v) + R.roll(g, 0, 1) end) }
	elseif g.phase == "setup_road" then
		return { a = "road", id = best(g, R.road_spots(g, i), function(e) return road_value(g, i, e) end) }
	elseif g.phase == "roll" then
		return { a = "roll" }
	elseif g.phase == "storm" then
		return { a = "storm", id = best(g, R.storm_spots(g), function(tid)
			local t = g.tiles[tid]
			local value = 0
			for _, vid in t.verts do
				local owner = g.verts[vid].owner
				if owner == i then
					value -= 10
				elseif owner ~= 0 then
					value += R.pips(t.num) + R.cards(g.players[owner]) / 4 + R.vp(g, g.players[owner]) / 2
				end
			end
			return value
		end) }
	elseif g.phase ~= "build" then
		return nil
	end
	-- Wait for an answer to our own offer.
	if g.offer then
		if g.offer.from == i then return { a = "cancel" } end
		return nil
	end
	local function can(kind: string): boolean
		return R.can_afford(p, kind) and p.built[kind] < R.LIMIT[kind]
	end
	local towns = R.town_spots(g, i)
	local hamlets = R.hamlet_spots(g, i)
	if can("town") and #towns > 0 then
		return { a = "town", id = best(g, towns, function(v) return B.corner_value(g, v) end) }
	end
	if can("hamlet") and #hamlets > 0 then
		return { a = "hamlet", id = best(g, hamlets, function(v) return B.corner_value(g, v) end) }
	end
	if can("festival") and R.vp(g, p) >= R.GOAL - 2 then return { a = "festival" } end
	local want = goal(g, i)
	-- A road toward the Long Road when it is close.
	if can("road") and want ~= "road" and g.long_road ~= i and p.road_len >= R.LONG_ROAD - 1 and p.road_len >= g.long_road_len then
		local roads = R.road_spots(g, i)
		if #roads > 0 then return { a = "road", id = best(g, roads, function(e) return road_value(g, i, e) end) } end
	end
	local swap = bank_trade(g, i, want)
	if swap then return swap end
	if memo.offered ~= g.round * 10 + g.turn then
		local offer = table_offer(g, i, want)
		if offer then
			memo.offered = g.round * 10 + g.turn
			return offer
		end
	end
	if want == "road" and can("road") then
		local roads = R.road_spots(g, i)
		if #roads > 0 then return { a = "road", id = best(g, roads, function(e) return road_value(g, i, e) end) } end
	end
	if can("festival") then return { a = "festival" } end
	return { a = "end" }
end

return B
