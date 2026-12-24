--!strict
-- Shape helpers over lib/clay (copied from Hidden Armies' lib/figures):
-- closed cylinders, lathed profiles, boxes, two-sided panels, and `pack`,
-- which drops degenerate triangles and returns an exact-size buffer for
-- world.mesh. `mesh` turns a builder into one or more mesh entities
-- (a mesh holds at most 65536 vertices).
local Clay = require("lib/clay")

local vec = vector.create
local sin, cos, pi = math.sin, math.cos, math.pi
local TAU = pi * 2

local M = {}

local function v3(b: buffer, o: number, rf): vector
	return vec(rf(b, o), rf(b, o + 4), rf(b, o + 8))
end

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


-- Build with `fn(c)` and spawn the result: returns the first mesh entity.
function M.mesh(max_tris: number, fn: (any) -> (), opts: any?): number
	local c = Clay.new(max_tris)
	fn(c)
	local data = M.pack(c)
	local o = opts or {}
	local per = 21000 * 96
	local first = 0
	local at = 0
	while at < buffer.len(data) do
		local len = math.min(per, buffer.len(data) - at)
		local part = buffer.create(len)
		buffer.copy(part, 0, data, at, len)
		local id, err = world.mesh({ { data = part, surface = o.surface or Clay.SURFACE, roughness = o.roughness or 0.92 } },
			{ solid = false, tag = o.tag or "scenery", pos = o.pos, visible = o.visible })
		if not id then error(`mesh: {err}`) end
		if first == 0 then first = id :: number end
		at += len
	end
	return first
end

return M
