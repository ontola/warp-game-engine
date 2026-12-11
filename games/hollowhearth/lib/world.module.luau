-- The tile world: 2048 x 512 tiles of 1 m, in chunks of 16 x 16 made the
-- first time anything looks at them (so nothing waits for a whole world).
-- Tile (x, y) fills the box [x, x+1] x [y, y+1]; +y is up, y = 0 the
-- bottom. Two layers: the tile and the back wall behind it.

local T = require("content/tiles")
local BIOMES = require("content/biomes")

local W, H, C = 2048, 512, 16
local CW, CH = W // C, H // C
local SURFACE = 400
local EMBER = 110 -- below this: Emberdeep
local readu8, writeu8 = buffer.readu8, buffer.writeu8
local noise = math.noise
local floor, abs, max, min = math.floor, math.abs, math.max, math.min

local M = { W = W, H = H, C = C, CW = CW, CH = CH, SURFACE = SURFACE, EMBER = EMBER }

local seed = 1
local so = 0.0 -- noise offset from the seed
local chunks: { [number]: any } = {}
local surf = buffer.create(W * 2) -- surface height per column (u16)
local top = buffer.create(W * 2) -- highest opaque tile per column (u16), for daylight
local biome = buffer.create(W) -- biome index per column
local tree = buffer.create(W) -- tree height per column, 0 none
local segments: { any } = {}
local dirty: { [number]: boolean } = {}
M.generated = 0

-- A deterministic hash of two integers and the seed, 0..1.
local function hash(x: number, y: number, s: number): number
	local h = bit32.bxor((x * 73856093) % 4294967296, (y * 19349663) % 4294967296, ((seed + s) * 83492791) % 4294967296)
	h = bit32.bxor(h, bit32.rshift(h, 13))
	h = (h * 1274126177) % 4294967296
	h = bit32.bxor(h, bit32.rshift(h, 16))
	return h / 4294967296
end
M.hash = hash

local function smooth(t: number): number
	t = math.clamp(t, 0, 1)
	return t * t * (3 - 2 * t)
end

local function column_height(b: any, x: number): number
	local n = noise(x * b.freq, so, 0.5) * b.amp
	if b.dunes then
		n = (1 - abs(noise(x * b.freq, so + 3.1, 0.2))) * b.amp - b.amp * 0.5
	end
	n += noise(x / 11, so + 7.7, 0.3) * b.rough
	return SURFACE + b.offset + n
end

