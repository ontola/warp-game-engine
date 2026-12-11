-- Placing base modules: where one fits, and stamping it into the world.

local T = require("content/tiles")
local MODULES = require("content/modules")
local World = require("lib/world")

local M = {}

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
		if ch ~= "-" then World.set_wall(x, y, T.PLANKS) end
		return true
	end)
end

-- Find a spot for a module near (x0, y0): the same column, a few rows up
-- or down. Returns x0, y0, ok, reason.
function M.settle(m: any, x0: number, y0: number, bodies: { any }, dir: number?): (number, number, boolean, string?)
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
	for x = x0 - 3, x0 + w + 2 do
		local s = World.surface(x)
		-- Fill up to the floor, clear above it.
		for y = math.min(s, y0 - 4), y0 - 1 do
			if not T.solid(World.get(x, y)) then World.set(x, y, if y == y0 - 1 then T.GRASS else T.DIRT) end
		end
		for y = y0, y0 + h + 8 do
			World.set(x, y, T.AIR)
		end
		if x < x0 - 1 or x > x0 + w then
			-- Ramps down to the land at either side.
		end
	end
	M.stamp(m, x0, y0)
	return x0, y0
end

return M
