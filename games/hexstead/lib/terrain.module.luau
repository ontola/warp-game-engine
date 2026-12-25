--!strict
-- The island's ground as a function of world position: height and how much
-- of each field's ground a point shows. One hex of the board is HEX metres
-- from centre to corner; board units (rules.lua x, y) times HEX are world
-- x, z. Every field meets its neighbours at the same base height, so roads
-- and hamlets on the borders stand on level ground; what makes a field
-- itself (hills, a pit, a peak, a lake) rises or sinks only inside it.
local Terrain = {}

Terrain.HEX = 24
Terrain.BASE = 3.0
-- The lake's water stands this far below the fields.
Terrain.LAKE_DROP = 1.1
-- Height of the sand where the dice land.
Terrain.SPIT = 0.9
local HEX = Terrain.HEX
local SQRT3 = math.sqrt(3)
local INNER = HEX * SQRT3 / 2

-- ------------------------------------------------------------ noise

-- a * b mod 2^32 without losing bits to doubles.
local function mul32(a: number, b: number): number
	a = a % 4294967296
	local hi, lo = a // 65536, a % 65536
	return ((hi * b) % 65536 * 65536 + lo * b) % 4294967296
end

local function hash2(ix: number, iz: number, seed: number): number
	local h = bit32.bxor(mul32(ix, 374761393), mul32(iz, 668265263), mul32(seed, 2246822519))
	h = mul32(bit32.bxor(h, bit32.rshift(h, 13)), 1274126177)
	h = bit32.bxor(h, bit32.rshift(h, 16))
	return (h % 65536) / 65535
end

local function smooth(t: number): number return t * t * (3 - 2 * t) end

function Terrain.noise(x: number, z: number, seed: number): number
	local ix, iz = math.floor(x), math.floor(z)
	local fx, fz = smooth(x - ix), smooth(z - iz)
	local a = hash2(ix, iz, seed)
	local b = hash2(ix + 1, iz, seed)
	local c = hash2(ix, iz + 1, seed)
	local d = hash2(ix + 1, iz + 1, seed)
	return (a + (b - a) * fx) + ((c + (d - c) * fx) - (a + (b - a) * fx)) * fz
end
local noise = Terrain.noise

local function fbm(x: number, z: number, seed: number, octaves: number): number
	local sum, amp, norm = 0, 1, 0
	for o = 1, octaves do
		sum += noise(x, z, seed + o * 17) * amp
		norm += amp
		amp *= 0.5
		x, z = x * 2.03 + 3.1, z * 2.03 - 1.7
	end
	return sum / norm
end
Terrain.fbm = fbm

local function smoothstep(a: number, b: number, x: number): number
	local t = math.clamp((x - a) / (b - a), 0, 1)
	return t * t * (3 - 2 * t)
end
Terrain.smoothstep = smoothstep

-- ------------------------------------------------------------ hexes

-- The axial hex (q, r) holding world point (x, z).
function Terrain.cell(x: number, z: number): (number, number)
	local q = (SQRT3 / 3 * x - z / 3) / HEX
	local r = (2 / 3 * z) / HEX
	local s = -q - r
	local rq, rr, rs = math.round(q), math.round(r), math.round(s)
	local dq, dr, ds = math.abs(rq - q), math.abs(rr - r), math.abs(rs - s)
	if dq > dr and dq > ds then rq = -rr - rs elseif dr > ds then rr = -rq - rs end
	-- + 0 turns -0 into 0, so "q,r" keys match.
	return rq + 0, rr + 0
end

function Terrain.center(q: number, r: number): (number, number)
	return HEX * SQRT3 * (q + r / 2), HEX * 1.5 * r
end

-- Signed distance from a point to the pointy-top hex centred at (cx, cz):
-- negative inside, 0 on its border.
local function hex_sdf(x: number, z: number, cx: number, cz: number): number
	local dx, dz = math.abs(x - cx), math.abs(z - cz)
	return math.max(dx, dx * 0.5 + dz * 0.8660254) - INNER
end
Terrain.hex_sdf = hex_sdf

local NEIGH = { { 0, 0 }, { 1, 0 }, { 1, -1 }, { 0, -1 }, { -1, 0 }, { -1, 1 }, { 0, 1 } }

-- Material slots, in the order surface.wgsl unpacks them.
local SLOT = { wool = 1, timber = 2, clay = 3, grain = 4, ore = 5, track = 6 }
Terrain.SLOT = SLOT

