-- Placing base modules: where one fits, and stamping it into the world.

local T = require("content/tiles")
local MODULES = require("content/modules")
local World = require("lib/world")

local M = {}
-- Outward-facing doors, keyed by their foundation tile. Two buildings
-- sharing an entrance remove it from this list of expansion sites.
local exits: { [number]: number } = {}
local yard = { left=0, right=-1, floor=0 }

local CELL: { [string]: number } = {
	W = T.BRICK, P = T.PLANKS, ["."] = T.AIR, D = T.DOOR, L = T.LADDER,
	["-"] = T.PLATFORM, T = T.TORCH, H = T.HEARTH, B = T.BENCH, K = T.BEACON,
}
local SOFT: { [number]: boolean } = { [T.AIR] = true, [T.LEAVES] = true, [T.PINE] = true }

function M.find(id: string): any
	for _, m in MODULES do
		if m.id == id then return m end
	end
	return nil
end

function M.size(m: any): (number, number)
	return #m.blueprint[1], #m.blueprint
end

-- Every cell of a module at (x0, y0) (bottom left): x, y, char.
local function cells(m: any, x0: number, y0: number, f: (number, number, string) -> boolean?): boolean
	local w, h = M.size(m)
	for r = 1, h do
		local row = m.blueprint[r]
		local y = y0 + (h - r)
		for c = 1, w do
			local ch = string.sub(row, c, c)
			if ch ~= " " then
				if f(x0 + c - 1, y, ch) == false then return false end
			end
		end
	end
	return true
end

-- Whether a module fits at (x0, y0); bodies is a list of boxes
-- {x0, y0, x1, y1} it must not land on. Returns ok, reason.
function M.fits(m: any, x0: number, y0: number, bodies: { any }): (boolean, string?)
	local w, h = M.size(m)
	if x0 < 1 or x0 + w >= World.W - 1 or y0 < 4 or y0 + h >= World.H - 2 then return false, "edge" end
	local ok = cells(m, x0, y0, function(x, y, ch)
		local t = World.get(x, y)
		if SOFT[t] then return true end
		-- The starter yard is flush with the door sill. Seat a room floor
		-- in its topsoil so there is no step between connected buildings.
		if ch == "W" and m.joins and y == y0 and y == yard.floor and x >= yard.left and x <= yard.right
			and (t == T.GRASS or t == T.DIRT) then return true end
		-- Shared walls with a module next door.
		if (ch == "W" or ch == "D") and (t == T.BRICK or t == T.DOOR) then return true end
		return false
	end)
	if not ok then return false, "blocked" end
	for _, b in bodies do
		if b[3] > x0 and b[1] < x0 + w and b[4] > y0 and b[2] < y0 + h then
			-- Only the solid cells matter for someone standing there.
			local hit = not cells(m, x0, y0, function(x, y, ch)
				if CELL[ch] and T.solid(CELL[ch]) and b[3] > x and b[1] < x + 1 and b[4] > y and b[2] < y + 1 then return false end
				return true
			end)
			if hit then return false, "someone" end
		end
	end
	if m.support == "floor" then
		local under = 0
		for x = x0, x0 + w - 1 do
			if T.solid(World.get(x, y0 - 1)) then under += 1 end
		end
		if under < math.ceil(w / 2) then return false, "ground" end
	elseif m.support == "ends" then
		if not (T.solid(World.get(x0 - 1, y0)) or T.solid(World.get(x0 + w, y0))) then return false, "ends" end
	end
	return true
end

-- Put a module into the world.
function M.stamp(m: any, x0: number, y0: number)
	cells(m, x0, y0, function(x, y, ch)
		local t = CELL[ch]
		local old = World.get(x, y)
		if ch == "W" and old == T.DOOR then t = T.DOOR end
		World.set(x, y, t)
		if ch ~= "-" and m.id ~= "ward" then World.set_wall(x, y, T.PLANKS) end
		return true
	end)
	if m.joins then
		local w = M.size(m)
		for _, direction in {-1, 1} do
			local x = if direction < 0 then x0 else x0 + w - 1
			local key = x + y0 * World.W
			if exits[key] == -direction then exits[key] = nil else exits[key] = direction end
		end
	end
end

