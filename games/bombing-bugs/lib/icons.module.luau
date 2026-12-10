--!strict
-- The power-up icons (the Godot game's assets/power-*.svg), redrawn as a few
-- discs and strokes so the same picture can be clay on a pickup in the
-- garden and flat on a player's name card. Coordinates are on a unit disc:
-- x right, y up; radii and widths in the same units.
--   { "c", x, y, r, colour }            a filled disc (rx, ry with "e")
--   { "e", x, y, rx, ry, colour }       an ellipse
--   { "l", x1, y1, x2, y2, w, colour }  a round-ended stroke
local M = {}

local BOMB, FUSE, SPARK = "#253c38", "#7e9b90", "#ffe093"

local function bomb(x: number, y: number, r: number, out: { any })
	table.insert(out, { "c", x, y, r, BOMB })
	table.insert(out, { "l", x + r * 0.45, y + r * 0.8, x + r * 0.85, y + r * 1.25, r * 0.22, FUSE })
	table.insert(out, { "c", x + r * 0.92, y + r * 1.32, r * 0.26, SPARK })
	table.insert(out, { "c", x - r * 0.35, y + r * 0.35, r * 0.22, "#4f6f68" })
end

local function arrow(x1: number, y1: number, x2: number, y2: number, w: number, col: string, out: { any })
	table.insert(out, { "l", x1, y1, x2, y2, w, col })
	local dx, dy = x2 - x1, y2 - y1
	local l = math.sqrt(dx * dx + dy * dy)
	dx, dy = dx / l, dy / l
	local s = 0.2
	table.insert(out, { "l", x2, y2, x2 - dx * s - dy * s, y2 - dy * s + dx * s, w, col })
	table.insert(out, { "l", x2, y2, x2 - dx * s + dy * s, y2 - dy * s - dx * s, w, col })
end

local function flame(x: number, y: number, s: number, outer: string, inner: string, out: { any })
	table.insert(out, { "e", x, y - 0.05 * s, 0.3 * s, 0.34 * s, outer })
	table.insert(out, { "e", x + 0.02 * s, y + 0.25 * s, 0.14 * s, 0.22 * s, outer })
	table.insert(out, { "e", x, y - 0.1 * s, 0.15 * s, 0.18 * s, inner })
end

M.BACK = {
	capacity = "#7fdbc8", range = "#ffd477", speed = "#a8dcef", kick = "#f2a27c", ghost = "#c9b8f0", mega = "#ffd477",
	remote = "#f08a8a", pierce = "#e2a6e8", square = "#f6c46a", line = "#9fd6a0", skull = "#6c5a86",
}

M.SHAPES = {}
do
	local s = M.SHAPES
	s.capacity = {}
	bomb(-0.28, -0.18, 0.3, s.capacity)
	bomb(0.22, -0.02, 0.3, s.capacity)
	s.range = {}
	for _, d in { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } } do arrow(d[1] * 0.42, d[2] * 0.42, d[1] * 0.78, d[2] * 0.78, 0.09, "#85422b", s.range) end
	flame(0, 0, 1.0, "#d9572e", "#fff4bb", s.range)
	s.speed = {}
	for i, y in { 0.32, 0, -0.32 } do table.insert(s.speed, { "l", -0.7 + i * 0.12, y, -0.05 + i * 0.12, y, 0.1, "#24566b" }) end
	table.insert(s.speed, { "c", 0.38, 0, 0.3, "#fff6d6" })
	table.insert(s.speed, { "l", 0.38, 0, 0.38, 0.17, 0.06, "#24566b" })
	table.insert(s.speed, { "l", 0.38, 0, 0.5, -0.05, 0.06, "#24566b" })
	s.kick = {
		{ "l", -0.15, 0.55, -0.15, -0.05, 0.3, "#7a3f2b" },
		{ "e", 0.08, -0.25, 0.42, 0.22, "#7a3f2b" },
		{ "l", -0.32, -0.42, 0.45, -0.42, 0.08, "#4b2416" },
	}
	bomb(0.62, -0.32, 0.17, s.kick)
	s.ghost = {
		{ "e", 0, 0.12, 0.48, 0.5, "#fbf8ff" },
		{ "l", -0.4, -0.25, 0.4, -0.25, 0.2, "#fbf8ff" },
		{ "c", -0.17, 0.18, 0.1, "#4d3d7a" },
		{ "c", 0.17, 0.18, 0.1, "#4d3d7a" },
		{ "e", 0, -0.05, 0.09, 0.07, "#4d3d7a" },
	}
	s.mega = {}
	for _, d in { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } } do table.insert(s.mega, { "l", 0, 0, d[1] * 0.78, d[2] * 0.78, 0.22, "#e8463a" }) end
	flame(0, 0, 1.3, "#e8463a", "#fff4bb", s.mega)
	s.remote = {
		{ "e", 0, -0.2, 0.34, 0.42, "#fbf2e6" },
		{ "c", 0, -0.08, 0.13, "#d83a32" },
		{ "e", 0, -0.42, 0.18, 0.06, "#4a2020" },
		{ "l", 0.18, 0.2, 0.38, 0.62, 0.07, "#4a2020" },
		{ "c", 0.4, 0.66, 0.11, "#ffdf6b" },
	}
	s.pierce = {
		{ "e", 0.05, -0.05, 0.3, 0.42, "#d9b48a" },
		{ "e", 0.05, -0.05, 0.16, 0.26, "#6b5a52" },
	}
	arrow(-0.75, 0, 0.72, 0, 0.1, "#5a2d61", s.pierce)
	s.square = {}
	for y = -1, 1 do
		for x = -1, 1 do
			table.insert(s.square, { "c", x * 0.34, y * 0.34, if x == 0 and y == 0 then 0.15 else 0.12, if x == 0 and y == 0 then "#3b2f2a" else "#ff8a2e" })
		end
	end
	s.line = {}
	for i = -1, 1 do bomb(i * 0.42 - 0.05, -0.12, 0.17, s.line) end
	arrow(-0.6, 0.45, 0.6, 0.45, 0.07, "#2f5f33", s.line)
	s.skull = {
		{ "e", 0, 0.1, 0.42, 0.4, "#f4efe4" },
		{ "e", 0, -0.32, 0.25, 0.16, "#f4efe4" },
		{ "c", -0.16, 0.08, 0.12, "#2c2238" },
		{ "c", 0.16, 0.08, 0.12, "#2c2238" },
		{ "e", 0, -0.1, 0.05, 0.07, "#2c2238" },
		{ "l", -0.1, -0.36, -0.1, -0.28, 0.04, "#2c2238" },
		{ "l", 0.1, -0.36, 0.1, -0.28, 0.04, "#2c2238" },
	}
