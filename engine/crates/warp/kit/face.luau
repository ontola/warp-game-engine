--!strict
-- Player portraits on things in the world: parts for world.mesh that show a
-- picture slot (players.show_face says whose). Lay them just off the surface
-- they decorate.
--
--   local face = require("kit/face")
--   local medal = world.mesh({ face.disc(1, 0.3) }, { pos = v(0, 2, 0) })
--   players.show_face(1, p.id)
--
-- or a whole banner that waves:
--
--   local flag = face.banner({ slot = 1, width = 1, height = 1.6, color = "#8e1f17", trim = "#d9a441" })
--   world.set(flag.id, { pos = v(0, 3, 0) }) -- the middle of its crossbar
--   flag.wave(game.time()) -- each tick
local M = {}

-- A flat square of `size` metres round the origin, facing -Z (yaw turns it).
-- opts: color (tint), roughness.
function M.disc(slot: number, size: number, opts: any?): any
	local h = size / 2
	return M.sheet(slot, function(u, w) return vector.create(h - u * size, h - w * size, 0), vector.create(0, 0, -1) end, 1, 1, opts)
end

-- The picture bent over any surface: `at(u, v)` gives the position and the
-- normal for each point of the picture, u from its left and v from its top
-- (0..1), sampled on a grid of cols x rows quads (default 8 x 8). For a mesh
-- with `reshape`, rewrite it each tick with M.data and the same grid.
function M.sheet(slot: number, at: (number, number) -> (vector, vector), cols: number?, rows: number?, opts: any?): any
	local nx, ny = cols or 8, rows or 8
	local indices = {}
	for j = 0, ny - 1 do
		for i = 0, nx - 1 do
			local a = j * (nx + 1) + i + 1
			local b, c, d = a + 1, a + nx + 1, a + nx + 2
			for _, k in { a, c, b, b, c, d } do table.insert(indices, k) end
		end
	end
	local o = opts or {}
	return { data = M.data(at, nx, ny), indices = indices, face = slot, color = o.color, roughness = o.roughness or 0.85 }
end

-- The packed vertices of M.sheet, for world.reshape(id, part, data).
function M.data(at: (number, number) -> (vector, vector), cols: number?, rows: number?): buffer
	local nx, ny = cols or 8, rows or 8
	local out = buffer.create((nx + 1) * (ny + 1) * 32)
	local o = 0
	for j = 0, ny do
		for i = 0, nx do
			local u, w = i / nx, j / ny
			local p, n = at(u, w)
			for k, x in { p.x, p.y, p.z, n.x, n.y, n.z, u, w } do buffer.writef32(out, o + (k - 1) * 4, x) end
			o += 32
		end
	end
	return out
end

-- A coin or medallion of `size` metres across with the picture struck in its
-- middle, facing -Z: two parts. opts: color, metal, roughness, surface (of
-- the coin), picture (its share of the coin; 0.8).
function M.medal(slot: number, size: number, opts: any?): { any }
	local o = opts or {}
	local r, n = size / 2, 28
	-- Radius and height over the back, from the middle of the face outwards.
	local profile = { { 0, 0.05 }, { 0.80, 0.05 }, { 0.85, 0.11 }, { 0.93, 0.13 }, { 1, 0.08 }, { 1, 0 } }
	local pos, nor, idx = {}, {}, {}
	for i = 1, #profile - 1 do
		local a, b = profile[i], profile[i + 1]
		local slope = vector.normalize(vector.create(a[2] - b[2], b[1] - a[1], 0))
		for k = 0, n do
			local t = k / n * math.pi * 2
			local c, s = math.cos(t), math.sin(t)
			-- A hair wider than nothing in the middle: no empty triangles.
			for _, p in { a, b } do
				local q = math.max(p[1], 0.002) * r
				table.insert(pos, vector.create(c * q, s * q, -p[2] * r))
				table.insert(nor, vector.create(c * slope.x, s * slope.x, -slope.y))
			end
			if k > 0 then
				local e = #pos
				for _, q in { e - 3, e - 1, e - 2, e - 1, e, e - 2 } do table.insert(idx, q) end
			end
		end
	end
	local picture = M.disc(slot, size * (o.picture or 0.8), { roughness = 0.6 })
	for i = 0, 3 do buffer.writef32(picture.data, i * 32 + 8, -0.075 * r) end
	return {
		{ positions = pos, normals = nor, indices = idx, color = o.color or "#c08a3a", metal = o.metal or 1, roughness = o.roughness or 0.35, surface = o.surface },
		picture,
	}
end

