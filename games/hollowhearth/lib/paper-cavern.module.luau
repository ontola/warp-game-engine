-- A repeatable cut-paper playtest, built into ordinary Hollowhearth chunks.
-- The dry bank is on the left. The reservoir can empty only through its dam.
local T = require("content/tiles")
local World = require("lib/world")

local M = {}
local X, Y = 1024, 352
local CELL = World.CELL

local function fill(x0: number, y0: number, x1: number, y1: number, material: number, only: number?)
	cells.rect(X + x0, Y + y0, X + x1, Y + y1, material, only)
end

local function taper(x: number, center: number, width: number): number
	return math.max(0, 1 - math.abs(x - center) / width)
end

local function crystal(x: number, y: number, rows: number, lean: number)
	for row = 0, rows - 1 do
		local t = row / rows
		local middle = x + t * lean
		local width = CELL + 0.22 * (1 - t)
		fill(middle - width, y + row * CELL, middle + width, y + (row + 1) * CELL, T.CRYSTAL, T.AIR)
	end
end

function M.build(): vector
	local rock = buffer.create(100)
	buffer.fill(rock, 0, T.SANDSTONE)
	local back = buffer.create(64)
	buffer.fill(back, 0, T.STONE)
	for cx = X // 8 - 2, X // 8 + 1 do
		for cy = Y // 8 - 1, Y // 8 + 1 do
			cells.fill(cx, cy, rock, { scale = 8, jitter = 0, walls = back })
		end
	end

	-- Two chambers separated by 11 columns of solid sandstone at the sill.
	for col = -112, 11 do
		local x = col * CELL
		local floor = if x > -3.75 then 0 else -0.75 + 0.75 * taper(x, -3, 5)
		local roof = 5.3 + math.sin(x * 0.8) * 0.45 - taper(x, -6, 0.65) * 1.25 - taper(x, -1, 0.42) * 0.8
		fill(x, floor, x + CELL, roof, T.AIR)
	end
	for col = 23, 80 do
		local x = col * CELL
		local roof = 4.85 + math.sin(x * 1.35) * 0.65 - taper(x, 6.6, 0.65) * 0.8
		fill(x, 0, x + CELL, roof, T.AIR)
	end
	cells.circle(X + 0.65, Y + 2.3, 1.15, T.AIR)
	cells.circle(X + 3.55, Y + 3.2, 1.05, T.AIR)
	cells.circle(X - 8.5, Y + 0.75, 2.6, T.AIR)

	crystal(-8.8, -1.7, 10, -0.5)
	crystal(-8.4, -1.75, 13, 0.2)
	crystal(-8, -1.75, 7, 0.45)
	crystal(8.35, 0, 9, 0.3)
	-- A pair of timber pit posts and a lintel hold the lamps. Logs sit
	-- behind the Keeper and leave the shot and the water channel clear.
	for _, dx in { -7, -4 } do
		for dy = -2, 4 do World.set_wall(X + dx, Y + dy, T.LOG) end
		World.set(X + dx, Y + 2, T.TORCH)
	end
	for dx = -7, -4 do World.set_wall(X + dx, Y + 4, T.PLANKS) end
	fill(3, 0, 9.5, 3.3, T.WATER, T.AIR)
	return vector.create(X - 2.5, Y, 0)
end

return M
