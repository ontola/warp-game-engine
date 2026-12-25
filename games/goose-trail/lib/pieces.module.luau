--!strict
-- The geese, one per player, and the two bone dice. A goose is a sculpted
-- white goose (tools/sculpt/goose.py) with a knitted scarf in its player's
-- lobby colour and a brass medal with its player's portrait on the scarf. It has two poses: standing with its wings folded, and in the
-- air with its neck stretched and two spread wings that beat. Geese face -Z
-- and are 1 m tall at size 1.
local face = require("kit/face")
local scarves = require("lib/scarf_data")
local vec = vector.create
local pi = math.pi

local M = {}

local DIR = "assets/goose/"

-- The scarf of a pose as a mesh part (lib/scarf_data's packing).
local function knit(data: { vertices: string, triangles: string }, color: string): any
	local pos, nor, idx = {}, {}, {}
	local function num(s: string, at: number, n: number): number return tonumber(string.sub(s, at, at + n - 1), 16) :: number end
	for i = 1, #data.vertices, 18 do
		local v = data.vertices
		table.insert(pos, vec(num(v, i, 4) - 32768, num(v, i + 4, 4) - 32768, num(v, i + 8, 4) - 32768) / 20000)
		table.insert(nor, vector.normalize(vec(num(v, i + 12, 2) - 128, num(v, i + 14, 2) - 128, num(v, i + 16, 2) - 128)))
	end
	for i = 1, #data.triangles, 3 do table.insert(idx, num(data.triangles, i, 3) + 1) end
	return { positions = pos, normals = nor, indices = idx, color = color, surface = 1, roughness = 0.95 }
end

-- A goose for a player's colour, with picture slot `slot` on its medal.
function M.goose(color: string, slot: number)
	local function part(name: string, parent: number?, opts: any): number
		opts.solid, opts.tag = false, "goose"
		local id = world.spawn(DIR .. name, opts)
		if parent then world.set_parent(id, parent) end
		return id
	end
	local body = part("stand.glb", nil, {})
	local function scarf(pose: string, visible: boolean): number
		local id, err = world.mesh({ knit((scarves :: any)[pose], color) }, { tag = "goose", visible = visible })
		assert(id, err)
		world.set_parent(id, body)
		return id
	end
	local function medal(pos: vector, rot: vector, visible: boolean): number
		local id, err = world.mesh(face.medal(slot, 0.20, { surface = 7 }), { pos = pos, rot = rot, tag = "goose", visible = visible })
		assert(id, err)
		world.set_parent(id, body)
		return id
	end
	local left = part("wing.glb", body, { pos = vec(-0.10, 0.45, -0.10), visible = false })
	local right = part("wing.glb", body, { pos = vec(0.10, 0.45, -0.10), size = vec(-1, 1, 1), visible = false })
	return { body = body, worn = scarf("scarf", true), blown = scarf("scarf_fly", false), left = left, right = right,
		medal = medal(vec(0, 0.50, -0.335), vec(-0.10, 0, 0), true), hung = medal(vec(0, 0.40, -0.432), vec(-0.25, 0, 0), false), flying = false }
end

function M.warm()
	for _, n in { "stand", "fly", "wing" } do world.warm(DIR .. n .. ".glb", {}) end
end

-- up: nil with the wings folded, else how far they are raised, -1..1.
function M.flap(g, up: number?)
	local flying = up ~= nil
	if flying ~= g.flying then
		g.flying = flying
		world.set(g.body, { shape = DIR .. (if flying then "fly.glb" else "stand.glb") })
		world.set(g.worn, { visible = not flying })
		world.set(g.blown, { visible = flying })
		world.set(g.medal, { visible = not flying })
		world.set(g.hung, { visible = flying })
		world.set(g.left, { visible = flying })
		world.set(g.right, { visible = flying })
	end
	if up then
		world.set(g.left, { rot = vec(0, 0, -up * 0.85 - 0.1) })
		world.set(g.right, { rot = vec(0, 0, up * 0.85 + 0.1) })
	end
end

M.DIE = 0.62 -- edge length

-- The rotation (x pitch, z roll) that turns each value's face to the top.
M.UPRIGHT = { vec(0, 0, 0), vec(-pi / 2, 0, 0), vec(0, 0, pi / 2), vec(0, 0, -pi / 2), vec(pi / 2, 0, 0), vec(pi, 0, 0) }


function M.die(): number
	return world.spawn("assets/isle/die.glb", { size = M.DIE, visible = false, solid = false, tag = "die" })
end

return M
