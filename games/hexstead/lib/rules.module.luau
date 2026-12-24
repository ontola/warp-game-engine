--!strict
-- Hexstead's rules: a new island of hex fields every game, dice that make
-- the fields produce, and roads, hamlets, towns and festivals to buy with
-- what they produce. Ported from the Godot game (github.com/joepio/hexstead,
-- src/rules.gd at 86b0b4b) and then changed where play was unclear:
--
-- * Trading with each other: on your turn you may offer cards to the table;
--   the first player who accepts swaps with you (phones, bots answer too).
-- * The Long Road: the first to build an unbroken road of five or more
--   sides holds it for 2 points, until someone builds a longer one.
-- * Harbours on the coast: a hamlet on a harbour corner trades its goods
--   with the bank at 2 for 1 (or any goods at 3 for 1 at a general harbour).
-- * A storm (a 7) can no longer be parked on the lake again, and the victim
--   is the neighbour with the most cards (the roller picks on ties).
--
-- A game is plain data (it lives in `state` and shows in the state JSON);
-- these functions change it. Ids and seat numbers are 1-based:
-- g.tiles[id], g.verts[id], g.edges[id], g.players[i].

local R = {}

R.RESOURCES = { "timber", "clay", "wool", "grain", "ore" }
R.LABEL = { timber = "Timber", clay = "Clay", wool = "Wool", grain = "Grain", ore = "Ore" }
R.FIELD = { timber = "Forest", clay = "Clay pit", wool = "Pasture", grain = "Farm", ore = "Mountain" }
R.COST = {
	road = { timber = 1, clay = 1 },
	hamlet = { timber = 1, clay = 1, wool = 1, grain = 1 },
	town = { grain = 2, ore = 3 },
	festival = { wool = 1, grain = 1, ore = 1 },
}
R.LIMIT = { road = 15, hamlet = 5, town = 4, festival = 2 }
R.GOAL = 10
-- The longest unbroken road needs this many sides to count.
R.LONG_ROAD = 5
-- A storm makes anyone holding more than this lose half their hand.
R.HAND_LIMIT = 9
R.COLORS = { "#e8553e", "#3d8fe0", "#f2c230", "#8a5cd6", "#3fbf7f", "#f08acb" }

local DIRS = { { 1, 0 }, { 1, -1 }, { 0, -1 }, { -1, 0 }, { -1, 1 }, { 0, 1 } }
R.DIRS = DIRS
local FIELDS = { "timber", "timber", "timber", "timber", "clay", "clay", "clay", "wool", "wool",
	"wool", "wool", "grain", "grain", "grain", "grain", "ore", "ore", "ore" }
local NUMBERS = { 2, 3, 3, 4, 4, 5, 5, 6, 6, 8, 8, 9, 9, 10, 10, 11, 11, 12 }
local SQRT3 = math.sqrt(3)

-- ------------------------------------------------------------ helpers

-- A small seeded generator (xorshift32) so a game replays exactly.
local function roll(g, lo: number, hi: number): number
	local x = g.rng
	x = bit32.bxor(x, bit32.lshift(x, 13))
	x = bit32.bxor(x, bit32.rshift(x, 17))
	x = bit32.bxor(x, bit32.lshift(x, 5))
	g.rng = x
	return lo + x % (hi - lo + 1)
end
R.roll = roll

local function contains(list, v): boolean
	for _, x in list do
		if x == v then return true end
	end
	return false
end
R.contains = contains

local function shuffle(g, list)
	local out = table.clone(list)
	for i = #out, 2, -1 do
		local j = roll(g, 1, i)
		out[i], out[j] = out[j], out[i]
	end
	return out
end

-- How many of 36 rolls hit each number.
function R.pips(n: number): number
	return if n == 0 then 0 else 6 - math.abs(7 - n)
end

