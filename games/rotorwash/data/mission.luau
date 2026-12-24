-- The sortie: start-up checklist, route and objective. Places are given
-- as a bearing (degrees from north, clockwise) and a distance from the
-- forward operating base; the game puts them on the terrain.
-- Live reload: edits apply when a new sortie starts.
-- The objective moves to the flattest spot near its place, on a levelled yard.
-- `side` prints the console a switch is on (L or R) on the paper checklist.
-- `check` names a condition the simulation knows (mission.rs CHECKS).

local checklist = {
	{ text = "BATT - ON", check = "battery", side = "R", seat = "pilot" },
	{ text = "ANTI COL - ON", check = "anti_collision", side = "R", seat = "pilot" },
	{ text = "BOOST PUMP - ON", check = "boost_pump", side = "R", seat = "pilot" },
	{ text = "APU - LIFT GUARD, ON. WAIT FOR APU ON", check = "apu_running", side = "R", seat = "pilot" },
	{ text = "MFDs - ON (BOTH SEATS)", check = "mfds", seat = "both" },
	{ text = "ROTOR BRAKE - OFF", check = "rotor_brake_off", side = "L", seat = "pilot" },
	{ text = "START 1 - PRESS. PWR 1 TO IDLE ABOVE 20 % NG", check = "eng1_idle", side = "L", seat = "pilot" },
	{ text = "START 2 - PRESS. PWR 2 TO IDLE ABOVE 20 % NG", check = "eng2_idle", side = "L", seat = "pilot" },
	{ text = "GEN 1 AND GEN 2 - ON", check = "gens", side = "R", seat = "pilot" },
	{ text = "APU - OFF", check = "apu_off", side = "R", seat = "pilot" },
	{ text = "PWR 1 AND PWR 2 - FLY", check = "levers_fly", side = "L", seat = "pilot" },
	{ text = "ROTOR - 100 % NR", check = "nr_100", seat = "pilot" },
	{ text = "SAS - ON", check = "sas", side = "R", seat = "pilot" },
	{ text = "PARK BRAKE - OFF", check = "park_brake_off", side = "L", seat = "pilot" },
	{ text = "CYCLIC - TAKE THE CONTROLS", check = "controls", seat = "pilot" },
	{ text = "COLLECTIVE UP - LIFT OFF", check = "airborne", seat = "pilot" },
}

return {
	mission = {
		name = "Ridge Watch",
		briefing = "Hostile vehicles are moving through the high valley. Start up, fly the route and find them.",
		checklist = checklist,
		route = {
			{ name = "WP1 RIVER", bearing = 35, distance = 1400 },
			{ name = "WP2 SADDLE", bearing = 60, distance = 2900 },
		},
		objective = { name = "OBJ HAWK", bearing = 70, distance = 4300, radius = 450 },
		-- Around the objective: metres east and north of its centre, and facing.
		targets = {
			{ kind = "truck", east = -30, north = 12, heading = 80 },
			{ kind = "truck", east = -8, north = 18, heading = 85 },
			{ kind = "truck", east = 16, north = 22, heading = 90 },
			{ kind = "truck", east = 40, north = 30, heading = 100 },
			{ kind = "aa", east = 70, north = -40, heading = 250 },
			{ kind = "aa", east = -90, north = 60, heading = 230 },
		},
	},
}
