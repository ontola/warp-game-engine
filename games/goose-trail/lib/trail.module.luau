--!strict
-- The trail: 64 flagstones (0 is the gate, 63 the golden pavilion) in a
-- gravel path that spirals in over a round island in a mountain lake, with a
-- place at every special square: the bridge over its pond, the inn of the
-- golden goose, the well, the hedge maze, the gaol and the graveyard. The
-- models are made by tools/sculpt/isle.py, which holds the same spiral;
-- surface.wgsl draws stone, timber, tiles, gravel and water.
local R = require("lib/rules")
local face = require("kit/face")

local vec = vector.create
local sin, cos, pi, sqrt, clamp = math.sin, math.cos, math.pi, math.sqrt, math.clamp
local TAU = pi * 2

local M = {}

M.TOP = 0.17 -- top of a stone, where geese stand
M.WATER = -0.28
-- A low sun from the side: long shadows over the meadow.
M.SUN = vector.normalize(vec(-0.62, 0.50, 0.60))

-- Spiral from radius 12 inwards, the stones about 1.15 m apart.
local SPOTS: { vector } = {}
local DIRS: { vector } = {}
do
	local r0, r1 = 12.2, 1.6
	local turns = 2.35
	local thetaMax = turns * TAU
	-- Sample the spiral finely, then walk equal arc lengths.
	local pts = {}
	local n = 4000
	for i = 0, n do
		local th = i / n * thetaMax
		local r = r0 + (r1 - r0) * (th / thetaMax)
		table.insert(pts, vec(cos(th + 2.1) * r, 0, sin(th + 2.1) * r))
	end
	local len = 0
	local acc = { 0 }
	for i = 2, #pts do
		len += vector.magnitude(pts[i] - pts[i - 1])
		acc[i] = len
	end
	local j = 1
	for s = 0, R.LAST do
		local want = len * s / R.LAST
		while j < #pts and acc[j + 1] < want do j += 1 end
		local p = pts[j]
		SPOTS[s + 1] = vec(p.x, M.TOP, p.z)
	end
	for s = 0, R.LAST do
		local a = SPOTS[math.max(1, s)]
		local b = SPOTS[math.min(R.LAST + 1, s + 2)]
		DIRS[s + 1] = vector.normalize(b - a)
	end
end

function M.spot(square: number): vector
	return SPOTS[math.clamp(square, 0, R.LAST) + 1]
end
function M.dir(square: number): vector
	return DIRS[math.clamp(square, 0, R.LAST) + 1]
end
-- Out from the island centre at a square (where the camera likes to be).
function M.out(square: number): vector
	local p = M.spot(square)
	local o = vec(p.x, 0, p.z)
	if vector.magnitude(o) < 0.5 then return vec(0, 0, 1) end
	return vector.normalize(o)
end


local function flat(p: vector): vector return p * vec(1, 0, 1) end

-- Where a goose sits in the well, and where the skeleton rises.
M.WELL = flat(M.spot(31)) + M.out(31) * 1.45
M.MAZE = flat(M.spot(42)) + M.out(42) * 2.12
M.GRAVE = flat(M.spot(58)) + M.out(58) * 1.35 - M.out(58) * 0.12
M.PRISON = flat(M.spot(52))
local POND = flat(M.spot(9)) - M.out(9) * 2.35

-- The way over the bridge, w from 0 (stone 6) to 1 (stone 12).
function M.bridge(w: number): vector
	local a, b = M.spot(6), M.spot(12)
	local m = (POND + M.out(9) * 0.10) * 2 - flat(a + b) / 2
	local p = flat(a) * ((1 - w) * (1 - w)) + m * (2 * w * (1 - w)) + flat(b) * (w * w)
	return p + vec(0, M.TOP + 1.14 * sin(pi * clamp((w - 0.06) / 0.88, 0, 1)) ^ 1.25, 0)
end

local function put(name: string, pos: vector, yaw: number?, size: number?): number
	return world.spawn(name, { pos = pos, rot = vec(0, yaw or 0, 0), size = size or 1, solid = false, tag = "scenery" })
end

