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
	[T.MAGMA] = { name = "Magma", solid = true, hard = 1.4, tier = 3, light = 0.9, shape = "block", hurts = 12 },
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

return T
