--!strict
-- Brown café with rain on the windows, a hearth and a back-lit bar.
-- Build the furniture once. Only the lights need per-tick updates.
local v = vector.create
local room = {}

room.FELT_Y = 0.76
room.HALF = 0.62 -- half the straight length of the table
room.R = 0.70 -- radius of its round ends
room.SEAT_H = 0.47
room.W, room.D, room.H = 12, 10, 3.2

-- A script reload keeps the furniture and does not run build again.
local FIREPLACE_Z = -room.D / 2 + 0.25
local FIRE_Z = FIREPLACE_Z + 0.12
local SCONCES = {
	v(-2.4, 1.75, -room.D / 2 + 0.12), v(2.4, 1.75, -room.D / 2 + 0.12),
	v(room.W / 2 - 0.12, 1.75, 0.2), v(-room.W / 2 + 0.12, 1.75, 1.8),
	v(-2.14, 1.75, room.D / 2 - 0.12), v(room.W / 2 - 0.12, 1.75, 3.2),
}

-- A point on the table's edge grown by `offset` metres, `f` (0..1) of the
-- way round, and the outward direction there. f = 0 is the middle of the
-- far side (z < 0, where the dealer stands); it runs towards +x.
function room.edge(f: number, offset: number): (vector, vector)
	local r = room.R + offset
	local half = room.HALF
	local per = 2 * math.pi * r + 4 * half
	local s = (f % 1) * per
	-- Segments from the dealer's spot: half the far side, right end, near side, left end, far side.
	if s < half then
		return v(s, 0, -r), v(0, 0, -1)
	end
	s -= half
	if s < math.pi * r then
		local a = -math.pi / 2 + s / r
		return v(half + r * math.cos(a), 0, r * math.sin(a)), v(math.cos(a), 0, math.sin(a))
	end
	s -= math.pi * r
	if s < 2 * half then
		return v(half - s, 0, r), v(0, 0, 1)
	end
	s -= 2 * half
	if s < math.pi * r then
		local a = math.pi / 2 + s / r
		return v(-half + r * math.cos(a), 0, r * math.sin(a)), v(math.cos(a), 0, math.sin(a))
	end
	s -= math.pi * r
	return v(-half + s, 0, -r), v(0, 0, -1)
end

-- Where seat `k` of `n` sits round the table: the dealer is at f = 0, the
-- players spread over the rest. Seat 1 is the dealer's left.
function room.seat_f(k: number, n: number): number
	local gap = 0.12
	return gap + (1 - 2 * gap) * (k - 1) / math.max(1, n - 1)
end

function room.yaw_to(dir: vector): number
	return math.atan2(dir.x, dir.z)
end

local CHAIR = { color = "#3a1412", roughness = 0.42 }
local CHAIR_DARK = { color = "#1d0b0a", roughness = 0.5 }
local PANEL = { color = "#41231a", roughness = 0.35, surface = 2 }
local PANEL_LIGHT = { color = "#693922", roughness = 0.32, surface = 2 }
local BRASS = { color = "#c89a4a", roughness = 0.25, metal = 1 }
local STONE = { color = "#6d6358", roughness = 0.8 }
local RUG = { color = "#531a16", roughness = 0.95, surface = 3 }
local RUG_EDGE = { color = "#b08a4a", roughness = 0.9 }
local CEILING = { color = "#1a120c", roughness = 0.7 }
local GLASS = { "#3e7d4a", "#8a4b1c", "#c9a36a", "#5a1d2a", "#2f5f7a", "#d8d0b8" }

local function cube(pos: vector, size: vector, look, yaw: number?)
	return world.spawn("cube", { pos = pos, size = size, rot = v(0, yaw or 0, 0), color = look.color, roughness = look.roughness,
		metal = look.metal or 0, emissive = look.emissive or 0, surface = look.surface, solid = false, tag = "room" })
end

local function window(at, yaw, width)
	local normal = v(math.sin(yaw), 0, math.cos(yaw))
	local side = v(normal.z, 0, -normal.x)
	local function part(x, y, z, w, h, depth, look)
		cube(at + side*x + v(0, y, 0) + normal*z, v(w,h,depth), look, yaw)
	end
	part(0, 1.86, 0, width, 1.87, 0.05, { color = "#172131", surface = 1 })
	for k = 0, 4 do
		local x = (k/4 - 0.5) * width
		part(x, 1.86, 0.05, if k%2 == 0 then 0.072 else 0.03, 1.92, 0.095, PANEL)
		if k%2 == 0 then part(x, 1.86, 0.102, 0.009, 1.91, 0.012, BRASS) end
	end
	for _, h in { 0.93, 2.33, 2.79 } do part(0, h, 0.066, width+0.12, 0.062, 0.12, PANEL_LIGHT) end
	part(0, 0.9, 0.1, width+0.21, 0.07, 0.31, PANEL_LIGHT)
	part(0, 2.87, 0.09, width+0.22, 0.11, 0.21, PANEL)
