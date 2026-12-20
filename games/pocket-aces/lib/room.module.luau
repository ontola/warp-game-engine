--!strict
-- The lounge: a stadium card table under a long green lamp, leather club
-- chairs, a herringbone floor with a rug, teal damask walls over dark wood
-- panelling, a fireplace behind the dealer, a back-lit bar and paintings.
-- Everything is built once in `build` (no renderer rebuilds later); the
-- fire and the lights are set every tick in `tick`.
local v = vector.create
local room = {}

room.FELT_Y = 0.76
room.HALF = 0.62 -- half the straight length of the table
room.R = 0.70 -- radius of its round ends
room.SEAT_H = 0.47
room.W, room.D, room.H = 12, 10, 3.2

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
local PANEL = { color = "#2a170c", roughness = 0.35 }
local PANEL_LIGHT = { color = "#3a2112", roughness = 0.32 }
local BRASS = { color = "#c89a4a", roughness = 0.25, metal = 1 }
local STONE = { color = "#6d6358", roughness = 0.8 }
local SOOT = { color = "#0c0a09", roughness = 0.9 }
local RUG = { color = "#4a1418", roughness = 0.95 }
local RUG_EDGE = { color = "#b08a4a", roughness = 0.9 }
local CEILING = { color = "#1a120c", roughness = 0.7 }
local GLASS = { "#3e7d4a", "#8a4b1c", "#c9a36a", "#5a1d2a", "#2f5f7a", "#d8d0b8" }

