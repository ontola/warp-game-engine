-- The two cockpits: panels, displays and every switch, in the aircraft's
-- body frame (metres; x right, y up, -z forward). The pilot sits behind
-- and above the gunner, as in a tandem attack helicopter.
-- Live reload: edits apply when a new sortie starts (Enter after a crash
-- or the end of a sortie).
-- `id` names what a switch does (cockpit.rs ACTIONS); `kind` is one of
-- toggle, guarded, button, lever, key or grip. Both stations share one
-- layout given relative to the seat's eye point.

local PILOT = { 0, 1.58, -1.22 }
local GUNNER = { 0, 1.03, -3.20 }

local panels = {}
local displays = {}
local switches = {}

local function at(eye, x: number, y: number, z: number) return { eye[1] + x, eye[2] + y, eye[3] + z } end

local function add(seat: string, eye, id: string, label: string, kind: string, x: number, y: number, z: number, help: string, face)
	table.insert(switches, { id = id, label = label, seat = seat, kind = kind, at = at(eye, x, y, z), face = face or { 0, 1, 0 }, help = help })
end

-- One station: front panel with two displays, glareshield, side consoles.
local function station(seat: string, eye)
	table.insert(panels, { seat = seat, at = at(eye, 0, -0.37, -0.71), size = { 0.64, 0.32, 0.05 }, tilt = 15 })
	table.insert(panels, { seat = seat, at = at(eye, 0, -0.195, -0.77), size = { 0.70, 0.045, 0.20 }, colour = { 0.02, 0.022, 0.022 } })
	table.insert(panels, { seat = seat, at = at(eye, -0.36, -0.585, -0.22), size = { 0.19, 0.07, 0.58 } })
	table.insert(panels, { seat = seat, at = at(eye, 0.36, -0.585, -0.22), size = { 0.19, 0.07, 0.58 } })
	local face = { 0, 0.26, 0.97 }
	for side, x in { -0.165, 0.165 } do
		local name = if side == 1 then "mfd_l" else "mfd_r"
		table.insert(displays, { seat = seat, side = side - 1, at = at(eye, x, -0.365, -0.68), size = 0.19, tilt = 15,
			page = if side == 1 then "eng" else "tsd" })
		local keys = x - 0.125
		local wpt = x + 0.125
		add(seat, eye, name .. "_page", "PAGE", "key", keys, -0.31, -0.675, "Next display page", face)
		add(seat, eye, name .. "_zoom_in", "+", "key", keys, -0.365, -0.66, "Map zoom in", face)
		add(seat, eye, name .. "_zoom_out", "-", "key", keys, -0.42, -0.645, "Map zoom out", face)
		add(seat, eye, name .. "_waypoint", "WPT", "key", wpt, -0.365, -0.66, "Next waypoint", face)
		add(seat, eye, name, "MFD", "toggle", x, -0.50, -0.625, "Display power", face)
	end
	add(seat, eye, "master_caution", "MSTR CAUT", "button", -0.24, -0.17, -0.68, "Acknowledge cautions", { 0, 0.5, 0.87 })
	add(seat, eye, "cyclic", "CYCLIC", "grip", 0, -0.48, -0.37, "Take or hand over the flight controls")
end

station("pilot", PILOT)
station("gunner", GUNNER)

-- Pilot, right console: electrics and lights.
add("pilot", PILOT, "battery", "BATT", "toggle", 0.32, -0.545, -0.43, "Battery: DC power for the APU start and the lamps")
add("pilot", PILOT, "boost_pump", "BOOST", "toggle", 0.40, -0.545, -0.43, "Fuel boost pump: fuel for the APU and engine starts")
add("pilot", PILOT, "apu", "APU", "guarded", 0.32, -0.545, -0.32, "APU: compressed air for the starters and AC power")
add("pilot", PILOT, "anti_collision", "ANTI COL", "toggle", 0.40, -0.545, -0.32, "Anti-collision strobes")
add("pilot", PILOT, "gen1", "GEN 1", "toggle", 0.32, -0.545, -0.21, "Engine 1 generator")
add("pilot", PILOT, "gen2", "GEN 2", "toggle", 0.40, -0.545, -0.21, "Engine 2 generator")
add("pilot", PILOT, "nav_lights", "NAV", "toggle", 0.32, -0.545, -0.10, "Position lights")
add("pilot", PILOT, "sas", "SAS", "toggle", 0.40, -0.545, -0.10, "Stability augmentation: holds attitude and heading")
-- Pilot, left console: engines and rotor.
add("pilot", PILOT, "eng1_start", "START 1", "button", -0.40, -0.545, -0.45, "Engine 1 starter (APU air, power lever OFF)")
add("pilot", PILOT, "eng2_start", "START 2", "button", -0.32, -0.545, -0.45, "Engine 2 starter (APU air, power lever OFF)")
add("pilot", PILOT, "lever1", "PWR 1", "lever", -0.40, -0.51, -0.28, "Engine 1 power lever: OFF, IDLE, FLY. IDLE once the starter passes 20 % NG")
add("pilot", PILOT, "lever2", "PWR 2", "lever", -0.32, -0.51, -0.28, "Engine 2 power lever: OFF, IDLE, FLY")
add("pilot", PILOT, "rotor_brake", "ROTOR BRK", "toggle", -0.36, -0.525, -0.06, "Rotor brake: release before the engines turn the rotor")
add("pilot", PILOT, "park_brake", "PARK BRK", "toggle", -0.36, -0.545, -0.57, "Parking brake on the main wheels")
-- Gunner, left console: weapons.
add("gunner", GUNNER, "master_arm", "MASTER ARM", "guarded", -0.36, -0.545, -0.40, "Master arm: weapons live")
add("gunner", GUNNER, "gun", "GUN", "toggle", -0.36, -0.545, -0.25, "Action the 30 mm gun: it follows your helmet")

return { cockpit = {
	eyes = { PILOT, GUNNER },
	panels = panels,
	displays = displays,
	switches = switches,
	-- The airframe model's canopy is cut away inside these boxes so the
	-- crew sees out; the cockpit tub and frame are drawn instead.
	canopy = {
		{ min = { -1.25, 1.05, -2.45 }, max = { 1.25, 3.2, -0.72 } },
		{ min = { -1.25, 0.50, -4.70 }, max = { 1.25, 3.2, -2.45 } },
	},
} }
