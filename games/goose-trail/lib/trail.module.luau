--!strict
-- The trail: 64 stepping stones (0 is the start meadow, 63 the golden
-- pavilion) spiralling in over a round island in a lake, with a little
-- scene on every special square: the bridge, the inn, the well, the hedge
-- maze, the prison cage, the skeleton's grave, and golden goose stones.
local Clay = require("lib/clay")
local S = require("lib/shapes")
local R = require("lib/rules")
local Rng = require("lib/rng")

local vec = vector.create
local sin, cos, pi, sqrt = math.sin, math.cos, math.pi, math.sqrt
local TAU = pi * 2
local hex = Clay.hex

local M = {}

M.TOP = 0.3 -- top of a stone, where geese stand
M.WATER = 3 -- surface.wgsl kind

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

local function yaw_of(d: vector): number return math.atan2(-d.x, -d.z) end

M.COLORS = {
	plain = hex("e9dcc0"), goose = hex("f2c14e"), bridge = hex("9c6b3e"), inn = hex("c9744a"), well = hex("6e8fa8"),
	maze = hex("4f8a46"), prison = hex("8a8d94"), skeleton = hex("3b3540"), finish = hex("f2c14e"), start = hex("bfe08a"),
}

local function stones(c, rng)
	for s = 0, R.LAST do
		local p = M.spot(s)
		local k = if s == 0 then "start" else R.kind(s)
		local col = M.COLORS[k] or M.COLORS.plain
		col = Clay.mix(col, hex("ffffff"), rng.range(0, 0.08))
		local r = if s == 0 or s == R.LAST then 0.85 else 0.5
		S.cyl(c, vec(p.x, 0, p.z), r + 0.05, r + 0.02, 0, M.TOP - 0.06, hex("8c8273"), 18)
		S.cyl(c, vec(p.x, 0, p.z), r, r - 0.02, M.TOP - 0.06, M.TOP, col, 18)
		if k == "goose" then
			-- A white wing painted on the gold.
			local d = M.dir(s)
			local side = vector.cross(d, vec(0, 1, 0))
			for i = -1, 1 do
				c.ball(p + vec(0, 0.005, 0) + side * (i * 0.1) - d * (math.abs(i) * 0.05), vec(0.12, 0.02, 0.32), hex("fffaf0"), 0.05, 8, vec(0, yaw_of(d) + i * 0.35, 0))
			end
		end
	end
	-- Pebbles between stones.
	for s = 0, R.LAST - 1 do
		local a, b = M.spot(s), M.spot(s + 1)
		local m = (a + b) / 2
		c.ball(vec(m.x, 0.04, m.z), vec(0.16, 0.06, 0.14), hex("b5a98f"), 0.1, 6)
	end
end