end

-- Draw an icon flat on the HUD: centre x, y and radius r in pixels.
function M.draw(kind: string, x: number, y: number, r: number)
	hud.circle(x, y, r, "#2f2a1c")
	hud.circle(x, y, r * 0.92, M.BACK[kind] or "#ffffff")
	for _, p in M.SHAPES[kind] or {} do
		if p[1] == "c" then
			hud.circle(x + p[2] * r * 0.8, y - p[3] * r * 0.8, p[4] * r * 0.8, p[5])
		elseif p[1] == "e" then
			-- An ellipse: a rounded box as wide and tall as it.
			local rx, ry = p[4] * r * 0.8, p[5] * r * 0.8
			hud.box(x + p[2] * r * 0.8 - rx, y - p[3] * r * 0.8 - ry, rx * 2, ry * 2, p[6], math.min(rx, ry))
		else
			local x1, y1 = x + p[2] * r * 0.8, y - p[3] * r * 0.8
			local x2, y2 = x + p[4] * r * 0.8, y - p[5] * r * 0.8
			local w = p[6] * r * 0.8
			local dx, dy = x2 - x1, y2 - y1
			local len = math.sqrt(dx * dx + dy * dy)
			local cx, cy = (x1 + x2) * 0.5, (y1 + y2) * 0.5
			hud.tilt(cx, cy, math.deg(math.atan2(dy, dx)))
			hud.box(cx - len * 0.5 - w * 0.5, cy - w * 0.5, len + w, w, p[7], w * 0.5)
			hud.tilt()
		end
	end
end

return M
