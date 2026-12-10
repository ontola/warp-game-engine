--!strict
-- The Godot game's clay.gd: one small mesh vocabulary (balls, rods, stones)
-- so the garden and its props share one art style. Shapes are written as a
-- smooth-shaded triangle soup straight into a buffer in the layout
-- `world.reshape` takes (32 bytes a vertex: position, normal, uv). The
-- colour rides in uv.x as 8-bit r, g and b packed into one number and uv.y
-- is the clay grain; surface.wgsl (kind 1) unpacks both.
local Rng = require("lib/rng")

local floor, sin, cos, sqrt, abs, pi, max, min = math.floor, math.sin, math.cos, math.sqrt, math.abs, math.pi, math.max, math.min
local vec = vector.create
local cross, dot, normalize, magnitude = vector.cross, vector.dot, vector.normalize, vector.magnitude
local writef32 = buffer.writef32
local TAU = pi * 2

local M = {}
M.SURFACE = 1 -- surface.wgsl kind for these meshes
M.ENTITY_SURFACE = 2 -- surface.wgsl kind for spheres and capsules

function M.hex(h: string): vector
	h = string.gsub(h, "#", "")
	local n = tonumber(string.sub(h, 1, 6), 16) :: number
	return vec(floor(n / 65536) / 255, floor(n / 256) % 256 / 255, n % 256 / 255)
end

function M.pack(c: vector): number
	local r, g, b = math.clamp(c.x, 0, 1), math.clamp(c.y, 0, 1), math.clamp(c.z, 0, 1)
	return floor(r * 255 + 0.5) + floor(g * 255 + 0.5) * 256 + floor(b * 255 + 0.5) * 65536
end
local pack = M.pack

function M.mix(a: vector, b: vector, t: number): vector
	return a + (b - a) * t
end

local ONE = vec(1, 1, 1)
function M.lightened(c: vector, amount: number): vector
	return c + (ONE - c) * amount
end
function M.darkened(c: vector, amount: number): vector
	return c * (1 - amount)
end

-- Godot's Color.from_hsv / .h .s .v, for the meadow moods' jitter.
function M.hsv(c: vector): (number, number, number)
	local r, g, b = c.x, c.y, c.z
	local mx, mn = max(r, g, b), min(r, g, b)
	local d = mx - mn
	local h = 0
	if d > 0 then
		if mx == r then h = ((g - b) / d) % 6 elseif mx == g then h = (b - r) / d + 2 else h = (r - g) / d + 4 end
		h /= 6
	end
	return h, (if mx > 0 then d / mx else 0), mx
end
function M.from_hsv(h: number, s: number, v: number): vector
	h = (h % 1) * 6
	local i = floor(h)
	local f = h - i
	local p, q, t = v * (1 - s), v * (1 - s * f), v * (1 - s * (1 - f))
	if i == 0 then return vec(v, t, p) elseif i == 1 then return vec(q, v, p) elseif i == 2 then return vec(p, v, t)
	elseif i == 3 then return vec(p, q, v) elseif i == 4 then return vec(t, p, v) end
	return vec(v, p, q)
end

-- Turn a local offset by yaw (radians, about +Y; a yaw of 0 leaves it).
local function yawed(v: vector, yaw: number): vector
	local c, s = cos(yaw), sin(yaw)
	return vec(v.x * c + v.z * s, v.y, -v.x * s + v.z * c)
end
M.yawed = yawed

