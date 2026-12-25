--!strict
-- The island's buildings, one builder for the players' villages and the
-- fields' farms alike: a stone footing, plaster walls with a timber frame, a
-- tiled roof with real eaves and bargeboards, shuttered windows, a plank
-- door and a chimney. About 150 triangles a house.
local Mk = require("lib/mk")
local v = vector.create

local H = {}

H.WALL = "#efe6d2"
H.TIMBER = "#4a3322"
H.STONE = "#a3968a"
local GLASS = "#ffd890"

-- A player's colour as roofs and kerbs show it. The pure colour washes out
-- in full sun, so it is deeper and more saturated than on the scoreboard.
function H.paint(color: string): string
	local c = {}
	for i = 2, 6, 2 do table.insert(c, (tonumber(string.sub(color, i, i + 1), 16) or 0) / 255) end
	local top = math.max(c[1], c[2], c[3], 0.01)
	local out = "#"
	for _, x in c do
		out ..= string.format("%02x", math.floor(math.clamp(top * (1 - (1 - x / top) * 1.2) * 0.76, 0, 1) * 255 + 0.5))
	end
	return out
end

-- A flat patch on the plane `z` metres in front of `at` (seen from +z under
-- `yaw`), from (x0, y0) to (x1, y1).
function H.panel(m, at: vector, yaw: number, z: number, x0: number, y0: number, x1: number, y1: number, color: string, finish: number?)
	local function P(x: number, y: number) return at + Mk.turn(v(x, y, z), yaw) end
	m:quad(P(x0, y0), P(x1, y0), P(x1, y1), P(x0, y1), color, finish)
end

-- A beam on that plane from (x0, y0) to (x1, y1), `w` wide.
function H.beam(m, at: vector, yaw: number, z: number, x0: number, y0: number, x1: number, y1: number, w: number, color: string)
	local dx, dy = x1 - x0, y1 - y0
	local l = math.sqrt(dx * dx + dy * dy)
	local nx, ny = -dy / l * w / 2, dx / l * w / 2
	local function P(x: number, y: number) return at + Mk.turn(v(x, y, z), yaw) end
	m:quad(P(x0 - nx, y0 - ny), P(x1 - nx, y1 - ny), P(x1 + nx, y1 + ny), P(x0 + nx, y0 + ny), color, Mk.WOOD)
end

local function window(m, at: vector, yaw: number, z: number, x: number, y: number, s: number, shutter: string)
	H.panel(m, at, yaw, z + 0.05, x - s * 0.6, y - 0.08, x + s * 0.6, y + s * 1.2 + 0.08, H.TIMBER, Mk.WOOD)
	H.panel(m, at, yaw, z + 0.07, x - s * 0.45, y, x + s * 0.45, y + s * 1.2, GLASS, Mk.WINDOW)
	for k = -1, 1, 2 do
		local a, b = x + k * s * 0.6, x + k * s * 1.05
		H.panel(m, at, yaw, z + 0.09, math.min(a, b), y - 0.05, math.max(a, b), y + s * 1.2 + 0.05, shutter, Mk.WOOD)
	end
end

-- A gable roof whose ridge runs along x: slopes with thick edges, eaves
-- that hang `over` metres past the walls, bargeboards on the gables.
function H.roof(m, at: vector, w: number, d: number, rise: number, yaw: number, color: string, wall: string, over: number?)
	local o = over or 0.4
	local slope = rise / (d / 2)
	local hw, hd = w / 2 + o, d / 2 + o
	local low, high = 0.14 - o * slope, rise + 0.14
	local t = v(0, 0.2, 0)
	local dark = Mk.mix(H.TIMBER, "#000000", 0.2)
	local function P(x: number, y: number, z: number) return at + Mk.turn(v(x, y, z), yaw) end
	local r1, r2 = P(-hw, high, 0), P(hw, high, 0)
	for s = -1, 1, 2 do
		local a, b = P(-hw * s, low, hd * s), P(hw * s, low, hd * s)
		local ra, rb = if s > 0 then r1 else r2, if s > 0 then r2 else r1
		m:quad(a, b, rb, ra, color, Mk.TILES)
		-- The edge of the eaves, the boards of the gable ends, the underside.
		m:quad(a - t, b - t, b, a, dark, Mk.WOOD)
		m:quad(b - t, rb - t, rb, b, dark, Mk.WOOD)
		m:quad(ra - t, a - t, a, ra, dark, Mk.WOOD)
		m:quad(ra - t, rb - t, b - t, a - t, dark, Mk.WOOD)
		-- The gable wall.
		local g = P(s * w / 2, 0, 0)
		m:tri(g + Mk.turn(v(0, 0, s * d / 2), yaw), g + Mk.turn(v(0, 0, -s * d / 2), yaw), g + v(0, rise, 0), wall, Mk.PLASTER)
	end
