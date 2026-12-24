--!strict
-- The figures: sculpted models baked by tools/sculpt (one per rank and army)
-- in assets/pieces. Every piece has two looks: the hooded standard bearer
-- everyone sees while its rank is secret (the same for all sixteen, Crown
-- and traps included), and its own figure once a battle turns it face up.
-- All stand on the same stone plinth, facing -Z.
local face = require("kit/face")
local vec = vector.create

local M = {}

local function rgb(hex: string): vector
	local n = tonumber(hex, 16) :: number
	return vec(bit32.rshift(n, 16) / 255, bit32.band(bit32.rshift(n, 8), 255) / 255, bit32.band(n, 255) / 255)
end

-- main: the army's cloth, trim: its metal, text: its lettering on dark.
M.TEAMS = {
	{ name = "Sun", id = "sun", main = rgb("8e1f17"), dark = rgb("3f0f0b"), trim = rgb("d9a441"), text = "#f0c56e", ink = "#8e1f17", ember = "#ff9a3c" },
	{ name = "Moon", id = "moon", main = rgb("1d3f86"), dark = rgb("0d1c3d"), trim = rgb("c3cfdf"), text = "#c6d6ee", ink = "#1d3f86", ember = "#78b4ff" },
}

M.KINDS = { "bearer", "dragon", "wizard", "captain", "knight", "soldier", "sapper", "scout", "spy", "trap", "crown" }

-- One board cell is 1 m; a plinth is 1.35 m across in the model.
M.SCALE = 0.60

-- The dragon stands a head over everybody; its plinth just fits a slab.
function M.size(look: string): number return if look == "dragon" then M.SCALE * 1.18 else M.SCALE end

function M.model(look: string, team: number): string
	return `assets/pieces/{look}_{M.TEAMS[team].id}{if game.phone() then "_low" else ""}.glb`
end

function M.spawn(look: string, team: number): number
	return world.spawn(M.model(look, team), { pos = vec(0, -20, 0), size = M.size(look), solid = false, visible = false, tag = "figure" })
end

function M.warm()
	for team = 1, 2 do
		for _, look in M.KINDS do world.warm(M.model(look, team), {}) end
	end
end

-- A standard bearer that shows picture slot `slot` (players.show_face) on
-- both sides of its flag, over the army's badge. The patches follow the
-- waves tools/sculpt/armour.py's banner() has in the model.
function M.bearer(team: number, slot: number): (number, number)
	local id = M.spawn("bearer", team)
	local size, w, h = 0.41, 0.46, 0.74
	local sin, cos = math.sin, math.cos
	local parts = {}
	for _, side in { 1, -1 } do
		table.insert(parts, face.sheet(slot, function(u, q)
			local x, y = (u - 0.5) * size * side, h * 0.42 + (q - 0.5) * size
			local d = math.min(1, y / h)
			local z = 0.030 * sin(x * 13 + y * 3) * d + 0.045 * sin(y * 7) * d
			local sx = 0.030 * cos(x * 13 + y * 3) * 13 * d
			local sy = (0.030 * cos(x * 13 + y * 3) * 3 + 0.045 * cos(y * 7) * 7) * d + (z / d) / h
			local n = vector.normalize(vec(sx, sy, -1)) * side
			return vec(0.396 - x, 2.698 - y, -0.433 - z) + n * 0.034, n
		end, 7, 7))
	end
	local patch, err = world.mesh(parts, { size = M.size("bearer"), solid = false, visible = false, tag = "bearer" })
	assert(patch, err)
	world.set_parent(patch, id)
	world.set(id, { tag = "bearer" })
	return id, patch
end

-- A turned pole as a mesh part: `profile` lists radius and height.
local function turned(profile: { { number } }, color: any, rough: number, metal: number): any
	local pos, nor, idx, n = {}, {}, {}, 12
	for i = 1, #profile - 1 do
		local a, b = profile[i], profile[i + 1]
		local slope = vector.normalize(vec(b[2] - a[2], a[1] - b[1], 0))
		for k = 0, n do
			local c = k / n * math.pi * 2
			local x, z = math.cos(c), math.sin(c)
			for _, r in { a, b } do
				table.insert(pos, vec(x * r[1], r[2], z * r[1]))
				table.insert(nor, vec(x * slope.x, slope.y, z * slope.x))
			end
			if k > 0 then
				local e = #pos
				for _, q in { e - 3, e - 2, e - 1, e - 1, e - 2, e } do table.insert(idx, q) end
			end
		end
	end
	return { positions = pos, normals = nor, indices = idx, color = color, roughness = rough, metal = metal, surface = 2 }
end

-- An army's great standard beside the board: a waving banner with picture
-- slot `slot`, on a tall pole. Returns what face.banner does.
function M.standard(team: number, slot: number, at: vector, yaw: number)
	local T = M.TEAMS[team]
	local metal = T.trim
	local pole = {
		turned({ { 0.026, 0.1 }, { 0.022, 3.34 } }, "#3a2415", 0.7, 0),
		turned({ { 0.24, 0 }, { 0.24, 0.05 }, { 0.17, 0.09 }, { 0.07, 0.15 }, { 0.045, 0.32 }, { 0.026, 0.34 } }, metal, 0.32, 1),
		turned({ { 0.024, 3.28 }, { 0.040, 3.30 }, { 0.028, 3.34 }, { 0.018, 3.37 }, { 0.048, 3.46 }, { 0.026, 3.56 }, { 0.002, 3.68 } }, metal, 0.32, 1),
	}
	local id, err = world.mesh(pole, { pos = at, rot = vec(0, yaw, 0), solid = false, tag = "scenery" })
	assert(id, err)
	local bar, bad = world.mesh({
		turned({ { 0.002, -0.60 }, { 0.034, -0.57 }, { 0.034, -0.53 }, { 0.016, -0.51 }, { 0.016, 0.51 }, { 0.034, 0.53 }, { 0.034, 0.57 }, { 0.002, 0.60 } }, metal, 0.32, 1),
	}, { pos = vec(0, 3.2, -0.045), rot = vec(0, 0, math.pi / 2), solid = false, tag = "scenery" })
	assert(bar, bad)
	world.set_parent(bar, id)
	local flag = face.banner({ slot = slot, width = 0.96, height = 1.62, color = T.main, trim = T.trim, surface = 2, tag = "scenery" })
	world.set(flag.id, { pos = vec(0, 3.2, -0.06) })
	world.set_parent(flag.id, id)
	return flag
end

return M
