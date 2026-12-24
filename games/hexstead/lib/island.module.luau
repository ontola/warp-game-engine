--!strict
-- The island on the TV: the ground of every field, the sea, the lake, and
-- what grows and stands on each field. Built in small steps (`job`), a
-- piece per tick, so the picture never stops; `I.build` returns a job to
-- call every tick until it returns true.
local Terrain = require("lib/terrain")
local Decor = require("lib/decor")
local v = vector.create

local I = {}

local HEX = Terrain.HEX
local STEP = 1.5 -- ground grid spacing, metres
local CHUNK = 64 -- grid cells per chunk side
local HORIZON = 14000 -- how far the sea runs, metres
local MARGIN = 46 -- metres of coast and sea floor around the outer fields

-- Board units (rules x, y) to world (x, z) on an island centred at `at`.
function I.world(isl, bx: number, by: number): vector
	local x, z = bx * HEX, by * HEX
	return v(isl.at.x + x, Terrain.height(isl.t, x, z), isl.at.z + z)
end

-- Ground height at local island coordinates.
function I.height(isl, x: number, z: number): number
	return Terrain.height(isl.t, x, z)
end

-- ------------------------------------------------------------ ground

-- Three weights of 5 bits in one number (vertex uvs keep about 16 bits).
local function bytes3(a: number, b: number, c: number): number
	return math.floor(a * 31 + 0.5) + math.floor(b * 31 + 0.5) * 32 + math.floor(c * 31 + 0.5) * 1024
end

-- One chunk of the ground grid: cells [i0, i0 + n) x [j0, j0 + n).
local function ground_chunk(isl, i0: number, j0: number, n: number, m: number)
	local t = isl.t
	local x0, z0 = isl.min_x, isl.min_z
	local W = n + 3 -- one extra sample each side for normals
	local hs, ua, ub = {}, {}, {}
	for jj = 0, m + 2 do
		for ii = 0, n + 2 do
			local x = x0 + (i0 + ii - 1) * STEP
			local z = z0 + (j0 + jj - 1) * STEP
			local h, w1, w2, w3, w4, w5, w6 = Terrain.sample(t, x, z)
			local k = jj * W + ii
			hs[k] = h
			ua[k] = bytes3(w1, w2, w3)
			ub[k] = bytes3(w4, w5, w6)
		end
	end
	local nv = (n + 1) * (m + 1)
	local buf = buffer.create(nv * 32)
	local o = 0
	for jj = 1, m + 1 do
		for ii = 1, n + 1 do
			local k = jj * W + ii
			local x = x0 + (i0 + ii - 1) * STEP
			local z = z0 + (j0 + jj - 1) * STEP
			local dx = (hs[k + 1] - hs[k - 1]) / (2 * STEP)
			local dz = (hs[k + W] - hs[k - W]) / (2 * STEP)
			local nl = math.sqrt(dx * dx + 1 + dz * dz)
			buffer.writef32(buf, o, x); buffer.writef32(buf, o + 4, hs[k]); buffer.writef32(buf, o + 8, z)
			buffer.writef32(buf, o + 12, -dx / nl); buffer.writef32(buf, o + 16, 1 / nl); buffer.writef32(buf, o + 20, -dz / nl)
			buffer.writef32(buf, o + 24, ua[k]); buffer.writef32(buf, o + 28, ub[k])
			o += 32
		end
	end
	local idx = table.create(n * m * 6)
	local c = 1
	for j = 0, m - 1 do
		for i = 0, n - 1 do
			local a = j * (n + 1) + i + 1
			local b = a + 1
			local d = a + (n + 1)
			local e = d + 1
			idx[c], idx[c + 1], idx[c + 2] = a, d, b
			idx[c + 3], idx[c + 4], idx[c + 5] = b, d, e
			c += 6
		end
	end
	local id, err = world.mesh({ { data = buf, indices = idx, surface = 1, roughness = 0.9 } }, { pos = isl.at, tag = "ground", reshape = 400 })
	if not id then error(err) end
	table.insert(isl.ids, id)
end

-- The sea: one grid, fine over the shelf and coarser out to the horizon,
-- each vertex carrying the depth of the sea floor under it.
local function sea_axis(lo: number, hi: number): { number }
	local out = {}
	local x = lo - 6
	local stepv = 30
	local far = {}
	while x > -HORIZON do
		table.insert(far, 1, x)
		x -= stepv
		stepv *= 1.3
	end
	for _, f in far do table.insert(out, f) end
	x = lo
	while x < hi do
		table.insert(out, x)
		x += 6
	end
	stepv = 30
	x = hi
	while x < HORIZON do
		table.insert(out, x)
		x += stepv
		stepv *= 1.3
	end
	return out
end

