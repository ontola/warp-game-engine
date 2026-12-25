-- The sortie: start-up checklist and objective. Places are given
-- as a bearing (degrees from north, clockwise) and a distance from the
-- forward operating base; the game puts them on the terrain.
-- Live reload: edits apply when a new sortie starts.
-- The objective moves to the flattest spot near its place, on a levelled yard.
-- The rings of the route there are laid out by the game (mission.rs `route`).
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
		-- What stands round them, to look at: tent, stores, sandbags, drums, mast.
		scenery = {
			{ kind = "sandbags", east = 70, north = -40, heading = 250 },
			{ kind = "sandbags", east = -90, north = 60, heading = 230 },
			{ kind = "tent", east = -58, north = 42, heading = 172 },
			{ kind = "tent", east = -47, north = 44, heading = 175 },
			{ kind = "tent", east = -36, north = 45, heading = 178 },
			{ kind = "tent", east = -4, north = 52, heading = 92 },
			{ kind = "stores", east = 24, north = 52, heading = 185 },
			{ kind = "stores", east = -44, north = -8, heading = 80 },
			{ kind = "stores", east = 52, north = -26, heading = 240 },
			{ kind = "drums", east = 12, north = 44, heading = 20 },
			{ kind = "drums", east = -18, north = -6, heading = 100 },
			{ kind = "drums", east = 60, north = 12, heading = 200 },
			{ kind = "mast", east = -20, north = 58, heading = 0 },
		},
		-- The other sortie in the same land: bring a car safely down the valley
		-- road (src/escort.rs). `at` is a share of the road. Men wait there; a
		-- pick-up shows up when the car gets there, `count` of them 45 m apart.
		escort = {
			name = "Road Home",
			briefing = "A witness drives down the valley. Everybody wants that car stopped. Keep it alive, and clear the road ahead of it.",
			speed = 15,
			village = { 0.35, 0.82 },
			foes = {
				{ kind = "pickup", at = 0.07, from = "behind" },
				{ kind = "man", at = 0.17, from = "right", count = 3 },
				{ kind = "pickup", at = 0.24, from = "behind", count = 2 },
				{ kind = "man", at = 0.36, from = "left", count = 4 },
				{ kind = "pickup", at = 0.42, from = "right" },
				{ kind = "pickup", at = 0.50, from = "left" },
				{ kind = "rocket", at = 0.53, from = "behind" },
				{ kind = "man", at = -0.01, village = true, from = "right", count = 3 },
				{ kind = "man", at = 0.012, village = true, from = "left", count = 3 },
				{ kind = "pickup", at = 0.68, from = "behind", count = 3 },
				{ kind = "man", at = 0.85, from = "left", count = 4 },
				{ kind = "rocket", at = 0.86, from = "right" },
			},
		},
	},
}
