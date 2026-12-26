-- The two cockpits: panels, displays and every switch, in the aircraft's
-- body frame (metres; x right, y up, -z forward). The pilot sits behind
-- and above the gunner, as in a tandem attack helicopter.
-- Live reload: switch places and names apply when a new sortie starts; the
-- modelled parts and printed labels follow at the next start of the game.
-- `id` names what a switch does (cockpit.rs ACTIONS); `kind` is one of
-- toggle, guarded, button, lever, key or grip.
-- Panels have a `style` the renderer shapes (art.rs):
--   panel    an instrument panel, thick, with a printed face
--   plate    a printed switch plate; `title` heads it, and every switch on
--            it gets its label printed below
--   console  the box a row of plates sits on
--   shield   the glareshield over a panel
--   tedac    the gunner's sight display between its two handgrips
--   notes    the paper start-up checklist on its clipboard; done steps
--            are struck through in pen
-- `tilt` leans the top away: 0 faces the crew, 90 faces up.
-- The moulded parts round them (walls, sills, canopy frame, seat) follow
-- the eye points.

local PILOT = { 0, 1.58, -1.22 }
local GUNNER = { 0, 1.36, -3.20 }

local panels = {}
local displays = {}
local switches = {}

local function at(eye, x: number, y: number, z: number) return { eye[1] + x, eye[2] + y, eye[3] + z } end

-- What a switch is called written out, and how it works: shown beside it
-- when a player points at it, the second a moment later.
local TEXT: { [string]: { string } } = {
	battery = { "Battery", "Feeds the lamps and turns the APU over. The first switch of every start: nothing works without it." },
	gen1 = { "Generator 1", "Makes electricity from engine 1. Turn it on once the engine runs, before the APU goes off, or the displays go dark." },
	gen2 = { "Generator 2", "Makes electricity from engine 2. With both on, the APU can go off." },
	apu = { "Auxiliary power unit", "A small turbine that gives power and compressed air to start the engines. Lift the red guard, then switch it on. It needs the battery and the boost pump, and 11 seconds." },
	boost_pump = { "Fuel boost pump", "Pushes fuel to the APU and the engines. Turn it on before the APU." },
	anti_collision = { "Anti-collision light", "The red flashing beacons. On before anything turns, to warn people outside." },
	nav_lights = { "Navigation lights", "The steady red, green and white position lights." },
	sas = { "Stability system", "Holds attitude and heading for you. Without it the helicopter wanders and every correction is yours." },
	eng1_start = { "Engine 1 starter", "Spins engine 1 with air from the APU. The power lever must be OFF. When you hear two notes, move the lever to IDLE." },
	eng2_start = { "Engine 2 starter", "Spins engine 2 with air from the APU. The power lever must be OFF. When you hear two notes, move the lever to IDLE." },
	lever1 = { "Engine 1 power lever", "OFF, IDLE, FLY. To IDLE lets the fuel in: wait until the starter has it above 20 %. FLY gives full power. Trigger or push: forward, B or pull: back." },
	lever2 = { "Engine 2 power lever", "OFF, IDLE, FLY. To IDLE lets the fuel in: wait until the starter has it above 20 %. FLY gives full power. Trigger or push: forward, B or pull: back." },
	rotor_brake = { "Rotor brake", "Holds the blades still. Let it go before you start the engines." },
	park_brake = { "Parking brake", "Locks the main wheels. Let it go before you lift off." },
	master_caution = { "Master caution", "Lights when something needs attention: the display beside it says what. Press to say you have seen it." },
	vision = { "Vision", "Day, night vision or thermal. Thermal shows warm engines and is only on the gunner's camera." },
	cyclic = { "Flight stick", "Press to take the controls or hand them over. Tilts the helicopter forward, back and sideways, and it stays tilted." },
	sight = { "Gun sight", "Aim with your own eyes, or through the camera in the nose." },
	tads_zoom = { "Camera zoom", "One step closer. The left stick zooms smoothly." },
	tads_lock = { "Laser lock", "Holds the camera, laser and gun on the vehicle at the cross, or else on that spot on the ground. Again lets go." },
	head_aim = { "Head aiming", "Lit: your head and your hand both move the aim. Off: only your hand does." },
	ort = { "Sight grip", "Look through the camera in the nose. Hold the grip to work the gun." },
	master_arm = { "Master arm", "Makes the weapons live. Lift the red guard, then switch it on." },
	gun = { "30 mm gun", "Readies the gun under the nose. It turns to where you aim. Needs master arm." },
	mfd = { "Display power", "Turns this display on. It needs the APU or a generator, and tests itself first." },
	mfd_page = { "Next page", "Goes through what this display can show: engines, map, flight, checklist, the gunner's camera and the weapons. The names along the bottom of the display do the same: touch one, or point at it and pull the trigger." },
	mfd_zoom_in = { "Map closer", "Shows a smaller piece of the map, larger." },
	mfd_zoom_out = { "Map wider", "Shows more of the map." },
	mfd_waypoint = { "Next waypoint", "Leads you to the next point of the route." },
}