-- Scenes on the special squares, set beside the stone (outwards).
local function scenes(c)
	local function at(s: number, off: number): (vector, vector, vector)
		local p = M.spot(s) * vec(1, 0, 1)
		local o = M.out(s)
		return p + o * off, o, M.dir(s)
	end
	do -- The bridge: a wooden arch over a little stream from 6 towards 12.
		local p, o, d = at(6, 0)
		local q = M.spot(12) * vec(1, 0, 1)
		local mid = (p + q) / 2
		local along = vector.normalize(q - p)
		local side = vector.cross(along, vec(0, 1, 0))
		local L = vector.magnitude(q - p)
		for i = 0, 10 do
			local u = i / 10
			local h = sin(u * pi) * 1.1 + M.TOP
			local x = p + along * (u * L)
			S.box(c, x + vec(0, h, 0), vec(0.42, 0.04, 0.16), hex("8a5a33"), yaw_of(along) + pi / 2)
			if i % 2 == 0 then
				c.rod(x + side * 0.4 + vec(0, h, 0), x + side * 0.4 + vec(0, h + 0.35, 0), 0.025, hex("5a3b22"), 0.06, 5)
				c.rod(x - side * 0.4 + vec(0, h, 0), x - side * 0.4 + vec(0, h + 0.35, 0), 0.025, hex("5a3b22"), 0.06, 5)
			end
		end
		S.box(c, mid + vec(0, 0.02, 0), vec(0.5, 0.015, L * 0.35), hex("3f86a8"), yaw_of(side))
	end
	do -- The inn.
		local p, o = at(19, 1.6)
		local yaw = yaw_of(-o)
		S.box(c, p + vec(0, 0.55, 0), vec(0.7, 0.55, 0.55), hex("efe1c4"), yaw)
		S.lathe(c, p, { { 1.0, 1.1 }, { 0.02, 1.85 } }, hex("b0493a"), 4)
		S.box(c, p + vec(0, 0.32, 0) - o * 0.56, vec(0.18, 0.32, 0.02), hex("5a3b22"), yaw)
		c.ball(p + vec(0.35, 0.75, 0) - o * 0.57, vec(0.12, 0.12, 0.06), hex("ffd27a"), 0.02, 8)
		c.rod(p + vec(-0.6, 0.9, 0) - o * 0.6, p + vec(-0.6, 0.9, 0) - o * 0.95, 0.02, hex("5a3b22"), 0.05, 5)
		S.box(c, p + vec(-0.6, 0.72, 0) - o * 0.95, vec(0.16, 0.12, 0.02), hex("f2c14e"), yaw)
	end
	do -- The well.
		local p = at(31, 1.25)
		S.cyl(c, p, 0.48, 0.5, 0, 0.55, hex("a69d8c"), 16)
		S.cyl(c, p, 0.38, 0.38, 0.5, 0.56, hex("203040"), 16)
		c.rod(p + vec(0.45, 0.5, 0), p + vec(0.45, 1.3, 0), 0.04, hex("5a3b22"), 0.06, 5)
		c.rod(p + vec(-0.45, 0.5, 0), p + vec(-0.45, 1.3, 0), 0.04, hex("5a3b22"), 0.06, 5)
		c.rod(p + vec(-0.5, 1.2, 0), p + vec(0.5, 1.2, 0), 0.03, hex("5a3b22"), 0.06, 5)
		S.lathe(c, p + vec(0, 1.25, 0), { { 0.75, 0 }, { 0.02, 0.45 } }, hex("7a4c2a"), 4)
		S.cyl(c, p + vec(0.05, 0.75, 0), 0.08, 0.1, 0, 0.14, hex("8a5a33"), 8)
	end
	do -- The hedge maze: rings of hedge with gaps.
		local p = at(42, 2.0)
		for k = 1, 3 do
			local r = 0.35 * k
			local gap = k * 1.7
			for i = 0, 23 do
				local a = i / 24 * TAU
				if math.abs(((a - gap + pi) % TAU) - pi) > 0.4 then
					c.ball(p + vec(cos(a) * r, 0.22, sin(a) * r), vec(0.22, 0.44, 0.22), Clay.mix(hex("3f7a32"), hex("5f9a3a"), (i % 3) / 3), 0.12, 8)
				end
			end
		end
	end
	do -- The prison: a cage of bars beside the stone.
		local p = at(52, 1.3)
		S.cyl(c, p, 0.6, 0.6, 0, 0.1, hex("6b6e75"), 16)
		S.cyl(c, p, 0.62, 0.55, 1.3, 1.4, hex("6b6e75"), 16)
		for i = 0, 11 do
			local a = i / 12 * TAU
			c.rod(p + vec(cos(a) * 0.56, 0.1, sin(a) * 0.56), p + vec(cos(a) * 0.56, 1.32, sin(a) * 0.56), 0.025, hex("3c3f45"), 0.04, 5)
		end
		S.lathe(c, p + vec(0, 1.4, 0), { { 0.66, 0 }, { 0.02, 0.4 } }, hex("4b4e55"), 12)
	end
	do -- The skeleton's grave.
		local p, o = at(58, 1.1)
		local yaw = yaw_of(-o)
		S.box(c, p + vec(0, 0.5, 0), vec(0.32, 0.5, 0.08), hex("8f8a92"), yaw)
		c.ball(p + vec(0, 1.0, 0), vec(0.64, 0.3, 0.16), hex("8f8a92"), 0.1, 12, vec(0, yaw, 0))
		c.ball(p + vec(0, 0.6, 0) - o * 0.09, vec(0.2, 0.2, 0.06), hex("efe9dc"), 0.05, 10)
		c.ball(p + vec(-0.05, 0.62, 0) - o * 0.12, vec(0.05, 0.05, 0.02), hex("1a1a1a"), 0.02, 6)
		c.ball(p + vec(0.05, 0.62, 0) - o * 0.12, vec(0.05, 0.05, 0.02), hex("1a1a1a"), 0.02, 6)
		S.box(c, p + vec(0, 0.03, 0) - o * 0.5, vec(0.35, 0.03, 0.5), hex("5c4a3a"), yaw)
	end
	do -- The finish: a golden pavilion over the last stone.
		local p = M.spot(R.LAST) * vec(1, 0, 1)
		for i = 0, 5 do
			local a = i / 6 * TAU
			c.rod(p + vec(cos(a) * 1.05, 0, sin(a) * 1.05), p + vec(cos(a) * 1.05, 2.0, sin(a) * 1.05), 0.06, hex("f5efe2"), 0.05, 8)
		end
		S.cyl(c, p, 1.25, 1.25, 2.0, 2.15, hex("f2c14e"), 24)
		S.lathe(c, p, { { 1.3, 2.15 }, { 1.0, 2.6 }, { 0.4, 3.0 }, { 0.02, 3.25 } }, hex("e9b949"), 24)
		c.rod(p + vec(0, 3.2, 0), p + vec(0, 3.9, 0), 0.03, hex("5a3b22"), 0.05, 5)
		S.panel(c, { p + vec(0, 3.85, 0), p + vec(0.55, 3.75, 0), p + vec(0, 3.6, 0) }, hex("c23b2a"))
	end
	do -- The start: a gate arch over the meadow.
		local p, o, d = at(0, 0)
		local side = vector.cross(d, vec(0, 1, 0))
		c.rod(p + side * 1.0, p + side * 1.0 + vec(0, 1.6, 0), 0.07, hex("8a5a33"), 0.08, 6)
		c.rod(p - side * 1.0, p - side * 1.0 + vec(0, 1.6, 0), 0.07, hex("8a5a33"), 0.08, 6)
		c.rod(p + side * 1.15 + vec(0, 1.6, 0), p - side * 1.15 + vec(0, 1.6, 0), 0.07, hex("8a5a33"), 0.08, 6)
		S.box(c, p + vec(0, 1.85, 0), vec(0.8, 0.18, 0.03), hex("f2c14e"), yaw_of(d))
	end
