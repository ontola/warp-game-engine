-- Box bodies on the tile grid: players and monsters. A body is a table
-- { x, y (feet, centre bottom), vx, vy, w, h }; `move` slides it through
-- solid tiles one axis at a time, climbs single steps when walking, lands
-- on platforms from above and reports what it touched.

local T = require("content/tiles")
local World = require("lib/world")

local floor, ceil = math.floor, math.ceil
local DEF = T.DEF

local M = {}

-- Whether tile id blocks this body.
local function blocks(id: number, monster: boolean): boolean
	local d = DEF[id]
	if not d then return false end
	if d.solid then return true end
	if monster and d.door then return true end
	return false
end

local function hits(x0: number, y0: number, x1: number, y1: number, monster: boolean): boolean
	for ty = floor(y0), ceil(y1) - 1 do
		for tx = floor(x0), ceil(x1) - 1 do
			if blocks(World.get(tx, ty), monster) then return true end
		end
	end
	return false
end
M.hits = hits

function M.new(x: number, y: number, w: number, h: number): any
	return { x = x, y = y, vx = 0.0, vy = 0.0, w = w, h = h, grounded = false, ladder = false, wall = 0 }
end

-- Is the body overlapping a ladder tile?
function M.on_ladder(b: any): boolean
	local cx = floor(b.x)
	for ty = floor(b.y), floor(b.y + b.h * 0.6) do
		local d = DEF[World.get(cx, ty)]
		if d and d.ladder then return true end
	end
	return false
end

function M.move(b: any, dt: number, opts: any?)
	local monster = opts and opts.monster or false
	local drop = opts and opts.drop or false
	local step = if opts and opts.step ~= nil then opts.step else true
	local hw = b.w * 0.5
	b.wall = 0
	local steps = if math.abs(b.vx) * dt > 0.4 or math.abs(b.vy) * dt > 0.4 then 3 else 1
	local sdt = dt / steps
	local was_grounded = b.grounded
	b.grounded = false
	for _ = 1, steps do
		-- Horizontal.
		local nx = b.x + b.vx * sdt
		if hits(nx - hw, b.y + 0.02, nx + hw, b.y + b.h - 0.02, monster) then
			-- A single step up while walking?
			local up = floor(b.y) + 1 - b.y
			if step and was_grounded and up > 0 and up <= 1.05
				and not hits(nx - hw, b.y + up + 0.01, nx + hw, b.y + up + b.h, monster) then
				b.y += up
				b.x = nx
			else
				if b.vx > 0 then
					b.x = floor(nx + hw) - hw - 0.001
					b.wall = 1
				elseif b.vx < 0 then
					b.x = floor(nx - hw) + 1 + hw + 0.001
					b.wall = -1
				end
				b.vx = 0
			end
		else
			b.x = nx
		end
		-- Vertical.
		local ny = b.y + b.vy * sdt
		if b.vy <= 0 then
			-- Falling: solid tiles, and platforms crossed from above.
			local landed = false
			local ty = floor(ny)
			for tx = floor(b.x - hw), ceil(b.x + hw) - 1 do
				local id = World.get(tx, ty)
				if blocks(id, monster) then landed = true end
				local d = DEF[id]
				if d and d.platform and not drop and b.y >= ty + 1 - 0.05 then landed = true end
			end
			if landed and ny < floor(ny) + 1 then
				b.y = floor(ny) + 1
				b.vy = 0
				b.grounded = true
			else
				b.y = ny
			end
		else
			if hits(b.x - hw, b.y + 0.02, b.x + hw, ny + b.h, monster) then
				b.y = ceil(ny + b.h) - 1 - b.h - 0.001
				b.vy = 0
				b.bonk = true
			else
				b.y = ny
			end
		end
	end
	-- Standing still on the ground counts as grounded.
	if not b.grounded and b.vy <= 0 then
		local ty = floor(b.y - 0.02)
		for tx = floor(b.x - hw), ceil(b.x + hw) - 1 do
			local id = World.get(tx, ty)
			local d = DEF[id]
			if blocks(id, monster) or (d and d.platform and not drop and math.abs(b.y - (ty + 1)) < 0.03) then
				b.grounded = true
			end
		end
	end
end

-- Does a box overlap the body?
function M.overlaps(b: any, x0: number, y0: number, x1: number, y1: number): boolean
	return b.x + b.w * 0.5 > x0 and b.x - b.w * 0.5 < x1 and b.y + b.h > y0 and b.y < y1
end

return M