local function sea(isl)
	local t = isl.t
	local xs = sea_axis(isl.min_x - 60, isl.max_x + 60)
	local zs = sea_axis(isl.min_z - 60, isl.max_z + 60)
	local nx, nz = #xs, #zs
	local buf = buffer.create(nx * nz * 32)
	local o = 0
	for j = 1, nz do
		for i = 1, nx do
			local x, z = xs[i], zs[j]
			local far = math.max(math.abs(x), math.abs(z))
			local depth = if far > 420 then math.min(14 + far * 0.01, 40) else -Terrain.height(t, x, z)
			buffer.writef32(buf, o, x); buffer.writef32(buf, o + 4, 0); buffer.writef32(buf, o + 8, z)
			buffer.writef32(buf, o + 12, 0); buffer.writef32(buf, o + 16, 1); buffer.writef32(buf, o + 20, 0)
			buffer.writef32(buf, o + 24, depth); buffer.writef32(buf, o + 28, 0)
			o += 32
		end
	end
	local idx = {}
	for j = 0, nz - 2 do
		for i = 0, nx - 2 do
			local a = j * nx + i + 1
			local d = a + nx
			table.insert(idx, a); table.insert(idx, d); table.insert(idx, a + 1)
			table.insert(idx, a + 1); table.insert(idx, d); table.insert(idx, d + 1)
		end
	end
	local id, err = world.mesh({ { data = buf, indices = idx, surface = 2, roughness = 0.1 } }, { pos = isl.at, tag = "sea" })
	if not id then error(err) end
	table.insert(isl.ids, id)
end

-- The lake's water: a disc over the bowl in the lake field.
local function lake(isl, tile)
	local cx, cz = Terrain.center(tile.q, tile.r)
	local level = Terrain.BASE - Terrain.LAKE_DROP
	local rings, sides = 8, 36
	local R = Terrain.INNER * 0.9
	local pts = {}
	local buf = buffer.create((rings * sides + 1) * 32)
	local o = 0
	local function put(x: number, z: number)
		local depth = level - Terrain.height(isl.t, x, z)
		buffer.writef32(buf, o, x); buffer.writef32(buf, o + 4, level); buffer.writef32(buf, o + 8, z)
		buffer.writef32(buf, o + 12, 0); buffer.writef32(buf, o + 16, 1); buffer.writef32(buf, o + 20, 0)
		buffer.writef32(buf, o + 24, depth); buffer.writef32(buf, o + 28, 0)
		o += 32
	end
	put(cx, cz)
	for i = 1, rings do
		for k = 0, sides - 1 do
			local a = k / sides * math.pi * 2
			put(cx + math.cos(a) * R * i / rings, cz + math.sin(a) * R * i / rings)
		end
	end
	local idx = {}
	for k = 0, sides - 1 do
		table.insert(idx, 1); table.insert(idx, 2 + (k + 1) % sides); table.insert(idx, 2 + k)
	end
	for i = 1, rings - 1 do
		for k = 0, sides - 1 do
			local a = 2 + (i - 1) * sides + k
			local b = 2 + (i - 1) * sides + (k + 1) % sides
			local c = a + sides
			local d = b + sides
			table.insert(idx, a); table.insert(idx, b); table.insert(idx, d)
			table.insert(idx, a); table.insert(idx, d); table.insert(idx, c)
		end
	end
	local id = world.mesh({ { data = buf, indices = idx, surface = 2, roughness = 0.1 } }, { pos = isl.at, tag = "lake", reshape = 400 })
	table.insert(isl.ids, id :: number)
end

-- ------------------------------------------------------------ build

-- A new island for the rules' game `g`, centred at world point `at`.
-- Returns the island and a job: call job() every tick until it returns true.
function I.build(g, at: vector, seed: number)
	local t = Terrain.new(g.tiles, seed)
	local isl: any = { g = g, t = t, at = at, ids = {}, plants = {}, props = {}, pieces = {}, ready = false, seed = seed }
	local min_x, max_x, min_z, max_z = math.huge, -math.huge, math.huge, -math.huge
	for _, tile in g.tiles do
		local x, z = Terrain.center(tile.q, tile.r)
		min_x, max_x = math.min(min_x, x), math.max(max_x, x)
		min_z, max_z = math.min(min_z, z), math.max(max_z, z)
	end
	isl.min_x = min_x - HEX - MARGIN
	isl.max_x = max_x + HEX + MARGIN
	isl.min_z = min_z - HEX - MARGIN
	isl.max_z = max_z + HEX + MARGIN
	local ni = math.ceil((isl.max_x - isl.min_x) / STEP)
	local nj = math.ceil((isl.max_z - isl.min_z) / STEP)
	local steps = {}
	for j0 = 0, nj - 1, CHUNK do
		for i0 = 0, ni - 1, CHUNK do
			table.insert(steps, function() ground_chunk(isl, i0, j0, math.min(CHUNK, ni - i0), math.min(CHUNK, nj - j0)) end)
		end
	end
	table.insert(steps, function() sea(isl) end)
	for _, tile in g.tiles do
		if tile.res == "" then table.insert(steps, function() lake(isl, tile) end) end
	end
	-- Then what grows and stands on each field.
	table.insert(steps, function()
		for _, f in Decor.steps(isl) do table.insert(steps, f) end
	end)
	isl.total = #steps
	local k = 0
	local function job(): boolean
		if k >= #steps then
			isl.ready = true
			return true
		end
		k += 1
		steps[k]()
		isl.progress = k / math.max(#steps, isl.total)
		return false
	end
	return isl, job
end

function I.remove(isl)
	for _, id in isl.ids do world.remove(id) end
	for _, id in isl.plants do plants.remove(id) end
	isl.ids, isl.plants = {}, {}
end

function I.tick(isl, dt: number, t: number)
	Decor.tick(isl, dt, t)
end

return I