-- Metres to the nearest stone.
local function room(x: number, z: number): number
	local best = 1e9
	for s = 0, R.LAST do
		local q = M.spot(s)
		best = math.min(best, (q.x - x) ^ 2 + (q.z - z) ^ 2)
	end
	return sqrt(best)
end

-- A height for the woods on the far shore, as tools/sculpt/isle.py has it.
local function far_ground(r: number): number return math.min(6, -5 + (r - 50) * 0.62) end

local function woods(phone: boolean)
	local low = if phone then "-low" else ""
	-- Round the shore, behind the trail as the camera sees it.
	local k = 0
	for i = 1, (if phone then 16 else 26) do
		local a = i / (if phone then 16 else 26) * TAU + sin(i * 12.99) * 0.07
		local r = 14.15 + 0.35 * sin(i * 7.3)
		local x, z = cos(a) * r, sin(a) * r
		-- Leave the gate, its jetty and the inn their view of the lake.
		local gate = M.spot(0)
		local near = math.abs(((a - math.atan2(gate.z, gate.x) - 0.2 + pi) % TAU) - pi)
		if near > 0.42 then
			k += 1
			local kind = if k % 4 == 1 then "birch-a" elseif k % 4 == 3 then "broadleaf-a" else "spruce"
			local s = (if kind == "spruce" then 0.34 else 0.40) * (0.85 + 0.35 * math.abs(sin(i * 3.7)))
			local form = if kind == "spruce" then k % 4 else k % 6
			put(`assets/trees/{kind}{low}-{form}.gltf`, vec(x, -0.12, z), a * 5, s)
		end
	end
	-- The far shore.
	for i = 1, (if phone then 90 else 330) do
		local a = i * 2.399963
		local r = 57.5 + 24 * ((i * 0.7548777) % 1) ^ 1.3
		local s = 1.0 + 0.6 * math.abs(sin(i * 5.1))
		put(`assets/trees/spruce-low-{i % 4}.gltf`, vec(cos(a) * r, far_ground(r) - 0.6, sin(a) * r), a * 3, s)
	end
end

local function meadow()
	-- Grass over the flat of the island, cut out along the path and round
	-- everything that stands on it.
	local patches, cut = { { pos = vec(0, 0, 0), width = 29, depth = 29 } }, {}
	local function hole(p: vector, d: vector, w: number, l: number)
		table.insert(cut, { pos = vec(p.x, 0, p.z), width = w, depth = l, yaw = math.atan2(d.x, d.z) })
	end
	for s = 0, R.LAST - 1 do
		local a, b = M.spot(s), M.spot(s + 1)
		hole((a + b) / 2, vector.normalize(b - a), 1.12, vector.magnitude(b - a) + 0.3)
	end
	local function place(s: number, off: number, w: number, d: number)
		hole(M.spot(s) + M.out(s) * off, M.out(s), w, d)
	end
	place(0, 0, 3.6, 2.3)
	place(9, -2.35, 5.6, 2.5)
	place(9, -2.35, 4.2, 3.0)
	place(19, 2.3, 4.0, 2.6)
	place(31, 1.45, 1.4, 1.4)
	place(42, 2.12, 3.1, 3.1)
	place(52, 1.75, 2.1, 2.1)
	place(58, 1.3, 1.1, 1.5)
	place(R.LAST, 0, 3.2, 3.2)
	for i = 0, 10 do
		local p = M.bridge(i / 10)
		hole(p, vector.normalize(M.bridge(math.min(1, i / 10 + 0.05)) - M.bridge(math.max(0, i / 10 - 0.05))), 1.2, 1.0)
	end
	-- Outside the round of the meadow: strips along its edge.
	for i = 0, 27 do
		local a = i / 28 * TAU
		local d = vec(sin(a), 0, cos(a))
		hole(d * 17.7, d, 4.2, 7)
	end
	grass.set({ patches = patches, cutouts = cut, seed = 7, growth = 0.34, distance = 45 })
	-- Wild flowers in drifts between the paths.
	local function free(p: vector): boolean
		for _, c in cut do
			local q = p - c.pos
			local x, z = math.cos(c.yaw), math.sin(c.yaw)
			if math.abs(q.x * x - q.z * z) < c.width / 2 + 0.12 and math.abs(q.x * z + q.z * x) < c.depth / 2 + 0.12 then return false end
		end
		return true
	end
	local many = if game.phone() then 110 else 420
	local drifts = 23
	for i = 1, many do
		local d = i % drifts
		local a = d * 2.399963 + 0.7
		local r = 13.6 * sqrt((d + 0.5) / drifts)
		local b, w = i * 2.399963, 1.7 * sqrt(((i * 0.754878) % 1))
		local p = vec(cos(a) * r + cos(b) * w, -0.02, sin(a) * r + sin(b) * w)
		if free(p) then
			put(`assets/isle/flowers-{(d + (if i % 5 == 0 then 1 else 0)) % 4}.glb`, p, b * 3, 0.42 + 0.20 * math.abs(sin(i * 5.3)))
		end
	end
