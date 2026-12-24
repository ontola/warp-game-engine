--!strict
-- One die as real geometry: a cube with round edges and corners and a
-- hollow bowl cut out for every pip, with a softly rounded lip, so light,
-- shadow and reflections fall into the pips as they do on a real die.
-- 1 m across, centred. Opposite faces add up to seven: +y 1, +x 2, +z 3,
-- -z 4, -x 5, -y 6. The uvs tell the shader (surface.wgsl kind 4) what it
-- paints: u is the distance from the pip's middle over its radius (1 or
-- more is ivory), v the depth in the bowl (0 to 1), plus 2 on the red one.
local v = vector.create

local Die = {}

local ROUND = 0.15 -- radius of the edges and corners
local FLAT = 0.5 - ROUND -- half the flat part of a face
local PITCH = 0.225 -- from pip to pip
local PIP = 0.088 -- radius of a pip's opening
local DEPTH = 0.056 -- how deep the bowl goes
local LIP = 0.014 -- how far the rounded lip reaches outside the opening
local SIDE = 8 -- steps along each side of a pip's square
local ARC = 8 -- steps round an edge
local BOWL = 6 -- rings in a bowl

-- Which of the 3 x 3 squares hold a pip (row by row).
local PIPS = {
	{ 5 }, { 1, 9 }, { 1, 5, 9 }, { 1, 3, 7, 9 }, { 1, 3, 5, 7, 9 }, { 1, 3, 4, 6, 7, 9 },
}
-- Each face's normal and the two directions along it (cross(a, b) = n).
local X, Y, Z = v(1, 0, 0), v(0, 1, 0), v(0, 0, 1)
local FACES = {
	{ n = Y, a = Z, b = X, value = 1 }, { n = -Y, a = X, b = Z, value = 6 },
	{ n = X, a = Y, b = Z, value = 2 }, { n = -X, a = Z, b = Y, value = 5 },
	{ n = Z, a = X, b = Y, value = 3 }, { n = -Z, a = Y, b = X, value = 4 },
}