end

local function candle(at)
	cube(at+v(0,0.008,0), v(0.097,0.016,0.097), BRASS)
	world.spawn("sphere", {pos=at+v(0,0.055,0), size=v(0.078,0.106,0.078), color="#c27336", emissive=0.005, solid=false, tag="room"})
	world.spawn("sphere", {pos=at+v(0,0.127,0), size=v(0.019,0.042,0.019), color="#ffd482", emissive=0.035, solid=false, tag="room"})
end

local function nook(at, yaw)
	local side = v(math.cos(yaw), 0, -math.sin(yaw))
	local front = v(math.sin(yaw), 0, math.cos(yaw))
	cube(at+v(0,0.37,0),v(0.12,0.74,0.12),PANEL, yaw)
	cube(at+v(0,0.735,0),v(0.84,0.08,0.66),PANEL_LIGHT, yaw)
	cube(at+v(0,0.709,0),v(0.85,0.009,0.67),BRASS, yaw)
	candle(at+v(0,0.775,0))
	for _, dir in {-1,1} do
		local seat = room.chair()
		room.place_chair(seat, at + side * (0.72*dir) + front*0.1, yaw-dir*1.78, true)
	end
end

-- A club chair: its parts (local offset from the seat centre, size, look).
local CHAIR_PARTS = {
	{ v(0, 0.36, -0.02), v(0.62, 0.16, 0.58), CHAIR },
	{ v(0, 0.24, -0.02), v(0.6, 0.12, 0.56), CHAIR_DARK },
	{ v(0, 0.7, -0.3), v(0.62, 0.62, 0.14), CHAIR },
	{ v(-0.33, 0.55, -0.04), v(0.12, 0.3, 0.58), CHAIR },
	{ v(0.33, 0.55, -0.04), v(0.12, 0.3, 0.58), CHAIR },
	{ v(0, 0.08, -0.02), v(0.56, 0.16, 0.5), CHAIR_DARK },
}

function room.chair(): { number }
	local ids = {}
	for _, part in CHAIR_PARTS do table.insert(ids, cube(v(0, -5, 0), part[2], part[3])) end
	return ids
end

-- Put a chair's parts at `at` (floor under the seat centre), facing `yaw`.
function room.place_chair(ids: { number }, at: vector, yaw: number, visible: boolean)
	local f = v(math.sin(yaw), 0, math.cos(yaw))
	local r = v(f.z, 0, -f.x)
	for k, part in CHAIR_PARTS do
		local o = part[1]
		world.set(ids[k], { pos = at + r * o.x + v(0, o.y, 0) + f * o.z, rot = v(0, yaw, 0), visible = visible })
	end
end

-- Unit vector from a wall point into the room.
function room.inward(p: vector): vector
	if math.abs(p.x) > room.W / 2 - 0.5 then return vector.create(-math.sign(p.x), 0, 0) end
	return vector.create(0, 0, -math.sign(p.z))
end

