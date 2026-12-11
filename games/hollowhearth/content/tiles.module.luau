-- Every tile kind: the numbers are stored in the world and read by
-- surface.wgsl (keep the ids and the shader's palette in step).
--
-- solid:  players and monsters collide with it
-- hard:   seconds to break with the first pickaxe (tier 1)
-- tier:   pickaxe tier needed (0 = hands do)
-- drop:   item id it gives (defaults to its own id), false for nothing
-- light:  light it gives off, 0..1 (torches, crystals, magma)
-- shape:  "block" (a 1 m cube), "back" (a panel behind the player),
--         or a box {x0, x1, y0, y1, z0, z1} within the tile
-- wall:   it counts as a back wall kind as well (dirt, stone ...)
-- Applies at the next chunk rebuild.

local T = {}

T.AIR = 0
T.DIRT = 1
T.GRASS = 2
T.STONE = 3
T.SAND = 4
T.SANDSTONE = 5
T.SNOW = 6
T.ICE = 7
T.MUD = 8
T.GLOWCAP = 9
T.ROOT = 10
T.BASALT = 11
T.MAGMA = 12
T.VERDIGRIS = 13
T.IRONBLOOM = 14
T.SUNSTEEL = 15
T.EMBERSILVER = 16
T.AMBER = 17
T.LOG = 18
T.LEAVES = 19
T.PLANKS = 20
T.BRICK = 21
T.PLATFORM = 22
T.LADDER = 23
T.DOOR = 24
T.TORCH = 25
T.CRYSTAL = 26
T.BEDROCK = 27
T.HEARTH = 28
T.BENCH = 29
T.BEACON = 30
T.STEM = 31
T.PINE = 32
T.WATER = 33
T.STEAM = 34
T.FIRE = 35
T.SMOKE = 36
T.GRAVEL = 37
T.SOIL = 38
T.OIL = 39

local DEF: { [number]: any } = {
	[T.AIR] = { name = "Air", solid = false, shape = "none" },
	[T.DIRT] = { name = "Dirt", solid = true, hard = 0.35, tier = 0, shape = "block" },
	[T.GRASS] = { name = "Turf", solid = true, hard = 0.4, tier = 0, drop = T.DIRT, shape = "block" },
	[T.STONE] = { name = "Stone", solid = true, hard = 0.9, tier = 1, shape = "block" },
	[T.SAND] = { name = "Sand", solid = true, hard = 0.3, tier = 0, shape = "block" },
	[T.SANDSTONE] = { name = "Sandstone", solid = true, hard = 0.8, tier = 1, shape = "block" },
	[T.SNOW] = { name = "Snow", solid = true, hard = 0.3, tier = 0, shape = "block" },
	[T.ICE] = { name = "Ice", solid = true, hard = 0.7, tier = 1, shape = "block" },
	[T.MUD] = { name = "Mire mud", solid = true, hard = 0.4, tier = 0, shape = "block" },
	[T.GLOWCAP] = { name = "Glowcap", solid = true, hard = 0.3, tier = 0, light = 0.6, shape = "block" },
	[T.ROOT] = { name = "Old root", solid = true, hard = 1.1, tier = 1, drop = T.LOG, shape = "block" },
	[T.BASALT] = { name = "Basalt", solid = true, hard = 1.6, tier = 2, shape = "block" },
	[T.MAGMA] = { name = "Magma", solid = false, hard = math.huge, tier = 99, drop = false, light = 0.9, shape = "none", hurts = 12 },
	[T.VERDIGRIS] = { name = "Verdigris ore", solid = true, hard = 1.2, tier = 1, shape = "block" },
	[T.IRONBLOOM] = { name = "Ironbloom ore", solid = true, hard = 1.6, tier = 2, shape = "block" },
	[T.SUNSTEEL] = { name = "Sunsteel ore", solid = true, hard = 2.2, tier = 3, light = 0.25, shape = "block" },
	[T.EMBERSILVER] = { name = "Embersilver ore", solid = true, hard = 3.0, tier = 4, light = 0.35, shape = "block" },
	[T.AMBER] = { name = "Amber", solid = true, hard = 0.9, tier = 1, light = 0.15, shape = "block" },
	[T.LOG] = { name = "Wood", solid = false, hard = 0.6, tier = 0, shape = { 0.22, 0.78, 0, 1, -0.45, -0.05 } },
	[T.LEAVES] = { name = "Leaves", solid = false, hard = 0.1, tier = 0, drop = false, shape = { 0, 1, 0, 1, -0.5, -0.1 } },
	[T.PLANKS] = { name = "Planks", solid = true, hard = 0.5, tier = 0, drop = T.LOG, shape = "block" },
	[T.BRICK] = { name = "Hearthbrick", solid = true, hard = 1.0, tier = 1, drop = T.STONE, shape = "block" },
	[T.PLATFORM] = { name = "Platform", solid = false, platform = true, hard = 0.3, tier = 0, drop = T.LOG, shape = { 0, 1, 0.78, 1, -0.5, 0.5 } },
	[T.LADDER] = { name = "Ladder", solid = false, ladder = true, hard = 0.3, tier = 0, drop = T.LOG, shape = { 0.1, 0.9, 0, 1, -0.42, -0.3 } },
	[T.DOOR] = { name = "Door", solid = false, door = true, hard = 0.4, tier = 0, drop = T.LOG, shape = { 0.15, 0.85, 0, 1, -0.12, 0.12 } },
	[T.TORCH] = { name = "Torch", solid = false, hard = 0.05, tier = 0, light = 1.0, shape = { 0.42, 0.58, 0.05, 0.7, -0.4, -0.25 } },
	[T.CRYSTAL] = { name = "Crystal", solid = true, hard = 1.0, tier = 2, light = 0.55, shape = "block" },
	[T.BEDROCK] = { name = "Bedrock", solid = true, hard = math.huge, tier = 99, drop = false, shape = "block" },
	[T.HEARTH] = { name = "Hearth", solid = false, hard = math.huge, tier = 99, drop = false, light = 1.0, shape = { 0.05, 0.95, 0, 0.9, -0.45, -0.1 } },
	[T.BENCH] = { name = "Workbench", solid = false, hard = math.huge, tier = 99, drop = false, light = 0.1, shape = { 0.05, 0.95, 0, 0.55, -0.45, 0.05 } },
	[T.BEACON] = { name = "Beacon", solid = false, hard = math.huge, tier = 99, drop = false, light = 0.5, shape = { 0.15, 0.85, 0, 0.9, -0.4, 0.1 } },
	[T.STEM] = { name = "Glowcap stem", solid = false, hard = 0.5, tier = 0, drop = T.LOG, shape = { 0.3, 0.7, 0, 1, -0.45, -0.1 } },
	[T.PINE] = { name = "Pine needles", solid = false, hard = 0.1, tier = 0, drop = false, shape = { 0, 1, 0, 1, -0.5, -0.1 } },
	[T.WATER] = { name = "Water", solid = false, hard = math.huge, tier = 99, drop = false, shape = "none" },
	[T.STEAM] = { name = "Steam", solid = false, hard = math.huge, tier = 99, drop = false, shape = "none" },
	[T.FIRE] = { name = "Fire", solid = false, hard = math.huge, tier = 99, drop = false, light = 1.0, shape = "none", hurts = 8 },
	[T.SMOKE] = { name = "Smoke", solid = false, hard = math.huge, tier = 99, drop = false, shape = "none" },
	[T.GRAVEL] = { name = "Gravel", solid = true, hard = 0.3, tier = 0, drop = T.STONE, shape = "block" },
	[T.SOIL] = { name = "Loose soil", solid = true, hard = 0.2, tier = 0, drop = T.DIRT, shape = "block" },
	[T.OIL] = { name = "Rock oil", solid = false, hard = math.huge, tier = 99, drop = false, shape = "none" },
}
T.DEF = DEF

local SOLID = buffer.create(256)
local OPAQUE = buffer.create(256)
local LIGHT = buffer.create(256)
for id, d in DEF do
	buffer.writeu8(SOLID, id, if d.solid then 1 else 0)
	buffer.writeu8(OPAQUE, id, if d.shape == "block" then 1 else 0)
	buffer.writeu8(LIGHT, id, math.floor((d.light or 0) * 255))
end

function T.solid(id: number): boolean
	return buffer.readu8(SOLID, id) == 1
end
function T.opaque(id: number): boolean
	return buffer.readu8(OPAQUE, id) == 1
end
function T.light(id: number): number
	return buffer.readu8(LIGHT, id) / 255
end
function T.def(id: number): any
	return DEF[id] or DEF[0]
end
function T.drop(id: number): number?
	local d = DEF[id]
	if not d or d.drop == false then return nil end
	return d.drop or id
end

-- The cell world (cells.material): how each kind falls, flows, burns
-- and what a walker does with it. `hard` is the pick tier it needs.
local BURN: { [number]: number } = { [T.GRASS] = 0.035, [T.OIL] = 0.35, [T.LOG] = 0.03, [T.LEAVES] = 0.09, [T.PINE] = 0.09, [T.PLANKS] = 0.015,
	[T.PLATFORM] = 0.02, [T.LADDER] = 0.02, [T.DOOR] = 0.015, [T.ROOT] = 0.01, [T.STEM] = 0.03 }
local POWDER: { [number]: boolean } = { [T.SAND] = true, [T.GRAVEL] = true, [T.SOIL] = true }
-- What a cell thrown by a blast lands as.
local DEBRIS: { [number]: number } = { [T.DIRT] = T.SOIL, [T.GRASS] = T.SOIL, [T.MUD] = T.SOIL, [T.SNOW] = T.SOIL, [T.ROOT] = T.SOIL,
	[T.LOG] = T.SOIL, [T.LEAVES] = T.SOIL, [T.PINE] = T.SOIL, [T.PLANKS] = T.SOIL, [T.STEM] = T.SOIL, [T.GLOWCAP] = T.SOIL,
	[T.STONE] = T.GRAVEL, [T.BASALT] = T.GRAVEL, [T.SANDSTONE] = T.SAND, [T.ICE] = T.GRAVEL, [T.BRICK] = T.GRAVEL,
	[T.VERDIGRIS] = T.GRAVEL, [T.IRONBLOOM] = T.GRAVEL, [T.SUNSTEEL] = T.GRAVEL, [T.EMBERSILVER] = T.GRAVEL, [T.AMBER] = T.GRAVEL,
	[T.CRYSTAL] = T.GRAVEL, [T.PLATFORM] = T.SOIL, [T.LADDER] = T.SOIL, [T.DOOR] = T.SOIL, [T.TORCH] = T.FIRE }
local CRISP: { [number]: boolean } = { [T.BRICK] = true, [T.PLANKS] = true, [T.PLATFORM] = true, [T.LADDER] = true, [T.DOOR] = true,
	[T.TORCH] = true, [T.HEARTH] = true, [T.BENCH] = true, [T.BEACON] = true }
function T.water(plastic: boolean)
	T.plastic = plastic
	cells.material(T.WATER, { kind = "liquid", paper_stream = true, density = 1, flow = 6, front = if plastic then 0 else 0.30, hard = 200 })
end

function T.cells()
	for id, d in DEF do
		if id == T.AIR then
			cells.material(id, { kind = "air" })
			continue
		end
		local o: any = { hard = if d.tier == nil then 0 elseif d.tier >= 99 then 200 else d.tier, emit = d.light or 0,
			crisp = CRISP[id] or false, burns = BURN[id] or 0, fire = T.FIRE, debris = DEBRIS[id] }
		if id == T.BEDROCK then o.hard = 255 end
		if POWDER[id] then
			o.kind = "powder"
			o.density = 5
		elseif d.shape == "block" then
			o.kind = "solid"
			o.bevel = not CRISP[id]
		else
			o.kind = "solid"
			o.walk = if d.platform then "platform" elseif d.ladder then "ladder" elseif d.door then "door" else "none"
			if type(d.shape) == "table" then o.front = d.shape[6] end
		end
		cells.material(id, o)
	end
	cells.material(T.DIRT, { kind = "solid", bevel = true, hard = 0, skin = { T.GRASS, 2 }, debris = T.SOIL })
	cells.material(T.GRASS, { kind = "solid", bevel = true, hard = 0, burns = BURN[T.GRASS], fire = T.FIRE, debris = T.SOIL })
	cells.material(T.OIL, { kind = "liquid", density = 0.8, flow = 5, front = 0.3, hard = 200, burns = BURN[T.OIL], fire = T.FIRE })
	cells.material(T.MAGMA, { kind = "liquid", density = 3, flow = 2, emit = 0.9, hurt = true, front = 0.4, hard = 200 })
	T.water(false)
	cells.material(T.STEAM, { kind = "gas", density = 0.05, life = { 60, 150 }, to = T.AIR, front = 0.15, hard = 200, walk = "none" })
	cells.material(T.FIRE, { kind = "fire", emit = 1, life = { 18, 45 }, to = T.SMOKE, hurt = true, front = 0.3, hard = 200, walk = "none" })
	cells.material(T.SMOKE, { kind = "gas", density = 0.08, life = { 40, 100 }, to = T.AIR, front = 0.1, hard = 200, walk = "none" })
	-- Lava meets water: rock and steam. Water puts fire out. Lava lights wood.
	cells.react(T.MAGMA, T.WATER, { to = T.BASALT, other_to = T.STEAM, chance = 0.5 })
	cells.react(T.FIRE, T.WATER, { to = T.STEAM, chance = 0.6 })
	for id, p in BURN do
		cells.react(T.MAGMA, id, { other_to = T.FIRE, chance = p * 2 })
	end
end

return T