local function add(seat: string, eye, id: string, label: string, kind: string, x: number, y: number, z: number, help: string, face)
	local text = TEXT[id] or TEXT[(string.gsub(id, "^mfd_[lr]", "mfd"))] or { label, help }
	table.insert(switches, { id = id, label = label, name = text[1], seat = seat, kind = kind, at = at(eye, x, y, z), face = face or { 0, 1, 0 }, help = text[2] })
end

local function panel(seat: string, eye, style: string, x: number, y: number, z: number, w: number, h: number, d: number, tilt: number, title: string?)
	table.insert(panels, { seat = seat, style = style, at = at(eye, x, y, z), size = { w, h, d }, tilt = tilt, title = title or "" })
end

-- A place on the front of a panel `depth` thick with its centre at x, y, z:
-- `dx` right, `dy` up along the face, `off` the face towards the crew.
local function on(x: number, y: number, z: number, tilt: number, depth: number?)
	local t = math.rad(tilt)
	return function(dx: number, dy: number, off: number)
		local out = off + (depth or 0) / 2
		return x + dx, y + dy * math.cos(t) + out * math.sin(t), z - dy * math.sin(t) + out * math.cos(t)
	end, { 0, math.sin(t), math.cos(t) }
end

-- A display with its bezel keys.
local function mfd(seat: string, eye, side: number, x: number, y: number, z: number, size: number, tilt: number, page: string)
	local name = if side == 0 then "mfd_l" else "mfd_r"
	table.insert(displays, { seat = seat, side = side, at = at(eye, x, y, z), size = size, tilt = tilt, page = page })
	local place, face = on(x, y, z, tilt)
	local function key(id: string, label: string, kind: string, dx: number, dy: number, help: string)
		local kx, ky, kz = place(dx, dy, 0.006)
		add(seat, eye, id, label, kind, kx, ky, kz, help, face)
	end
	local edge = size * 0.5 + 0.017
	key(name .. "_page", "PAGE", "key", -edge, size * 0.32, "Next display page")
	key(name .. "_zoom_in", "+", "key", -edge, 0, "Map zoom in")
	key(name .. "_zoom_out", "-", "key", -edge, -size * 0.32, "Map zoom out")
	key(name .. "_waypoint", "WPT", "key", edge, size * 0.32, "Next waypoint")
	key(name, "MFD PWR", "toggle", 0, -size * 0.5 - 0.062, "Display power")
end

-- Pilot (rear seat): two big displays under a glareshield with the amber
-- up-front display between them, consoles either side, centre cyclic.
panel("pilot", PILOT, "panel", 0, -0.395, -0.66, 0.78, 0.42, 0.07, 18)
panel("pilot", PILOT, "shield", 0, -0.165, -0.74, 0.80, 0.03, 0.16, 0)
local front, forward = on(0, -0.395, -0.66, 18, 0.07)
local function pilot_front(id: string, label: string, kind: string, dx: number, dy: number, help: string)
	local x, y, z = front(dx, dy, 0.004)
	add("pilot", PILOT, id, label, kind, x, y, z, help, forward)
