-- The world: 2048 x 512 tiles of 1 m, each 8 x 8 cells of 12.5 cm that
-- sand, water and lava move through (the engine's `cells`). The generator
-- here says what each tile is; cells.fill roughens that into cells, one
-- chunk of 8 x 8 tiles at a time, the first time a player comes near.
-- Tile (x, y) fills the box [x, x+1] x [y, y+1]; +y is up, y = 0 the
-- bottom. Tile queries (get, set) read and write the cells inside.

local T = require("content/tiles")
local BASE = require("content/biomes")
local BIOMES = BASE
local Ground = require("lib/stage-ground")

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
local surf = buffer.create(W * 2) -- surface height per column (u16)
local top = buffer.create(W * 2) -- highest opaque tile per column (u16), for daylight
local biome = buffer.create(W) -- biome index per column
local tree = buffer.create(W) -- tree height per column, 0 none
local segments: { any } = {}
local pending: { any } = {}
local landmarks: { [string]: any } = {}
M.generated = 0

-- Already generated chunks and the columns still waiting for a visitor
-- must use the same material tables until the next round.
function M.mods(catalog: any)
	pending = catalog.biomes
end

function M.modBiomes()
	return landmarks
end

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

-- Two routes out of Mosswold. A theatre lies under each of the four
-- clearings. Seeded offsets leave room for the Hearth and for other biomes.
local names = { "Applefall", "Squall Coast", "Redrail Canyon", "Mooncap Wood",
	"Root Cellar", "Whale Grotto", "Cinderworks", "Clockwork Vault" }
M.places = {}
local function clearings()
	table.clear(M.places)
	for i, steps in { 7, -27, 24, -10 } do
		local variation = floor(hash(i, 0, 871) * (if i==1 or i==4 then 3 else 13))
		local x = W//2 + (steps + math.sign(steps) * variation) * 8
		local y = 8 * floor((buffer.readu16(surf, x*2)+4)/8)
		for j = i, i+4, 4 do
			M.places[j] = { id=j, name=names[j], x=x, y=if j==i then y else y-40 }
		end
		-- Grade the approaches before the generator plants any trees.
		for col = x-32,x+31 do
			local old = buffer.readu16(surf,col*2)
			local f = smooth(math.clamp((abs(col-x+0.5)-17)/15,0,1))
			local h = floor(y-1 + f*(old-y+1) + 0.5)
			buffer.writeu16(surf,col*2,h)
			buffer.writeu16(top,col*2,h)
		end
	end
end

-- The backdrop shader has four palette slots per depth layer. Keep these
-- separate from the column indices, which also include the mod biomes.
local function palette(sky: string): number
	local id, best = 1, math.huge
	for i, b in BASE do
		local d = 0
		for p = 2, 6, 2 do
			d += (tonumber(sky:sub(p, p+1), 16) - tonumber(b.sky:sub(p, p+1), 16))^2
		end
		if d < best then id, best = i, d end
	end
	return id
end

-- Reserve a stretch for each entry, alternating east and west. Fit
-- the first pair on the near side of the outer stages where possible.
-- Leave the 32 m graded approach to every stage intact.
local function extensions()
	landmarks = {}
	if #pending == 0 then return end
	BIOMES = table.clone(BASE)
	for i, def in pending do
		local b = table.clone(def)
		local side = if i % 2 == 1 then 1 else -1
		local stage = M.places[if side == 1 then 3 else 2]
		local distance = abs(stage.x - W//2)
		local ring = (i - 1) // 2
		local radius = if ring == 0 then 24 else 48
		local offset = if ring == 0 then distance + (if distance >= 248 then -56 else 56)
			else 320 + ring * 192
		local x = W//2 + side * offset
		b.id, b.center = palette(b.sky), x
		table.insert(BIOMES, b)
		local h = column_height(b, x)
		landmarks[b.key] = {x=x, y=floor(h + .5) + 1, name=b.name}
		for cx = x - radius, x + radius - 1 do
			-- A small level patch for visitors at the centre, then
			-- blend down into the original hills at either end.
			local d = abs(cx - x + .5)
			local localHeight = h + (column_height(b, cx) - h) * smooth((d - 3) / 8)
			local old = buffer.readu16(surf, cx * 2)
			local y = floor(old + (localHeight - old) * smooth((radius - d) / min(24, radius - 4)) + .5)
			buffer.writeu16(surf, cx * 2, y)
			buffer.writeu16(top, cx * 2, y)
			writeu8(biome, cx, #BIOMES)
		end
	end
	-- A new stretch can cross an old border.
	segments = {}
	for x = 0, W - 1 do
		local b = readu8(biome, x)
		local last = segments[#segments]
		if last and last.b == b then last.x1 = x + 1
		else table.insert(segments, {x0=x, x1=x+1, b=b}) end
	end
end

-- Lay out the biomes and the surface for a new world.
function M.new(world_seed: number)
	BIOMES = BASE
	seed = world_seed
	so = (world_seed % 997) * 1.618 + 0.37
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
	clearings()
	extensions()
	-- Trees: never two within three columns, only on gentle ground.
	for cx = 0, W - 1 do
		writeu8(tree, cx, 0)
		local b = BIOMES[readu8(biome, cx)]
		if not b.tree or cx < 3 or cx > W - 4 then continue end
		if b.center and abs(cx - b.center) <= 4 then continue end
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
		if noise(x / 9, y / 7, so + 40) > 0.62 then tile = T.MAGMA end
	elseif d <= b.depth + floor(noise(x / 7, so + 2, 0.1) * 2) then
		tile = if d == 0 then (if b.top == T.GRASS then T.DIRT else b.top) else b.under
		wall = if b.under == T.SANDSTONE then T.SANDSTONE elseif b.top == T.MUD then T.MUD else T.DIRT
		if b.top == T.SNOW and d > 2 and noise(x / 5, y / 5, so + 9) > 0.35 then tile = T.ICE end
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
	if cave and not (b.center and d <= 2 and abs(x - b.center) <= 3) then
		if d <= 1 then return T.AIR, 0 end
		-- Some caves hold water, the Emberdeep holds lava.
		if d > 14 and noise(x / 23, y / 11, so + 60) > 0.42 then
			if y < EMBER then return T.MAGMA, wall end
			-- Rock oil pools in the Rootdeep, water elsewhere.
			if d < 60 and noise(x / 31, y / 17, so + 66) > 0.15 then return T.OIL, wall end
			return T.WATER, wall
		end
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

local CELL = 0.125
local K = 8 -- tiles per cell chunk (64 cells)
M.CELL = CELL

-- Start the cell world for the generated surface (after M.new).
function M.setup()
	cells.setup({ width = W * 8, height = H * 8, size = CELL, paper_scraps = true })
	T.cells()
	Ground.init()
	local hint = table.create(W)
	for x = 0, W - 1 do
		hint[x + 1] = buffer.readu16(surf, x * 2) + 1
	end
	cells.hint(hint)
	M.generated = 0
end

local coarse = buffer.create(100)
local walls = buffer.create(64)
local function fill(cx: number, cy: number)
	local tx0, ty0 = cx * K - 1, cy * K - 1
	for gy = 0, K + 1 do
		local y = ty0 + gy
		for gx = 0, K + 1 do
			local x = tx0 + gx
			local t, w = T.BEDROCK, 0
			if y >= H then
				t = T.AIR
			elseif x >= 0 and x < W and y >= 0 then
				t, w = natural(x, y)
			end
			writeu8(coarse, gy * (K + 2) + gx, t)
			if gx >= 1 and gx <= K and gy >= 1 and gy <= K then writeu8(walls, (gy - 1) * K + gx - 1, w) end
		end
	end
	cells.fill(cx, cy, coarse, { scale = 8, jitter = 0.5, walls = walls })
	M.generated += 1
end

-- Stamp a pair only on the first stream of its columns. Do this before
-- asking for missing chunks so the regular generator never overwrites it.
function M.prepare(s: any)
	local top = M.places[(s.id-1)%4+1]
	if top.generated then return end
	local below = M.places[top.id+4]
	Ground.build(top)
	Ground.build(below)
	local cx, cy = (top.x-11)//8, (below.y+16)//8
	fill(cx,cy)
	Ground.connect(top,below)
	M.generated += 32
	top.generated, below.generated = true, true
end

-- Fill the chunks near the observers, at most `budget`. Returns how many
-- are still missing in the near range.
function M.stream(observers: { vector }, budget: number): number
	for i=1,4 do
		local s = M.places[i]
		if s.generated then continue end
		for _, o in observers do
			if abs(o.x-s.x) <= 64 and o.y >= s.y-88 and o.y <= s.y+48 then
				M.prepare(s)
				break
			end
		end
	end
	local list = cells.wanted(observers, 44, 26, budget)
	for i = 1, #list, 2 do
		fill(list[i], list[i + 1])
	end
	return #list // 2
end

-- The tile at (x, y): the most common material among its cells (a thin
-- shape such as a torch counts from a few cells), air when it is mostly
-- dug out.
function M.get(x: number, y: number): number
	x, y = floor(x), floor(y)
	if y >= H then return T.AIR end
	if x < 0 or x >= W or y < 0 then return T.BEDROCK end
	local m, n, total = cells.major(x, y, x + 1, y + 1)
	if m == nil then return (natural(x, y)) end
	if m == T.AIR then return T.AIR end
	if T.DEF[m] and T.DEF[m].shape ~= "block" then
		if n >= 3 then return m end
		return T.AIR
	end
	if n * 3 < total then return T.AIR end
	return m
end

function M.wall(x: number, y: number): number
	return cells.wall(floor(x) + 0.5, floor(y) + 0.5) or 0
end

-- Placed light sources (torches, hearth, beacon) for the real lamps.
local lights: { [number]: number } = {}

-- Put a whole tile: its cells, in the tile's shape.
function M.set(x: number, y: number, id: number)
	x, y = floor(x), floor(y)
	if x < 0 or x >= W or y < 0 or y >= H then return end
	local d = T.def(id)
	cells.rect(x, y, x + 1, y + 1, T.AIR)
	if type(d.shape) == "table" then
		local s = d.shape
		cells.rect(x + s[1], y + s[3], x + s[2], y + s[4], id)
	elseif id ~= T.AIR then
		cells.rect(x, y, x + 1, y + 1, id)
	end
	local k = x + y * W
	if id == T.TORCH or id == T.HEARTH or id == T.BEACON then lights[k] = id else lights[k] = nil end
end

function M.set_wall(x: number, y: number, id: number)
	cells.set_wall(floor(x) + 0.5, floor(y) + 0.5, id)
end

-- The highest solid tile row in column x (for daylight and spawns).
function M.top(x: number): number
	x = math.clamp(floor(x), 0, W - 1)
	local t = cells.top(x + 0.5)
	if not t then return buffer.readu16(surf, x * 2) end
	return math.ceil(t) - 1
end

-- Collision: is the tile at (x, y) solid for a walker?
function M.solid(x: number, y: number): boolean
	return T.solid(M.get(x, y))
end

-- Light sources near a point (for the 32 real lamps).
function M.lights_near(px: number, py: number, r: number, out: { any })
	for k, id in lights do
		local lx, ly = k % W, k // W
		local dx, dy = lx - px, ly - py
		if dx * dx + dy * dy < r * r then
			if M.get(lx, ly) ~= id then
				lights[k] = nil
			else
				table.insert(out, { x = lx, y = ly, d = dx * dx + dy * dy, t = id })
			end
		end
	end
end

function M.reset_lights()
	table.clear(lights)
end

return M
