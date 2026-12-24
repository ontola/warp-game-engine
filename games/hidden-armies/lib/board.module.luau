--!strict
-- The table-top field: an 8 x 8 meadow board in a carved wooden frame with
-- two lakes, each army's castle behind its back row, and a valley around it.
-- Built once in init as a few static clay meshes; the lakes use the water
-- kind of surface.wgsl.
local Clay = require("lib/clay")
local F = require("lib/figures")
local R = require("lib/rules")
local Rng = require("lib/rng")

local vec = vector.create
local sin, cos, pi = math.sin, math.cos, math.pi
local TAU = pi * 2
local hex = Clay.hex

local M = {}

M.TILE = 1.0
M.TOP = 0.36 -- height of a tile's top: where plinths stand
M.WATER = 3 -- surface.wgsl kind for the lakes

function M.cell(x: number, y: number): vector
	return vec((x - 3.5) * M.TILE, M.TOP, (3.5 - y) * M.TILE)
end

-- The yaw a team's figures face: team 1 looks towards -Z (up the board).
function M.yaw(team: number): number
	return if team == 1 then 0 else pi
end

local function finish(c, surface: number?, rough: number?): number
	local data = F.pack(c)
	-- A mesh holds at most 65536 vertices: cut big scenery into pieces.
	local per = 21000 * 96
	local first = 0
	local o = 0
	while o < buffer.len(data) do
		local len = math.min(per, buffer.len(data) - o)
		local part = buffer.create(len)
		buffer.copy(part, 0, data, o, len)
		local id, err = world.mesh({ { data = part, surface = surface or Clay.SURFACE, roughness = rough or 0.92 } }, { solid = false, tag = "scenery" })
		if not id then error(`board mesh: {err}`) end
		if first == 0 then first = id :: number end
		o += len
	end
	return first
end

local function board(rng)
	local c = Clay.new(16000)
	local WOOD, WOOD_D = hex("7a4c2a"), hex("4a2c18")
	-- The frame: a stepped wooden slab.
	F.box(c, vec(0, 0.12, 0), vec(4.75, 0.12, 4.75), WOOD_D)
	F.box(c, vec(0, 0.27, 0), vec(4.45, 0.04, 4.45), WOOD)
	-- Brass corner studs.
	for _, sx in { -1, 1 } do
		for _, sz in { -1, 1 } do
			c.ball(vec(sx * 4.5, 0.25, sz * 4.5), vec(0.22, 0.1, 0.22), hex("caa14a"), 0.03, 12)
		end
	end
	-- Tiles.
	for y = 0, 7 do
		for x = 0, 7 do
			if not R.lake(x, y) then
				local p = M.cell(x, y)
				local light = (x + y) % 2 == 0
				local col = if light then hex("7fae4a") else hex("6a9a3e")
				-- Home rows carry a faint wash of their army's colour.
				if y <= 1 then col = Clay.mix(col, hex("c9a24a"), 0.18) end
				if y >= 6 then col = Clay.mix(col, hex("6f93b8"), 0.18) end
				col = Clay.mix(col, hex("8fb85a"), rng.range(0, 0.12))
				F.box(c, p - vec(0, 0.035, 0), vec(0.475, 0.035, 0.475), col)
				-- A few blades and flowers on the tile edges.
				for _ = 1, 3 do
					local o = vec(rng.range(-0.42, 0.42), 0, rng.range(-0.42, 0.42))
					if math.max(math.abs(o.x), math.abs(o.z)) > 0.33 then
						c.ball(p + o + vec(0, 0.01, 0), vec(0.05, 0.035, 0.05), Clay.darkened(col, 0.15), 0.1, 6)
					end
				end
			end
		end
	end
	-- Lake basins: a sunken stone rim.
	for _, lx in { 2, 5 } do
		local a, b = M.cell(lx, 3), M.cell(lx, 4)
		local mid = (a + b) / 2
		for i = 0, 11 do
			local t = i / 12 * TAU
			local o = vec(cos(t) * 0.5, 0, sin(t) * 0.98)
			c.stone(vec(mid.x + o.x, 0.3, mid.z + o.z), 100 + i + lx * 20, false, t, 0.32)
		end
		-- Reeds.
		for i = 1, 5 do
			local o = vec(rng.range(-0.4, 0.4), -0.04, rng.range(-0.9, 0.9))
			if math.abs(o.x) > 0.25 then
				c.rod(mid + o, mid + o + vec(0, 0.28, 0), 0.008, hex("5d7a32"), 0.05, 4)
				c.rod(mid + o + vec(0, 0.2, 0), mid + o + vec(0, 0.27, 0), 0.016, hex("6b4a2a"), 0.05, 5)
			end
		end
	end
	return finish(c)