local function hex_distance(aq: number, ar: number, bq: number, br: number): number
	local dq, dr = aq - bq, ar - br
	return math.max(math.abs(dq), math.abs(dr), math.abs(dq + dr))
end
R.hex_distance = hex_distance

-- Board units (a hex has radius 1) of hex (q, r)'s centre.
function R.center(q: number, r: number): (number, number)
	return SQRT3 * (q + r / 2), 1.5 * r
end

-- ------------------------------------------------------------ the island

-- Grow a random connected island of 19 hexes. Every game gets a new
-- coastline, so no two boards play alike.
local function island(g)
	local cells = {}
	local seen = { ["0,0"] = true }
	local frontier = {}
	local function add(q: number, r: number)
		table.insert(cells, { q, r })
		for _, d in DIRS do
			local nq, nr = q + d[1], r + d[2]
			local k = `{nq},{nr}`
			-- Keep the island compact enough to read from the couch.
			if not seen[k] and hex_distance(nq, nr, 0, 0) <= 3 then
				seen[k] = true
				table.insert(frontier, { nq, nr })
			end
		end
	end
	add(0, 0)
	while #cells < 19 do
		-- Prefer cells with more land around them, so the island stays solid.
		local best, best_score = 1, -1
		for i, f in frontier do
			local around = 0
			for _, c in cells do
				if hex_distance(c[1], c[2], f[1], f[2]) == 1 then around += 1 end
			end
			local score = around * 10 + roll(g, 0, 14)
			if score > best_score then best, best_score = i, score end
		end
		local c = table.remove(frontier, best) :: any
		add(c[1], c[2])
	end
	return cells
end

