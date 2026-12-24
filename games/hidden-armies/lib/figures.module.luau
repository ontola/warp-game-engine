--!strict
-- The painted clay figurines. Every piece has two looks: the hooded banner
-- bearer everyone sees while its rank is secret (the same for all sixteen,
-- Crown and traps included), and its own figure once a battle turns it face
-- up. Both stand on the same round plinth, facing -Z, about 0.55 m tall on a
-- 1 m cell. Built once per kind and team as clay meshes (lib/clay).
local Clay = require("lib/clay")

local vec = vector.create
local sin, cos, pi = math.sin, math.cos, math.pi
local TAU = pi * 2
local hex = Clay.hex

local M = {}

local function v3(b: buffer, o: number, rf): vector
	return vec(rf(b, o), rf(b, o + 4), rf(b, o + 8))
end

M.TEAMS = {
	{ name = "Sun", main = hex("c23b2a"), dark = hex("7a1e16"), trim = hex("f2c14e"), metal = hex("e7b84a"), text = "#ffcf6b" },
	{ name = "Moon", main = hex("2f5fb3"), dark = hex("1b335f"), trim = hex("dfe6f0"), metal = hex("c9d3e2"), text = "#9cc4ff" },
}

local WOOD = hex("6b4428")
local WOOD_D = hex("3f2716")
local SKIN = hex("e0a77f")
local STEEL = hex("a9adb3")
local IRON = hex("5c5f66")
local GOLD = hex("e9b949")
local LEATHER = hex("7b5233")
local CLOTH = hex("e8dcc0")

-- A closed cylinder (or frustum) between heights y0 and y1 at `at`.
local function cyl(c, at: vector, r0: number, r1: number, y0: number, y1: number, col: vector, segs: number?, grain: number?)
	local n = segs or 16
	local rings = {}
	for _, row in { { r0, y0 }, { r1, y1 } } do
		local ring = {}
		for j = 0, n - 1 do
			local a = j / n * TAU
			table.insert(ring, at + vec(cos(a) * row[1], row[2], sin(a) * row[1]))
		end
		table.insert(rings, ring)
	end
	c.rings(rings, col, grain or 0.12, true, at + vec(0, y1, 0), at + vec(0, y0, 0))
end

