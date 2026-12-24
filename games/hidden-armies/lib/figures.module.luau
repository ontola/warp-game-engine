--!strict
-- The figures: sculpted models baked by tools/sculpt (one per rank and army)
-- in assets/pieces. Every piece has two looks: the hooded standard bearer
-- everyone sees while its rank is secret (the same for all sixteen, Crown
-- and traps included), and its own figure once a battle turns it face up.
-- All stand on the same stone plinth, facing -Z.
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

-- Height of each look in its own metres (tools/sculpt), for badges over heads.
local TOP = { bearer = 2.95, dragon = 2.2, wizard = 2.55, captain = 2.5, knight = 2.35, soldier = 2.3, sapper = 2.2, scout = 2.2, spy = 1.75, trap = 1.35, crown = 1.5 }

-- One board cell is 1 m; a plinth is 1.35 m across in the model.
M.SCALE = 0.60

function M.model(look: string, team: number): string
	return `assets/pieces/{look}_{M.TEAMS[team].id}{if game.phone() then "_low" else ""}.glb`
end

function M.spawn(look: string, team: number): number
	return world.spawn(M.model(look, team), { pos = vec(0, -20, 0), size = M.SCALE, solid = false, visible = false, tag = "figure" })
end

function M.warm()
	for team = 1, 2 do
		for _, look in M.KINDS do world.warm(M.model(look, team), {}) end
	end
end

function M.top(look: string): number return (TOP :: any)[look] or 2.3 end

return M