end

-- Lanterns and windows that glow: a few real lights among them.
M.LAMPS = {}

-- Medallions round the pavilion's frieze, one over every opening, with
-- picture slot `slot`: whoever leads the race.
function M.medallions(slot: number)
	local at = flat(M.spot(R.LAST))
	for k = 0, 7 do
		local a = k / 8 * TAU
		local d = vec(cos(a), 0, sin(a))
		local id, err = world.mesh(face.medal(slot, 0.50, { surface = 7 }), { pos = at + d * 1.37 + vec(0, 2.56, 0), rot = vec(0, math.atan2(-d.x, -d.z), 0), solid = false, tag = "scenery" })
		assert(id, err)
	end
end

function M.build(_seed: number)
	local phone = game.phone()
	for _, m in { "ground", "lake", "peaks", "stones", "village", "stonework", "rocks", "hedge" } do
		put(`assets/isle/{m}.glb`, vec(0, 0, 0))
	end
	woods(phone)
	meadow()
	local inn = flat(M.spot(19)) + M.out(19) * 1.0
	table.insert(M.LAMPS, inn + vec(0, 0.9, 0))
	table.insert(M.LAMPS, flat(M.spot(52)) + M.out(52) * 0.7 + vec(0, 1.3, 0))
	table.insert(M.LAMPS, flat(M.spot(0)) + vec(0, 1.7, 0))
end

-- Where the camera stands for a goose on each square: an angle round it, 0
-- from the island's middle. Chosen so that nothing big hides the goose, the
-- shot stays off the trees on the shore, and it turns slowly along the trail.
M.SHOT = {} :: { number }
M.BACK, M.UP = 4.7, 2.35
function M.eye(square: number, turn: number): vector
	local o = -M.out(square)
	local c, s = cos(turn), sin(turn)
	return vec(o.x * c + o.z * s, 0, o.z * c - o.x * s)
end
-- What the camera must stay out of: middle, radius, height and, where the
-- lens needs more than `AWAY`, how far it keeps from it.
local solid: { { any } } = {
	{ flat(M.spot(52)) + M.out(52) * 1.75, 1.25, 4.2 }, { flat(M.spot(42)) + M.out(42) * 2.12, 1.9, 1.3 }, { flat(M.spot(R.LAST)), 1.5, 4.6, 1.3 },
	{ flat(M.spot(19)) + M.out(19) * 2.3, 1.7, 4.2 }, { flat(M.spot(31)) + M.out(31) * 1.45, 0.9, 2.4 }, { M.bridge(0.35) * vec(1, 0, 1), 1.0, 2.3 },
	{ M.bridge(0.5) * vec(1, 0, 1), 1.0, 2.4 }, { M.bridge(0.65) * vec(1, 0, 1), 1.0, 2.3 }, { flat(M.spot(58)) + M.out(58) * 1.8, 1.2, 1.4 },
	{ M.bridge(0.2) * vec(1, 0, 1), 0.9, 1.9 }, { M.bridge(0.8) * vec(1, 0, 1), 0.9, 1.9 },
}
-- The lens keeps this far from a wall.
local AWAY = 0.45