end

local function tree(c, at: vector, s: number, rng)
	c.rod(at, at + vec(0, 0.8 * s, 0), 0.07 * s, hex("5a3b22"), 0.1, 6)
	if rng.chance(0.5) then
		local g = Clay.mix(hex("3f7a32"), hex("6a9f3c"), rng.float())
		c.ball(at + vec(0, 1.2 * s, 0), vec(1.0, 0.95, 1.0) * s, g, 0.12, 12)
		c.ball(at + vec(0.28 * s, 1.0 * s, 0.15 * s), vec(0.6, 0.55, 0.6) * s, Clay.darkened(g, 0.1), 0.12, 10)
		if rng.chance(0.4) then
			for _ = 1, 4 do
				local a = rng.float() * TAU
				c.ball(at + vec(cos(a) * 0.45 * s, (1.1 + rng.range(-0.2, 0.25)) * s, sin(a) * 0.45 * s), vec(0.08, 0.08, 0.08) * s, hex("e2574c"), 0.05, 6)
			end
		end
	else
		local g = Clay.mix(hex("2e5a33"), hex("3d6e3a"), rng.float())
		for k = 0, 2 do
			local y = (0.45 + k * 0.45) * s
			local r = (0.68 - k * 0.18) * s
			S.lathe(c, at, { { r, y }, { r * 0.55, y + 0.32 * s }, { 0.02, y + 0.7 * s } }, Clay.mix(g, hex("4f8a46"), k * 0.15), 10)
		end
	end