-- A hanging banner with the picture on both sides, ready to wave; it faces
-- -Z from the middle of its crossbar. Make it in init. o: slot, width,
-- height, color (cloth), trim (its border), surface (of the cloth), size (the
-- picture's, of the width; 0.95), tag.
-- Returns { id, wave = function(t, wind?) } (wind 1 is a light breeze).
function M.banner(o: any): any
	local w, h, nx, ny = o.width, o.height, 6, 9
	local size = (o.size or 0.95) * w
	local sin, abs = math.sin, math.abs
	local t, wind = 0, 1
	-- Out of the plane at `x` across and `y` down, and its slopes.
	local function bend(x: number, y: number): (number, number, number)
		local a, b = x * 4.2 / w + y * 2.6 / h - t * 2.3, y * 6.5 / h - t * 3.1
		local k = 0.055 * h * wind
		local d = y / h
		local s = 0.45 * sin(a) + 0.55 * sin(b)
		local ca, cb = 0.45 * math.cos(a), 0.55 * math.cos(b)
		return k * d * s, k * d * ca * 4.2 / w, k * (s / h + d * (ca * 2.6 / h + cb * 6.5 / h))
	end
	-- One side of a layer: `lift` off the cloth's middle.
	local function layer(side: number, lift: number, inset: number, picture: boolean): (number, number) -> (vector, vector)
		return function(u: number, q: number): (vector, vector)
			local x, y
			if picture then
				x, y = (u - 0.5) * size, h * 0.43 + (q - 0.5) * size
			else
				x = (u - 0.5) * (w - 2 * inset)
				-- A swallowtail.
				y = inset + q * (h * (1 - 0.18 * (1 - abs(2 * u - 1))) - 2 * inset)
			end
			-- Seen from behind, left is right.
			x *= side
			local z, sx, sy = bend(x, y)
			local n = vector.normalize(vector.create(sx, sy, -1)) * side
			return vector.create(-x, -y, -z) + n * lift, n
		end
	end
	-- The cloth is the same for both sides, so each point is worked out once
	-- and written twice, over the packed vertices the mesh began with.
	local layers, parts = {}, {}
	for k, l in { { 0.004, 0, false, o.trim or "#d9a441" }, { 0.010, 0.05 * w, false, o.color }, { 0.016, 0, true } } do
		local made = { lift = l[1], points = {} }
		for s, side in { 1, -1 } do
			local part = M.sheet(o.slot, layer(side, l[1] :: number, l[2] :: number, l[3] :: boolean), nx, ny)
			if not l[3] then
				part.face, part.color, part.surface, part.roughness = nil, l[4], o.surface, 0.9
			end
			local at = (s - 1) * 3 + k
			parts[at] = part
			made[s] = { part = at, data = part.data }
		end
		for j = 0, ny do
			for i = 0, nx do
				local p = layer(1, 0, l[2] :: number, l[3] :: boolean)(i / nx, j / ny)
				local x, y = -p.x, -p.y
				-- Where it is in the front's and in the back's vertices.
				local front, back = (j * (nx + 1) + i) * 32, (j * (nx + 1) + nx - i) * 32
				table.insert(made.points, { x, y, x * 4.2 / w + y * 2.6 / h, y * 6.5 / h, y / h, front, back })
			end
		end
		table.insert(layers, made)
	end
	local cos, sqrt, write = math.cos, math.sqrt, buffer.writef32
	local ax, ay, by = 4.2 / w, 2.6 / h, 6.5 / h
	local function wave()
		local k, ta, tb = 0.055 * h * wind, t * 2.3, t * 3.1
		for _, l in layers do
			local lift, front, back = l.lift, l[1].data, l[2].data
			for _, p in l.points do
				local a, b, d = p[3] - ta, p[4] - tb, p[5]
				local ca, cb = 0.45 * cos(a), 0.55 * cos(b)
				local s = 0.45 * sin(a) + 0.55 * sin(b)
				local sx, sy = k * d * ca * ax, k * (s / h + d * (ca * ay + cb * by))
				local nz = -1 / sqrt(sx * sx + sy * sy + 1)
				local nx_, ny_ = -sx * nz, -sy * nz
				local x, y, z = -p[1], -p[2], -k * d * s
				local f, g = p[6], p[7]
				write(front, f, x + nx_ * lift)
				write(front, f + 4, y + ny_ * lift)
				write(front, f + 8, z + nz * lift)
				write(front, f + 12, nx_)
				write(front, f + 16, ny_)
				write(front, f + 20, nz)
				write(back, g, x - nx_ * lift)
				write(back, g + 4, y - ny_ * lift)
				write(back, g + 8, z - nz * lift)
				write(back, g + 12, -nx_)
				write(back, g + 16, -ny_)
				write(back, g + 20, -nz)
			end
		end
	end
	local id, err = world.mesh(parts, { reshape = math.sqrt(h * h + w * w / 4) + 0.2 * h, tag = o.tag, solid = false })
	assert(id, err)
	return {
		id = id,
		wave = function(time: number, strength: number?)
			t, wind = time, strength or 1
			wave()
			for _, l in layers do
				world.reshape(id, l[1].part, l[1].data)
				world.reshape(id, l[2].part, l[2].data)
			end
		end,
	}
end

return M