end

local function lakes()
	local c = Clay.new(200)
	for _, lx in { 2, 5 } do
		local a, b = M.cell(lx, 3), M.cell(lx, 4)
		local mid = (a + b) / 2
		F.box(c, vec(mid.x, 0.322, mid.z), vec(0.5, 0.006, 1.0), hex("2d6f8f"))
	end
	return finish(c, M.WATER, 0.08)
end

local function castle(c, team: number, rng)
	local T = F.TEAMS[team]
	local z = if team == 1 then 7.6 else -7.6
	local base = vec(0, 0, z)
	local STONE, STONE_D = hex("bdb3a2"), hex("8c8273")
	-- Curtain wall with crenellations.
	F.box(c, base + vec(0, 0.9, 0), vec(3.6, 0.9, 0.45), STONE)
	for i = -7, 7 do
		F.box(c, base + vec(i * 0.48, 1.92, 0), vec(0.16, 0.14, 0.5), STONE_D)
	end
	-- Gate.
	F.box(c, base + vec(0, 0.55, if team == 1 then -0.46 else 0.46), vec(0.55, 0.55, 0.02), hex("3d2616"))
	-- Towers with cone roofs in the army's colour.
	for _, tx in { -3.9, 3.9, -1.6, 1.6 } do
		local tall = if math.abs(tx) > 2 then 3.2 else 2.5
		local r = if math.abs(tx) > 2 then 0.85 else 0.6
		F.cyl(c, base + vec(tx, 0, 0), r, r * 0.94, 0, tall, STONE, 18)
		F.cyl(c, base + vec(tx, 0, 0), r * 1.08, r * 1.08, tall, tall + 0.22, STONE_D, 18)
		F.lathe(c, base + vec(tx, 0, 0), { { r * 1.12, tall + 0.22 }, { r * 0.6, tall + 0.9 }, { 0.02, tall + 1.6 } }, T.main, 16)
		c.rod(base + vec(tx, tall + 1.55, 0), base + vec(tx, tall + 2.2, 0), 0.03, hex("4a2c18"), 0.05, 5)
		F.panel(c, { base + vec(tx, tall + 2.15, 0), base + vec(tx + 0.6, tall + 2.05, 0.05), base + vec(tx + 0.6, tall + 1.8, 0.05), base + vec(tx, tall + 1.85, 0) }, T.trim)
		-- Windows.
		for k = 1, 3 do
			local a = (k / 3 - 0.5) * 1.6 + (if team == 1 then pi else 0)
			c.ball(base + vec(tx + sin(a) * r * 0.98, tall * 0.65, -cos(a) * r * 0.98), vec(0.12, 0.24, 0.12), hex("2a1e17"), 0.02, 8)
		end
	end
	-- The keep behind the wall.
	local keep = base + vec(0, 0, if team == 1 then 1.4 else -1.4)
	F.box(c, keep + vec(0, 1.6, 0), vec(1.2, 1.6, 1.0), STONE)
	F.lathe(c, keep, { { 1.5, 3.2 }, { 0.8, 4.2 }, { 0.02, 5.0 } }, T.dark, 4)
	-- Long banners on the wall face.
	for _, bx in { -2.7, 2.7 } do
		local zf = z + (if team == 1 then -0.47 else 0.47)
		F.panel(c, { vec(bx - 0.3, 1.75, zf), vec(bx + 0.3, 1.75, zf), vec(bx + 0.3, 0.6, zf), vec(bx, 0.4, zf), vec(bx - 0.3, 0.6, zf) }, T.main)
		c.ball(vec(bx, 1.25, zf + (if team == 1 then -0.01 else 0.01)), vec(0.32, 0.32, 0.02), T.trim, 0.03, 12)
	end