-- An island for the terrain: tiles by "q,r", from the rules' tiles.
function Terrain.new(tiles, seed: number)
	local by, list = {}, {}
	for _, t in tiles do
		by[`{t.q},{t.r}`] = t
		local cx, cz = Terrain.center(t.q, t.r)
		table.insert(list, { cx = cx, cz = cz })
	end
	-- A flat spit of sand in front of the island's nearest field (towards
	-- +z, where the camera looks from): the dice land there.
	local spit, best = { x = 0, z = 0 }, -math.huge
	for _, t in list do
		local score = t.cz - math.abs(t.cx) * 0.6
		if score > best then best, spit = score, { x = t.cx, z = t.cz + HEX + 11 } end
	end
	return { by = by, tiles = list, seed = seed % 100000, spit = spit }
end

-- The field's own relief at a point `inner` metres inside its border.
local function relief(t, x: number, z: number, inner: number, seed: number): (number, number)
	local res = t.res
	local w = smoothstep(1.5, 0.55 * INNER, inner)
	if res == "wool" then
		local hills = fbm(x * 0.03, z * 0.03, seed + t.id, 3)
		return w * (hills - 0.25) * 6.0, 0
	elseif res == "timber" then
		return w * (fbm(x * 0.04, z * 0.04, seed + 40 + t.id, 3) - 0.3) * 4.0, 0
	elseif res == "grain" then
		return w * (noise(x * 0.02, z * 0.02, seed + 80 + t.id) - 0.5) * 1.2, 0
	elseif res == "clay" then
		-- A worked pit in terraces, with spoil heaped at its rim.
		local pit = smoothstep(0.25 * INNER, 0.75 * INNER, inner + (noise(x * 0.08, z * 0.08, seed + 9) - 0.5) * 5)
		local depth = pit * 2.4
		local steps = math.floor(depth / 0.8) * 0.8 + smoothstep(0.7, 1, (depth / 0.8) % 1) * 0.8
		local rim = smoothstep(0.1 * INNER, 0.3 * INNER, inner) * (1 - pit) * 1.6
		return rim - steps, 0
	elseif res == "ore" then
		-- A massif: a main summit off centre, sharp spurs with gullies
		-- between them running down to the fields, crags on the way.
		local m = smoothstep(0.02 * INNER, INNER * 0.95, inner)
		local cx, cz = Terrain.center(t.q, t.r)
		local wx = x - cx + (noise(x * 0.06, z * 0.06, seed + 130) - 0.5) * 11
		local wz = z - cz + (noise(x * 0.06, z * 0.06, seed + 131) - 0.5) * 11
		-- Spurs: a triangle wave round the summit, five to seven of them,
		-- that wanders on the way down.
		local spurs = 5 + (seed + t.id) % 3
		local turn = math.atan2(wz, wx) / (2 * math.pi) * spurs + noise(x * 0.05, z * 0.05, seed + 132 + t.id) * 1.6 + t.id * 0.37
		local spur = 1 - math.abs((turn % 1) * 2 - 1)
		local crag = 0
		local amp, f = 1, 0.085
		for o = 1, 3 do
			crag += (1 - math.abs(noise(x * f, z * f, seed + 120 + o * 7 + t.id) * 2 - 1)) ^ 2 * amp
			amp *= 0.5
			f *= 2.1
		end
		crag /= 1.75
		local flank = m * (1 - m) * 4
		local h = 25 * m ^ 1.5 + 11 * flank * (spur - 0.42) + 9 * m * (crag - 0.4)
		h = math.max(h, 0)
		local rock = smoothstep(0.05, 0.3, m) * (0.55 + 0.6 * spur)
		return h, math.clamp(rock * 1.3, 0, 1)
	elseif res == "" then
		-- The lake.
		local bowl = smoothstep(0.12 * INNER, 0.62 * INNER, inner + (noise(x * 0.07, z * 0.07, seed + 200) - 0.5) * 6)
		return -bowl * 4.5 + w * 0.6, 0
	end
	return 0, 0
end