local function build()
	local verts: { any } = {}
	local indices: { number } = {}
	local function vert(p: vector, n: vector, u: number, w: number): number
		table.insert(verts, { p, n, u, w })
		return #verts
	end
	-- A triangle that faces the way its normals point.
	local function tri(a: number, b: number, c: number)
		local A, B, C = verts[a], verts[b], verts[c]
		local face = vector.cross(B[1] - A[1], C[1] - A[1])
		if vector.dot(face, face) < 1e-14 then return end
		if vector.dot(face, A[2] + B[2] + C[2]) < 0 then b, c = c, b end
		table.insert(indices, a)
		table.insert(indices, b)
		table.insert(indices, c)
	end
	local function grid(rows: { { number } })
		for j = 1, #rows - 1 do
			local r0, r1 = rows[j], rows[j + 1]
			for i = 1, #r0 - 1 do
				tri(r0[i], r0[i + 1], r1[i + 1])
				tri(r0[i], r1[i + 1], r1[i])
			end
		end
	end

	-- The faces: nine squares each, plain or with a bowl.
	local cuts = { -FLAT, -PITCH / 2, PITCH / 2, FLAT }
	-- The bowl is a piece of a sphere through its rim and its floor.
	local ball = (PIP * PIP + DEPTH * DEPTH) / (2 * DEPTH)
	local rim = math.asin(PIP / ball)
	for _, f in FACES do
		local red = if f.value == 1 then 2 else 0
		local function on(x: number, y: number, down: number): vector
			return f.n * (0.5 - down) + f.a * x + f.b * y
		end
		for cell = 1, 9 do
			local i, j = (cell - 1) % 3 + 1, (cell - 1) // 3 + 1
			local x0, x1, y0, y1 = cuts[i], cuts[i + 1], cuts[j], cuts[j + 1]
			if not table.find(PIPS[f.value], cell) then
				local rows = {}
				for b = 0, SIDE do
					local row = {}
					for a = 0, SIDE do
						table.insert(row, vert(on(x0 + (x1 - x0) * a / SIDE, y0 + (y1 - y0) * b / SIDE, 0), f.n, 2, 0))
					end
					table.insert(rows, row)
				end
				grid(rows)
				continue
			end
			local cx, cy = (i - 2) * PITCH, (j - 2) * PITCH
			local count = SIDE * 4
			-- Rings from the square's edge inwards; each is closed.
			local rings: { { number } } = {}
			local function ring(place: (number, number, number) -> number)
				local row = {}
				for k = 0, count do
					local side, t = (k // SIDE) % 4, (k % SIDE) / SIDE
					local ex = if side == 0 then t elseif side == 1 then 1 elseif side == 2 then 1 - t else 0
					local ey = if side == 0 then 0 elseif side == 1 then t elseif side == 2 then 1 else 1 - t
					local angle = -math.pi * 0.75 + k / count * math.pi * 2
					table.insert(row, place(x0 + (x1 - x0) * ex, y0 + (y1 - y0) * ey, angle))
				end
				table.insert(rings, row)
			end
			local function round_ring(radius: number, down: number, tilt: number, u: number, w: number)
				ring(function(_, _, angle)
					local c, s = math.cos(angle), math.sin(angle)
					-- Normals lean towards the middle inside the bowl.
					local n = f.n * math.cos(tilt) - (f.a * c + f.b * s) * math.sin(tilt)
					return vert(on(cx + c * radius, cy + s * radius, down), n, u, w + red)
				end)
			end
			ring(function(x, y) return vert(on(x, y, 0), f.n, 2, red) end)
			-- The lip bends from flat into the bowl's slope.
			for _, t in { 0, 0.35, 0.7 } do
				round_ring(PIP + LIP * (1 - t), LIP * 0.45 * t * t, rim * t, 1 + LIP / PIP * (1 - t), 0)
			end
			local top = LIP * 0.45
			for k = 0, BOWL - 1 do
				local a = rim * (1 - k / BOWL)
				local down = ball * math.cos(a) - ball * math.cos(rim)
				round_ring(ball * math.sin(a), top + down, a, 1 - k / BOWL, down / DEPTH)
			end
			grid(rings)
			local floor = vert(on(cx, cy, top + DEPTH), f.n, 0, 1 + red)
			local last = rings[#rings]
			for k = 1, count do tri(last[k], last[k + 1], floor) end
		end
	end

	-- The twelve edges: quarter cylinders between two faces, split like
	-- the squares beside them.
	local steps = {}
	for c = 1, 3 do
		for k = 0, SIDE - 1 do table.insert(steps, cuts[c] + (cuts[c + 1] - cuts[c]) * k / SIDE) end
	end
	table.insert(steps, FLAT)
	for _, e in { { X, Y, Z }, { Y, Z, X }, { Z, X, Y } } do
		for _, sa in { -1, 1 } do
			for _, sb in { -1, 1 } do
				local rows = {}
				for k = 0, ARC do
					local a = k / ARC * math.pi / 2
					local n = e[1] * (sa * math.cos(a)) + e[2] * (sb * math.sin(a))
					local base = e[1] * (sa * FLAT) + e[2] * (sb * FLAT) + n * ROUND
					local row = {}
					for _, t in steps do table.insert(row, vert(base + e[3] * t, n, 2, 0)) end
					table.insert(rows, row)
				end
				grid(rows)
			end
		end
	end
	-- The eight corners: an eighth of a sphere each.
	for _, sx in { -1, 1 } do
		for _, sy in { -1, 1 } do
			for _, sz in { -1, 1 } do
				local rows = {}
				for j = 0, ARC do
					local up = j / ARC * math.pi / 2
					local row = {}
					for k = 0, ARC do
						local a = k / ARC * math.pi / 2
						local n = v(sx * math.cos(up) * math.cos(a), sy * math.sin(up), sz * math.cos(up) * math.sin(a))
						table.insert(row, vert(v(sx, sy, sz) * FLAT + n * ROUND, n, 2, 0))
					end
					table.insert(rows, row)
				end
				grid(rows)
			end
		end
	end

	local data = buffer.create(#verts * 32)
	for k, p in verts do
		local o = (k - 1) * 32
		buffer.writef32(data, o, p[1].x); buffer.writef32(data, o + 4, p[1].y); buffer.writef32(data, o + 8, p[1].z)
		buffer.writef32(data, o + 12, p[2].x); buffer.writef32(data, o + 16, p[2].y); buffer.writef32(data, o + 20, p[2].z)
		buffer.writef32(data, o + 24, p[3]); buffer.writef32(data, o + 28, p[4])
	end
	return { { data = data, indices = indices, surface = 4, roughness = 0.12 } }
end

local parts: any = nil

-- A die of `size` metres. Build it in init: a new mesh rebuilds the scene.
-- `reshape` keeps every triangle: levels of detail merge the flat faces with
-- the lips and leave smears in the gloss.
function Die.spawn(size: number): number
	parts = parts or build()
	return world.mesh(parts, { reshape = 0.9, pos = v(0, -500, 0), size = size, solid = false, visible = false, tag = "die" }) :: number
end

return Die
