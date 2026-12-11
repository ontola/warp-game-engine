-- The surface biomes. A world is a row of stretches of these, left to
-- right, with Mosswold under the Hearth in the middle. Numbers apply to
-- the next world (New round).
--
-- offset/amp/freq: the surface height around 400 (tiles), noise in tiles
-- top/under/depth: the turf, what lies under it and how deep
-- tree: "oak", "pine", "glowcap" or nil, with how often (0..1 a column)
-- night: monsters spawn as at night all day long

local T = require("content/tiles")

return {
	{
		id = 1, name = "Mosswold",
		offset = 0, amp = 7, freq = 1 / 42, rough = 2.5,
		top = T.GRASS, under = T.DIRT, depth = 8,
		tree = "oak", trees = 0.24,
		sky = "#9ccbe6",
	},
	{
		id = 2, name = "Amberdunes",
		offset = -3, amp = 10, freq = 1 / 34, rough = 0.8, dunes = true,
		top = T.SAND, under = T.SANDSTONE, depth = 14,
		tree = nil, trees = 0,
		sky = "#e6c79c",
	},
	{
		id = 3, name = "Frostfell",
		offset = 16, amp = 22, freq = 1 / 58, rough = 5,
		top = T.SNOW, under = T.STONE, depth = 4,
		tree = "pine", trees = 0.2,
		sky = "#c8dcf0",
	},
	{
		id = 4, name = "Glowmire",
		offset = -7, amp = 2.5, freq = 1 / 30, rough = 1.2,
		top = T.MUD, under = T.MUD, depth = 10,
		tree = "glowcap", trees = 0.18, night = true,
		sky = "#6a5d8c",
	},
}