-- Height (metres above the sea) and ground weights at world (x, z):
-- returns height, then six weights (pasture, forest, clay, wheat, rock, track).
function Terrain.sample(isl, x: number, z: number): (number, number, number, number, number, number, number)
	local seed = isl.seed
	local cq, cr = Terrain.cell(x, z)
	local base = Terrain.BASE + (noise(x * 0.015, z * 0.015, seed + 3) - 0.5) * 1.0
	local w1, w2, w3, w4, w5 = 0, 0, 0, 0, 0
	local total = 0
	local coast = math.huge
	local own = isl.by[`{cq},{cr}`]
	for _, d in NEIGH do
		local t = isl.by[`{cq + d[1]},{cr + d[2]}`]
		if t then
			local tx, tz = Terrain.center(t.q, t.r)
			local sdf = hex_sdf(x, z, tx, tz)
			if sdf < coast then coast = sdf end
			-- Fields meet in a narrow seam, so the borders stay readable.
			local wt = smoothstep(0.9, -0.9, sdf)
			if wt > 0 then
				total += wt
				local res = t.res
				if res == "wool" or res == "" then w1 += wt
				elseif res == "timber" then w2 += wt
				elseif res == "clay" then w3 += wt
				elseif res == "grain" then w4 += wt
				elseif res == "ore" then w1 += wt end
			end
		end
	end
	local h = base
	if own then
		local tx, tz = Terrain.center(own.q, own.r)
		local inner = -hex_sdf(x, z, tx, tz)
		local rh, rock = relief(own, x, z, inner, seed)
		h += rh
		if rock > 0 then
			w5 += rock * math.max(total, 0.01)
			w1 = math.max(0, w1 - rock * total)
		end
	else
		-- The sea around the island: a beach, then a shelf, then the deep.
		local wobble = (noise(x * 0.04, z * 0.04, seed + 7) - 0.5) * 12 + (noise(x * 0.13, z * 0.13, seed + 8) - 0.5) * 3
		local d = coast + wobble
		-- The shelf follows a rounded outline of the whole island (a soft
		-- minimum over every field), not the zigzag of the hexes.
		local far = 0
		for _, t in isl.tiles do
			local dx, dz = x - t.cx, z - t.cz
			far += math.exp(-(math.sqrt(dx * dx + dz * dz) - 22.5) / 14)
		end
		local round = 10 - 14 * math.log(math.max(far, 1e-30)) + wobble
		h = base * (1 - smoothstep(0, 13, d)) - 2.5 * smoothstep(9, 30, round) - 10 * smoothstep(25, 95, round)
		local sx, sz = x - isl.spit.x, z - isl.spit.z
		h += (Terrain.SPIT - h) * (1 - smoothstep(8, 16, math.sqrt(sx * sx * 0.45 + sz * sz) + wobble * 0.55)) * smoothstep(0, 6, coast)
		-- The coast carries on the look of the field it borders until the
		-- sand takes over, so the island's edge has no seam.
		if total < 0.01 then
			local best, near = math.huge, nil
			for _, d in NEIGH do
				local t = isl.by[`{cq + d[1]},{cr + d[2]}`]
				if t then
					local tx, tz = Terrain.center(t.q, t.r)
					local sdf = hex_sdf(x, z, tx, tz)
					if sdf < best then best, near = sdf, t end
				end
			end
			local res = if near then near.res else "wool"
			if res == "timber" then w2 = 1 elseif res == "clay" then w3 = 1 elseif res == "grain" then w4 = 1 else w1 = 1 end
			total = 1
		end
		-- Just past the border still counts as the board: the coastal verge.
		if coast < 3 then return h, w1 / total, w2 / total, w3 / total, w4 / total, w5 / total, 1 end
	end
	if total <= 0 then total = 1 end
	-- The last slot says whether this is one of the board's fields (1) or
	-- the coast and sea around it (0): borders and beaches go by it.
	return h, w1 / total, w2 / total, w3 / total, w4 / total, w5 / total, if own then 1 else 0
end

-- Height only, where the board's pieces and props stand.
function Terrain.height(isl, x: number, z: number): number
	local h = Terrain.sample(isl, x, z)
	return h
end

-- Is (x, z) on one of the island's fields (not the sea or the coast)?
function Terrain.on_island(isl, x: number, z: number): boolean
	local q, r = Terrain.cell(x, z)
	return isl.by[`{q},{r}`] ~= nil
end

-- How far a point is inside its own field (metres), or a negative number
-- outside the island.
function Terrain.inside(isl, x: number, z: number)
	local q, r = Terrain.cell(x, z)
	local t = isl.by[`{q},{r}`]
	if not t then return -1, nil end
	local tx, tz = Terrain.center(q, r)
	return -hex_sdf(x, z, tx, tz), t
end

Terrain.INNER = INNER
return Terrain