end

-- Is (x, z) clear of the trail and the scenes?
local function clear(p: vector, room: number): boolean
	for s = 0, R.LAST do
		local q = M.spot(s)
		local dx, dz = q.x - p.x, q.z - p.z
		if dx * dx + dz * dz < room * room then return false end
	end
	return true
end

local function island(rng)
	return S.mesh(60000, function(c)
		-- The island: a low grassy dome over a sandy shore.
		S.lathe(c, vec(0, -0.4, 0), { { 16.5, 0 }, { 16.2, 0.38 }, { 15.2, 0.42 } }, hex("d8c38f"), 48)
		S.lathe(c, vec(0, -0.05, 0), { { 15.3, 0 }, { 14.6, 0.12 }, { 9, 0.16 }, { 0.02, 0.2 } }, hex("78a744"), 48)
		-- Flower dots and grass tufts.
		for _ = 1, 260 do
			local a, r = rng.float() * TAU, sqrt(rng.float()) * 14
			local p = vec(cos(a) * r, 0.12, sin(a) * r)
			if clear(p, 0.7) then
				if rng.chance(0.35) then
					c.ball(p, vec(0.07, 0.05, 0.07), Clay.mix(hex("ffffff"), hex("f2c14e"), rng.float()), 0.05, 6)
				else
					c.ball(p, vec(0.16, 0.08, 0.16), Clay.darkened(hex("78a744"), rng.range(0.05, 0.2)), 0.1, 6)
				end
			end
		end
		stones(c, rng)
		scenes(c)
		-- Trees ring the shore, so they never stand between the camera and
		-- the trail; inside, only low bushes.
		for k = 1, 40 do
			local a = k / 40 * TAU + rng.range(-0.05, 0.05)
			local r = rng.range(14.0, 15.6)
			tree(c, vec(cos(a) * r, 0.1, sin(a) * r), rng.range(0.9, 1.5), rng)
		end
		local placed = 0
		for _ = 1, 400 do
			if placed >= 40 then break end
			local a, r = rng.float() * TAU, rng.range(2.5, 12.5)
			local p = vec(cos(a) * r, 0.1, sin(a) * r)
			if clear(p, 1.1) then
				local g = Clay.mix(hex("3f7a32"), hex("6a9f3c"), rng.float())
				local sz = rng.range(0.35, 0.6)
				c.ball(p + vec(0, sz * 0.35, 0), vec(sz * 1.3, sz * 0.8, sz * 1.2), g, 0.12, 10)
				c.ball(p + vec(sz * 0.3, sz * 0.25, 0.1), vec(sz * 0.8, sz * 0.6, sz * 0.8), Clay.darkened(g, 0.1), 0.12, 8)
				placed += 1
			end
		end
		for k = 1, 14 do
			local a, r = rng.float() * TAU, rng.range(13, 16)
			c.stone(vec(cos(a) * r, 0, sin(a) * r), k * 11, false, rng.float() * TAU, rng.range(0.7, 1.4))
		end
		-- Far hills round the lake.
		for k = 1, 18 do
			local a = k / 18 * TAU + rng.range(-0.1, 0.1)
			local d = rng.range(46, 56)
			c.ball(vec(sin(a) * d, -3, cos(a) * d), vec(rng.range(18, 30), rng.range(9, 16), rng.range(18, 30)), Clay.mix(hex("4d7a3a"), hex("6c8f4a"), rng.float()), 0.1, 16)
		end
	end)
end

function M.build(seed: number)
	local rng = Rng.new(seed)
	island(rng)
	-- The lake round the island.
	S.mesh(200, function(c)
		S.box(c, vec(0, -0.12, 0), vec(60, 0.02, 60), hex("2d6f8f"))
	end, { surface = M.WATER, roughness = 0.08 })
end

return M