end

local function tree(c, at: vector, s: number, rng)
	local trunk = hex("5a3b22")
	c.rod(at, at + vec(0, 0.9 * s, 0), 0.08 * s, trunk, 0.1, 6)
	local kind = rng.int(1, 3)
	if kind == 1 then
		-- Round broadleaf: a cluster of balls.
		local g = Clay.mix(hex("3f7a32"), hex("5f9a3a"), rng.float())
		c.ball(at + vec(0, 1.3 * s, 0), vec(1.1, 1.0, 1.1) * s, g, 0.12, 12)
		c.ball(at + vec(0.3 * s, 1.1 * s, 0.2 * s), vec(0.7, 0.6, 0.7) * s, Clay.darkened(g, 0.1), 0.12, 10)
		c.ball(at + vec(-0.25 * s, 1.55 * s, -0.1 * s), vec(0.6, 0.55, 0.6) * s, Clay.lightened(g, 0.1), 0.12, 10)
	else
		-- A layered fir.
		local g = Clay.mix(hex("2e5a33"), hex("3d6e3a"), rng.float())
		for k = 0, 2 do
			local y = (0.5 + k * 0.5) * s
			local r = (0.75 - k * 0.2) * s
			F.lathe(c, at, { { r, y }, { r * 0.55, y + 0.35 * s }, { 0.02, y + 0.75 * s } }, Clay.mix(g, hex("4f8a46"), k * 0.15), 10)
		end
	end
end

local function valley(rng)
	local c = Clay.new(40000)
	-- Meadow ground round the table, a little lower than the frame foot.
	for i = -6, 6 do
		for j = -6, 6 do
			local p = vec(i * 5, -0.02, j * 5)
			local col = Clay.mix(hex("5f8e3a"), hex("77a447"), rng.float())
			F.box(c, p, vec(2.5, 0.02, 2.5), col)
		end
	end
	-- A dirt road from each castle gate to the board.
	F.box(c, vec(0, 0.005, 5.6), vec(0.9, 0.012, 1.2), hex("a88a5c"))
	F.box(c, vec(0, 0.005, -5.6), vec(0.9, 0.012, 1.2), hex("a88a5c"))
	castle(c, 1, rng)
	castle(c, 2, rng)
	-- Woods along both long sides, rocks, a few hills far off.
	for _, side in { -1, 1 } do
		for k = 1, 22 do
			local x = side * rng.range(6.2, 14)
			local z = rng.range(-12, 12)
			tree(c, vec(x, 0, z), rng.range(0.9, 1.6), rng)
		end
		for k = 1, 8 do
			c.stone(vec(side * rng.range(5.4, 9), 0, rng.range(-9, 9)), k * 7 + (if side > 0 then 50 else 0), false, rng.float() * TAU, rng.range(0.6, 1.2))
		end
	end
	for k = 1, 14 do
		local a = k / 14 * TAU + rng.range(-0.1, 0.1)
		local d = rng.range(24, 30)
		local col = Clay.mix(hex("4d7a3a"), hex("6c8f4a"), rng.float())
		c.ball(vec(sin(a) * d, -1.5, cos(a) * d), vec(rng.range(12, 20), rng.range(5, 9), rng.range(12, 20)), col, 0.1, 16)
	end
	return finish(c)
end

function M.build(seed: number)
	local rng = Rng.new(seed)
	board(rng)
	lakes()
	valley(rng)
end

return M