-- Whether something `r` wide can lie on the ground at `p`: clear of the
-- stones, the buildings and the water.
function M.open(p: vector, r: number): boolean
	for q = 0, R.LAST do
		if vector.magnitude(flat(M.spot(q) - p)) < r + 0.45 then return false end
	end
	for _, o in solid do
		if vector.magnitude(flat(o[1] - p)) < o[2] + r then return false end
	end
	return vector.magnitude(flat(p)) < 12.6 and vector.magnitude(flat(POND - p)) > 1.5 + r
end

-- `eye` moved out of whatever it is in, sideways: it glides along a wall.
function M.outside(eye: vector): vector
	for _ = 1, 3 do
		local hit = false
		for _, o in solid do
			local d = flat(eye - o[1])
			local r = vector.magnitude(d)
			local keep = o[2] + (o[4] or AWAY)
			if r < keep - 0.001 and eye.y < o[3] + AWAY then
				hit = true
				eye = o[1] + (if r < 0.01 then vec(1, 0, 0) else d / r) * keep + vec(0, eye.y, 0)
			end
		end
		if not hit then break end
	end
	return eye
end

-- Whether the goose at `at` is seen from `eye` without a wall between or
-- round the lens. What stands right beside the goose may be in the picture.
function M.sees(eye: vector, at: vector): boolean
	if vector.magnitude(M.outside(eye) - eye) > 0.01 or (eye.y < 4 and vector.magnitude(flat(eye)) > 13.2) then return false end
	local goal = at + vec(0, 0.6, 0)
	for i = 0, 12 do
		local p = eye + (goal - eye) * (i / 12)
		if vector.magnitude(p - goal) < 0.8 then break end
		for _, o in solid do
			if p.y < o[3] and vector.magnitude(flat(p - o[1])) < o[2] then return false end
		end
	end
	return true
end

do
	local function cost(q: number, turn: number): number
		local at = flat(M.spot(q))
		local d = M.eye(q, turn)
		local bad = math.abs(turn) * 0.8
		local e = at + d * M.BACK
		bad += math.max(0, vector.magnitude(e) - 12.6) * 4
		for _, o in solid do
			local to = o[1] - at
			local along = clamp(vector.dot(to, d), 0, M.BACK + 0.8)
			local gap = vector.magnitude(to - d * along)
			-- What stands beside the goose may be in the picture, not in the way.
			if along > 0.6 and gap < o[2] then bad += 6 * (o[2] - gap) + 2 end
		end
		-- The camera of lib/show stands a step aside.
		if not M.sees(e + vec(0, M.TOP + M.UP, 0) + vector.cross(d, vec(0, 1, 0)) * 0.9, at) then bad += 14 end
		return bad
	end
	local n = 24
	local best, from = {}, {}
	for q = 0, R.LAST do
		best[q], from[q] = {}, {}
		for i = 0, n - 1 do
			local turn = (i / n * 2 - 1) * pi
			local c = cost(q, turn)
			if q > 0 then
				local least, who = 1e9, 0
				for j = 0, n - 1 do
					local step = math.abs(((i - j + n / 2) % n) - n / 2)
					local t = best[q - 1][j] + step * step * 0.35
					if t < least then least, who = t, j end
				end
				c += least
				from[q][i] = who
			end
			best[q][i] = c
		end
	end
	local at, least = 0, 1e9
	for i = 0, n - 1 do
		if best[R.LAST][i] < least then at, least = i, best[R.LAST][i] end
	end
	for q = R.LAST, 0, -1 do
		M.SHOT[q + 1] = (at / n * 2 - 1) * pi
		at = from[q][at] or at
	end
end

-- The squares where even so something hides the goose (for the tests).
function M.hidden(): { number }
	local out = {}
	for q = 0, R.LAST - 1 do
		local d = M.eye(q, M.SHOT[q + 1])
		if not M.sees(flat(M.spot(q)) + d * M.BACK + vec(0, M.TOP + M.UP, 0) + vector.cross(d, vec(0, 1, 0)) * 0.9, flat(M.spot(q))) then table.insert(out, q) end
	end
	return out
end

-- The inn's chimney.
M.CHIMNEY = flat(M.spot(19)) + M.out(19) * 2.5 + vector.cross(vec(0, 1, 0), -M.out(19)) * 0.85 + vec(0, 3.95, 0)

return M
