--!strict
-- The geese (one per player, in their lobby colour: scarf, cap and the
-- ring of their stand) and the two big dice. A goose is a body mesh with
-- two wing meshes parented to it, so wings can flap on a flight. Geese face
-- -Z and stand about 0.6 m tall.
local Clay = require("lib/clay")
local S = require("lib/shapes")

local vec = vector.create
local sin, cos, pi = math.sin, math.cos, math.pi
local TAU = pi * 2
local hex = Clay.hex

local M = {}

local WHITE = hex("f4efe4")
local ORANGE = hex("f08a24")

local function body(c, col: vector)
	-- Stand.
	S.cyl(c, vec(0, 0, 0), 0.26, 0.25, 0, 0.04, hex("5a3b22"), 18)
	S.cyl(c, vec(0, 0, 0), 0.245, 0.24, 0.04, 0.06, col, 18)
	-- Feet and legs.
	for sx = -1, 1, 2 do
		c.rod(vec(0.06 * sx, 0.06, 0), vec(0.06 * sx, 0.17, 0.02), 0.018, ORANGE, 0.05, 5)
		c.ball(vec(0.06 * sx, 0.07, -0.04), vec(0.08, 0.025, 0.12), ORANGE, 0.05, 8)
	end
	-- Body, tail, chest.
	c.ball(vec(0, 0.27, 0.03), vec(0.28, 0.24, 0.38), WHITE, 0.08, 14)
	c.ball(vec(0, 0.31, 0.2), vec(0.12, 0.1, 0.12), WHITE, 0.08, 8, vec(-0.6, 0, 0))
end

-- Neck, head, scarf and cap: a piece of its own, so it can nod from the shoulders.
M.NECK = vec(0, 0.32, -0.1)
local function head(c, col: vector)
	-- Neck and head.
	c.rod(vec(0, 0.32, -0.1), vec(0, 0.47, -0.13), 0.05, WHITE, 0.08, 8)
	c.rod(vec(0, 0.47, -0.13), vec(0, 0.55, -0.11), 0.045, WHITE, 0.08, 8)
	c.ball(vec(0, 0.58, -0.13), vec(0.11, 0.1, 0.14), WHITE, 0.08, 10)
	c.ball(vec(0, 0.565, -0.22), vec(0.05, 0.035, 0.1), ORANGE, 0.05, 8)
	c.ball(vec(0.04, 0.6, -0.17), vec(0.022, 0.022, 0.022), hex("1d1d22"), 0.02, 6)
	c.ball(vec(-0.04, 0.6, -0.17), vec(0.022, 0.022, 0.022), hex("1d1d22"), 0.02, 6)
	-- Scarf and a little cap in the player's colour.
	S.cyl(c, vec(0, 0, -0.115), 0.062, 0.058, 0.4, 0.45, col, 12)
	c.rod(vec(0.03, 0.42, -0.07), vec(0.07, 0.33, 0.0), 0.022, col, 0.06, 6)
	S.lathe(c, vec(0, 0, -0.12), { { 0.06, 0.635 }, { 0.04, 0.68 }, { 0.002, 0.71 } }, col, 10)
	c.ball(vec(0, 0.715, -0.12), vec(0.03, 0.03, 0.03), hex("fff6dc"), 0.03, 6)
end

local function wing(c, side: number)
	-- Built at the shoulder (origin), spreading along +X * side.
	local pts = {
		vec(0, 0, -0.1), vec(0.04 * side, 0.02, -0.12), vec(0.1 * side, 0.01, -0.06), vec(0.13 * side, -0.01, 0.06),
		vec(0.1 * side, -0.03, 0.18), vec(0.03 * side, -0.02, 0.16), vec(0, -0.01, 0.06),
	}
	S.panel(c, pts, hex("e8e1d2"))
	c.ball(vec(0.06 * side, 0, 0.02), vec(0.09, 0.05, 0.22), hex("ece6d8"), 0.06, 8)
end

