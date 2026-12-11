-- Each seat has its own paper costume, posed by the animated human joints.
-- Local +Z is forward on both the figure and the cutout boots.
local Limbs = require("lib/paper-limbs")
local v = vector.create
local M = {}
local slots: { any } = {}
local palettes = {
	{ "#a469be", "#694486", "#c48ed1" },
	{ "#c17748", "#8d4936", "#dda575" },
	{ "#518e8e", "#315f70", "#8db4a0" },
	{ "#687fbc", "#475581", "#9dadda" },
}
local function card(color: string)
	return { positions = {}, normals = {}, indices = {}, color = color, roughness = 1, surface = 75 }
end

local function fold(part: any, a: vector, b: vector, c: vector, inside: vector?)
	-- Warp's visibility pipeline draws both windings. Give each fold one
	-- outward-facing triangle so equal-depth normals cannot compete.
	local n = vector.normalize(vector.cross(b - a, c - a))
	local outside = (a + b + c) / 3 - (inside or v(0, -0.10, -0.035))
	if vector.dot(n, outside) < 0 then b, c, n = c, b, -n end
	for _, point in { a, b, c } do
		table.insert(part.positions, point)
		table.insert(part.normals, n)
		table.insert(part.indices, #part.positions)
	end
end

local function panel(part: any, a: vector, b: vector, c: vector, d: vector, inside: vector?)
	fold(part, a, b, c, inside)
	fold(part, a, c, d, inside)
end

local function mesh(parts: { any }): number
	local id, err = world.mesh(parts, { visible = false, solid = false, tag = "keeper-mantle" })
	assert(id, err)
	return id
end

local function hood(colors: { string }): number
	local paper, shadow, turned = card(colors[1]), card(colors[2]), card(colors[3])
	local lining, mask, eyes = card("#f2c99a"), card("#332337"), card("#ffd576")
	local brow = v(0, 0.13, 0.28)
	local nose = v(0, -0.035, 0.235)
	local chin = v(0, -0.17, 0.16)
	local ridge = v(0, 0.37, -0.06)
	local elbow = v(0, 0.39, -0.22)
	local tip = v(0, 0.19, -0.55)
	local nape = v(0, -0.19, -0.20)
	for _, side in { -1, 1 } do
		local temple = v(side * 0.205, 0.065, 0.17)
		local jaw = v(side * 0.18, -0.13, 0.13)
		local back = v(side * 0.18, -0.09, -0.21)
		local crease = v(side * 0.16, 0.19, -0.20)
		local knuckle = v(side * 0.09, 0.25, -0.28)
		fold(turned, brow, temple, ridge)
		fold(paper, temple, crease, ridge)
		fold(paper, temple, jaw, back)
		fold(shadow, temple, back, crease)
		fold(paper, crease, elbow, ridge)
		fold(turned, crease, knuckle, elbow)
		fold(paper, knuckle, tip, elbow)
		fold(shadow, knuckle, back, tip)
		fold(shadow, crease, back, knuckle)
		fold(shadow, tip, back, nape)
		fold(shadow, nape, back, jaw)
		fold(shadow, nape, jaw, chin)

		-- The turned-in brim, dark face and small leaf-shaped eyes read in profile.
		local innerBrow = v(0, 0.102, 0.255)
		local innerTemple = v(side * 0.172, 0.045, 0.157)
		local innerJaw = v(side * 0.15, -0.115, 0.128)
		panel(lining, brow, temple, innerTemple, innerBrow)
		panel(turned, temple, jaw, innerJaw, innerTemple)
		fold(lining, jaw, chin, innerJaw)
		fold(mask, innerBrow, innerTemple, nose)
		fold(mask, innerTemple, innerJaw, nose)
		fold(mask, innerJaw, chin, nose)
		-- Offset the eye along the face normal to clear the folded cheek.
		local eye = v(side * 0.12, -0.008, 0.203)
		panel(eyes, eye + v(-side * 0.028, 0.008, 0.015), eye + v(side * 0.028, 0.019, -0.008),
			eye + v(side * 0.022, -0.008, -0.007), eye + v(-side * 0.015, -0.018, 0.012))
	end
	return mesh({ paper, shadow, turned, lining, mask, eyes })
end

local function robe(colors: { string }): number
	local paper, shadow, turned = card(colors[1]), card(colors[2]), card(colors[3])
	local lining = card("#efbd87")
	local collar = v(0, 0.18, 0.135)
	local nape = v(0, 0.15, -0.16)
	local clasp = v(0, -0.07, 0.24)
	local belt = v(0, -0.28, 0.195)
	local backWaist = v(0, -0.27, -0.20)
	local frontHem = v(0, -0.76, 0.27)
	local train = v(0, -0.96, -0.47)
	for _, side in { -1, 1 } do
		local shoulder = v(side * 0.28, 0.075, -0.015)
		local sleeve = v(side * 0.32, -0.165, 0.025)
		local capelet = v(side * 0.235, -0.32, -0.20)
		local hip = v(side * 0.188, -0.27, 0.085)
		local backHip = v(side * 0.17, -0.25, -0.14)
		local slit = v(side * 0.095, -0.96, 0.32)
		local knee = v(side * 0.32, -0.91, 0.22)
		local valley = v(side * 0.29, -0.88, -0.03)
		local hem = v(side * 0.36, -0.99, -0.26)

		-- Split front, two side pleats and a trailing rear point. The knees and
		-- feet can move below the hem; the casting forearm clears the capelet.
		fold(shadow, belt, frontHem, slit)
		panel(paper, belt, slit, knee, hip)
		fold(turned, hip, knee, valley)
		fold(shadow, hip, valley, backHip)
		fold(paper, backHip, valley, hem)
		panel(shadow, backHip, hem, train, backWaist)
		panel(paper, collar, clasp, hip, shoulder)
		fold(shadow, clasp, belt, hip)
		panel(paper, shoulder, hip, backHip, nape)
		fold(shadow, nape, backHip, backWaist)

		-- A second, short sheet folds over the shoulder and closes at a gold tab.
		local lapel = v(side * 0.20, -0.14, 0.14)
		fold(turned, collar, shoulder, lapel)
		fold(paper, lapel, shoulder, sleeve)
		panel(paper, shoulder, nape, capelet, sleeve)
		fold(shadow, nape, capelet, v(0, -0.36, -0.235))
		fold(turned, sleeve, lapel, capelet)
		fold(lining, collar, lapel, clasp)
		fold(shadow, lapel, v(side * 0.15, -0.205, 0.15), clasp)
	end
	return mesh({ paper, shadow, turned, lining })
end

local function boot(): number
	local upper, sole, toe = card("#593e50"), card("#b18a60"), card("#81586a")
	-- Cut the sole in the shape of the foot and pinch the upper sheet
	-- into an upturned toe. The ankle is the model origin.
	local outline = {
		v(-0.070, 0, -0.092), v(0.070, 0, -0.092),
		v(0.093, 0, 0.145), v(0.046, 0.024, 0.250),
		v(-0.060, 0.015, 0.232), v(-0.094, 0, 0.128),
	}
	local instep = v(0, 0.107, 0.008)
	local inside = v(0, -0.025, 0.055)
	for i, a in outline do
		local b = outline[i % #outline + 1]
		local lowA, lowB = a - v(0, 0.069, 0), b - v(0, 0.069, 0)
		local highA, highB = a - v(0, 0.047, 0), b - v(0, 0.047, 0)
		panel(sole, lowA, lowB, highB, highA, inside)
		fold(if i == 3 or i == 4 then toe else upper, highA, highB, instep, inside)
		-- The sole faces down even when a ragdolled boot turns toward the camera.
		fold(sole, lowA, lowB, v(0, -0.075, 0.055), inside)
	end
	return mesh({ upper, sole, toe })
end

function M.init()
	table.clear(slots)
	for i, colors in palettes do
		local shades = { upper = colors[2], sleeve = colors[1], mitt = "#865968", thigh = "#574554", shin = "#594452" }
		slots[i] = { hood = hood(colors), robe = robe(colors), limbs = Limbs.new(shades, "keeper-mantle", boot) }
	end
end

function M.hide(slot: number)
	local s = slots[slot]
	world.set(s.hood, { visible = false })
	world.set(s.robe, { visible = false })
	Limbs.hide(s.limbs)
end

function M.show(slot: number, human: number, yaw: number)
	local head = humans.joint(human, "head")
	local chest = humans.joint(human, "chest")
	local hips = humans.joint(human, "hips")
	if not head or not chest or not hips then M.hide(slot) return end
	local s = slots[slot]
	world.set(s.hood, { pos = head, rot = Limbs.rotation(head - chest, yaw), visible = true })
	world.set(s.robe, { pos = chest, rot = Limbs.rotation(chest - hips, yaw), visible = true })

	Limbs.show(s.limbs, human, hips, yaw)
end

return M