end

-- opts: w, d, h (walls), yaw, roof (colour), wall?, rise?, frame? (false: no
-- timber frame), chimney? (false: none), shutter? The front is +z.
function H.house(m, at: vector, o)
	local w, d, h, yaw = o.w, o.d, o.h, o.yaw
	local wall = o.wall or H.WALL
	local rise = o.rise or d * 0.68
	local shutter = o.shutter or Mk.mix(o.roof, "#e8dcc4", 0.15)
	-- Footing: goes down into the ground, so slopes show no gap.
	m:box(at - v(0, 0.6, 0), v(w + 0.24, 0.95, d + 0.24), yaw, H.STONE, Mk.STONE)
	m:box(at, v(w, h, d), yaw, wall, Mk.PLASTER)
	H.roof(m, at + v(0, h, 0), w, d, rise, yaw, o.roof, wall)
	local s = math.clamp(h * 0.24, 0.45, 0.9)
	for side = 0, 3 do
		local a = yaw + side * math.pi / 2
		local z = (if side % 2 == 0 then d else w) / 2
		local half = (if side % 2 == 0 then w else d) / 2
		if o.frame ~= false then
			local f = z + 0.04
			H.beam(m, at, a, f, -half + 0.1, 0.35, -half + 0.1, h, 0.2, H.TIMBER)
			H.beam(m, at, a, f, half - 0.1, 0.35, half - 0.1, h, 0.2, H.TIMBER)
			H.beam(m, at, a, f, -half, h - 0.1, half, h - 0.1, 0.2, H.TIMBER)
			H.beam(m, at, a, f + 0.01, -half + 0.15, h * 0.42, -half + 0.15 + h * 0.42, h - 0.12, 0.15, H.TIMBER)
			H.beam(m, at, a, f + 0.01, half - 0.15, h * 0.42, half - 0.15 - h * 0.42, h - 0.12, 0.15, H.TIMBER)
			if side % 2 == 1 then H.beam(m, at, a, f, 0, h, 0, h + rise * 0.86, 0.17, H.TIMBER) end
		end
		local y = h * 0.36
		if side == 0 then
			-- Door on the left, a window or two beside it.
			local dw, dh = math.min(0.95, w * 0.24), math.min(1.95, h * 0.74)
			local dx = -w * 0.22
			H.panel(m, at, a, z + 0.05, dx - dw * 0.62, 0, dx + dw * 0.62, dh + 0.14, H.TIMBER, Mk.WOOD)
			H.panel(m, at, a, z + 0.08, dx - dw / 2, 0, dx + dw / 2, dh, "#8a5a34", Mk.WOOD)
			window(m, at, a, z, w * 0.2, y, s, shutter)
			if w > 6 then window(m, at, a, z, w * 0.4 - s * 0.6, y, s, shutter) end
		elseif side == 2 and w > 6 then
			window(m, at, a, z, -w * 0.25, y, s, shutter)
			window(m, at, a, z, w * 0.25, y, s, shutter)
		else
			window(m, at, a, z, 0, y, s, shutter)
		end
	end
	if o.chimney ~= false then
		local c = at + Mk.turn(v(w * 0.28, h, -d * 0.16), yaw)
		local ch = rise * 0.68 + 0.95
		m:box(c, v(0.62, ch, 0.62), yaw, "#8d7f74", Mk.STONE)
		m:box(c + v(0, ch, 0), v(0.8, 0.16, 0.8), yaw, "#6f645c", Mk.STONE)
	end
end

return H