-- A goose for a player colour. Returns { body = id, left = id, right = id, head = id }.
function M.goose(col: vector)
	local b = S.mesh(2000, function(c) body(c, col) end, { tag = "goose" })
	local l = S.mesh(300, function(c) wing(c, -1) end, { tag = "goose" })
	local r = S.mesh(300, function(c) wing(c, 1) end, { tag = "goose" })
	local h = S.mesh(2000, function(c) head(c, col) end, { tag = "goose" })
	world.set_parent(l, b)
	world.set_parent(r, b)
	world.set_parent(h, b)
	world.set(l, { pos = vec(-0.12, 0.3, 0.02) })
	world.set(r, { pos = vec(0.12, 0.3, 0.02) })
	return { body = b, left = l, right = r, head = h }
end

-- Wing roll: 0 folded, 1 raised.
function M.flap(g, up: number)
	world.set(g.left, { rot = vec(0, 0, -up * 1.2) })
	world.set(g.right, { rot = vec(0, 0, up * 1.2) })
end

-- Nod forward by `pitch`, round the root of the neck.
function M.nod(g, pitch: number)
	local n = M.NECK
	local c, k = cos(pitch), -sin(pitch)
	-- The mesh is modelled round the goose's feet: the neck's root stays put.
	world.set(g.head, { pos = n - vec(0, n.y * c - n.z * k, n.y * k + n.z * c), rot = vec(-pitch, 0, 0) })
end

M.DIE = 0.55 -- edge length

-- Pip layout per face value in face-local (u, v) in -1..1.
local PIPS = {
	{ { 0, 0 } },
	{ { -0.5, -0.5 }, { 0.5, 0.5 } },
	{ { -0.5, -0.5 }, { 0, 0 }, { 0.5, 0.5 } },
	{ { -0.5, -0.5 }, { 0.5, -0.5 }, { -0.5, 0.5 }, { 0.5, 0.5 } },
	{ { -0.5, -0.5 }, { 0.5, -0.5 }, { 0, 0 }, { -0.5, 0.5 }, { 0.5, 0.5 } },
	{ { -0.5, -0.5 }, { 0.5, -0.5 }, { -0.5, 0 }, { 0.5, 0 }, { -0.5, 0.5 }, { 0.5, 0.5 } },
}
-- Faces: value -> outward normal and its two tangents. Opposite faces add to 7.
local FACES = {
	{ vec(0, 1, 0), vec(1, 0, 0), vec(0, 0, 1) },
	{ vec(0, 0, 1), vec(1, 0, 0), vec(0, 1, 0) },
	{ vec(1, 0, 0), vec(0, 0, 1), vec(0, 1, 0) },
	{ vec(-1, 0, 0), vec(0, 0, 1), vec(0, 1, 0) },
	{ vec(0, 0, -1), vec(1, 0, 0), vec(0, 1, 0) },
	{ vec(0, -1, 0), vec(1, 0, 0), vec(0, 0, 1) },
}
-- The rotation (x pitch, z roll) that turns each value's face to the top.
M.UPRIGHT = { vec(0, 0, 0), vec(-pi / 2, 0, 0), vec(0, 0, pi / 2), vec(0, 0, -pi / 2), vec(pi / 2, 0, 0), vec(pi, 0, 0) }

function M.die(col: vector, pip: vector): number
	return S.mesh(3000, function(c)
		local h = M.DIE / 2
		-- A slightly rounded cube: a box with balls softening the edges.
		S.box(c, vec(0, 0, 0), vec(h, h, h), col)
		for _, f in FACES do
			local n = f[1]
			for i, uv in PIPS[table.find(FACES, f) :: number] do
				local p = n * (h + 0.002) + f[2] * (uv[1] * h * 0.62) + f[3] * (uv[2] * h * 0.62)
				local size = vec(0.09, 0.09, 0.09) - vec(math.abs(n.x), math.abs(n.y), math.abs(n.z)) * 0.07
				c.ball(p, size, pip, 0.03, 8)
			end
		end
	end, { tag = "die" })
end

return M