-- Harbours: sides on the coast (an island hex next to the sea), spread
-- around the island. Five favour one good each, four take any at 3 for 1.
local function harbours(g)
	local coast = {}
	for _, e in g.edges do
		if #e.tiles == 1 then table.insert(coast, e) end
	end
	-- Walk the coast in angle order so harbours spread evenly.
	table.sort(coast, function(a, b)
		local va, vb = g.verts[a.a], g.verts[b.a]
		local ma = math.atan2((va.y + g.verts[a.b].y) / 2, (va.x + g.verts[a.b].x) / 2)
		local mb = math.atan2((vb.y + g.verts[b.b].y) / 2, (vb.x + g.verts[b.b].x) / 2)
		if ma == mb then return a.id < b.id end
		return ma < mb
	end)
	local kinds = shuffle(g, { "timber", "clay", "wool", "grain", "ore", "any", "any", "any", "any" })
	local n = #kinds
	local step = #coast / n
	local offset = roll(g, 0, math.max(0, math.floor(step) - 1))
	g.harbours = {}
	for i = 1, n do
		local e = coast[(math.floor((i - 1) * step) + offset) % #coast + 1]
		if e and not e.harbour then
			e.harbour = kinds[i]
			g.verts[e.a].harbour = kinds[i]
			g.verts[e.b].harbour = kinds[i]
			table.insert(g.harbours, { edge = e.id, kind = kinds[i] })
		end
	end
end

-- Build the board: tiles, the corners where hamlets go (vertices) and the
-- sides where roads go (edges).
local function board(g)
	local cells = island(g)
	local lake = roll(g, 1, #cells)
	local fields = shuffle(g, FIELDS)
	local placed = {}
	-- 6s and 8s never touch, so no corner is a jackpot; two of the same
	-- number never touch either.
	for _try = 1, 300 do
		local numbers = shuffle(g, NUMBERS)
		placed = {}
		local k = 1
		for i = 1, #cells do
			if i ~= lake then
				placed[i] = numbers[k]
				k += 1
			end
		end
		local ok = true
		for i = 1, #cells do
			for j = i + 1, #cells do
				if placed[i] and placed[j] and hex_distance(cells[i][1], cells[i][2], cells[j][1], cells[j][2]) == 1 then
					if (R.pips(placed[i]) == 5 and R.pips(placed[j]) == 5) or placed[i] == placed[j] then ok = false end
				end
			end
		end
		if ok then break end
	end
	g.tiles, g.verts, g.edges = {}, {}, {}
	local k = 1
	for i, c in cells do
		local x, y = R.center(c[1], c[2])
		local tile = { id = i, q = c[1], r = c[2], x = x, y = y, verts = {}, res = "", num = 0 }
		if i ~= lake then
			tile.res = fields[k]
			tile.num = placed[i]
			k += 1
		end
		table.insert(g.tiles, tile)
	end
	local vert_at = {}
	local edge_at = {}
	for _, tile in g.tiles do
		local ring = {}
		for c = 0, 5 do
			local a = math.rad(60 * c - 30)
			local x = tile.x + math.cos(a)
			local y = tile.y + math.sin(a)
			local key = `{math.round(x * 100)},{math.round(y * 100)}`
			local v = vert_at[key]
			if not v then
				v = { id = #g.verts + 1, x = x, y = y, tiles = {}, adj = {}, edges = {}, owner = 0, kind = "" }
				table.insert(g.verts, v)
				vert_at[key] = v
			end
			table.insert(ring, v)
			table.insert(tile.verts, v.id)
			table.insert(v.tiles, tile.id)
		end
		for c = 1, 6 do
			local a = ring[c]
			local b = ring[c % 6 + 1]
			local lo, hi = math.min(a.id, b.id), math.max(a.id, b.id)
			local key = `{lo}-{hi}`
			local e = edge_at[key]
			if not e then
				e = { id = #g.edges + 1, a = lo, b = hi, owner = 0, tiles = {} }
				table.insert(g.edges, e)
				edge_at[key] = e
				table.insert(a.adj, b.id)
				table.insert(b.adj, a.id)
				table.insert(a.edges, e.id)
				table.insert(b.edges, e.id)
			end
			table.insert(e.tiles, tile.id)
		end
	end
	g.lake = lake
	g.storm = lake
	harbours(g)
end

-- A new game for these players ({id, name, color, bot}), in seat order.
function R.create(roster, seed: number)
	local g: any = { rng = math.max(1, math.floor(seed) % 2147483646 + 1), players = {}, setup = {}, setup_step = 1,
		turn = 1, phase = "setup_hamlet", round = 1, market = "timber", dice = {}, last_hamlet = 0, winner = 0,
		messages = {}, events = 0, last_event = {}, offer = false, long_road = 0, long_road_len = 0, seed = seed }
	for _ = 1, 8 do roll(g, 0, 1) end
	board(g)
	for i, p in roster do
		local hand = {}
		for _, res in R.RESOURCES do hand[res] = 0 end
		table.insert(g.players, {
			index = i, id = p.id, name = p.name or `Player {i}`, color = p.color or R.COLORS[(i - 1) % #R.COLORS + 1],
			bot = p.bot == true, hand = hand, built = { road = 0, hamlet = 0, town = 0, festival = 0 }, road_len = 0,
		})
	end
	-- Setup: everyone places a hamlet and a road, then again in reverse.
	for i = 1, #g.players do table.insert(g.setup, i) end
	for i = #g.players, 1, -1 do table.insert(g.setup, i) end
	g.turn = g.setup[1]
	g.market = R.RESOURCES[roll(g, 1, #R.RESOURCES)]
	R.say(g, "A new island rises. Place your first hamlets.")
	return g
end

function R.say(g, text: string)
	table.insert(g.messages, 1, text)
	while #g.messages > 6 do table.remove(g.messages) end
	g.events += 1
end

-- ------------------------------------------------------------ scoring

function R.vp(g, p): number
	return p.built.hamlet + 2 * p.built.town + p.built.festival + (if g.long_road == p.index then 2 else 0)
end

function R.cards(p): number
	local n = 0
	for _, res in R.RESOURCES do n += p.hand[res] end
	return n
end

function R.can_afford(p, kind: string): boolean
	for res, n in R.COST[kind] do
		if p.hand[res] < n then return false end
	end
	return true
end

local function pay(p, kind: string)
	for res, n in R.COST[kind] do p.hand[res] -= n end
end

-- The longest unbroken road of player i: sides walked once each, never
-- through a corner someone else has built on.
function R.road_length(g, i: number): number
	local best = 0
	local used = {}
	local function walk(vid: number, length: number)
		if length > best then best = length end
		local v = g.verts[vid]
		if length > 0 and v.owner ~= 0 and v.owner ~= i then return end
		for _, eid in v.edges do
			local e = g.edges[eid]
			if e.owner == i and not used[eid] then
				used[eid] = true
				walk(if e.a == vid then e.b else e.a, length + 1)
				used[eid] = nil
			end
		end
	end
	for _, e in g.edges do
		if e.owner == i then
			walk(e.a, 0)
			walk(e.b, 0)
		end
	end
	return best
end

-- Recount every road and hand the Long Road to whoever now holds it. The
-- holder keeps it on a tie; if it is broken, the longest qualifying road
-- takes it (nobody, when two tie for it).
local function update_long_road(g)
	local best, who, tie = 0, 0, false
	for _, p in g.players do
		p.road_len = R.road_length(g, p.index)
		if p.road_len > best then best, who, tie = p.road_len, p.index, false
		elseif p.road_len == best and best > 0 then tie = true end
	end
	local holder = g.long_road
	if holder ~= 0 and g.players[holder].road_len >= R.LONG_ROAD and g.players[holder].road_len >= best then
		g.long_road_len = g.players[holder].road_len
		return
	end
	local before = holder
	if best >= R.LONG_ROAD and not tie then
		g.long_road, g.long_road_len = who, best
	else
		g.long_road, g.long_road_len = 0, 0
	end
	if g.long_road ~= before then
		if g.long_road ~= 0 then
			R.say(g, `{g.players[g.long_road].name} has the Long Road ({best} sides).`)
		else
			R.say(g, "Nobody holds the Long Road now.")
		end
		g.road_change = { from = before, to = g.long_road }
	end
end

-- ------------------------------------------------------------ where things go

local function free_corner(g, v): boolean
	if v.owner ~= 0 then return false end
	for _, other in v.adj do
		if g.verts[other].owner ~= 0 then return false end
	end
	return true
end

-- Corners where player i may put a hamlet now.
function R.hamlet_spots(g, i: number)
	local out = {}
	for _, v in g.verts do
		if free_corner(g, v) then
			local reached = g.phase == "setup_hamlet"
			if not reached then
				for _, e in v.edges do
					if g.edges[e].owner == i then reached = true end
				end
			end
			if reached then table.insert(out, v.id) end
		end
	end
	return out
end

-- Sides where player i may put a road now.
function R.road_spots(g, i: number)
	local out = {}
	for _, e in g.edges do
		if e.owner ~= 0 then continue end
		local ok = false
		if g.phase == "setup_road" then
			ok = e.a == g.last_hamlet or e.b == g.last_hamlet
		else
			for _, end_id in { e.a, e.b } do
				local v = g.verts[end_id]
				if v.owner == i then
					ok = true
				elseif v.owner == 0 then
					for _, other in v.edges do
						if other ~= e.id and g.edges[other].owner == i then ok = true end
					end
				end
			end
		end
		if ok then table.insert(out, e.id) end
	end
	return out
end

function R.town_spots(g, i: number)
	local out = {}
	for _, v in g.verts do
		if v.owner == i and v.kind == "hamlet" then table.insert(out, v.id) end
	end
	return out
end

-- Fields the storm may move to: any field with goods, but not where it is.
function R.storm_spots(g)
	local out = {}
	for _, t in g.tiles do
		if t.id ~= g.storm and t.res ~= "" then table.insert(out, t.id) end
	end
	return out
end

-- Cards of `res` the bank wants from player i for one card of their choice:
-- 2 for the market's good of the round, else the best harbour they built
-- on, else 4.
function R.rate(g, i: number, res: string): number
	if res == g.market then return 2 end
	local best = 4
	for _, v in g.verts do
		if v.owner == i and v.harbour then
			if v.harbour == res then best = math.min(best, 2) elseif v.harbour == "any" then best = math.min(best, 3) end
		end
	end
	return best
end

-- ------------------------------------------------------------ turns

local function check_win(g, i: number)
	local p = g.players[i]
	if R.vp(g, p) >= R.GOAL and g.phase ~= "over" then
		g.winner = i
		g.phase = "over"
		g.offer = false
		g.last_event = { kind = "win", player = i }
		R.say(g, `{p.name} wins with {R.vp(g, p)} points!`)
	end
end

local function next_setup(g)
	g.setup_step += 1
	if g.setup_step > #g.setup then
		g.turn = 1
		g.phase = "roll"
		R.say(g, `{g.players[1].name} rolls first.`)
	else
		g.turn = g.setup[g.setup_step]
		g.phase = "setup_hamlet"
	end
end

-- Pays out a roll. Returns {{tile, player, count, vert}, ...} so the TV can
-- fly goods from each field to whoever it pays.
local function produce(g, sum: number)
	local got = {}
	for _, t in g.tiles do
		if t.num == sum and t.id ~= g.storm then
			for _, vid in t.verts do
				local v = g.verts[vid]
				if v.owner ~= 0 then
					local n = if v.kind == "town" then 2 else 1
					g.players[v.owner].hand[t.res] += n
					table.insert(got, { tile = t.id, player = v.owner, count = n, vert = vid, res = t.res })
				end
			end
		end
	end
	return got
end

local function lose_random(g, p, n: number)
	local lost = {}
	for _ = 1, n do
		local pool = {}
		for _, res in R.RESOURCES do
			for _ = 1, p.hand[res] do table.insert(pool, res) end
		end
		if #pool == 0 then break end
		local res = pool[roll(g, 1, #pool)]
		p.hand[res] -= 1
		table.insert(lost, res)
	end
	return lost
end

local function valid_bundle(b): boolean
	if type(b) ~= "table" then return false end
	local n = 0
	for res, c in b do
		if not R.LABEL[res] or type(c) ~= "number" or c < 0 or c ~= math.floor(c) or c > 19 then return false end
		n += c
	end
	return n > 0
end

local function has_bundle(p, b): boolean
	for res, c in b do
		if p.hand[res] < c then return false end
	end
	return true
end

local function bundle_text(b): string
	local parts = {}
	for _, res in R.RESOURCES do
		local c = b[res] or 0
		if c > 0 then table.insert(parts, `{c} {R.LABEL[res]}`) end
	end
	return table.concat(parts, ", ")
end
R.bundle_text = bundle_text

-- Apply one action by player i. Returns "" when it worked, else why not.
-- Actions: {a="hamlet", id=vertex}, {a="road", id=edge}, {a="town", id=vertex},
-- {a="festival"}, {a="roll"}, {a="storm", id=tile}, {a="bank", give=res, get=res},
-- {a="offer", give={res=n}, get={res=n}} (to the table), {a="cancel"} (the offer),
-- {a="accept"} and {a="decline"} (someone else's offer), {a="end"}.
function R.act(g, i: number, action): string
	if g.phase == "over" then return "The game is over." end
	local a = tostring(action.a or "")
	local id = tonumber(action.id) or 0
	-- Answers to an open offer come from the other players.
	if a == "accept" or a == "decline" then
		local o = g.offer
		if not o then return "There is no offer on the table." end
		if i == o.from then return "That is your own offer." end
		if action.n and tonumber(action.n) ~= o.n then return "That offer is gone." end
		if a == "decline" then
			if not contains(o.declined, i) then table.insert(o.declined, i) end
			g.events += 1
			if #o.declined >= #g.players - 1 then
				g.offer = false
				g.last_event = { kind = "offer_off", player = o.from }
				R.say(g, `Nobody took {g.players[o.from].name}'s offer.`)
			end
			return ""
		end
		local p, q = g.players[o.from], g.players[i]
		if not has_bundle(p, o.give) then
			g.offer = false
			g.events += 1
			return "The offer is no longer there."
		end
		if not has_bundle(q, o.get) then return "You don't have those cards." end
		for res, c in o.give do p.hand[res] -= c; q.hand[res] += c end
		for res, c in o.get do q.hand[res] -= c; p.hand[res] += c end
		g.offer = false
		g.last_event = { kind = "trade", player = o.from, with = i, give = o.give, get = o.get }
		R.say(g, `{p.name} and {q.name} traded.`)
		return ""
	end
	if i ~= g.turn then return "Wait for your turn." end
	local p = g.players[i]
	if g.phase == "setup_hamlet" then
		if a ~= "hamlet" or not contains(R.hamlet_spots(g, i), id) then return "Pick a free corner for your hamlet." end
		local v = g.verts[id]
		v.owner = i
		v.kind = "hamlet"
		p.built.hamlet += 1
		g.last_hamlet = id
		g.phase = "setup_road"
		local gift = {}
		-- The second hamlet starts you off with what it touches.
		if g.setup_step > #g.players then
			for _, tid in v.tiles do
				local t = g.tiles[tid]
				if t.res ~= "" then
					p.hand[t.res] += 1
					table.insert(gift, { tile = tid, res = t.res })
				end
			end
		end
		g.last_event = { kind = "hamlet", player = i, id = id, gift = gift }
		R.say(g, `{p.name} founded a hamlet.`)
		return ""
	elseif g.phase == "setup_road" then
		if a ~= "road" or not contains(R.road_spots(g, i), id) then return "Pick a side next to your new hamlet." end
		g.edges[id].owner = i
		p.built.road += 1
		g.last_event = { kind = "road", player = i, id = id }
		update_long_road(g)
		next_setup(g)
		g.events += 1
		return ""
	elseif g.phase == "roll" then
		if a ~= "roll" then return "Roll the dice first." end
		g.dice = { roll(g, 1, 6), roll(g, 1, 6) }
		local sum = g.dice[1] + g.dice[2]
		if sum == 7 then
			local losses = {}
			for _, other in g.players do
				local n = R.cards(other)
				if n > R.HAND_LIMIT then
					table.insert(losses, { player = other.index, lost = lose_random(g, other, n // 2) })
					R.say(g, `{other.name} lost {n // 2} cards to the storm.`)
				end
			end
			g.phase = "storm"
			g.last_event = { kind = "roll", player = i, dice = g.dice, sum = sum, got = {}, losses = losses }
			R.say(g, `{p.name} rolled 7. A storm is coming!`)
		else
			local got = produce(g, sum)
			g.last_event = { kind = "roll", player = i, dice = g.dice, sum = sum, got = got }
			R.say(g, `{p.name} rolled {sum}{if #got > 0 then "." else ". Nothing grows."}`)
			g.phase = "build"
		end
		return ""
	elseif g.phase == "storm" then
		if a ~= "storm" or not contains(R.storm_spots(g), id) then return "Move the storm to another field." end
		g.storm = id
		local victims = {}
		for _, vid in g.tiles[id].verts do
			local owner = g.verts[vid].owner
			if owner ~= 0 and owner ~= i and R.cards(g.players[owner]) > 0 and not contains(victims, owner) then
				table.insert(victims, owner)
			end
		end
		-- The neighbour with the most cards loses one; ties at random.
		local most, pick = 0, {}
		for _, o in victims do
			local n = R.cards(g.players[o])
			if n > most then most, pick = n, { o } elseif n == most then table.insert(pick, o) end
		end
		local taken, victim = "", 0
		if #pick > 0 then
			victim = pick[roll(g, 1, #pick)]
			local lost = lose_random(g, g.players[victim], 1)
			if #lost > 0 then
				taken = lost[1]
				p.hand[taken] += 1
			end
			R.say(g, `{p.name} took a card from {g.players[victim].name}.`)
		else
			R.say(g, "The storm settles over an empty field.")
		end
		g.last_event = { kind = "storm", player = i, id = id, victim = victim, res = taken }
		g.phase = "build"
		return ""
	end
	-- Build phase.
	if a == "road" or a == "hamlet" or a == "town" then
		if not R.can_afford(p, a) then return "You need more cards for that." end
		if p.built[a] >= R.LIMIT[a] then return `You have no {a}s left.` end
		local spots = if a == "road" then R.road_spots(g, i) elseif a == "hamlet" then R.hamlet_spots(g, i) else R.town_spots(g, i)
		if not contains(spots, id) then return "You can't build there." end
		pay(p, a)
		if a == "road" then
			g.edges[id].owner = i
		else
			local v = g.verts[id]
			v.owner = i
			v.kind = a
			if a == "town" then p.built.hamlet -= 1 end
		end
		p.built[a] += 1
		g.offer = false
		g.last_event = { kind = a, player = i, id = id }
		R.say(g, `{p.name} built a {a}.`)
		-- A road can make the Long Road; a hamlet can break someone's.
		if a ~= "town" then update_long_road(g) end
		check_win(g, i)
		return ""
	elseif a == "festival" then
		if p.built.festival >= R.LIMIT.festival then return "You already held two festivals." end
		if not R.can_afford(p, "festival") then return "A festival takes wool, grain and ore." end
		pay(p, "festival")
		p.built.festival += 1
		g.offer = false
		g.last_event = { kind = "festival", player = i }
		R.say(g, `{p.name} threw a festival!`)
		check_win(g, i)
		return ""
	elseif a == "bank" then
		local give, get = tostring(action.give or ""), tostring(action.get or "")
		if not R.LABEL[give] or not R.LABEL[get] or give == get then return "Pick two different goods." end
		local r = R.rate(g, i, give)
		if p.hand[give] < r then return `The bank wants {r} {R.LABEL[give]}.` end
		p.hand[give] -= r
		p.hand[get] += 1
		g.offer = false
		g.last_event = { kind = "bank", player = i, give = give, get = get, rate = r }
		R.say(g, `{p.name} traded {r} {R.LABEL[give]} for {R.LABEL[get]}.`)
		return ""
	elseif a == "offer" then
		local give, get = action.give, action.get
		if not valid_bundle(give) or not valid_bundle(get) then return "Pick what you give and what you want." end
		for res in give do
			if (get[res] or 0) > 0 and give[res] > 0 then return "Give and want different goods." end
		end
		if not has_bundle(p, give) then return "You don't have those cards." end
		local clean_give, clean_get = {}, {}
		for res, c in give do if c > 0 then clean_give[res] = c end end
		for res, c in get do if c > 0 then clean_get[res] = c end end
		g.offers = (g.offers or 0) + 1
		g.offer = { from = i, give = clean_give, get = clean_get, declined = {}, n = g.offers }
		g.last_event = { kind = "offer", player = i, give = clean_give, get = clean_get }
		R.say(g, `{p.name} offers {bundle_text(clean_give)} for {bundle_text(clean_get)}.`)
		return ""
	elseif a == "cancel" then
		if g.offer then
			g.offer = false
			g.last_event = { kind = "offer_off", player = i }
			g.events += 1
		end
		return ""
	elseif a == "end" then
		g.offer = false
		g.turn = g.turn % #g.players + 1
		if g.turn == 1 then
			g.round += 1
			-- The market wants something new each round.
			local options = {}
			for _, res in R.RESOURCES do
				if res ~= g.market then table.insert(options, res) end
			end
			g.market = options[roll(g, 1, #options)]
			R.say(g, `Market day: the bank takes {R.LABEL[g.market]} at 2 for 1.`)
		end
		g.phase = "roll"
		g.dice = {}
		g.last_event = { kind = "end", player = i }
		g.events += 1
		return ""
	end
	return "Roll, build, trade or end your turn."
end

-- What player i may do now: {hamlet = {ids}, road = {ids}, town = {ids},
-- storm = {ids}, festival = bool}.
function R.legal(g, i: number)
	local p = g.players[i]
	local legal: any = {}
	if g.turn ~= i or g.phase == "over" then return legal end
	if g.phase == "setup_hamlet" then
		legal.hamlet = R.hamlet_spots(g, i)
	elseif g.phase == "setup_road" then
		legal.road = R.road_spots(g, i)
	elseif g.phase == "storm" then
		legal.storm = R.storm_spots(g)
	elseif g.phase == "build" then
		for _, kind in { "road", "hamlet", "town" } do
			if R.can_afford(p, kind) and p.built[kind] < R.LIMIT[kind] then
				local spots = if kind == "road" then R.road_spots(g, i) elseif kind == "hamlet" then R.hamlet_spots(g, i) else R.town_spots(g, i)
				if #spots > 0 then legal[kind] = spots end
			end
		end
		legal.festival = R.can_afford(p, "festival") and p.built.festival < R.LIMIT.festival
	end
	return legal
end

-- What player i sees on their phone: the board, everyone's scores and card
-- counts, and only their own hand.
function R.view(g, i: number)
	local p = g.players[i]
	local tiles = {}
	for _, t in g.tiles do
		local tv: any = { id = t.id, x = t.x, y = t.y }
		if t.res ~= "" then tv.res, tv.num = t.res, t.num end
		table.insert(tiles, tv)
	end
	local verts = {}
	for _, v in g.verts do
		local vv: any = { id = v.id, x = v.x, y = v.y }
		if v.owner ~= 0 then vv.owner, vv.kind = v.owner, v.kind end
		if v.harbour then vv.harbour = v.harbour end
		table.insert(verts, vv)
	end
	local edges = {}
	for _, e in g.edges do
		local a, b = g.verts[e.a], g.verts[e.b]
		local ev: any = { id = e.id, x1 = a.x, y1 = a.y, x2 = b.x, y2 = b.y }
		if e.owner ~= 0 then ev.owner = e.owner end
		if e.harbour then ev.harbour = e.harbour end
		table.insert(edges, ev)
	end
	local others = {}
	for _, o in g.players do
		table.insert(others, { name = o.name, color = o.color, vp = R.vp(g, o), cards = R.cards(o), road = o.road_len, bot = o.bot })
	end
	local rates = {}
	for _, res in R.RESOURCES do rates[res] = R.rate(g, i, res) end
	local offer: any = false
	if g.offer then
		local o = g.offer
		offer = { from = o.from, give = o.give, get = o.get, n = o.n, mine = o.from == i,
			can = o.from ~= i and has_bundle(p, o.get), declined = contains(o.declined, i) }
	end
	local out: any = {
		t = "view",
		you = { index = i, color = p.color, name = p.name, hand = p.hand, vp = R.vp(g, p), built = p.built, turn = g.turn == i },
		phase = g.phase, turn = g.turn, storm = g.storm, market = g.market, goal = R.GOAL, round = g.round,
		cost = R.COST, rates = rates, legal = R.legal(g, i), players = others, long_road = g.long_road,
		tiles = tiles, verts = verts, edges = edges, log = g.messages, offer = offer,
	}
	if #g.dice > 0 then out.dice = g.dice end
	if g.winner ~= 0 then out.winner = g.winner end
	return out
end

return R
