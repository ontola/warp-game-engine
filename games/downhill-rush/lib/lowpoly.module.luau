--!strict
-- Flat-shaded triangle soup, written straight into a buffer in the layout
-- `world.reshape` takes (32 bytes a vertex: position, normal, uv). Every
-- triangle has its own colour, or one per corner: the colour rides in uv.x
-- as 8-bit r, g and b packed into one number, and surface.wgsl unpacks it.
-- uv.y picks the finish (0 matte, 1 glossy, 2 water; 5 to 8 are smooth:
-- cloth, paint, metal, rubber, for `pipe`, `lathe` and `patch`).
--
-- Positions are vectors in the mesh's own space.

local floor, sin, cos, sqrt, abs, min, max, pi = math.floor, math.sin, math.cos, math.sqrt, math.abs, math.min, math.max, math.pi
local vec = vector.create
local cross, dot, normalize, magnitude = vector.cross, vector.dot, vector.normalize, vector.magnitude
local writef32 = buffer.writef32
local TAU = pi * 2
local UP = vec(0, 1, 0)
local RIGHT = vec(1, 0, 0)
local X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)

-- sRGB 0..1 colour to the packed number.
local function pack(c: vector): number
	local r, g, b = c.x, c.y, c.z
	r = if r < 0 then 0 elseif r > 1 then 1 else r
	g = if g < 0 then 0 elseif g > 1 then 1 else g
	b = if b < 0 then 0 elseif b > 1 then 1 else b
	return floor(r * 255 + 0.5) + floor(g * 255 + 0.5) * 256 + floor(b * 255 + 0.5) * 65536
end

local function hex(h: string): vector
	local n = tonumber(h, 16) :: number
	return vec(floor(n / 65536) / 255, floor(n / 256) % 256 / 255, n % 256 / 255)
end

local ONE = vec(1, 1, 1)
local function lightened(c: vector, amount: number): vector
	return c + (ONE - c) * amount
end
local function darkened(c: vector, amount: number): vector
	return c * (1 - amount)
end
local function shade(c: vector, amount: number): vector
	return if amount > 0 then lightened(c, amount) else darkened(c, -amount)
end
local function mix(a: vector, b: vector, t: number): vector
	return a + (b - a) * t
end