end
for side, x in { -0.145, 0.145 } do
	local dx, dy, dz = front(x, 0.004, 0.024)
	mfd("pilot", PILOT, side - 1, dx, dy, dz, 0.19, 18, if side == 1 then "eng" else "tsd")
end
pilot_front("master_caution", "MASTER CAUTION", "button", -0.325, 0.125, "Acknowledge cautions")
pilot_front("vision", "NVS MODE", "button", -0.325, 0.045, "Your helmet picture: day, night vision (green) or thermal")
add("pilot", PILOT, "cyclic", "CYCLIC", "grip", 0, -0.48, -0.36, "Take or hand over the flight controls")

local TOP = -0.55 -- the consoles' top
local function console(seat: string, eye, x: number, z: number, length: number) panel(seat, eye, "console", x, TOP - 0.25, z, 0.25, 0.50, length, 0) end
local function plate(seat: string, eye, title: string, x: number, z: number, h: number) panel(seat, eye, "plate", x, TOP, z, 0.232, h, 0.006, 90, title) end

console("pilot", PILOT, -0.355, -0.27, 0.68)
console("pilot", PILOT, 0.355, -0.27, 0.68)
-- Pilot, right console: electrics, fuel, lights, flight control.
plate("pilot", PILOT, "ELEC PWR", 0.355, -0.540, 0.118)
add("pilot", PILOT, "battery", "BATT", "toggle", 0.285, TOP, -0.536, "Battery: DC power for the APU start and the lamps")
add("pilot", PILOT, "gen1", "GEN 1", "toggle", 0.355, TOP, -0.536, "Engine 1 generator")
add("pilot", PILOT, "gen2", "GEN 2", "toggle", 0.425, TOP, -0.536, "Engine 2 generator")
plate("pilot", PILOT, "APU / FUEL", 0.355, -0.415, 0.124)
add("pilot", PILOT, "apu", "APU", "guarded", 0.310, TOP, -0.411, "APU: compressed air for the starters and AC power")
add("pilot", PILOT, "boost_pump", "BOOST PUMP", "toggle", 0.405, TOP, -0.411, "Fuel boost pump: fuel for the APU and engine starts")
plate("pilot", PILOT, "EXT LT", 0.355, -0.290, 0.118)
add("pilot", PILOT, "anti_collision", "ANTI COL", "toggle", 0.310, TOP, -0.286, "Anti-collision strobes")
add("pilot", PILOT, "nav_lights", "NAV", "toggle", 0.400, TOP, -0.286, "Position lights")
plate("pilot", PILOT, "FLT CONTROL", 0.355, -0.169, 0.118)
add("pilot", PILOT, "sas", "SAS", "toggle", 0.355, TOP, -0.165, "Stability augmentation: holds attitude and heading")
-- Pilot, left console: engine start, power levers, brakes.
plate("pilot", PILOT, "ENG START", -0.355, -0.546, 0.106)
add("pilot", PILOT, "eng1_start", "START 1", "button", -0.400, TOP, -0.540, "Engine 1 starter (APU air, power lever OFF)")
add("pilot", PILOT, "eng2_start", "START 2", "button", -0.310, TOP, -0.540, "Engine 2 starter (APU air, power lever OFF)")
plate("pilot", PILOT, "POWER", -0.355, -0.378, 0.222)
add("pilot", PILOT, "lever1", "PWR 1", "lever", -0.395, TOP + 0.075, -0.378, "Engine 1 power lever: OFF, IDLE, FLY. IDLE once the starter passes 20 % NG")
add("pilot", PILOT, "lever2", "PWR 2", "lever", -0.315, TOP + 0.075, -0.378, "Engine 2 power lever: OFF, IDLE, FLY")
plate("pilot", PILOT, "BRAKES", -0.355, -0.204, 0.118)
add("pilot", PILOT, "rotor_brake", "ROTOR", "toggle", -0.400, TOP, -0.200, "Rotor brake: release before the engines turn the rotor")
add("pilot", PILOT, "park_brake", "PARK", "toggle", -0.310, TOP, -0.200, "Parking brake on the main wheels")