-- A body of stacked rings: profile = { {radius, y}, ... } bottom to top.
local function lathe(c, at: vector, profile: { { number } }, col: any, segs: number?, squash: number?, grain: number?)
	local n = segs or 16
	local sq = squash or 1
	local rings = {}
	for _, row in profile do
		local ring = {}
		for j = 0, n - 1 do
			local a = j / n * TAU
			table.insert(ring, at + vec(cos(a) * row[1], row[2], sin(a) * row[1] * sq))
		end
		table.insert(rings, ring)
	end
	local top = profile[#profile]
	c.rings(rings, col, grain or 0.12, true, at + vec(0, top[2], 0), at + vec(0, profile[1][2], 0))
end

-- A box from its centre and half extents, turned about Y by yaw.
local function box(c, at: vector, half: vector, col: vector, yaw: number?, pitch: number?)
	local cy, sy = cos(yaw or 0), sin(yaw or 0)
	local cp, sp = cos(pitch or 0), sin(pitch or 0)
	local function t(v: vector): vector
		v = vec(v.x, v.y * cp - v.z * sp, v.y * sp + v.z * cp)
		return at + vec(v.x * cy + v.z * sy, v.y, -v.x * sy + v.z * cy)
	end
	local hx, hy, hz = half.x, half.y, half.z
	local p = {
		t(vec(-hx, -hy, -hz)), t(vec(hx, -hy, -hz)), t(vec(hx, hy, -hz)), t(vec(-hx, hy, -hz)),
		t(vec(-hx, -hy, hz)), t(vec(hx, -hy, hz)), t(vec(hx, hy, hz)), t(vec(-hx, hy, hz)),
	}
	local faces = { { 1, 2, 3, 4 }, { 6, 5, 8, 7 }, { 5, 1, 4, 8 }, { 2, 6, 7, 3 }, { 4, 3, 7, 8 }, { 5, 6, 2, 1 } }
	for _, f in faces do
		local a, b, cc, d = p[f[1]], p[f[2]], p[f[3]], p[f[4]]
		local mid = (a + b + cc + d) / 4
		local out = mid - at
		c.flat(a, b, cc, col, 0.12, out)
		c.flat(a, cc, d, col, 0.12, out)
	end
end

-- A thin two-sided cloth panel from a list of points (a fan from the first).
local function panel(c, pts: { vector }, col: vector)
	for i = 2, #pts - 1 do
		c.flat(pts[1], pts[i], pts[i + 1], col, 0.08, vec(0, 0, -1))
		c.flat(pts[1], pts[i + 1], pts[i], col, 0.08, vec(0, 0, 1))
	end
end

M.cyl, M.box, M.lathe, M.panel = cyl, box, lathe, panel

local function plinth(c, team)
	local T = M.TEAMS[team]
	cyl(c, vec(0, 0, 0), 0.32, 0.31, 0, 0.045, WOOD_D, 20)
	cyl(c, vec(0, 0, 0), 0.30, 0.285, 0.045, 0.075, T.main, 20)
	cyl(c, vec(0, 0, 0), 0.27, 0.26, 0.075, 0.085, WOOD, 20)
end

-- A simple standing person: robe profile, head, arms. Returns shoulder height.
local function person(c, body: vector, scale: number, slim: number?)
	local s = scale
	local w = slim or 1
	lathe(c, vec(0, 0, 0), {
		{ 0.16 * s * w, 0.085 }, { 0.15 * s * w, 0.14 * s }, { 0.11 * s * w, 0.26 * s }, { 0.12 * s * w, 0.33 * s }, { 0.06 * s, 0.37 * s },
	}, body, 14, 0.8)
	c.ball(vec(0, 0.42 * s, 0), vec(0.13, 0.14, 0.13) * s, SKIN, 0.06, 12)
	-- Arms as short rods from the shoulders.
	c.rod(vec(-0.12 * s * w, 0.33 * s, 0), vec(-0.15 * s * w, 0.22 * s, -0.04 * s), 0.035 * s, body, 0.1, 6)
	c.rod(vec(0.12 * s * w, 0.33 * s, 0), vec(0.15 * s * w, 0.22 * s, -0.04 * s), 0.035 * s, body, 0.1, 6)
	return 0.33 * s
end

-- The secret look: a hooded bearer behind a team banner.
local function bearer(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	lathe(c, vec(0, 0, 0), {
		{ 0.17, 0.085 }, { 0.165, 0.15 }, { 0.12, 0.30 }, { 0.10, 0.36 }, { 0.05, 0.40 },
	}, T.dark, 14, 0.85)
	-- Hood.
	c.ball(vec(0, 0.43, 0.005), vec(0.17, 0.18, 0.17), T.dark, 0.1, 12)
	c.ball(vec(0, 0.425, -0.035), vec(0.11, 0.12, 0.08), hex("2a211c"), 0.05, 10)
	-- Banner pole on the right, the flag across the front.
	c.rod(vec(0.15, 0.09, -0.03), vec(0.15, 0.78, -0.03), 0.014, WOOD, 0.1, 6)
	c.ball(vec(0.15, 0.79, -0.03), vec(0.05, 0.05, 0.05), T.metal, 0.05, 8)
	local top, w = 0.74, 0.34
	local flag = {}
	for i = 0, 6 do
		local u = i / 6
		table.insert(flag, vec(0.15 - u * w, top - u * 0.02, -0.03 + sin(u * pi * 1.4) * 0.035))
	end
	for i = 6, 0, -1 do
		local u = i / 6
		local drop = 0.22 + (if i == 6 then -0.06 else 0)
		table.insert(flag, vec(0.15 - u * w, top - drop - u * 0.02, -0.03 + sin(u * pi * 1.4) * 0.035))
	end
	-- Strip the flag into quads so it stays a ribbon.
	for i = 1, 6 do
		local a, b = flag[i], flag[i + 1]
		local d, cc = flag[14 - i + 1], flag[14 - i]
		panel(c, { a, b, cc, d }, T.main)
	end
	-- The emblem: a sun disc or a crescent.
	local e = vec(0.15 - w * 0.45, top - 0.11, -0.03 + sin(0.45 * pi * 1.4) * 0.035 - 0.012)
	if team == 1 then
		c.ball(e, vec(0.08, 0.08, 0.02), T.trim, 0.04, 10)
	else
		c.ball(e, vec(0.08, 0.08, 0.02), T.trim, 0.04, 10)
		c.ball(e + vec(0.022, 0.012, -0.006), vec(0.065, 0.065, 0.02), T.main, 0.04, 10)
	end
end

local function sword(c, hand: vector, tip: vector)
	local d = vector.normalize(tip - hand)
	c.rod(hand - d * 0.05, hand, 0.012, LEATHER, 0.05, 6)
	c.rod(hand, tip, 0.016, STEEL, 0.02, 6)
	local side = vector.normalize(vector.cross(d, vec(0, 0, 1)))
	c.rod(hand - side * 0.05, hand + side * 0.05, 0.012, GOLD, 0.03, 6)
end

local function shield(c, at: vector, r: number, col: vector, trim: vector)
	c.ball(at, vec(r * 2, r * 2, 0.04), trim, 0.06, 14)
	c.ball(at + vec(0, 0, -0.012), vec(r * 1.7, r * 1.7, 0.03), col, 0.06, 14)
end

local BUILD = {}

function BUILD.crown(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	-- A little pedestal, a cushion, the crown on top.
	cyl(c, vec(0, 0, 0), 0.15, 0.12, 0.085, 0.26, CLOTH, 12)
	c.ball(vec(0, 0.29, 0), vec(0.26, 0.09, 0.26), T.main, 0.08, 14)
	cyl(c, vec(0, 0, 0), 0.105, 0.11, 0.31, 0.37, GOLD, 18, 0.03)
	for j = 0, 5 do
		local a = j / 6 * TAU
		local p = vec(cos(a) * 0.1, 0.37, sin(a) * 0.1)
		c.rod(p, p + vec(0, 0.07, 0), 0.016, GOLD, 0.03, 6)
		c.ball(p + vec(0, 0.085, 0), vec(0.035, 0.035, 0.035), if j % 2 == 0 then hex("d0263a") else hex("2fa36b"), 0.02, 8)
	end
end

function BUILD.trap(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	lathe(c, vec(0, 0, 0), {
		{ 0.15, 0.085 }, { 0.18, 0.18 }, { 0.185, 0.25 }, { 0.17, 0.34 }, { 0.14, 0.40 },
	}, WOOD, 16)
	cyl(c, vec(0, 0, 0), 0.185, 0.185, 0.15, 0.17, IRON, 16)
	cyl(c, vec(0, 0, 0), 0.178, 0.178, 0.32, 0.34, IRON, 16)
	c.rod(vec(0.02, 0.4, 0), vec(0.07, 0.5, -0.04), 0.01, hex("2b2b2b"), 0.05, 5)
	c.ball(vec(0.075, 0.51, -0.045), vec(0.03, 0.03, 0.03), hex("ff9b2e"), 0.02, 6)
	-- A painted skull-and-cross mark in team colour.
	c.ball(vec(0, 0.25, -0.18), vec(0.07, 0.07, 0.02), T.trim, 0.04, 10)
	c.rod(vec(-0.05, 0.2, -0.178), vec(0.05, 0.3, -0.178), 0.01, T.trim, 0.04, 5)
	c.rod(vec(0.05, 0.2, -0.178), vec(-0.05, 0.3, -0.178), 0.01, T.trim, 0.04, 5)
end

function BUILD.spy(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	person(c, hex("2b2e36"), 0.95, 0.8)
	c.ball(vec(0, 0.405, 0.01), vec(0.15, 0.16, 0.15), hex("1e2026"), 0.08, 12)
	c.ball(vec(0, 0.41, -0.04), vec(0.1, 0.035, 0.05), T.main, 0.04, 8) -- mask
	c.rod(vec(0.15, 0.21, -0.06), vec(0.2, 0.31, -0.16), 0.01, STEEL, 0.02, 5)
	c.rod(vec(-0.13, 0.32, 0.03), vec(-0.15, 0.1, 0.09), 0.05, hex("1e2026"), 0.08, 6) -- cloak tail
end

function BUILD.scout(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	person(c, hex("4f6b3a"), 0.95, 0.85)
	c.ball(vec(0, 0.455, 0), vec(0.15, 0.07, 0.15), T.main, 0.08, 12)
	c.rod(vec(0.03, 0.47, 0.03), vec(0.11, 0.6, 0.09), 0.012, T.trim, 0.04, 5) -- feather
	-- A bow in the left hand: an arc of short rods and a string.
	local pts = {}
	for i = 0, 6 do
		local a = (i / 6 - 0.5) * 2.2
		table.insert(pts, vec(-0.17, 0.25 + sin(a) * 0.17, -0.08 - cos(a) * 0.07))
	end
	for i = 1, 6 do c.rod(pts[i], pts[i + 1], 0.011, WOOD, 0.05, 5) end
	c.rod(pts[1], pts[7], 0.003, CLOTH, 0.02, 4)
	c.rod(vec(0.09, 0.18, 0.08), vec(0.11, 0.42, 0.11), 0.03, LEATHER, 0.08, 6) -- quiver
end

function BUILD.sapper(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	person(c, hex("7a5a3a"), 0.95, 1.15)
	c.ball(vec(0, 0.46, 0), vec(0.17, 0.08, 0.17), IRON, 0.05, 12)
	cyl(c, vec(0, 0, 0), 0.125, 0.125, 0.24, 0.27, T.main, 14) -- belt
	-- Shovel over the shoulder.
	c.rod(vec(0.16, 0.2, -0.06), vec(0.1, 0.55, 0.12), 0.012, WOOD, 0.06, 5)
	box(c, vec(0.17, 0.16, -0.08), vec(0.045, 0.06, 0.008), IRON, 0.3, 0.4)
end

function BUILD.soldier(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	person(c, T.main, 1, 1)
	c.ball(vec(0, 0.455, 0), vec(0.155, 0.1, 0.155), IRON, 0.04, 12)
	c.rod(vec(0.16, 0.12, -0.04), vec(0.16, 0.7, -0.04), 0.011, WOOD, 0.06, 5)
	lathe(c, vec(0.16, 0, -0.04), { { 0.025, 0.7 }, { 0.0, 0.79 } }, STEEL, 6)
	shield(c, vec(-0.15, 0.24, -0.08), 0.1, T.main, T.trim)
end

function BUILD.knight(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	person(c, STEEL, 1.05, 1.05)
	cyl(c, vec(0, 0, 0), 0.13, 0.1, 0.12, 0.28, T.main, 14) -- tabard
	c.ball(vec(0, 0.46, 0), vec(0.16, 0.17, 0.16), STEEL, 0.03, 12)
	box(c, vec(0, 0.455, -0.075), vec(0.05, 0.008, 0.01), hex("1a1a1a"))
	c.rod(vec(0, 0.53, 0.0), vec(0, 0.6, 0.08), 0.03, T.trim, 0.08, 6) -- plume
	sword(c, vec(0.17, 0.24, -0.08), vec(0.2, 0.62, -0.14))
	-- Kite shield.
	local s = vec(-0.16, 0.26, -0.09)
	panel(c, { s + vec(0, 0.12, 0), s + vec(0.08, 0.08, 0), s + vec(0.06, -0.04, 0), s + vec(0, -0.14, 0), s + vec(-0.06, -0.04, 0), s + vec(-0.08, 0.08, 0) }, T.main)
	c.rod(s + vec(0, 0.1, -0.006), s + vec(0, -0.11, -0.006), 0.012, T.trim, 0.03, 5)
end

function BUILD.captain(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	-- Cape behind.
	panel(c, { vec(-0.13, 0.36, 0.05), vec(0.13, 0.36, 0.05), vec(0.2, 0.09, 0.13), vec(-0.2, 0.09, 0.13) }, T.main)
	person(c, T.dark, 1.1, 1.05)
	c.ball(vec(0, 0.49, 0), vec(0.17, 0.12, 0.17), GOLD, 0.03, 12)
	c.ball(vec(0, 0.55, 0), vec(0.05, 0.05, 0.05), T.main, 0.03, 8)
	cyl(c, vec(0, 0, 0), 0.13, 0.13, 0.3, 0.33, GOLD, 14)
	sword(c, vec(0.17, 0.3, -0.06), vec(0.22, 0.72, -0.02))
end

function BUILD.wizard(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	lathe(c, vec(0, 0, 0), { { 0.17, 0.085 }, { 0.15, 0.2 }, { 0.11, 0.33 }, { 0.06, 0.38 } }, hex("4b2f7a"), 14, 0.85)
	c.ball(vec(0, 0.42, 0), vec(0.13, 0.14, 0.13), SKIN, 0.06, 12)
	c.ball(vec(0, 0.36, -0.06), vec(0.1, 0.12, 0.05), CLOTH, 0.08, 8) -- beard
	cyl(c, vec(0, 0, 0), 0.13, 0.13, 0.455, 0.47, hex("3a2462"), 16)
	lathe(c, vec(0, 0, 0), { { 0.085, 0.47 }, { 0.05, 0.58 }, { 0.02, 0.68 }, { 0.002, 0.74 } }, hex("3a2462"), 12)
	c.ball(vec(0.03, 0.56, -0.07), vec(0.03, 0.03, 0.01), T.trim, 0.02, 6) -- star
	c.rod(vec(0.17, 0.09, -0.05), vec(0.17, 0.64, -0.05), 0.013, WOOD, 0.06, 5)
	c.rod(vec(-0.12, 0.33, 0), vec(-0.16, 0.24, -0.06), 0.035, hex("4b2f7a"), 0.1, 6)
	c.rod(vec(0.12, 0.33, 0), vec(0.16, 0.27, -0.05), 0.035, hex("4b2f7a"), 0.1, 6)
end

function BUILD.dragon(c, team)
	local T = M.TEAMS[team]
	plinth(c, team)
	local body, belly = T.main, T.trim
	-- Coiled body sitting on the plinth, neck up and forward, head looking ahead.
	c.ball(vec(0, 0.2, 0.04), vec(0.34, 0.24, 0.42), body, 0.12, 14)
	c.ball(vec(0, 0.17, -0.04), vec(0.24, 0.18, 0.3), belly, 0.1, 12)
	local neck = { vec(0, 0.26, -0.1), vec(0, 0.36, -0.14), vec(0, 0.46, -0.13), vec(0, 0.53, -0.17) }
	for i = 1, #neck - 1 do c.rod(neck[i], neck[i + 1], 0.065 - i * 0.008, body, 0.12, 8) end
	local head = vec(0, 0.55, -0.22)
	c.ball(head, vec(0.13, 0.1, 0.18), body, 0.1, 12)
	c.ball(head + vec(0, -0.02, -0.08), vec(0.09, 0.06, 0.1), body, 0.1, 10)
	c.ball(head + vec(0.04, 0.03, -0.03), vec(0.03, 0.03, 0.03), hex("ffd23a"), 0.02, 6)
	c.ball(head + vec(-0.04, 0.03, -0.03), vec(0.03, 0.03, 0.03), hex("ffd23a"), 0.02, 6)
	c.rod(head + vec(0.03, 0.04, 0.03), head + vec(0.05, 0.12, 0.09), 0.012, belly, 0.04, 5)
	c.rod(head + vec(-0.03, 0.04, 0.03), head + vec(-0.05, 0.12, 0.09), 0.012, belly, 0.04, 5)
	-- Tail curling round the plinth.
	local tail = {}
	for i = 0, 8 do
		local a = i / 8 * 2.2
		table.insert(tail, vec(sin(a + 0.4) * 0.22, 0.12 + i * 0.004, cos(a + 0.4) * 0.22))
	end
	for i = 1, 8 do c.rod(tail[i], tail[i + 1], 0.05 - i * 0.005, body, 0.12, 6) end
	-- Wings: two bat panels up and back.
	for side = -1, 1, 2 do
		local root = vec(0.1 * side, 0.3, 0.02)
		local tipp = vec(0.36 * side, 0.62, 0.12)
		c.rod(root, tipp, 0.014, T.dark, 0.06, 5)
		panel(c, { root, tipp, vec(0.34 * side, 0.4, 0.2), vec(0.22 * side, 0.3, 0.18), vec(0.12 * side, 0.26, 0.12) }, T.dark)
	end
	-- Back spikes.
	for i = 0, 3 do
		local p = vec(0, 0.32 - i * 0.02, -0.02 + i * 0.08)
		lathe(c, p, { { 0.025, 0 }, { 0.0, 0.06 } }, belly, 5)
	end
end

M.BUILD = BUILD

-- The clay writer's triangles in an exact-size buffer for world.mesh,
-- without the degenerate ones (cone tips, zero-width rings) it refuses.
function M.pack(c): buffer
	local n = c.count()
	local src = c.buf
	local rf = buffer.readf32
	local keep = 0
	local out = buffer.create(n * 32)
	for t = 0, n // 3 - 1 do
		local o = t * 96
		local a = v3(src, o, rf)
		local b = v3(src, o + 32, rf)
		local cc = v3(src, o + 64, rf)
		local cr = vector.cross(b - a, cc - a)
		if vector.dot(cr, cr) > 1e-14 then
			buffer.copy(out, keep * 96, src, o, 96)
			keep += 1
		end
	end
	local exact = buffer.create(keep * 96)
	buffer.copy(exact, 0, out, 0, keep * 96)
	return exact
end

-- Pack a builder's triangles into an exact-size buffer for world.mesh.
function M.data(build: (any) -> ()): buffer
	local c = Clay.new(6000)
	build(c)
	return M.pack(c)
end

-- One mesh entity of a piece look ("bearer" or a kind) for a team.
local cache: { [string]: buffer } = {}
function M.spawn(look: string, team: number): number
	local key = look .. team
	local data = cache[key]
	if not data then
		data = M.data(function(c)
			if look == "bearer" then bearer(c, team) else BUILD[look](c, team) end
		end)
		cache[key] = data
	end
	local id, err = world.mesh({ { data = data, surface = Clay.SURFACE, roughness = 0.9 } }, { pos = vec(0, -20, 0), solid = false, visible = false, tag = "figure" })
	if not id then error(`figure {look}: {err}`) end
	return id :: number
end

-- Where a figure's head is (for labels and the battle camera), by look.
function M.top(look: string): number
	if look == "dragon" then return 0.7 end
	if look == "bearer" or look == "wizard" or look == "captain" then return 0.62 end
	return 0.55
end

return M