local function cube(pos: vector, size: vector, look, yaw: number?)
	return world.spawn("cube", { pos = pos, size = size, rot = v(0, yaw or 0, 0), color = look.color, roughness = look.roughness,
		metal = look.metal or 0, emissive = look.emissive or 0, solid = false, tag = "room" })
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
		world.spawn("assets/wallpaper.glb", { pos = w.pos + v(0, 1.05, 0) + f * 0.01, rot = v(0, w.yaw, 0), size = v(w.len / 12, 1, 1), solid = false, tag = "room" })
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
	-- Ceiling beams.
	for k = -2, 2 do cube(v(k * 2.4, H - 0.12, 0), v(0.22, 0.2, D), PANEL) end
	-- The table and its lamp.
	world.spawn("assets/table.glb", { pos = v(0, 0, 0), solid = false, tag = "room" })
	world.spawn("assets/lamp.glb", { pos = v(0, 1.8, 0), solid = false, tag = "room" })
	-- The fireplace behind the dealer.
	local fz = -D / 2 + 0.25
	cube(v(0, 0.6, fz), v(2.1, 1.2, 0.5), STONE)
	cube(v(0, 1.25, fz + 0.06), v(2.4, 0.1, 0.62), PANEL_LIGHT)
	cube(v(0, 0.45, fz + 0.06), v(1.0, 0.8, 0.42), SOOT)
	cube(v(0, 0.08, fz + 0.5), v(2.3, 0.1, 0.5), STONE)
	for k = -1, 1 do cube(v(k * 0.2, 0.12, fz + 0.2), v(0.16, 0.1, 0.5), { color = "#2a1a10", roughness = 0.9 }, 0.3 * k) end
	cube(v(0, 1.9, fz - 0.1), v(1.4, 1.0, 0.06), BRASS)
	world.spawn("assets/painting_0.glb", { pos = v(0, 1.9, fz - 0.05), solid = false, tag = "room" })
	-- The bar on the left wall: a counter, shelves of bottles, a warm back light.
	local bx = -W / 2 + 0.35
	cube(v(bx, 1.75, -1.0), v(0.08, 1.1, 2.8), { color = "#e0a860", emissive = 0.35, roughness = 0.6 }, 0)
	for k, y in { 1.35, 1.75, 2.15 } do
		cube(v(bx + 0.12, y - 0.03, -1.0), v(0.28, 0.04, 2.8), PANEL_LIGHT)
		for b = 0, 12 do
			local glass = GLASS[(b * 7 + k * 3) % #GLASS + 1]
			local h = 0.22 + ((b * 5 + k) % 4) * 0.04
			cube(v(bx + 0.14, y + h / 2, -2.25 + b * 0.2), v(0.07, h, 0.07), { color = glass, roughness = 0.08, metal = 0.1, emissive = 0.02 })
		end
	end
	cube(v(bx + 0.9, 0.55, -1.0), v(0.6, 1.1, 3.2), PANEL)
	cube(v(bx + 0.9, 1.12, -1.0), v(0.72, 0.05, 3.3), PANEL_LIGHT)
	cube(v(bx + 0.62, 1.0, -1.0), v(0.03, 0.03, 3.3), BRASS)
	-- Paintings on the right wall and behind the camera's usual side.
	world.spawn("assets/painting_1.glb", { pos = v(W / 2 - 0.05, 1.8, -1.2), rot = v(0, -math.pi / 2, 0), solid = false, tag = "room" })
	world.spawn("assets/painting_2.glb", { pos = v(W / 2 - 0.05, 1.8, 1.6), rot = v(0, -math.pi / 2, 0), solid = false, tag = "room" })
	world.spawn("assets/painting_1.glb", { pos = v(-1.8, 1.8, D / 2 - 0.05), rot = v(0, math.pi, 0), solid = false, tag = "room" })
	world.spawn("assets/painting_2.glb", { pos = v(1.8, 1.8, D / 2 - 0.05), rot = v(0, math.pi, 0), solid = false, tag = "room" })
	-- Wall sconces.
	room.sconces = { v(-2.4, 1.75, -D / 2 + 0.12), v(2.4, 1.75, -D / 2 + 0.12), v(W / 2 - 0.12, 1.75, 0.2), v(-W / 2 + 0.12, 1.75, 1.8),
		v(0, 1.75, D / 2 - 0.12), v(W / 2 - 0.12, 1.75, 3.2) }
	for _, p in room.sconces do
		local inward = room.inward(p)
		cube(p - inward * 0.04, v(0.16, 0.24, 0.16), BRASS)
		-- A frosted shade, not a bare bulb: in a dark close-up a bright bulb
		-- blooms into a blob behind the face.
		world.spawn("box", { pos = p + inward * 0.08 + v(0, 0.1, 0), size = v(0.12, 0.13, 0.12), color = "#6e5a40", emissive = 0.02, solid = false, tag = "room" })
	end
	-- A side table with a whisky glass and a deck box near the bar.
	cube(v(-3.6, 0.32, 2.4), v(0.5, 0.64, 0.5), PANEL)
	world.spawn("sphere", { pos = v(-3.6, 0.85, 2.4), size = v(0.3, 0.42, 0.3), color = "#2a4030", roughness = 0.2, solid = false, tag = "room" })
	room.fire_z = fz + 0.12
end

-- Lights for this moment: the lamp over the table (three shadowed spots),
-- the fire flickering, the sconces and the bar glow.
function room.light(t: number)
	local spots = {}
	for _, x in { -0.62, 0, 0.62 } do
		table.insert(spots, { pos = v(x, 1.78, 0), dir = v(0, -1, 0), color = "#ffd7a0", intensity = 520, range = 6, angle = 58, inner = 0.45 })
	end
	local flicker = 0.78 + 0.12 * math.sin(t * 7.3) + 0.07 * math.sin(t * 13.1 + 1.7) + 0.05 * math.sin(t * 23.7)
	table.insert(spots, { pos = v(0, 0.55, room.fire_z + 0.45), dir = v(0, 0.15, 1), color = "#ff8a3a", intensity = 260 * flicker, range = 9, angle = 70, inner = 0.3 })
	lights.spots(spots)
	local lamps = {}
	for _, p in room.sconces do table.insert(lamps, { pos = p + room.inward(p) * 0.6 + v(0, 0.05, 0), color = "#ffc988", intensity = 14, range = 5.5 }) end
	table.insert(lamps, { pos = v(-room.W / 2 + 0.6, 1.8, -1.0), color = "#ffb060", intensity = 60, range = 4.5 })
	table.insert(lamps, { pos = v(0, 0.5, room.fire_z + 0.3), color = "#ff7a2a", intensity = 90 * flicker, range = 5 })
	lights.set(lamps)
end

-- Flames in the fireplace, a few tongues a tick.
function room.fire(tick: number)
	if tick % 3 ~= 0 then return end
	local k = tick // 3
	for i = -1, 1 do
		local wob = math.sin(k * 0.9 + i * 2.1)
		fx.flame(v(i * 0.18 + wob * 0.03, 0.2, room.fire_z + 0.18), 0.16 + 0.04 * math.abs(wob), 0.34 + 0.12 * (1 + math.sin(k * 1.7 + i)), 0.45)
	end
end

return room
