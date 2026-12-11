-- Base modules: what X (build mode) can place. Each is a small blueprint
-- on the tile grid, rows from the top down:
--
--   W hearthbrick   P planks     . open, with a plank back wall (inside)
--   D door (people pass, monsters do not)        L ladder
--   - platform      T torch      H hearth        B workbench
--   K beacon        (space) leave the tile as it is
--
-- Modules may share an outer wall or door with a module next to them.
-- cost: items it takes. support: "floor" (needs ground under its bottom
-- row), "ends" (a bridge: ground at both ends) or "any".
-- Applies at once (the next placement).

local T = require("content/tiles")

return {
	{
		id = "hearth", name = "Hearth", free_once = true, joins = true,
		blueprint = {
			"WWWWWWW",
			"D.T.T.D",
			"D.HHH.D",
			"WWWWWWW",
		},
		cost = {}, support = "floor",
		about = "Where everyone wakes up. Keep the fire alight.",
	},
	{
		id = "room", name = "Room", joins = true,
		blueprint = {
			"WWWWWW",
			"D..T.D",
			"D....D",
			"WWWWWW",
		},
		cost = { [T.LOG] = 12, [T.STONE] = 8 }, support = "floor",
		about = "Rest inside to recover 5 health per second.",
	},
	{
		id = "workshop", name = "Workshop", joins = true,
		blueprint = {
			"WWWWWW",
			"D..T.D",
			"D.BB.D",
			"WWWWWW",
		},
		cost = { [T.LOG] = 16, [T.STONE] = 10 }, support = "floor",
		about = "A workbench: better picks and blades.",
	},
	{
		id = "ladder", name = "Ladder shaft",
		blueprint = { "L", "L", "L", "L", "L", "L" },
		cost = { [T.LOG] = 4 }, support = "any",
		about = "Climb up and down.",
	},
	{
		id = "bridge", name = "Bridge",
		blueprint = { "------" },
		cost = { [T.LOG] = 4 }, support = "ends",
		about = "A walkway over a gap. Hold down to drop through.",
	},
	{
		id = "beacon", name = "Beacon",
		blueprint = {
			" K ",
			"WWW",
			"WWW",
		},
		cost = { [T.STONE] = 20, [T.VERDIGRIS] = 6 }, support = "floor",
		about = "Offer a Root idol here to wake the Rootmother.",
	},
	{
		id = "ward", name = "Ward post",
		blueprint = { "T" },
		cost = { [T.LOG] = 6 }, support = "floor",
		about = "Slows ember moths within five metres.",
	},
}
