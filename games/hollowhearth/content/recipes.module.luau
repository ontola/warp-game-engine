-- What Y (make) can make. `needs` is the station that must be within 6
-- tiles ("workbench", "hearth" or nil for anywhere); `gives` either an item
-- and a count, a tool tier or personal travel gear.
-- Items are tile ids for blocks; ids from 100 are things you carry.
-- Applies at once.

local T = require("content/tiles")

local I = {
	IDOL = 100, -- wakes the Rootmother at a Beacon
	POULTICE = 101, -- heals
}

local R = {
	{ name = "Torches", cost = { [T.LOG] = 2 }, gives = { item = T.TORCH, count = 4 } },
	{ name = "Glow poultice", cost = { [T.GLOWCAP] = 3 }, gives = { item = I.POULTICE, count = 1 } },
	{ name = "Spool hook", cost = { [T.LOG] = 5, [T.STONE] = 2 }, gives = { gear = "hasHook" } },
	{ name = "Stone pick", cost = { [T.STONE] = 12, [T.LOG] = 6 }, gives = { pick = 2 }, needs = "workbench" },
	{ name = "Stone blade", cost = { [T.STONE] = 10, [T.LOG] = 4 }, gives = { blade = 2 }, needs = "workbench" },
	{ name = "Verdigris pick", cost = { [T.VERDIGRIS] = 10, [T.LOG] = 6 }, gives = { pick = 3 }, needs = "workbench" },
	{ name = "Kite wings", cost = { [T.LOG] = 8, [T.IRONBLOOM] = 4 }, gives = { gear = "wings" }, needs = "workbench", requires = "hasHook" },
	{ name = "Verdigris blade", cost = { [T.VERDIGRIS] = 10, [T.LOG] = 4 }, gives = { blade = 3 }, needs = "workbench" },
	{ name = "Ironbloom pick", cost = { [T.IRONBLOOM] = 10, [T.VERDIGRIS] = 4 }, gives = { pick = 4 }, needs = "workbench" },
	{ name = "Ironbloom blade", cost = { [T.IRONBLOOM] = 10, [T.VERDIGRIS] = 4 }, gives = { blade = 4 }, needs = "workbench" },
	{ name = "Bomb wand", cost = { [T.STONE] = 15, [T.LOG] = 6, [T.VERDIGRIS] = 3 }, gives = { item = 111, count = 1 }, needs = "workbench" },
	{ name = "Fire wand", cost = { [T.AMBER] = 4, [T.LOG] = 8, [T.STONE] = 6 }, gives = { item = 112, count = 1 }, needs = "workbench" },
	{ name = "Tide wand", cost = { [T.GLOWCAP] = 4, [T.ICE] = 4, [T.STONE] = 6 }, gives = { item = 114, count = 1 }, needs = "workbench" },
	{ name = "Bow", cost = { [T.LOG] = 8, [T.GLOWCAP] = 1 }, gives = { item = 116, count = 1 } },
	{ name = "Arrows", cost = { [T.LOG] = 2, [T.STONE] = 1 }, gives = { item = 117, count = 10 } },
	{ name = "Flintlock", cost = { [T.IRONBLOOM] = 6, [T.LOG] = 4, [T.AMBER] = 1 }, gives = { item = 115, count = 1 }, needs = "workbench" },
	{ name = "Root idol", cost = { [T.LOG] = 10, [T.DIRT] = 10, [T.VERDIGRIS] = 4 }, gives = { item = I.IDOL, count = 1 }, needs = "workbench" },
}

local NAMES = {
	[I.IDOL] = "Root idol",
	[I.POULTICE] = "Glow poultice",
	[110] = "Spark wand",
	[111] = "Bomb wand",
	[112] = "Fire wand",
	[113] = "Burrowing wand",
	[114] = "Tide wand",
	[115] = "Flintlock",
	[116] = "Bow",
	[117] = "Arrows",
}

return { columns = 6, items = I, recipes = R, names = NAMES,
	picks = { "Bone pick", "Stone pick", "Verdigris pick", "Ironbloom pick" },
	blades = { "Bone knife", "Stone blade", "Verdigris blade", "Ironbloom blade" },
	blade_damage = { 10, 16, 24, 34 },
}