-- A room meets the jamb on the side the Keeper faces. Give the Ward post
-- one room of clearance so it protects the approach without blocking expansion.
local function doorway(m, x0, y0, bodies, dir)
	local w = M.size(m)
	local nearest = math.huge
	local bestX, bestY
	local builderX = if dir > 0 then x0-1.5 else x0+w+0.5
	for key, facing in exits do
		local x, floor = key % World.W, key // World.W
		if math.abs(y0 - floor) > 3 then continue end
		-- Outdoors the Keeper can also look back at the entrance.
		if facing ~= dir and (m.id == "ward" or (builderX-x)*facing < 1) then continue end
		local px = if facing > 0 then x else x - w + 1
		local distance = math.abs(px - x0)
		if distance > 14 or distance >= nearest then continue end
		if World.get(x, floor + 1) ~= T.DOOR then continue end
		if m.id == "ward" then
			for _, gap in {7,6,8,5,4,3,2,1} do
				local outside = x + dir * gap
				for _, dy in {1, 0, 2, -1} do
					if M.fits(m, outside, floor + dy, bodies) then
						bestX, bestY, nearest = outside, floor + dy, distance
						break
					end
				end
				if nearest == distance then break end
			end
		elseif M.fits(m, px, floor, bodies) then
			bestX, bestY, nearest = px, floor, distance
		end
	end
	return bestX, bestY
end

-- Find a spot for a module near (x0, y0): the same column, a few rows up
-- or down. Returns x0, y0, ok, reason.
function M.settle(m: any, x0: number, y0: number, bodies: { any }, dir: number?): (number, number, boolean, string?)
	if dir and (m.joins or m.id == "ward") then
		local x, y = doorway(m, x0, y0, bodies, dir)
		if x then return x, y, true, nil end
	end
	local first: string? = nil
	local w = M.size(m)
	local step = dir or 1
	local shifts = { 0 }
	if dir then
		-- Nearest first, the way you face before the way you came.
		for i = 1, w + 8 do
			table.insert(shifts, i * step)
			if i <= 3 or i > w then table.insert(shifts, -i * step) end
		end
	end
	for _, dx in shifts do
		for _, dy in { 0, -1, 1, -2, 2, -3, 3 } do
			local ok, why = M.fits(m, x0 + dx, y0 + dy, bodies)
			if ok then return x0 + dx, y0 + dy, true, nil end
			if dx == 0 then first = first or why end
		end
	end
	return x0, y0, false, first
end

-- Is there a tile of kind `id` within r tiles of (x, y)?
function M.near(id: number, x: number, y: number, r: number): boolean
	for ty = math.floor(y - r), math.floor(y + r) do
		for tx = math.floor(x - r), math.floor(x + r) do
			if World.get(tx, ty) == id then return true end
		end
	end
	return false
end

-- Clear and level the ground for the Hearth, then build it. Returns the
-- Hearth's bottom-left tile.
function M.found_hearth(cx: number): (number, number)
	local m = M.find("hearth")
	local w, h = M.size(m)
	local x0 = cx - w // 2
	local y0 = World.surface(cx) + 1
	table.clear(exits)
	yard = { left=x0-10, right=x0+w+9, floor=y0 }
	-- Two rooms fit on either side. The last few metres grade naturally
	-- back into the hillside, keeping an open route to both clearings.
	for x = yard.left-5, yard.right+5 do
		local natural = World.surface(x)
		local margin = math.max(yard.left-x, x-yard.right, 0)
		local ground = math.floor(y0 + (natural-y0) * margin/5 + 0.5)
		for y = math.min(natural, ground-2), ground-1 do
			if not T.solid(World.get(x,y)) then World.set(x,y,T.DIRT) end
		end
		World.set(x,ground,T.GRASS)
		for y = ground+1, math.max(natural+13,ground+h+3) do
			World.set(x,y,T.AIR)
			World.set_wall(x,y,T.AIR)
		end
	end
	-- A small near-surface seam reaches daylight at the east edge of the
	-- yard. Its lower courses remain mineable from beside the foundation.
	for i = 0, 6 do
		local x = yard.right-2+i
		local surface = math.floor(y0 + (World.surface(x)-y0)*math.max(0,x-yard.right)/5 + 0.5)
		local top = if i == 4 or i == 5 then surface else surface-1
		for y = surface-3, top do World.set(x,y,T.STONE) end
	end
	-- Coppiced trees at the ends leave the doorways and building pads clear.
	for _, x in {yard.left-2, yard.right+2} do
		local ground = math.floor(y0+(World.surface(x)-y0)*2/5+0.5)
		for y = 1, 5 do World.set(x,ground+y,T.LOG) end
		for side = -1, 1, 2 do
			World.set(x+side,ground+3,T.LOG)
			for y = 4, 5 do World.set(x+side,ground+y,T.LEAVES) end
			World.set(x+side*2,ground+4,T.LEAVES)
		end
		World.set(x,ground+6,T.LEAVES)
	end
	M.stamp(m, x0, y0)
	return x0, y0
end

return M