function M.new(max_tris: number)
	local buf = buffer.create(max_tris * 96)
	local limit = max_tris * 3
	local n = 0
	local self: any = { buf = buf, dropped = 0, max_tris = max_tris }

	local function put(p: vector, nr: vector, col: number, grain: number)
		local o = n * 32
		writef32(buf, o, p.x)
		writef32(buf, o + 4, p.y)
		writef32(buf, o + 8, p.z)
		writef32(buf, o + 12, nr.x)
		writef32(buf, o + 16, nr.y)
		writef32(buf, o + 20, nr.z)
		writef32(buf, o + 24, col)
		writef32(buf, o + 28, grain)
		n += 1
	end

	-- One triangle with a normal and a colour per corner.
	local function tri(a: vector, b: vector, c: vector, na: vector, nb: vector, nc: vector, ca: number, cb: number, cc: number, grain: number)
		if n + 3 > limit then
			self.dropped += 1
			return
		end
		put(a, na, ca, grain)
		put(b, nb, cb, grain)
		put(c, nc, cc, grain)
	end
	self.tri = tri

	-- A flat triangle in one colour, facing up (or away from `inside`).
	function self.flat(a: vector, b: vector, c: vector, col: vector, grain: number, up: vector?)
		local nr = cross(b - a, c - a)
		if dot(nr, nr) < 1e-14 then return end
		nr = normalize(nr)
		if dot(nr, up or vec(0, 1, 0)) < 0 then nr = -nr end
		local k = pack(col)
		tri(a, b, c, nr, nr, nr, k, k, k, grain)
	end

	-- A grid of rings (each ring a closed loop of the same count) with
	-- smooth normals: the shared shape of balls, stones, rods and the bank.
	-- colors: one per ring (vector) or one for all. cap: also close the last
	-- ring to `tip` (a point).
	function self.rings(rings: { { vector } }, color: any, grain: number, closed: boolean, tip: vector?, base: vector?)
		local nr = #rings
		local count = #rings[1]
		local normals: { { vector } } = {}
		for r = 1, nr do
			normals[r] = {}
			for j = 1, count do normals[r][j] = vec(0, 0, 0) end
		end
		local center = vec(0, 0, 0)
		for r = 1, nr do
			for j = 1, count do center += rings[r][j] end
		end
		center /= nr * count
		local steps = if closed then count else count - 1
		for r = 1, nr - 1 do
			for j = 1, steps do
				local k = j % count + 1
				local a, b, c, d = rings[r][j], rings[r][k], rings[r + 1][j], rings[r + 1][k]
				-- Both triangles of the quad (a, b, c) and (b, d, c), wound the same way.
				local f = cross(b - a, c - a) + cross(d - b, c - b)
				normals[r][j] += f
				normals[r][k] += f
				normals[r + 1][j] += f
				normals[r + 1][k] += f
			end
		end
		local function nrm(r: number, j: number): vector
			local v = normals[r][j]
			local l = magnitude(v)
			if l < 1e-9 then return normalize(rings[r][j] - center) end
			v /= l
			-- Faces wind either way; point every normal outwards.
			if dot(v, rings[r][j] - center) < 0 then v = -v end
			return v
		end
		local cols: { number } = {}
		for r = 1, nr do
			local c = if type(color) == "table" then color[r] else color
			cols[r] = pack(c)
		end
		for r = 1, nr - 1 do
			for j = 1, steps do
				local k = j % count + 1
				local a, b, c, d = rings[r][j], rings[r][k], rings[r + 1][j], rings[r + 1][k]
				local na, nb, nc, nd = nrm(r, j), nrm(r, k), nrm(r + 1, j), nrm(r + 1, k)
				tri(a, b, c, na, nb, nc, cols[r], cols[r], cols[r + 1], grain)
				tri(b, d, c, nb, nd, nc, cols[r], cols[r + 1], cols[r + 1], grain)
			end
		end
		if tip then
			local nt = normalize(tip - center)
			for j = 1, count do
				local k = j % count + 1
				tri(rings[nr][j], rings[nr][k], tip, nrm(nr, j), nrm(nr, k), nt, cols[nr], cols[nr], cols[nr], grain)
			end
		end
		if base then
			local nb = normalize(base - center)
			for j = 1, count do
				local k = j % count + 1
				tri(rings[1][k], rings[1][j], base, nrm(1, k), nrm(1, j), nb, cols[1], cols[1], cols[1], grain)
			end
		end
	end

	-- An ellipsoid: Godot's 1 m SphereMesh scaled by `size` (diameters).
	-- yaw turns it about +Y; tilt (x pitch, z roll) leans it.
	function self.ball(at: vector, size: vector, col: vector, grain: number?, segs: number?, rot: vector?)
		local segments = segs or 12
		local nrings = floor(segments / 2)
		local k = pack(col)
		local g = grain or 0.1
		local rx, ry, rz = size.x * 0.5, size.y * 0.5, size.z * 0.5
		local function turn(v: vector): vector
			if not rot then return v end
			-- YXZ like the engine: roll, then pitch, then yaw.
			local cz, sz = cos(rot.z), sin(rot.z)
			v = vec(v.x * cz - v.y * sz, v.x * sz + v.y * cz, v.z)
			local cx, sx = cos(rot.x), sin(rot.x)
			v = vec(v.x, v.y * cx - v.z * sx, v.y * sx + v.z * cx)
			return yawed(v, rot.y)
		end
		local pts: { { vector } } = {}
		local nrs: { { vector } } = {}
		for r = 0, nrings do
			local phi = r / nrings * pi
			local sy, cy = sin(phi), cos(phi)
			pts[r] = {}
			nrs[r] = {}
			for j = 0, segments - 1 do
				local th = j / segments * TAU
				local ux, uy, uz = sy * cos(th), cy, sy * sin(th)
				pts[r][j] = at + turn(vec(ux * rx, uy * ry, uz * rz))
				nrs[r][j] = normalize(turn(vec(ux / max(rx, 1e-4), uy / max(ry, 1e-4), uz / max(rz, 1e-4))))
			end
		end
		for r = 0, nrings - 1 do
			for j = 0, segments - 1 do
				local j2 = (j + 1) % segments
				local a, b, c, d = pts[r][j], pts[r][j2], pts[r + 1][j], pts[r + 1][j2]
				local na, nb, nc, nd = nrs[r][j], nrs[r][j2], nrs[r + 1][j], nrs[r + 1][j2]
				if r > 0 then tri(a, c, b, na, nc, nb, k, k, k, g) end
				if r < nrings - 1 then tri(b, c, d, nb, nc, nd, k, k, k, g) end
			end
		end
	end

	-- A capsule from a to b, `width` its radius (Godot's Clay.rod).
	function self.rod(a: vector, b: vector, width: number, col: vector, grain: number?, segs: number?)
		local segments = segs or 8
		local k = pack(col)
		local g = grain or 0.1
		local axis = b - a
		local len = magnitude(axis)
		if len < 1e-5 then
			self.ball(a, vec(width * 2, width * 2, width * 2), col, g, segments)
			return
		end
		local d = axis / len
		local side = if abs(d.y) < 0.9 then normalize(cross(d, vec(0, 1, 0))) else normalize(cross(d, vec(1, 0, 0)))
		local up = cross(side, d)
		-- Rings: a hemisphere at each end, a cylinder between.
		local rows: { { vector } } = {}
		local nrms: { { vector } } = {}
		local caps = 2
		local function ring(center: vector, ang: number, toward: vector)
			local r = cos(ang) * width
			local off = sin(ang) * width
			local row, nrow = {}, {}
			for j = 0, segments - 1 do
				local th = j / segments * TAU
				local radial = side * cos(th) + up * sin(th)
				table.insert(row, center + radial * r + toward * off)
				table.insert(nrow, normalize(radial * cos(ang) + toward * sin(ang)))
			end
			table.insert(rows, row)
			table.insert(nrms, nrow)
		end
		for i = caps, 0, -1 do ring(a, i / caps * pi / 2, -d) end
		for i = 0, caps do ring(b, i / caps * pi / 2, d) end
		for r = 1, #rows - 1 do
			for j = 1, segments do
				local j2 = j % segments + 1
				local p1, p2, p3, p4 = rows[r][j], rows[r][j2], rows[r + 1][j], rows[r + 1][j2]
				local n1, n2, n3, n4 = nrms[r][j], nrms[r][j2], nrms[r + 1][j], nrms[r + 1][j2]
				tri(p1, p3, p2, n1, n3, n2, k, k, k, g)
				tri(p2, p3, p4, n2, n3, n4, k, k, k, g)
			end
		end
	end

	-- A torus around `axis` through `at` (Godot's TorusMesh).
	function self.torus(at: vector, inner: number, outer: number, col: vector, axis: vector?, segs: number?)
		local segments = segs or 20
		local ax = normalize(axis or vec(0, 1, 0))
		local u = if abs(ax.y) < 0.9 then normalize(cross(ax, vec(0, 1, 0))) else normalize(cross(ax, vec(1, 0, 0)))
		local v = cross(ax, u)
		local R = (inner + outer) * 0.5
		local r = (outer - inner) * 0.5
		local tube = 6
		local rings: { { vector } } = {}
		for i = 0, segments do
			local th = i / segments * TAU
			local dir = u * cos(th) + v * sin(th)
			local c = at + dir * R
			local row = {}
			for j = 0, tube - 1 do
				local ph = j / tube * TAU
				table.insert(row, c + (dir * cos(ph) + ax * sin(ph)) * r)
			end
			table.insert(rings, row)
		end
		local k = pack(col)
		for i = 1, segments do
			local th0, th1 = (i - 1) / segments * TAU, i / segments * TAU
			local d0, d1 = u * cos(th0) + v * sin(th0), u * cos(th1) + v * sin(th1)
			for j = 1, tube do
				local j2 = j % tube + 1
				local ph0, ph1 = (j - 1) / tube * TAU, (j2 - 1) / tube * TAU
				local function nr(d: vector, ph: number): vector return d * cos(ph) + ax * sin(ph) end
				tri(rings[i][j], rings[i + 1][j], rings[i][j2], nr(d0, ph0), nr(d1, ph0), nr(d0, ph1), k, k, k, 0.1)
				tri(rings[i][j2], rings[i + 1][j], rings[i + 1][j2], nr(d0, ph1), nr(d1, ph0), nr(d1, ph1), k, k, k, 0.1)
			end
		end
	end

	-- Godot's Clay.stone_shape: a lumpy rock or a sandy mound on a cell, with
	-- loose grains (sand) or moss patches (rock) round its foot.
	function self.stone(at: vector, seed: number, sand: boolean, yaw: number?, scale: number?)
		local rng = Rng.new(seed)
		local sides = 12
		local s = scale or 1
		local turn = yaw or 0
		local phases = {}
		for j = 1, sides do phases[j] = rng.range(0.86, 1.12) end
		local height = if sand then rng.range(0.54, 0.72) else rng.range(0.69, 0.88)
		local rings: { { vector } } = {}
		for r = 0, 5 do
			local t = r / 6
			local radius = if sand then 0.48 * math.pow(max(0, 1 - t), 0.7) else 0.47 * math.pow(sin((t * 0.85 + 0.10) * pi), 0.36)
			local ring = {}
			for j = 1, sides do
				local a = (j - 1) * TAU / sides
				local jitter = rng.range(0.92, 1.08)
				local y = t * height + sin(a * 3 + seed) * 0.035 * sin(t * pi)
				local p = vec(cos(a) * radius * phases[j] * jitter + t * 0.07, y - 0.025, sin(a) * radius * phases[j] * jitter - t * 0.04)
				table.insert(ring, at + yawed(p * s, turn))
			end
			table.insert(rings, ring)
		end
		-- The top: a small flat ring for rock, nearly a point for sand.
		local top_r = if sand then 0.015 else 0.19
		local ring = {}
		for j = 1, sides do
			local a = (j - 1) * TAU / sides
			local p = vec(cos(a) * top_r * phases[j] + 0.07, height - 0.025, sin(a) * top_r * phases[j] - 0.04)
			table.insert(ring, at + yawed(p * s, turn))
		end
		table.insert(rings, ring)
		local color = if sand then M.hex("b68a50") else M.hex("88877d")
		self.rings(rings, color, if sand then 0.07 else 0.15, true, at + yawed(vec(0.07, height - 0.025, -0.04) * s, turn))
		for _ = 1, (if sand then 6 else 4) do
			local a = rng.float() * TAU
			local radius = rng.range(0.34, 0.45)
			local size = if sand then rng.range(0.035, 0.09) else rng.range(0.06, 0.16)
			local y = if sand then 0.015 else rng.range(0.06, 0.20)
			local col = if sand then M.hex("cfac70") else M.mix(M.hex("52632b"), M.hex("7b893c"), rng.float())
			self.ball(at + yawed(vec(cos(a) * radius, y, sin(a) * radius) * s, turn), vec(size, size * 0.45, size) * s, col, 0.1, 6, vec(rng.float(), a, rng.float()))
		end
	end

	function self.count(): number
		return n
	end
	function self.tris(): number
		return n / 3
	end
	function self.room(): number
		return (limit - n) / 3
	end
	function self.clear()
		n = 0
		self.dropped = 0
	end
	-- Collapse the unused triangles to a point, so the whole buffer can go
	-- to `world.reshape`.
	local filled = limit
	function self.close()
		if n < filled then buffer.fill(buf, n * 32, 0, (filled - n) * 32) end
		filled = n
	end
	return self
end

-- A reshapeable mesh entity for these shapes: made once (in init), refilled
-- with `world.reshape` whenever its contents change.
function M.mesh(max_tris: number, radius: number, opts: any?): number
	local o: any = { reshape = radius, solid = false, visible = false }
	if opts then for k, v in opts do o[k] = v end end
	local id, err = world.mesh({ { data = buffer.create(max_tris * 96), surface = M.SURFACE, roughness = 0.94 } }, o)
	if not id then error(`clay mesh: {err}`) end
	return id :: number
end

return M
