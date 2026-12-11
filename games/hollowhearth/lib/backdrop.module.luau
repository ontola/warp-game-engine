-- Parallax behind the world: three silhouettes at depth, a treeline, hills
-- and mountains, each following the surface of the biome in front of it.
-- The camera's perspective moves them slower the further back they stand.
-- surface.wgsl draws them soft and hazed toward the sky colour (materials
-- 60 + layer * 4 + biome), so the far ones melt into the sky.
-- The final sheet is the paper sky behind the three silhouettes.

local World = require("lib/world")

local floor, max, abs = math.floor, math.max, math.abs

local M = {}

-- z (metres behind the world), column step, extra width beyond the world.
local LAYERS = {
	{ z = -11, step = 0.5, pad = 40 }, -- treeline
	{ z = -38, step = 2.0, pad = 160 },
	{ z = -130, step = 4.0, pad = 700 },
}

local function hash(i: number): number
	local h = (i * 374761393 + 668265263) % 2147483647
	h = (h * 1274126177) % 2147483647
	return (h % 100000) / 100000
end

local function vnoise(x: number, seed: number): number
	local i = floor(x)
	local f = x - i
	local a, b = hash(i + seed * 7919), hash(i + 1 + seed * 7919)
	f = f * f * (3 - 2 * f)
	return a + (b - a) * f
end

local function fbm(x: number, seed: number): number
	return vnoise(x, seed) * 0.55 + vnoise(x * 2.1, seed + 1) * 0.3 + vnoise(x * 4.3, seed + 2) * 0.15
end

-- The surface, smoothed over +-r metres.
local function smooth(x: number, r: number): number
	local s, n = 0, 0
	local W = World.W
	for dx = -r, r, max(1, r // 6) do
		s += World.surface(math.clamp(x + dx, 0, W - 1))
		n += 1
	end
	return s / n
end

-- The height of layer l at x.
local function height(l: number, x: number, seed: number): number
	if l == 1 then
		-- A forest canopy: a bumpy band, spikes of pines where they grow.
		local base = smooth(x, 10)
		local b = World.biome(math.clamp(x, 0, World.W - 1))
		local trees = b and b.trees and b.trees > 0
		local h = base + 1 + fbm(x / 9, seed) * 2
		if trees then
			h = base + 4 + fbm(x / 7, seed) * 3.5 + fbm(x / 1.9, seed + 3) * 1.6
			if b.tree == "pine" then
				local cell = floor(x / 1.6)
				for c = cell - 2, cell + 2 do
					local cx = (c + 0.5 + (hash(c * 3 + 1) - 0.5) * 0.6) * 1.6
					local top = base + 6 + hash(c * 7 + 2) * 5
					h = max(h, top - abs(x - cx) * 2.6)
				end
			end
		end
		return h
	elseif l == 2 then
		return smooth(x, 40) + 6 + fbm(x / 70, seed + 5) * 16 + fbm(x / 13, seed + 6) * 2.5
	end
	local ridge = 1 - abs(fbm(x / 260, seed + 9) * 2 - 1)
	return 440 + ridge * ridge * 95 + fbm(x / 40, seed + 11) * 10
end

local ids: { number } = {}

function M.init(surface_kind: number, seed: number)
	table.clear(ids)
	local W = World.W
	local v = vector.create
	local sky_uv = v(72 * 4, 0, 0)
	local normal = v(0, 0, 1)
	local sky_id, sky_error = world.mesh({ {
		positions = { v(-750, -300, -170), v(W + 750, -300, -170), v(W + 750, 1050, -170), v(-750, 1050, -170) },
		normals = { normal, normal, normal, normal },
		uvs = { sky_uv, sky_uv, sky_uv, sky_uv },
		indices = { 1, 2, 3, 1, 3, 4 },
		surface = surface_kind, roughness = 1,
	} }, { tag = "paper-sky", solid = false })
	assert(sky_id, sky_error)
	for l, L in LAYERS do
		local x0, x1 = -L.pad, W + L.pad
		local cols = floor((x1 - x0) / L.step)
		-- Share each vertical edge inside a biome. Duplicate the edge at a
		-- material boundary so the encoded tile ID never interpolates.
		local materials = table.create(cols)
		local pairs = cols
		for i = 1, cols do
			local x = x0 + (i - 1) * L.step
			local biome = World.biome(math.clamp(x, 0, W - 1))
			materials[i] = 60 + (l - 1) * 4 + ((biome and biome.id or 1) - 1)
			if materials[i] ~= materials[i - 1] then pairs += 1 end
		end
		local data = buffer.create(pairs * 2 * 32)
		local indices = table.create(cols * 6)
		local o = 0
		local function vert(x: number, y: number, u: number, below: number)
			buffer.writef32(data, o, x); buffer.writef32(data, o + 4, y); buffer.writef32(data, o + 8, L.z)
			buffer.writef32(data, o + 12, 0); buffer.writef32(data, o + 16, 0); buffer.writef32(data, o + 20, 1)
			buffer.writef32(data, o + 24, u); buffer.writef32(data, o + 28, below)
			o += 32
		end
		local function edge(x: number, top: number, u: number): number
			local bottom_index = o // 32 + 1
			vert(x, top - 120, u, 120)
			vert(x, top, u, 0)
			return bottom_index
		end
		local top = height(l, x0, seed)
		local left = 0
		for i = 1, cols do
			local x = x0 + (i - 1) * L.step
			local u = materials[i] * 4
			if materials[i] ~= materials[i - 1] then left = edge(x, top, u) end
			top = height(l, x + L.step, seed)
			local right = edge(x + L.step, top, u)
			local offset = (i - 1) * 6
			indices[offset + 1], indices[offset + 2], indices[offset + 3] = left, right, right + 1
			indices[offset + 4], indices[offset + 5], indices[offset + 6] = left, right + 1, left + 1
			left = right
		end
		local id, err = world.mesh({ { data = data, indices = indices, surface = surface_kind, roughness = 1.0 } }, { pos = vector.create(0, 0, 0), tag = "backdrop" })
		assert(id, err)
		ids[l] = id
	end
end

return M
