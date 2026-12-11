-- Box bodies in the cell world: players and monsters. A body is a table
-- { x, y (feet, centre bottom), vx, vy, w, h }; `move` slides it through
-- solid cells in small steps, climbs up to half a metre when walking,
-- lands on platforms from above and reports what it touched.

local band = bit32.band
local floor, ceil, abs, max = math.floor, math.ceil, math.abs, math.max

local S = 0.125 -- cell size
local SOLID, PLATFORM, LADDER, DOOR, LIQUID, HURT = 1, 2, 4, 8, 16, 32
local M = { SOLID = SOLID, PLATFORM = PLATFORM, LADDER = LADDER, DOOR = DOOR, LIQUID = LIQUID, HURT = HURT }

local function blocked(x0: number, y0: number, x1: number, y1: number, monster: boolean): boolean
	return band(cells.walk(x0, y0, x1, y1), if monster then SOLID + DOOR else SOLID) ~= 0
end
M.hits = blocked

function M.new(x: number, y: number, w: number, h: number): any
	return { x = x, y = y, vx = 0.0, vy = 0.0, w = w, h = h, grounded = false, ladder = false, wall = 0 }
end

-- Walk flags of everything the body overlaps.
function M.flags(b: any): number
	return cells.walk(b.x - b.w * 0.5, b.y, b.x + b.w * 0.5, b.y + b.h)
end

function M.on_ladder(b: any): boolean
	return band(cells.walk(b.x - 0.12, b.y, b.x + 0.12, b.y + b.h * 0.6), LADDER) ~= 0
end

function M.move(b: any, dt: number, opts: any?)
	local monster = opts and opts.monster or false
	local drop = opts and opts.drop or false
	local step = if opts and opts.step ~= nil then opts.step else true
	local hw = b.w * 0.5
	b.wall = 0
	local was_grounded = b.grounded
	b.grounded = false
	-- Buried (sand fell in): come up.
	if blocked(b.x - hw, b.y + 0.01, b.x + hw, b.y + b.h, monster) then
		for up = S, 1.0, S do
			if not blocked(b.x - hw, b.y + up + 0.01, b.x + hw, b.y + up + b.h, monster) then
				b.y += up
				break
			end
		end
	end
	local dx, dy = b.vx * dt, b.vy * dt
	local n = max(1, ceil(max(abs(dx), abs(dy)) / 0.1))
	for _ = 1, n do
		-- Horizontal.
		local sx = dx / n
		if sx ~= 0 then
			local nx = b.x + sx
			if not blocked(nx - hw, b.y + 0.01, nx + hw, b.y + b.h, monster) then
				b.x = nx
			else
				local stepped = false
				if step and was_grounded then
					for up = S, 0.5 + 1e-3, S do
						if not blocked(nx - hw, b.y + up + 0.01, nx + hw, b.y + up + b.h, monster) then
							b.y += up
							b.x = nx
							stepped = true
							break
						end
					end
				end
				if not stepped then
					local lo, hi = 0.0, sx
					for _ = 1, 4 do
						local mid = (lo + hi) * 0.5
						if blocked(b.x + mid - hw, b.y + 0.01, b.x + mid + hw, b.y + b.h, monster) then hi = mid else lo = mid end
					end
					b.x += lo
					b.wall = if sx > 0 then 1 else -1
					b.vx = 0
					dx = 0
				end
			end
		end
		-- Vertical.
		local sy = dy / n
		if sy < 0 then
			local ny = b.y + sy
			local landed = nil
			-- Cell rows under the feet, top down: the first that holds us.
			local r1, r0 = floor((b.y - 1e-4) / S), floor(ny / S)
			for row = r1, r0, -1 do
				local f = cells.walk(b.x - hw, row * S, b.x + hw, (row + 1) * S)
				if band(f, if monster then SOLID + DOOR else SOLID) ~= 0
					or (band(f, PLATFORM) ~= 0 and not drop and (row + 1) * S <= b.y + 0.02) then
					landed = (row + 1) * S
					break
				end
			end
			if landed then
				b.y = landed
				b.vy = 0
				b.grounded = true
				dy = 0
			else
				b.y = ny
			end
		elseif sy > 0 then
			local ny = b.y + sy
			local r0, r1 = floor((b.y + b.h) / S), floor((ny + b.h) / S)
			local hit = nil
			for row = r0, r1 do
				if blocked(b.x - hw, row * S, b.x + hw, (row + 1) * S, monster) then
					hit = row * S
					break
				end
			end
			if hit then
				b.y = hit - b.h - 0.001
				b.vy = 0
				b.bonk = true
				dy = 0
			else
				b.y = ny
			end
		end
	end
	-- Standing still on the ground counts as grounded.
	if not b.grounded and b.vy <= 0 then
		local f = cells.walk(b.x - hw, b.y - 0.03, b.x + hw, b.y - 0.001)
		if band(f, if monster then SOLID + DOOR else SOLID) ~= 0 or (band(f, PLATFORM) ~= 0 and not drop) then
			b.grounded = true
		end
	end
end

-- Does a box overlap the body?
function M.overlaps(b: any, x0: number, y0: number, x1: number, y1: number): boolean
	return b.x + b.w * 0.5 > x0 and b.x - b.w * 0.5 < x1 and b.y + b.h > y0 and b.y < y1
end

return M
