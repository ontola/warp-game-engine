-- A single folded sheet around the Keeper's head and shoulders. The face
-- stays open toward local +Z, which is forward on the human rig.
local v = vector.create
local M = {}
local slots: { number } = {}
local shades = { "#9357aa", "#c37545", "#397e83", "#586eae" }

local function make(color: string): number
	local paper = { positions = {}, normals = {}, indices = {}, color = color, roughness = 1 }
	local lining = { positions = {}, normals = {}, indices = {}, color = "#d5b889", roughness = 1 }
	local function fold(part: any, a: vector, b: vector, c: vector)
		local normal = vector.normalize(vector.cross(b - a, c - a))
		-- The open sheet can be seen from either side as a player turns.
		for i, point in { a, b, c, c, b, a } do
			table.insert(part.positions, point)
			table.insert(part.normals, if i <= 3 then normal else -normal)
			table.insert(part.indices, #part.positions)
		end
	end
	local peak = v(0, 0.19, 0.18)
	local crown = v(0, 0.33, -0.15)
	local tip = v(0, 0.24, -0.40)
	local nape = v(0, -0.18, -0.17)
	local spine = v(0, -0.41, -0.25)
	local tail = v(0, -0.82, -0.34)
	for _, side in { -1, 1 } do
		local temple = v(side * 0.17, 0.10, 0.12)
		local cheek = v(side * 0.15, -0.12, 0.09)
		local hem = v(side * 0.19, -0.15, -0.13)
		fold(paper, peak, temple, crown)
		fold(paper, crown, temple, hem)
		fold(paper, cheek, hem, temple)
		fold(paper, tip, crown, hem)
		fold(paper, nape, tip, hem)
		-- A turned-back lip shows the pale reverse of the dyed paper.
		fold(lining, peak, temple, v(side * 0.14, 0.085, 0.13))
		local shoulder = v(side * 0.23, -0.22, -0.07)
		local corner = v(side * 0.27, -0.67, -0.19)
		fold(paper, nape, hem, shoulder)
		fold(paper, nape, shoulder, spine)
		fold(paper, shoulder, corner, spine)
		fold(paper, spine, corner, tail)
	end
	local id, err = world.mesh({ paper, lining }, { visible = false, solid = false, tag = "keeper-mantle" })
	assert(id, err)
	return id
end

function M.init()
	table.clear(slots)
	for i, color in shades do slots[i] = make(color) end
end

function M.hide(slot: number)
	world.set(slots[slot], { visible = false })
end

function M.show(slot: number, human: number, yaw: number)
	local head = humans.joint(human, "head")
	local chest = humans.joint(human, "chest")
	if not head or not chest then M.hide(slot) return end
	-- Tilt the fold with the animated torso in the human's facing frame.
	local up = vector.normalize(head - chest)
	local c, s = math.cos(yaw), math.sin(yaw)
	local pitch = math.atan2(up.x * s + up.z * c, up.y)
	local roll = -math.asin(math.clamp(up.x * c - up.z * s, -1, 1))
	world.set(slots[slot], { pos = head, rot = v(pitch, yaw, roll), visible = true })
end

return M