local function new(max_tris: number)
	local buf = buffer.create(max_tris * 96)
	local limit = max_tris * 3
	local n = 0 -- Vertices written.
	local finish = 0
	local self = { buf = buf, dropped = 0 }

	local function put(p: vector, nr: vector, col: number)
		local o = n * 32
		writef32(buf, o, p.x)
		writef32(buf, o + 4, p.y)
		writef32(buf, o + 8, p.z)
		writef32(buf, o + 12, nr.x)
		writef32(buf, o + 16, nr.y)
		writef32(buf, o + 20, nr.z)
		writef32(buf, o + 24, col)
		writef32(buf, o + 28, finish)
		n += 1
	end

	-- A triangle facing away from `inside` (or up without one), with a colour
	-- per corner.
	local function tri3(a: vector, b: vector, c: vector, ca: vector, cb: vector, cc: vector, inside: vector?)
		local nr = cross(b - a, c - a)
		local l2 = dot(nr, nr)
		if l2 < 1e-12 then return end
		if n + 3 > limit then
			self.dropped += 1
			return
		end
		nr /= sqrt(l2)
		local flip
		if inside then
			flip = dot(nr, (a + b + c) / 3 - inside) < 0
		else
			flip = nr.y < 0
		end
		if flip then
			nr = -nr
			b, c = c, b
			cb, cc = cc, cb
		end
		put(a, nr, pack(ca))
		put(b, nr, pack(cb))
		put(c, nr, pack(cc))
	end

	local function tri(a: vector, b: vector, c: vector, col: vector, inside: vector?)
		tri3(a, b, c, col, col, col, inside)
	end

	local function quad(a: vector, b: vector, c: vector, d: vector, col: vector, inside: vector?)
		tri3(a, b, c, col, col, col, inside)
		tri3(a, c, d, col, col, col, inside)
	end

	-- Cone or truncated cone along `up` (a unit vector), starting at `base`.
	-- `caps` false leaves the ends open (nobody sees under a tree).
	local function cone(base: vector, r0: number, r1: number, height: number, segments: number, col: vector, bx: vector?, by: vector?, bz: vector?, shading: number?, rng: any?, caps: boolean?)
		local ax, ay, az = bx or X, by or Y, bz or Z
		local up = ay * height
		local centre = base + up * 0.5
		local ring0, ring1 = table.create(segments), table.create(segments)
		for i = 0, segments - 1 do
			local a = TAU * i / segments
			local dir = ax * cos(a) + az * sin(a)
			local j = if rng then rng.range(0.85, 1.15) else 1.0
			ring0[i + 1] = base + dir * (r0 * j)
			ring1[i + 1] = base + up + dir * (r1 * j)
		end
		local sh = shading or 0.0
		for i = 1, segments do
			local k = i % segments + 1
			local c = if sh ~= 0 then shade(col, sh * sin(TAU * (i - 1) / segments)) else col
			if r1 <= 0.001 then
				tri(ring0[i], ring0[k], base + up, c, centre)
			else
				quad(ring0[i], ring0[k], ring1[k], ring1[i], c, centre)
			end
		end
		if caps ~= false then
			local under = shade(col, -0.2)
			for i = 2, segments - 1 do
				tri(ring0[1], ring0[i], ring0[i + 1], under, centre)
				if r1 > 0.001 then tri(ring1[1], ring1[i], ring1[i + 1], col, centre) end
			end
		end
	end

	local FACES = { { 1, 2, 4, 3 }, { 5, 6, 8, 7 }, { 1, 2, 6, 5 }, { 3, 4, 8, 7 }, { 1, 3, 7, 5 }, { 2, 4, 8, 6 } }
	local corners = table.create(8)
	local function box(centre: vector, size: vector, col: vector, bx: vector?, by: vector?, bz: vector?)
		local hx, hy, hz = (bx or X) * (size.x * 0.5), (by or Y) * (size.y * 0.5), (bz or Z) * (size.z * 0.5)
		local i = 1
		for z = -1, 1, 2 do
			for y = -1, 1, 2 do
				for x = -1, 1, 2 do
					corners[i] = centre + hx * x + hy * y + hz * z
					i += 1
				end
			end
		end
		for _, f in FACES do
			quad(corners[f[1]], corners[f[2]], corners[f[3]], corners[f[4]], col, centre)
		end
	end

	-- A box spanning two points, for struts, limbs and posts.
	local function beam(a: vector, b: vector, thickness: number, col: vector)
		local dir = b - a
		local len = magnitude(dir)
		if len < 0.001 then return end
		local z = dir / len
		local x = normalize(cross(z, if abs(z.y) < 0.95 then UP else RIGHT))
		local y = normalize(cross(z, x))
		box((a + b) * 0.5, vec(thickness, thickness, len), col, x, y, z)
	end

	-- A lumpy low-poly blob: rocks, bushes, heads.
	local function blob(centre: vector, radius: vector, col: vector, rng: any?, rings: number?, segments: number?, jitter: number?)
		local nr, ns, jit = rings or 3, segments or 6, jitter or 0.18
		local pts = table.create(nr + 1)
		for r = 0, nr do
			local row = table.create(ns)
			local phi = pi * r / nr
			local sp, cp = sin(phi), cos(phi)
			for i = 0, ns - 1 do
				local a = TAU * (i + (if r % 2 == 1 then 0.5 else 0.0)) / ns
				local j = 1.0 + (if rng and r > 0 and r < nr then rng.range(-jit, jit) else 0.0)
				row[i + 1] = centre + vec(sp * cos(a), cp, sp * sin(a)) * radius * j
			end
			pts[r + 1] = row
		end
		for r = 1, nr do
			for i = 1, ns do
				local k = i % ns + 1
				local c = if rng then lightened(col, rng.range(-0.04, 0.08)) else col
				local a, b, cc, d = pts[r][i], pts[r][k], pts[r + 1][k], pts[r + 1][i]
				if r == 1 then
					tri(a, cc, d, c, centre)
				elseif r == nr then
					tri(a, b, d, c, centre)
				else
					quad(a, b, cc, d, c, centre)
				end
			end
		end
	end

	-- A tyre: a coarse torus around `centre` in the plane across `axis`
	-- (`u` and `v` span that plane).
	local SIDES = { { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, 1 } }
	local function ring(centre: vector, radius: number, tube: number, col: vector, segments: number, axis: vector, u: vector, v: vector)
		for i = 0, segments - 1 do
			local a0, a1 = TAU * i / segments, TAU * (i + 1) / segments
			local d0 = u * cos(a0) + v * sin(a0)
			local d1 = u * cos(a1) + v * sin(a1)
			local mid = centre + normalize(d0 + d1) * radius
			for j = 1, 4 do
				local s0, s1 = SIDES[j], SIDES[j % 4 + 1]
				local p00 = centre + d0 * (radius + s0[2] * tube) + axis * (s0[1] * tube)
				local p01 = centre + d0 * (radius + s1[2] * tube) + axis * (s1[1] * tube)
				local p10 = centre + d1 * (radius + s0[2] * tube) + axis * (s0[1] * tube)
				local p11 = centre + d1 * (radius + s1[2] * tube) + axis * (s1[1] * tube)
				quad(p00, p10, p11, p01, col, mid)
			end
		end
	end

	-- The top half of an ellipsoid, open at the bottom: helmets and caps.
	local function dome(centre: vector, radius: vector, col: vector, rings: number, segments: number)
		local pts = table.create(rings + 1)
		for r = 0, rings do
			local row = table.create(segments)
			local phi = pi * 0.5 * r / rings
			for i = 0, segments - 1 do
				local a = TAU * i / segments
				row[i + 1] = centre + vec(sin(phi) * cos(a), cos(phi), sin(phi) * sin(a)) * radius
			end
			pts[r + 1] = row
		end
		for r = 1, rings do
			for i = 1, segments do
				local k = i % segments + 1
				if r == 1 then
					tri(pts[1][i], pts[2][k], pts[2][i], col, centre)
				else
					quad(pts[r][i], pts[r][k], pts[r + 1][k], pts[r + 1][i], col, centre)
				end
			end
		end
	end

	-- A triangle with a normal per corner, for smooth shapes.
	local function smooth(a: vector, b: vector, c: vector, na: vector, nb: vector, nc: vector, col: vector)
		local face = cross(b - a, c - a)
		if dot(face, face) < 1e-14 then return end
		if n + 3 > limit then
			self.dropped += 1
			return
		end
		if dot(face, na + nb + nc) < 0 then
			b, c, nb, nc = c, b, nc, nb
		end
		local k = pack(col)
		put(a, na, k)
		put(b, nb, k)
		put(c, nc, k)
	end

	-- A smooth grid of points `rows[r][i]` with `normals[r][i]`; `closed`
	-- joins the last column to the first. `colour(r, i)` paints a cell.
	local function patch(rows: { { vector } }, normals: { { vector } }, closed: boolean, colour: (number, number) -> vector)
		for r = 1, #rows - 1 do
			local p, q, np, nq = rows[r], rows[r + 1], normals[r], normals[r + 1]
			for i = 1, if closed then #p else #p - 1 do
				local k = i % #p + 1
				local c = colour(r, i)
				smooth(p[i], p[k], q[k], np[i], np[k], nq[k], c)
				smooth(p[i], q[k], q[i], np[i], nq[k], nq[i], c)
			end
		end
	end

	-- A round tube through `path`, bent smoothly. `radii` holds one radius
	-- per point (or one for all); `flat` squashes it across X.
	local function pipe(path: { vector }, radii: number | { number }, segments: number, col: vector, flat: number?)
		local rows, normals = {}, {}
		local side: vector? = nil
		local squash = flat or 1.0
		for i, p in path do
			local along = normalize(path[min(i + 1, #path)] - path[max(i - 1, 1)])
			local ref = side or (if abs(along.x) < 0.9 then X else Y)
			local u = normalize(ref - along * dot(ref, along))
			local v = cross(along, u)
			side = u
			local r = if type(radii) == "table" then radii[i] else radii
			local row, nrow = table.create(segments), table.create(segments)
			for k = 0, segments - 1 do
				local a = TAU * k / segments
				local ca, sa = cos(a), sin(a)
				row[k + 1] = p + u * (ca * r * squash) + v * (sa * r)
				nrow[k + 1] = normalize(u * (ca / squash) + v * sa)
			end
			rows[i], normals[i] = row, nrow
		end
		patch(rows, normals, true, function() return col end)
		-- Ends.
		for e = 1, #path, max(#path - 1, 1) do
			local out = normalize(path[e] - path[if e == 1 then 2 else e - 1])
			for k = 2, segments - 1 do smooth(rows[e][1], rows[e][k], rows[e][k + 1], out, out, out, col) end
		end
	end

	-- `profile` (points as {along the axis, radius}) turned about `axis`
	-- through `centre`; its corners stay sharp when `sharp`.
	local function lathe(centre: vector, axis: vector, profile: { { number } }, segments: number, col: vector, sharp: boolean?)
		local u = normalize(cross(axis, if abs(axis.y) < 0.9 then Y else X))
		local v = cross(axis, u)
		local function slope(i: number): (number, number)
			local a, b = profile[max(i, 1)], profile[min(i + 1, #profile)]
			local da, dr = b[1] - a[1], b[2] - a[2]
			local l = sqrt(da * da + dr * dr)
			if l < 1e-9 then return 0, 1 end
			return -dr / l, da / l
		end
		local function row(q: { number }, na: number, nr: number): ({ vector }, { vector })
			local points, normals = table.create(segments), table.create(segments)
			for k = 0, segments - 1 do
				local a = TAU * k / segments
				local d = u * cos(a) + v * sin(a)
				points[k + 1], normals[k + 1] = centre + axis * q[1] + d * q[2], normalize(axis * na + d * nr)
			end
			return points, normals
		end
		for i = 1, #profile - 1 do
			local a0, r0 = slope(i)
			local a1, r1 = a0, r0
			if not sharp then
				if i > 1 then
					local a, r = slope(i - 1)
					a0, r0 = a0 + a, r0 + r
				end
				if i < #profile - 1 then
					local a, r = slope(i + 1)
					a1, r1 = a1 + a, r1 + r
				end
			end
			local p, np = row(profile[i], a0, r0)
			local q, nq = row(profile[i + 1], a1, r1)
			patch({ p, q }, { np, nq }, true, function() return col end)
		end
	end

	self.pipe, self.lathe, self.patch, self.smooth = pipe, lathe, patch, smooth
	self.tri, self.tri3, self.quad, self.cone, self.box, self.beam, self.blob, self.ring, self.dome = tri, tri3, quad, cone, box, beam, blob, ring, dome
	function self.finish(f: number)
		finish = f
	end
	function self.count(): number
		return n
	end
	function self.room(): number
		return (limit - n) / 3
	end
	-- Start over; `close` then hides whatever the last shape left behind.
	function self.clear()
		n = 0
		finish = 0
		self.dropped = 0
	end
	-- Collapse the unused triangles to a point, so the whole buffer can be
	-- handed to `world.reshape`.
	local filled = 0
	function self.close()
		if n < filled then buffer.fill(buf, n * 32, 0, (filled - n) * 32) end
		filled = n
	end
	return self
end

return { new = new, pack = pack, hex = hex, lightened = lightened, darkened = darkened, shade = shade, mix = mix }
