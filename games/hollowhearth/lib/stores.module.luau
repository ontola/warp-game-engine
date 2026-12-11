-- Loose resources belong to their Keeper until they unload them at the Hearth.
local T = require("content/tiles")
local M = {stock = {}}
local homeX, homeY = nil, nil
local materials = {
	T.LOG, T.STONE, T.DIRT, T.SAND, T.SANDSTONE, T.SNOW, T.ICE, T.MUD, T.GLOWCAP, T.BASALT,
	T.AMBER, T.VERDIGRIS, T.IRONBLOOM, T.SUNSTEEL, T.EMBERSILVER, T.CRYSTAL,
}

function M.reset(x0: number, y0: number)
	homeX, homeY = x0+3.5, y0+1
	table.clear(M.stock)
	M.stock[T.LOG] = 8
end

function M.near(k: any): boolean
	if homeX == nil then return false end
	local dx, dy = k.body.x-homeX, k.body.y-homeY
	return dx*dx+dy*dy <= 13*13
end

function M.count(k: any, id: number): number
	return (k.inv[id] or 0) + (if M.near(k) then M.stock[id] or 0 else 0)
end

function M.has(k: any, cost: {[number]: number}): boolean
	for id,n in cost do
		if M.count(k,id)<n then return false end
	end
	return true
end

-- Check the whole cost before changing either inventory. Two Keepers can
-- confirm builds in the same game tick.
function M.pay(k: any, cost: {[number]: number}): boolean
	if not M.has(k,cost) then return false end
	local atHome = M.near(k)
	for id,n in cost do
		local shared = if atHome then math.min(n,M.stock[id] or 0) else 0
		if shared>0 then M.stock[id]-=shared end
		if n>shared then k.inv[id]-=n-shared end
	end
	return true
end

function M.deposit(k: any): number
	if not M.near(k) then return 0 end
	local moved = 0
	for _,id in materials do
		local n = k.inv[id] or 0
		if n>0 then
			M.stock[id]=(M.stock[id] or 0)+n
			k.inv[id]=0
			moved+=n
		end
	end
	return moved
end

return M