-- The start-up checklist on a board clamped to the right console.
panel("pilot", PILOT, "notes", 0.130, -0.505, -0.290, 0.180, 0.240, 0.004, 62)

-- Gunner (front seat): the sight display (TEDAC) in the middle between its
-- two handgrips, a display either side, a side-stick on the right.
local TEDAC = 14
panel("gunner", GUNNER, "tedac", 0, -0.335, -0.50, 0.27, 0.25, 0.12, TEDAC)
panel("gunner", GUNNER, "shield", 0, -0.215, -0.71, 0.80, 0.03, 0.28, 0)
panel("gunner", GUNNER, "panel", -0.285, -0.415, -0.645, 0.27, 0.36, 0.06, 24)
panel("gunner", GUNNER, "panel", 0.285, -0.415, -0.645, 0.27, 0.36, 0.06, 24)
console("gunner", GUNNER, -0.335, -0.22, 0.66)
console("gunner", GUNNER, 0.335, -0.22, 0.66)
for side, x in { -0.285, 0.285 } do
	local spot, face = on(x, -0.415, -0.645, 24, 0.06)
	local dx, dy, dz = spot(0, -0.012, 0.022)
	mfd("gunner", GUNNER, side - 1, dx, dy, dz, 0.165, 24, if side == 1 then "tsd" else "eng")
	if side == 1 then
		dx, dy, dz = spot(-0.09, 0.147, 0.004)
		add("gunner", GUNNER, "master_caution", "MASTER CAUTION", "button", dx, dy, dz, "Acknowledge cautions", face)
	end
end
local sight, outward = on(0, -0.335, -0.50, TEDAC, 0.12)
for i, k in {
	{ "sight", "SIGHT", "Aim the gun with your helmet (HEAD) or the nose camera (TADS)" },
	{ "vision", "VIDEO", "Picture: day, night vision (green), thermal white hot or black hot" },
	{ "tads_zoom", "FOV", "TADS field of view: wide, medium, narrow, zoom" },
	{ "tads_lock", "LOCK", "Lock on the vehicle at the crosshair, else on the ground there, or let go" },
	{ "head_aim", "HEAD", "The sight follows your head and your hand (lit), or only your hand" },
} do
	local x, y, z = sight((i - 3) * 0.046, -0.094, 0.006)
	add("gunner", GUNNER, k[1], k[2], "key", x, y, z, k[3], outward)
end
add("gunner", GUNNER, "ort", "SIGHT GRIP", "grip", 0.180, -0.45, -0.40, "Look through the TADS: the stick (or mouse) moves the sight")
add("gunner", GUNNER, "cyclic", "SIDE STICK", "grip", 0.335, -0.43, -0.16, "Take or hand over the flight controls")
-- Gunner, left console: weapons.
plate("gunner", GUNNER, "ARMAMENT", -0.335, -0.375, 0.130)
add("gunner", GUNNER, "master_arm", "MASTER ARM", "guarded", -0.382, TOP, -0.371, "Master arm: weapons live")
add("gunner", GUNNER, "gun", "GUN 30 MM", "toggle", -0.290, TOP, -0.371, "Action the 30 mm gun: it follows your helmet or the TADS")
-- Blank covers where nothing is fitted.
plate("gunner", GUNNER, "COMMS", -0.335, -0.490, 0.090)
plate("gunner", GUNNER, "STOWAGE", 0.335, -0.440, 0.190)
panel("gunner", GUNNER, "notes", 0.325, -0.505, -0.350, 0.165, 0.220, 0.004, 55)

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
