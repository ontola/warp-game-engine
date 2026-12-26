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
		-- road (src/escort.rs). `at` is a share of the road. Men wait there. A
		-- pick-up is parked at the end of a side path there: left or right it
		-- drives out as the car comes, "behind" it lets the car pass first.
		-- `intel` is what command knows of them: nothing, an "area" to search, or
		-- the "exact" place. Whoever it doesn't know has to be spotted.
		escort = {
			name = "Road Home",
			briefing = "The leader of the opposition has to get out: the regime wants them dead. They drive down the valley to a safe house. Keep the car alive, and clear the road ahead of it.",
			speed = 15,
			village = { 0.35, 0.82 },
			foes = {
				{ kind = "man", at = 0.16, from = "right", count = 3, intel = "exact" },
				{ kind = "pickup", at = 0.24, from = "behind" },
				{ kind = "pickup", at = 0.29, from = "behind", count = 2 },
				{ kind = "man", at = 0.35, from = "left", count = 4, intel = "area" },
				{ kind = "rocket", at = 0.395, from = "behind" },
				-- A `block` stands across the road, and the car waits till it is gone.
				{ kind = "pickup", at = 0.45, from = "right", block = true, count = 2 },
				{ kind = "man", at = 0.452, from = "left", count = 3 },
				{ kind = "pickup", at = 0.50, from = "behind", count = 2 },
				{ kind = "pickup", at = 0.53, from = "right", intel = "exact" },
				{ kind = "rocket", at = 0.55, from = "left", intel = "area" },
				{ kind = "pickup", at = 0.63, from = "left", block = true, count = 2 },
				{ kind = "rocket", at = 0.64, from = "right" },
				{ kind = "man", at = -0.01, village = true, from = "right", count = 3 },
				{ kind = "man", at = 0.012, village = true, from = "left", count = 3, intel = "area" },
				{ kind = "pickup", at = 0.71, from = "behind", count = 3 },
				{ kind = "man", at = 0.85, from = "left", count = 4, intel = "area" },
				{ kind = "rocket", at = 0.88, from = "right", intel = "exact" },
			},
		},
		-- The army comes up the same road, to the house where the VIP hides
		-- (src/column.rs). The `line` drives `gap` metres apart from `at`, a share
		-- of the road. A wreck holds up those behind it for a while; one at
		-- either end shuts the rest of that group in. `apart` metres lie between two
		-- groups, and a truck that has to stop lets its `men` out.
		column = {
			name = "The Pass",
			briefing = "The army knows where the VIP is. A column is coming up the valley. Stop it before it reaches the safe house: hit the first one and the last one, and the rest can't get away. The armoured cars take a missile. Hide behind the ridges.",
			speed = 8,
			at = 0.24,
			gap = 24,
			line = {
				{ "armour", "truck", "rocket", "truck", "pickup", "truck", "armour" },
				{ "armour", "truck", "pickup", "armour", "truck", "rocket", "armour" },
			},
			apart = 330,
			men = 2,
		},
		-- The first one: the guns that keep the air over the town closed. `at` is
		-- metres right and back of the square before the ministry; outside the
		-- town the game moves a gun to the flattest spot near there. `guards` are
		-- men with rifles round it. The people `gathered` stand on the square.
		guns = {
			name = "Open Sky",
			briefing = "The people are gathering in the town against a corrupt president. The army has put anti-aircraft guns round it. Take them out, one by one. Stay away from the houses: nobody in the town is an enemy yet.",
			people = 10000,
			limit = 10,
			square = 2,
			gathered = 5000,
			outside = true,
			foes = {
				{ kind = "aa", at = { -330, -40 }, guards = 3, intel = "exact" },
				{ kind = "aa", at = { 90, -360 }, guards = 2, intel = "exact" },
				{ kind = "aa", at = { 560, -60 }, guards = 3, intel = "area" },
				{ kind = "aa", at = { 170, 330 }, guards = 2, intel = "area" },
			},
		},
		-- One by itself: a few armed men in a crowded town (src/city.rs). `at` is
		-- metres right and back of the market square's middle; on a house they
		-- stand on its roof. `people` walk the streets, and hitting more than
		-- `limit` of them ends it.
		city = {
			name = "Market Day",
			briefing = "Armed men hold the town centre and hide among the people. Take them out. The people have nothing to do with it: watch where you shoot.",
			people = 10000,
			limit = 20,
			foes = {
				{ kind = "man", at = { 9, -8 }, count = 4, intel = "area" },
				{ kind = "man", at = { -70, 55 }, count = 3, intel = "exact" },
				{ kind = "pickup", at = { 42, 24 }, intel = "exact" },
				{ kind = "man", at = { 118, 36 }, count = 4, intel = "area" },
				{ kind = "pickup", at = { -126, -34 } },
				{ kind = "man", at = { 98, -56 }, count = 2, intel = "area" },
				{ kind = "man", at = { -168, 108 }, count = 3, intel = "area" },
			},
		},
		-- The same town on another day: a march before the ministry (square 2),
		-- and the regime's soldiers in a rank before it. Nobody may shoot at them
		-- until they shoot at the people, `calm` seconds after the helicopter
		-- comes; `spare` people may die of theirs, `limit` of ours. A `rank`
		-- is the step from one to the next.
		protest = {
			name = "Hold Fire",
			briefing = "The leader of the opposition speaks to the people. Our team stands by the stage. Watch over them: find everybody who is armed, on the roofs and in the side streets too, and the guns outside the town. Do not shoot first. If the army opens fire, cover the team while they bring the VIP to the car.",
			people = 12000,
			limit = 10,
			square = 2,
			march = { people = 7000, spare = 60, calm = { 75, 100 } },
			foes = {
				{ kind = "man", at = { 0, 34.5 }, count = 10, rank = { 2.4, 0 } },
				{ kind = "man", at = { 0, 38 }, count = 4, rank = { 3.2, 0 } },
				{ kind = "pickup", at = { -27, 36.5 }, rank = { 0, 0 } },
				{ kind = "pickup", at = { 27, 36.5 }, rank = { 0, 0 } },
				-- Out of sight until somebody looks for them: gun trucks in the
				-- streets behind the ministry, men on roofs and in a side street.
				{ kind = "pickup", at = { 42, 70 }, intel = "area" },
				{ kind = "pickup", at = { -42, 70 } },
				{ kind = "man", at = { -70, -16 }, count = 2, intel = "area" },
				{ kind = "man", at = { 66, 16 }, count = 2 },
				{ kind = "man", at = { -74, 17 }, count = 2 },
				{ kind = "man", at = { -14, -56 }, count = 2 },
				{ kind = "man", at = { -42, -34 }, count = 2 },
				-- They wait along the way to the car.
				{ kind = "man", at = { 74, -92 }, count = 2, intel = "area" },
				{ kind = "pickup", at = { 126, -72 } },
				-- The guns outside keep still until it goes wrong.
				{ kind = "aa", at = { -336, -72 }, guards = 1, intel = "exact" },
				{ kind = "aa", at = { 168, 288 }, guards = 1, intel = "area" },
			},
		},
	},
}