-- Lay out the biomes and the surface for a new world.
function M.new(world_seed: number)
	seed = world_seed
	so = (world_seed % 997) * 1.618 + 0.37
	table.clear(chunks)
	table.clear(dirty)
	M.generated = 0
	-- Stretches of 180 to 320 columns; the middle one is Mosswold.
	segments = {}
	local x = 0
	local i = 0
	local mid = W // 2
	while x < W do
		local len = 180 + floor(hash(i, 1, 11) * 140)
		local b = 1 + floor(hash(i, 2, 12) * #BIOMES)
		if #segments > 0 and segments[#segments].b == b then b = (b % #BIOMES) + 1 end
		if x <= mid and x + len > mid then
			b = 1
			-- Centre the start stretch on the middle.
			local start = mid - len // 2
			if #segments > 0 then segments[#segments].x1 = start end
			x = start
		end
		table.insert(segments, { x0 = x, x1 = min(W, x + len), b = b })
		x += len
		i += 1
	end
	-- Merge neighbours with the same biome.
	local merged = {}
	for _, s in segments do
		if s.x1 <= s.x0 then continue end
		local last = merged[#merged]
		if last and last.b == s.b then last.x1 = s.x1 else table.insert(merged, s) end
	end
	segments = merged
	for _, s in segments do
		for cx = s.x0, s.x1 - 1 do
			-- Blend the height over 24 columns at each border.
			local b = BIOMES[s.b]
			local h = column_height(b, cx)
			local prev = segments[table.find(segments, s) - 1]
			local next = segments[table.find(segments, s) + 1]
			if prev and cx - s.x0 < 24 then
				local t = smooth((cx - s.x0) / 24 * 0.5 + 0.5)
				h = column_height(BIOMES[prev.b], cx) * (1 - t) + h * t
			elseif next and s.x1 - cx <= 24 then
				local t = smooth((s.x1 - cx) / 24 * 0.5 + 0.5)
				h = column_height(BIOMES[next.b], cx) * (1 - t) + h * t
			end
			local hi = floor(h + 0.5)
			buffer.writeu16(surf, cx * 2, hi)
			buffer.writeu16(top, cx * 2, hi)
			writeu8(biome, cx, s.b)
		end
	end
	-- Trees: never two within three columns, only on gentle ground.
	for cx = 0, W - 1 do
		writeu8(tree, cx, 0)
		local b = BIOMES[readu8(biome, cx)]
		if not b.tree or cx < 3 or cx > W - 4 then continue end
		if hash(cx, 0, 21) >= b.trees then continue end
		local blocked = false
		for k = 1, 3 do
			if readu8(tree, cx - k) > 0 then blocked = true end
		end
		local h0 = buffer.readu16(surf, cx * 2)
		if abs(buffer.readu16(surf, (cx - 1) * 2) - h0) > 1 or abs(buffer.readu16(surf, (cx + 1) * 2) - h0) > 1 then blocked = true end
		if not blocked then writeu8(tree, cx, 5 + floor(hash(cx, 1, 22) * 5)) end
	end
end

function M.surface(x: number): number
	x = math.clamp(floor(x), 0, W - 1)
	return buffer.readu16(surf, x * 2)
end
function M.top(x: number): number
	x = math.clamp(floor(x), 0, W - 1)
	return buffer.readu16(top, x * 2)
end
function M.biome(x: number): any
	x = math.clamp(floor(x), 0, W - 1)
	return BIOMES[readu8(biome, x)]
end
function M.segments(): { any }
	return segments
end

-- What the generator puts at (x, y): tile and back wall.
local function natural(x: number, y: number): (number, number)
	local s = buffer.readu16(surf, x * 2)
	local d = s - y
	local b = BIOMES[readu8(biome, x)]
	if y <= 1 or (y <= 3 and hash(x, y, 31) < 0.5) then return T.BEDROCK, T.BASALT end
	if d < 0 then
		-- Above the ground: trees.
		if d < -16 then return T.AIR, 0 end
		for dx = -3, 3 do
			local tx = x + dx
			if tx < 0 or tx >= W then continue end
			local th = readu8(tree, tx)
			if th == 0 then continue end
			local base = buffer.readu16(surf, tx * 2)
			local ty = y - base -- 1 = first trunk tile
			local kind = BIOMES[readu8(biome, tx)].tree
			if kind == "oak" then
				if dx == 0 and ty >= 1 and ty <= th then return T.LOG, 0 end
				local cy = ty - th
				if cy >= -1 and cy <= 2 and abs(dx) + max(0, cy - 1) <= 2 + (if cy <= 0 then 1 else 0) and abs(dx) <= 3 then
					if hash(x, y, 23) < 0.9 then return T.LEAVES, 0 end
				end
			elseif kind == "pine" then
				if dx == 0 and ty >= 1 and ty <= th then return T.LOG, 0 end
				local from = th - 1 - ty -- 0 at the tip
				if ty >= 3 and ty <= th + 1 and abs(dx) <= floor((th + 1 - ty) / 2) then return T.PINE, 0 end
			elseif kind == "glowcap" then
				if dx == 0 and ty >= 1 and ty < th then return T.STEM, 0 end
				if ty == th and abs(dx) <= 2 then return T.GLOWCAP, 0 end
				if ty == th + 1 and abs(dx) <= 1 then return T.GLOWCAP, 0 end
			end
		end
		return T.AIR, 0
	end
	-- Under the ground: the layer's material.
	local tile, wall
	if y < EMBER then
		tile, wall = T.BASALT, T.BASALT
		if noise(x / 9, y / 7, so + 40) > 0.5 then tile = T.MAGMA end
	elseif d <= b.depth + floor(noise(x / 7, so + 2, 0.1) * 2) then
		tile = if d == 0 then b.top else b.under
		wall = if b.under == T.SANDSTONE then T.SANDSTONE elseif b.top == T.MUD then T.MUD else T.DIRT
		if b.top == T.SNOW and d > 2 then tile = if noise(x / 5, y / 5, so + 9) > 0.35 then T.ICE else T.STONE end
		if b.top == T.MUD and d > 2 and noise(x / 4, y / 4, so + 12) > 0.55 then tile = T.GLOWCAP end
	elseif d < 60 then
		-- Rootdeep: dirt and stone, old roots.
		tile = if noise(x / 14, y / 10, so + 5) > -0.1 + d * 0.006 then T.DIRT else T.STONE
		wall = T.DIRT
		if abs(noise(x / 18, y / 6, so + 6)) < 0.035 and d < 40 then tile = T.ROOT end
	else
		tile, wall = T.STONE, T.STONE
	end
	if b.under == T.SANDSTONE and d > b.depth and d < 40 then tile, wall = T.SANDSTONE, T.SANDSTONE end
	-- Caves: winding tunnels everywhere, wide caverns deeper down.
	local depth01 = math.clamp(d / 220, 0, 1)
	local cave = false
	if d >= 3 or (d >= 0 and hash(x // 9, 0, 41) < 0.12) then
		local worm = abs(noise(x / 26, y / 17, so + 20)) < 0.05 + 0.03 * depth01
		local worm2 = abs(noise(x / 40, y / 13, so + 27)) < 0.04 + 0.02 * depth01
		cave = worm or worm2
		if d > 22 and noise(x / 48, y / 28, so + 30) > 0.38 - depth01 * 0.2 then cave = true end
	end
	if y < EMBER + 6 and y > EMBER - 30 and noise(x / 60, y / 20, so + 35) > 0.25 then cave = true end
	if cave then
		if d <= 1 then return T.AIR, 0 end
		return T.AIR, wall
	end
	-- Ores and crystals in stone.
	if tile == T.STONE or tile == T.DIRT or tile == T.BASALT or tile == T.SANDSTONE then
		local n1 = noise(x / 5, y / 5, so + 50)
		if tile == T.SANDSTONE and noise(x / 6, y / 6, so + 51) > 0.6 then
			tile = T.AMBER
		elseif y < EMBER then
			if n1 > 0.66 then tile = T.EMBERSILVER end
		elseif d > 8 and d < 140 and n1 > 0.6 then
			tile = T.VERDIGRIS
		elseif d > 45 and noise(x / 5, y / 5, so + 52) > 0.64 then
			tile = T.IRONBLOOM
		elseif d > 110 and noise(x / 5, y / 5, so + 53) > 0.68 then
			tile = T.SUNSTEEL
		elseif d > 70 and tile == T.STONE and noise(x / 4, y / 4, so + 54) > 0.74 then
			tile = T.CRYSTAL
		end
	end
	return tile, wall
end

local function key(cx: number, cy: number): number
	return cy * CW + cx
end
M.key = key

local function generate(cx: number, cy: number): any
	local tiles = buffer.create(C * C)
	local walls = buffer.create(C * C)
	local lights = {}
	for ly = 0, C - 1 do
		local y = cy * C + ly
		for lx = 0, C - 1 do
			local x = cx * C + lx
			local t, w = natural(x, y)
			writeu8(tiles, ly * C + lx, t)
			writeu8(walls, ly * C + lx, w)
			if T.light(t) > 0 then table.insert(lights, x + y * W) end
		end
	end
	local ch = { tiles = tiles, walls = walls, lights = lights }
	chunks[key(cx, cy)] = ch
	M.generated += 1
	return ch
end

function M.chunk(cx: number, cy: number): any?
	if cx < 0 or cx >= CW or cy < 0 or cy >= CH then return nil end
	return chunks[key(cx, cy)] or generate(cx, cy)
end
function M.has_chunk(cx: number, cy: number): boolean
	return chunks[key(cx, cy)] ~= nil
end

function M.get(x: number, y: number): number
	x, y = floor(x), floor(y)
	if y >= H then return T.AIR end
	if x < 0 or x >= W or y < 0 then return T.BEDROCK end
	local ch = chunks[key(x // C, y // C)] or generate(x // C, y // C)
	return readu8(ch.tiles, (y % C) * C + (x % C))
end

function M.wall(x: number, y: number): number
	x, y = floor(x), floor(y)
	if x < 0 or x >= W or y < 0 or y >= H then return 0 end
	local ch = chunks[key(x // C, y // C)] or generate(x // C, y // C)
	return readu8(ch.walls, (y % C) * C + (x % C))
end

local function mark(x: number, y: number)
	local cx, cy = x // C, y // C
	dirty[key(cx, cy)] = true
	local lx, ly = x % C, y % C
	if lx == 0 and cx > 0 then dirty[key(cx - 1, cy)] = true end
	if lx == C - 1 and cx < CW - 1 then dirty[key(cx + 1, cy)] = true end
	if ly == 0 and cy > 0 then dirty[key(cx, cy - 1)] = true end
	if ly == C - 1 and cy < CH - 1 then dirty[key(cx, cy + 1)] = true end
end

-- Mark every chunk whose light a change at (x, y) reaches.
local function mark_light(x: number, y0: number, y1: number, r: number)
	for cx = (x - r) // C, (x + r) // C do
		for cy = (y0 - r) // C, (y1 + r) // C do
			if cx >= 0 and cx < CW and cy >= 0 and cy < CH then dirty[key(cx, cy)] = true end
		end
	end
end

function M.set(x: number, y: number, id: number)
	x, y = floor(x), floor(y)
	if x < 0 or x >= W or y < 0 or y >= H then return end
	local ch = M.chunk(x // C, y // C)
	local i = (y % C) * C + (x % C)
	local old = readu8(ch.tiles, i)
	if old == id then return end
	writeu8(ch.tiles, i, id)
	mark(x, y)
	-- Lights in this chunk.
	local idx = x + y * W
	if T.light(old) > 0 then
		local at = table.find(ch.lights, idx)
		if at then table.remove(ch.lights, at) end
		mark_light(x, y, y, 8)
	end
	if T.light(id) > 0 then
		table.insert(ch.lights, idx)
		mark_light(x, y, y, 8)
	end
	-- Daylight: the highest opaque tile in the column.
	local t = buffer.readu16(top, x * 2)
	if T.opaque(id) and y > t then
		buffer.writeu16(top, x * 2, y)
		mark_light(x, t, y, 4)
	elseif not T.opaque(id) and y == t then
		local ny = y - 1
		while ny > y - 48 and ny > 0 and not T.opaque(M.get(x, ny)) do ny -= 1 end
		buffer.writeu16(top, x * 2, ny)
		mark_light(x, ny, y, 4)
	end
end

function M.set_wall(x: number, y: number, id: number)
	x, y = floor(x), floor(y)
	if x < 0 or x >= W or y < 0 or y >= H then return end
	local ch = M.chunk(x // C, y // C)
	writeu8(ch.walls, (y % C) * C + (x % C), id)
	mark(x, y)
end

-- Chunks that changed since the last call.
function M.take_dirty(): { [number]: boolean }
	local d = dirty
	dirty = {}
	return d
end

-- Light for the mesher: a (C+2) x (C+2) grid around a chunk, 0..1,
-- daylight from the columns' highest tiles plus every light source near.
function M.light_grid(cx: number, cy: number): (buffer, buffer)
	local N = C + 2
	local grid = buffer.create(N * N * 4)
	local emit = buffer.create(N * N * 4)
	local x0, y0 = cx * C - 1, cy * C - 1
	local tops = table.create(N + 8, 0)
	for i = 0, N + 7 do
		tops[i + 1] = M.top(x0 - 4 + i)
	end
	for gy = 0, N - 1 do
		local y = y0 + gy
		for gx = 0, N - 1 do
			local best = 0.0
			for dx = -3, 3 do
				local t = tops[gx + 4 + dx + 1]
				local l = if y > t then 1.0 else 1.0 - (t - y + 1) * 0.12
				l -= abs(dx) * 0.16
				if l > best then best = l end
			end
			best = max(best, 0.0)
			buffer.writef32(grid, (gy * N + gx) * 4, best)
		end
	end
	-- Light sources within 8 tiles.
	for kx = (x0 - 8) // C, (x0 + N + 8) // C do
		for ky = (y0 - 8) // C, (y0 + N + 8) // C do
			local ch = if kx >= 0 and kx < CW and ky >= 0 and ky < CH then chunks[key(kx, ky)] else nil
			if not ch then continue end
			for _, idx in ch.lights do
				local lx, ly = idx % W, idx // W
				local strength = T.light(M.get(lx, ly))
				local r = 3 + strength * 6
				local gx0, gx1 = max(0, lx - x0 - floor(r)), min(N - 1, lx - x0 + floor(r))
				local gy0, gy1 = max(0, ly - y0 - floor(r)), min(N - 1, ly - y0 + floor(r))
				for gy = gy0, gy1 do
					for gx = gx0, gx1 do
						local ddx, ddy = gx + x0 - lx, gy + y0 - ly
						local d = math.sqrt(ddx * ddx + ddy * ddy)
						local l = strength * (1 - d / (r + 0.5))
						local at = (gy * N + gx) * 4
						if l > buffer.readf32(emit, at) then buffer.writef32(emit, at, l) end
					end
				end
			end
		end
	end
	return grid, emit
end

function M.redirty(k: number)
	dirty[k] = true
end

-- Collision: is the tile at (x, y) solid for a walker?
function M.solid(x: number, y: number): boolean
	return T.solid(M.get(x, y))
end

-- Light sources near a point, nearest first (for the 32 real lamps).
function M.lights_near(px: number, py: number, r: number, out: { any })
	for kx = floor(px - r) // C, floor(px + r) // C do
		for ky = floor(py - r) // C, floor(py + r) // C do
			local ch = if kx >= 0 and kx < CW and ky >= 0 and ky < CH then chunks[key(kx, ky)] else nil
			if not ch then continue end
			for _, idx in ch.lights do
				local lx, ly = idx % W, idx // W
				local dx, dy = lx - px, ly - py
				if dx * dx + dy * dy < r * r then table.insert(out, { x = lx, y = ly, d = dx * dx + dy * dy, t = M.get(lx, ly) }) end
			end
		end
	end
end

return M