function room.build()
	local W, D, H = room.W, room.D, room.H
	world.spawn("assets/floor.glb", { pos = v(0, 0, 0), solid = false, tag = "room" })
	-- Rug under the table, with a gold border.
	cube(v(0, 0.006, 0), v(5.4, 0.012, 4.2), RUG_EDGE)
	cube(v(0, 0.012, 0), v(5.2, 0.012, 4.0), RUG)
	-- Walls: wallpaper above dark panelling, a brass picture rail.
	local walls = {
		{ pos = v(0, 0, -D / 2), yaw = 0, len = W },
		{ pos = v(0, 0, D / 2), yaw = math.pi, len = W },
		{ pos = v(-W / 2, 0, 0), yaw = math.pi / 2, len = D },
		{ pos = v(W / 2, 0, 0), yaw = -math.pi / 2, len = D },
	}
	for _, w in walls do
		local f = v(math.sin(w.yaw), 0, math.cos(w.yaw))
		cube(w.pos + v(0, 1.86, 0), v(w.len+0.04, 1.76, 0.048), {color="#57372b", surface=4}, w.yaw)
		cube(w.pos + v(0, 0.52, 0) + f * 0.03, v(w.len, 1.04, 0.06), PANEL, w.yaw)
		cube(w.pos + v(0, 1.06, 0) + f * 0.06, v(w.len, 0.05, 0.06), PANEL_LIGHT, w.yaw)
		cube(w.pos + v(0, 0.06, 0) + f * 0.07, v(w.len, 0.12, 0.04), PANEL_LIGHT, w.yaw)
		cube(w.pos + v(0, 2.62, 0) + f * 0.02, v(w.len, 0.03, 0.02), BRASS, w.yaw)
		-- Panels in the wainscot.
		local n = math.floor(w.len / 1.1)
		for k = 1, n do
			local x = (k - 0.5) / n * w.len - w.len / 2
			local side = v(f.z, 0, -f.x)
			cube(w.pos + side * x + v(0, 0.55, 0) + f * 0.065, v(w.len / n - 0.22, 0.7, 0.012), PANEL_LIGHT, w.yaw)
		end
		cube(w.pos + v(0, 2.9, 0) + f * 0.01, v(w.len, 0.6, 0.02), CEILING, w.yaw)
	end
	cube(v(0, H, 0), v(W, 0.1, D), CEILING)
	window(v(3.96,0,-D/2+0.18), 0, 2.72)
	window(v(-3.96,0,-D/2+0.18), 0, 2.72)
	window(v(W/2-0.18,0,-2.46), -math.pi/2, 3.64)
	window(v(0,0,D/2-0.18), math.pi, 3.04)
	nook(v(3.64,0,-3.96),0.11)
	nook(v(-3.56,0,-3.96),-0.19)
	nook(v(3.87,0,2.1),-1.42)
	nook(v(0.24,0,3.98),math.pi)
	-- Ceiling beams.
	for k = -2, 2 do cube(v(k * 2.4, H - 0.12, 0), v(0.22, 0.2, D), PANEL) end
	-- The table and its lamp.
	world.spawn("assets/table.glb", { pos = v(0, 0, 0), solid = false, tag = "room" })
	-- Leave the dealer's face visible over the felt from the high wide shot.
	local lamp = 2.05
	world.spawn("assets/lamp.glb", { pos = v(0, lamp, 0), solid = false, tag = "room" })
	for _, x in {-0.62,0,0.62} do
		for i = 0, 15 do
			local a = i * math.pi / 8
			local pos = v(x + 0.168*math.sin(a),lamp + 0.05,0.168*math.cos(a))
			cube(pos, v(0.068,0.014,0.012), BRASS, a)
			cube(pos-v(0,0.009,0), v(0.068,0.005,0.009), {color="#ffc369",emissive=0.012}, a)
		end
		cube(v(x,lamp + 0.213,0),v(0.108,0.061,0.11),BRASS)
	end
	-- The fireplace behind the dealer.
	local fz = FIREPLACE_Z
	cube(v(0, 0.6, fz), v(2.1, 1.2, 0.5), STONE)
	cube(v(0, 1.25, fz + 0.06), v(2.4, 0.1, 0.62), PANEL_LIGHT)
	for _, x in {-0.86,0.86} do
		candle(v(x,1.30,fz+0.2))
		candle(v(x*1.17,1.30,fz+0.16))
		cube(v(x*0.83,0.61,fz+0.256),v(0.31,1.14,0.1),PANEL)
		cube(v(x*0.83,0.61,fz+0.31),v(0.22,0.97,0.02),PANEL_LIGHT)
	end
	cube(v(0,1.08,fz+0.27), v(2.14,0.25,0.085),PANEL)
	cube(v(0, 0.45, fz + 0.06), v(1.0, 0.8, 0.42), {color = "#140c08", surface = 5})
	cube(v(0, 0.08, fz + 0.5), v(2.3, 0.1, 0.5), STONE)
	for k = -1, 1 do cube(v(k * 0.2, 0.12, fz + 0.2), v(0.16, 0.1, 0.5), { color = "#2a1a10", roughness = 0.9 }, 0.3 * k) end
	cube(v(0, 1.9, fz - 0.1), v(1.4, 1.0, 0.06), BRASS)
	world.spawn("assets/painting_0.glb", { pos = v(0, 1.9, fz - 0.05), solid = false, tag = "room" })
	-- The bar on the left wall: a counter, shelves of bottles, a warm back light.
	local bx = -W / 2 + 0.35
	cube(v(bx, 1.75, -1.0), v(0.08, 1.1, 2.8), { color = "#c9793c", emissive = 0.002, roughness = 0.6 }, 0)
	for k, y in { 1.35, 1.75, 2.15 } do
		cube(v(bx + 0.12, y - 0.03, -1.0), v(0.28, 0.04, 2.8), PANEL_LIGHT)
		for b = 0, 12 do
			local glass = GLASS[(b * 7 + k * 3) % #GLASS + 1]
			local h = 0.22 + ((b * 5 + k) % 4) * 0.04
			cube(v(bx + 0.14, y + h / 2, -2.25 + b * 0.2), v(0.07, h, 0.07), { color = glass, roughness = 0.08, metal = 0.1, emissive = 0.0007 })
			cube(v(bx + 0.14, y + h + 0.035, -2.25 + b * 0.2), v(0.035,0.07,0.035), BRASS)
		end
	end
	cube(v(bx + 0.9, 0.55, -1.0), v(0.6, 1.1, 3.2), PANEL)
	cube(v(bx + 0.9, 1.12, -1.0), v(0.72, 0.05, 3.3), PANEL_LIGHT)
	cube(v(bx + 1.21, 1.0, -1.0), v(0.03, 0.03, 3.3), BRASS)
	for _, z in {-2.42, -1.04, 0.34} do
		candle(v(bx + 1.04, 1.145, z))
	end
	-- Paintings on the right wall and behind the camera's usual side.
	world.spawn("assets/painting_2.glb", { pos = v(W / 2 - 0.05, 1.8, 1.6), rot = v(0, -math.pi / 2, 0), solid = false, tag = "room" })
	world.spawn("assets/painting_1.glb", { pos = v(-3.4, 1.8, D / 2 - 0.05), rot = v(0, math.pi, 0), solid = false, tag = "room" })
	world.spawn("assets/painting_2.glb", { pos = v(3.4, 1.8, D / 2 - 0.05), rot = v(0, math.pi, 0), solid = false, tag = "room" })
	-- Wall sconces.
	for _, p in SCONCES do
		local inward = room.inward(p)
		cube(p - inward * 0.04, v(0.16, 0.24, 0.16), BRASS)
		-- A frosted shade, not a bare bulb: in a dark close-up a bright bulb
		-- blooms into a blob behind the face.
		world.spawn("box", { pos = p + inward * 0.08 + v(0, 0.1, 0), size = v(0.12, 0.13, 0.12), color = "#6e5a40", emissive = 0.02, solid = false, tag = "room" })
	end
	nook(v(-3.66, 0, 2.38), 1.9)
end

-- Lights for this moment: the lamp over the table (three shadowed spots),
-- the fire flickering, the sconces and the bar glow.
function room.light(t: number)
	local spots = {}
	for _, x in { -0.62, 0, 0.62 } do
		table.insert(spots, { pos = v(x, 1.78, 0), dir = v(0, -1, 0), color = "#ffdeb1", intensity = 25, range = 2.4, angle = 50, inner = 22 })
	end
	local flicker = 0.78 + 0.12 * math.sin(t * 7.3) + 0.07 * math.sin(t * 13.1 + 1.7) + 0.05 * math.sin(t * 23.7)
	table.insert(spots, { pos = v(0, 0.55, FIRE_Z + 0.45), dir = v(0, 0.15, 1), color = "#ff8a3a", intensity = 55 * flicker, range = 6, angle = 70, inner = 20 })
	lights.spots(spots)
	local lamps = {}
	for _, p in {v(3.64,0.96,-3.96),v(-3.56,0.96,-3.96),v(3.87,0.96,2.1),v(0.24,0.96,3.98),v(-3.66,0.96,2.38)} do
		table.insert(lamps, {pos=p,color="#ffae58",intensity=2.1*flicker,range=1.6})
	end
	for _, p in SCONCES do table.insert(lamps, { pos = p + room.inward(p) * 0.6 + v(0, 0.05, 0), color = "#ffc988", intensity = 18, range = 4 }) end
	-- Spill below the pendant shades reaches faces outside the direct cones.
	for _, x in { -0.62, 0.62 } do
		table.insert(lamps, { pos = v(x, 1.82, 0), color = "#ffe1bf", intensity = 18, range = 3.2 })
	end
	table.insert(lamps, { pos = v(3.0, 2.35, 0.8), color = "#91bcff", intensity = 52, range = 5 })
	table.insert(lamps, { pos = v(-1.3, 2.18, -2.22), color = "#ffad62", intensity = 36, range = 3.2 })
	table.insert(lamps, { pos = v(-2.2, 1.95, 1.96), color = "#ffbc82", intensity = 30, range = 3.5 })
	table.insert(lamps, { pos = v(0.5, 2.16, 2.7), color = "#93c3ff", intensity = 39, range = 3.6 })
	table.insert(lamps, { pos = v(-room.W / 2 + 0.72, 1.8, -1.0), color = "#ffb060", intensity = 42, range = 4.5 })
	table.insert(lamps, { pos = v(-3.87, 1.43, -1.02), color = "#ffad59", intensity = 14 * flicker, range = 2.7 })
	table.insert(lamps, { pos = v(0, 0.5, FIRE_Z + 0.3), color = "#ff7a2a", intensity = 16 * flicker, range = 3 })
	lights.set(lamps)
end

return room
