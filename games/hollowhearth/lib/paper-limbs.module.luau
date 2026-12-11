-- Both the Keepers and the Hollowed are paper figures riding Warp Human
-- joints. Their folded tubes meet at the elbows and knees without gaps.
local v = vector.create
local M = {}

local function limb(color: string, tag: string): number
	return world.spawn("outline6:0.5", {
		color = color, surface = 75, roughness = 1, visible = false, solid = false, tag = tag,
	})
end

function M.new(shades: any, tag: string, makeBoot: (() -> number)?)
	local rig = { sides = {}, cutBoots = makeBoot ~= nil }
	for _, side in { "l", "r" } do
		rig.sides[side] = {
			upper = limb(shades.upper, tag), sleeve = limb(shades.sleeve, tag), mitt = limb(shades.mitt, tag),
			thigh = limb(shades.thigh, tag), shin = limb(shades.shin, tag),
			boot = if makeBoot then makeBoot() else limb(shades.boot, tag),
		}
	end
	return rig
end

function M.hide(rig: any)
	for _, side in rig.sides do
		for _, id in side do world.set(id, { visible = false }) end
	end
end

function M.rotation(up: vector, yaw: number): vector
	local direction = vector.normalize(up)
	local c, s = math.cos(yaw), math.sin(yaw)
	local pitch = math.atan2(direction.x * s + direction.z * c, direction.y)
	local roll = -math.asin(math.clamp(direction.x * c - direction.z * s, -1, 1))
	return v(pitch, yaw, roll)
end

-- A closed hexagonal tube follows a pair of joints. The overlapping ends
-- keep the paper sleeves closed as the elbow bends to grip a wand.
local function segment(id: number, a: vector, b: vector, width: number, depth: number, yaw: number)
	local axis = a - b
	local len = vector.magnitude(axis)
	if len < 0.001 then world.set(id, { visible = false }) return end
	world.set(id, { pos = (a + b) * 0.5, rot = M.rotation(axis, yaw),
		size = v(width, len + 0.055, depth), visible = true })
end

function M.show(rig: any, human: number, hips: vector, yaw: number)
	local right = v(math.cos(yaw), 0, -math.sin(yaw))
	for side, pieces in rig.sides do
		local shoulder = humans.joint(human, "shoulder_" .. side)
		local elbow = humans.joint(human, "elbow_" .. side)
		local hand = humans.joint(human, "hand_" .. side)
		local knee = humans.joint(human, "knee_" .. side)
		local foot = humans.joint(human, "foot_" .. side)
		if not shoulder or not elbow or not hand or not knee or not foot then M.hide(rig) return end
		segment(pieces.upper, shoulder, elbow, 0.163, 0.178, yaw)
		segment(pieces.sleeve, elbow, hand, 0.138, 0.153, yaw)
		local wrist = hand - elbow
		if vector.magnitude(wrist) > 0.001 then wrist = vector.normalize(wrist) end
		segment(pieces.mitt, hand - wrist * 0.035, hand + wrist * 0.097, 0.135, 0.135, yaw)
		local hip = hips + right * (if side == "l" then -0.083 else 0.083)
		segment(pieces.thigh, hip, knee, 0.185, 0.20, yaw)
		segment(pieces.shin, knee, foot, 0.157, 0.17, yaw)
		if rig.cutBoots then
			world.set(pieces.boot, { pos = foot, rot = v(0, yaw, 0), visible = true })
		else
			local toe = v(math.sin(yaw), 0, math.cos(yaw)) * 0.075
			world.set(pieces.boot, { pos = foot + toe, rot = v(-0.06, yaw, 0),
				size = v(0.19, 0.15, 0.35), visible = true })
		end
	end
end

return M
