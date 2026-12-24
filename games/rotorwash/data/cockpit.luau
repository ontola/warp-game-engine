-- The two cockpits: panels, displays and every switch, in the aircraft's
-- body frame (metres; x right, y up, -z forward). The pilot sits behind
-- and above the gunner, as in a tandem attack helicopter.
-- Live reload: edits apply when a new sortie starts (Enter after a crash
-- or the end of a sortie).
-- `id` names what a switch does (cockpit.rs ACTIONS); `kind` is one of
-- toggle, guarded, button, lever, key or grip. Panels have a `style`
-- (panel, shield, console, ort) that the renderer gives its shape; the
-- moulded parts round them (walls, sills, canopy frame, seat) follow the
-- eye points.

local PILOT = { 0, 1.58, -1.22 }
local GUNNER = { 0, 1.03, -3.20 }

local panels = {}
local displays = {}
local switches = {}

local function at(eye, x: number, y: number, z: number) return { eye[1] + x, eye[2] + y, eye[3] + z } end

local function add(seat: string, eye, id: string, label: string, kind: string, x: number, y: number, z: number, help: string, face)
	table.insert(switches, { id = id, label = label, seat = seat, kind = kind, at = at(eye, x, y, z), face = face or { 0, 1, 0 }, help = help })
end

local function panel(seat: string, eye, style: string, x: number, y: number, z: number, w: number, h: number, d: number, tilt: number)
	table.insert(panels, { seat = seat, style = style, at = at(eye, x, y, z), size = { w, h, d }, tilt = tilt })
end

-- A display with its bezel keys. `tilt` leans the top away; keys sit on
-- the display's face plane, just proud of it.
local function mfd(seat: string, eye, side: number, x: number, y: number, z: number, size: number, tilt: number, page: string)
	local name = if side == 0 then "mfd_l" else "mfd_r"
	table.insert(displays, { seat = seat, side = side, at = at(eye, x, y, z), size = size, tilt = tilt, page = page })
	local t = math.rad(tilt)
	local face = { 0, math.sin(t), math.cos(t) }
	local function key(id: string, label: string, kind: string, dx: number, dy: number, help: string)
		add(seat, eye, id, label, kind, x + dx, y + dy * math.cos(t), z - dy * math.sin(t) + 0.012, help, face)
	end
	local edge = size * 0.5 + 0.032
	key(name .. "_page", "PAGE", "key", -edge, size * 0.26, "Next display page")
	key(name .. "_zoom_in", "+", "key", -edge, 0, "Map zoom in")
	key(name .. "_zoom_out", "-", "key", -edge, -size * 0.26, "Map zoom out")
	key(name .. "_waypoint", "WPT", "key", edge, 0, "Next waypoint")
	key(name, "MFD", "toggle", 0, -size * 0.5 - 0.05, "Display power")
end

-- Pilot (rear seat): a wide panel with two displays under a glareshield,
-- consoles either side, centre cyclic.
panel("pilot", PILOT, "panel", 0, -0.40, -0.735, 0.74, 0.40, 0.08, 15)
panel("pilot", PILOT, "shield", 0, -0.17, -0.77, 0.70, 0.03, 0.22, -4)
panel("pilot", PILOT, "console", -0.35, -0.80, -0.30, 0.26, 0.50, 0.74, 0)
panel("pilot", PILOT, "console", 0.35, -0.80, -0.30, 0.26, 0.50, 0.74, 0)
mfd("pilot", PILOT, 0, -0.17, -0.385, -0.685, 0.19, 15, "eng")
mfd("pilot", PILOT, 1, 0.17, -0.385, -0.685, 0.19, 15, "tsd")
add("pilot", PILOT, "master_caution", "MSTR CAUT", "button", -0.25, -0.195, -0.655, "Acknowledge cautions", { 0, 0.5, 0.87 })
add("pilot", PILOT, "vision", "NVS MODE", "key", 0.25, -0.195, -0.655, "Your helmet picture: day, night vision (green) or thermal", { 0, 0.5, 0.87 })
add("pilot", PILOT, "cyclic", "CYCLIC", "grip", 0, -0.48, -0.37, "Take or hand over the flight controls")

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

-- Gunner (front seat): the TADS sight unit (ORT) in the middle with its two
-- handgrips, a display either side of it, a side-stick on the right.
panel("gunner", GUNNER, "ort", 0, -0.36, -0.56, 0.32, 0.30, 0.30, 0)
panel("gunner", GUNNER, "ort", 0, -0.17, -0.60, 0.28, 0.10, 0.26, -20)
panel("gunner", GUNNER, "shield", 0, -0.07, -0.76, 0.62, 0.03, 0.22, -4)
panel("gunner", GUNNER, "panel", -0.29, -0.47, -0.665, 0.25, 0.30, 0.06, 28)
panel("gunner", GUNNER, "panel", 0.29, -0.47, -0.665, 0.25, 0.30, 0.06, 28)
panel("gunner", GUNNER, "console", -0.33, -0.78, -0.25, 0.24, 0.46, 0.70, 0)
panel("gunner", GUNNER, "console", 0.33, -0.78, -0.25, 0.24, 0.46, 0.70, 0)
mfd("gunner", GUNNER, 0, -0.29, -0.46, -0.625, 0.16, 28, "tsd")
mfd("gunner", GUNNER, 1, 0.29, -0.46, -0.625, 0.16, 28, "eng")
add("gunner", GUNNER, "master_caution", "MSTR CAUT", "button", -0.24, -0.095, -0.645, "Acknowledge cautions", { 0, 0.5, 0.87 })
-- The ORT handgrips: left selects the sight and the picture, right takes
-- the TADS and zooms it.
add("gunner", GUNNER, "sight", "SIGHT SEL", "key", -0.18, -0.262, -0.425, "Aim the gun with your helmet (HEAD) or the nose camera (TADS)")
add("gunner", GUNNER, "vision", "VID SEL", "key", -0.235, -0.262, -0.425, "Picture: day, night vision (green) or thermal")
add("gunner", GUNNER, "ort", "ORT GRIP", "grip", 0.21, -0.35, -0.40, "Look through the TADS: the stick (or mouse) moves the sight")
add("gunner", GUNNER, "tads_zoom", "FOV", "key", 0.21, -0.262, -0.425, "TADS field of view: wide, medium, narrow, zoom")
add("gunner", GUNNER, "cyclic", "SIDE STICK", "grip", 0.33, -0.43, -0.18, "Take or hand over the flight controls")
-- Gunner, left console: weapons.
add("gunner", GUNNER, "master_arm", "MASTER ARM", "guarded", -0.33, -0.545, -0.40, "Master arm: weapons live")
add("gunner", GUNNER, "gun", "GUN", "toggle", -0.33, -0.545, -0.25, "Action the 30 mm gun: it follows your helmet or the TADS")

return { cockpit = {
	eyes = { PILOT, GUNNER },
	panels = panels,
	displays = displays,
	switches = switches,
	-- The airframe model is cut away round each cockpit (every triangle
	-- with a corner inside a box) for the crew's views; the cockpit's own
	-- walls, sills and canopy frame are drawn instead.
	canopy = {
		{ min = { -1.0, 1.0, -2.45 }, max = { 1.0, 1.95, 0.10 } },
		{ min = { -1.0, 0.45, -4.75 }, max = { 1.0, 1.95, -2.45 } },
	},
} }
