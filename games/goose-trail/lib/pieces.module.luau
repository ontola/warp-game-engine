--!strict
-- The geese, one per player, and the two bone dice. A goose is a sculpted
-- white goose (tools/sculpt/goose.py) with a knitted scarf in its player's
-- lobby colour and a brass medal with its player's portrait on the scarf. It
-- has two poses: standing with its wings folded and a head that turns (`idle`),
-- and in the air with its neck stretched and two spread wings that beat. Geese face -Z
-- and are 1 m tall at size 1.
local face = require("kit/face")
local scarves = require("lib/scarf_data")
local vec = vector.create
local pi = math.pi

local M = {}

local DIR = "assets/goose/"
-- Where the neck turns, inside the scarf (tools/sculpt/neck.py).
local NECK = vec(0, 0.60, -0.197)
-- Where the legs hang from the body (the same script), as x outwards.
local HIP = vec(0.085, 0.205, 0.015)

-- The look of an eyelid.
local LID = { color = "#efe9dd", roughness = 0.9 }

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
	local body = part("body.glb", nil, {})
	local head = part("head.glb", body, { pos = NECK })
	local legs = {
		part("leg.glb", body, { pos = HIP * vec(-1, 1, 1) }),
		part("leg.glb", body, { pos = HIP, size = vec(-1, 1, 1) }),
	}
	-- Eyelids: over the eyes for as long as a blink.
	local lids = {}
	for _, x in { -1, 1 } do
		table.insert(lids, world.spawn("sphere", { pos = vec(x * 0.0430, 0.3442, -0.0686), size = vec(0.026, 0.031, 0.031), color = LID.color, roughness = LID.roughness, solid = false, visible = false, tag = "goose" }, head))
	end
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
	return { body = body, head = head, legs = legs, lids = lids, worn = scarf("scarf", true), blown = scarf("scarf_fly", false), left = left, right = right,
		medal = medal(vec(0, 0.50, -0.335), vec(-0.10, 0, 0), true), hung = medal(vec(0, 0.40, -0.432), vec(-0.25, 0, 0), false), flying = false,
		-- What the head is doing (`idle`): where it looks, and what is next.
		look = { yaw = 0, pitch = 0, roll = 0, up = 1, to = vec(0, 0, 0), next = 0, blink = 0, shut = false, act = "", at = 0 } }
end

function M.warm()
	for _, n in { "body", "head", "leg", "fly", "wing" } do world.warm(DIR .. n .. ".glb", {}) end
	world.warm("sphere", LID)
end

-- up: nil with the wings folded, else how far they are raised, -1..1.
function M.flap(g, up: number?)
	local flying = up ~= nil
	if flying ~= g.flying then
		g.flying = flying
		world.set(g.body, { shape = DIR .. (if flying then "fly.glb" else "body.glb") })
		world.set(g.head, { visible = not flying })
		for _, id in g.legs do world.set(id, { visible = not flying }) end
		if flying then for _, id in g.lids do world.set(id, { visible = false }) end g.look.shut = false end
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

-- Treading on the spot: `step` counts footfalls (left, right, left...), `much`
-- 0..1 how eagerly. Returns how the body rolls and turns with it: it leans
-- over the foot that stands, while the other one comes up.
function M.tread(g, step: number, much: number): (number, number)
	local s = math.sin(step * pi)
	local roll, yaw = -s * 0.15 * much, math.cos(step * pi) * 0.10 * much
	if much <= 0 and not g.treads then return 0, 0 end
	g.treads = much > 0
	for i, id in g.legs do
		local side = if i == 1 then -1 else 1
		local up = math.max(0, s * side) ^ 0.8 * much
		-- The standing foot stays flat on the stone while the body rolls.
		world.set(id, { pos = vec(HIP.x * side, HIP.y + up * 0.055 - side * HIP.x * roll, HIP.z - up * 0.03), rot = vec(up * 0.55, -yaw, -roll) })
	end
	return roll, yaw
end

-- What a standing goose does with its head: quick looks about with a stop in
-- between, a tilt to see with one eye, a peck at the ground, a preen under
-- the wing, a stretch when it honks, and it blinks. `awake` 0..1: how much of
-- it (less for a goose that is asleep at the inn or stuck).
function M.honk(g)
	g.look.act, g.look.at = "honk", game.time()
end
function M.idle(g, dt: number, awake: number)
	if g.flying then return end
	local l, t = g.look, game.time()
	if l.act == "" and t >= l.next then
		local r = random.range(0, 1)
		l.next = t + random.range(0.7, 2.8) / math.max(awake, 0.3)
		if r < 0.52 then
			l.to = vec(random.range(-0.14, 0.10), random.range(-1.05, 1.05), 0)
		elseif r < 0.70 then
			l.to = vec(0.02, random.range(-0.5, 0.5), random.range(-0.42, 0.42))
		elseif r < 0.84 then
			l.to = vec(0, 0, 0)
		elseif awake >= 1 then
			l.act, l.at = (if r < 0.93 then "peck" else "preen"), t
			l.side = if random.range(0, 1) < 0.5 then -1 else 1
		end
	end
	local want, tall, quick = l.to * awake, 1, 9
	local w = t - l.at
	if l.act == "honk" then
		-- Neck up, beak up, twice.
		local out = math.clamp(w / 0.12, 0, 1) * math.clamp((0.75 - w) / 0.2, 0, 1)
		want, tall, quick = vec(0.22 * out * (0.6 + 0.4 * math.sin(w * 30)), l.yaw * 0.6, 0), 1 + 0.10 * out, 22
		if w > 0.75 then l.act = "" end
	elseif l.act == "peck" then
		local down = math.clamp(w / 0.35, 0, 1) * math.clamp((1.7 - w) / 0.4, 0, 1)
		want, quick = vec((-1.05 - 0.16 * math.max(0, math.sin(w * 13))) * down, 0.15 * l.side, 0), 12
		if w > 1.7 then l.act = "" end
	elseif l.act == "preen" then
		local on = math.clamp(w / 0.5, 0, 1) * math.clamp((2.6 - w) / 0.5, 0, 1)
		want, quick = vec((-0.42 + 0.07 * math.sin(w * 17)) * on, l.side * 1.75 * on, 0), 8
		if w > 2.6 then l.act = "" end
	end
	local k = 1 - math.exp(-dt * quick)
	l.pitch += (want.x - l.pitch) * k
	l.yaw += (want.y - l.yaw) * k
	l.roll += (want.z - l.roll) * k
	l.up += (tall - l.up) * k
	world.set(g.head, { rot = vec(l.pitch, l.yaw, l.roll), size = vec(1, l.up, 1) })
	-- A blink takes an eighth of a second; now and then two in a row.
	if t >= l.blink then l.blink = t + (if random.range(0, 1) < 0.2 then 0.28 else random.range(1.6, 5.0)) l.closed = t end
	local shut = l.closed ~= nil and t - l.closed < 0.13
	if shut ~= l.shut then
		l.shut = shut
		for _, id in g.lids do world.set(id, { visible = shut }) end
	end
end

M.DIE = 0.62 -- edge length

-- The rotation (x pitch, z roll) that turns each value's face to the top.
M.UPRIGHT = { vec(0, 0, 0), vec(-pi / 2, 0, 0), vec(0, 0, pi / 2), vec(0, 0, -pi / 2), vec(pi / 2, 0, 0), vec(pi, 0, 0) }

-- The pips inked dark, so the TV reads from the couch: discs over the drilled
-- holes, sides as in UPRIGHT. In metres: a child does not take its parent's size.
local PIPS = {
	{ { 0, 0 } }, { { -1, -1 }, { 1, 1 } }, { { -1, -1 }, { 0, 0 }, { 1, 1 } }, { { -1, -1 }, { 1, -1 }, { -1, 1 }, { 1, 1 } },
	{ { -1, -1 }, { 1, -1 }, { 0, 0 }, { -1, 1 }, { 1, 1 } }, { { -1, -1 }, { 1, -1 }, { -1, 0 }, { 1, 0 }, { -1, 1 }, { 1, 1 } },
}
local SIDES = {
	{ vec(0, 1, 0), vec(1, 0, 0), vec(0, 0, 1) }, { vec(0, 0, 1), vec(1, 0, 0), vec(0, 1, 0) }, { vec(1, 0, 0), vec(0, 0, 1), vec(0, 1, 0) },
	{ vec(-1, 0, 0), vec(0, 0, 1), vec(0, 1, 0) }, { vec(0, 0, -1), vec(1, 0, 0), vec(0, 1, 0) }, { vec(0, -1, 0), vec(1, 0, 0), vec(0, 0, 1) },
}
local function ink(): any
	local pos, nor, idx = {}, {}, {}
	local N = 20
	for value, side in SIDES do
		local n, a, b = side[1], side[2], side[3]
		local right = vector.dot(vector.cross(a, b), n) > 0
		local r = (if value == 1 then 0.15 else 0.108) * M.DIE
		for _, p in PIPS[value] do
			local c = (n * 0.503 + a * (p[1] * 0.27) + b * (p[2] * 0.27)) * M.DIE
			local first = #pos
			table.insert(pos, c)
			table.insert(nor, n)
			for k = 0, N - 1 do
				local q = k / N * 2 * pi
				table.insert(pos, c + a * (math.cos(q) * r) + b * (math.sin(q) * r))
				table.insert(nor, n)
				local one, two = first + 2 + k, first + 2 + (k + 1) % N
				for _, i in if right then { first + 1, one, two } else { first + 1, two, one } do table.insert(idx, i) end
			end
		end
	end
	return { positions = pos, normals = nor, indices = idx, color = "#1c120a", roughness = 0.55 }
end

function M.die(): number
	local id = world.spawn("assets/isle/die.glb", { size = M.DIE, visible = false, solid = false, tag = "die" })
	local pips, err = world.mesh({ ink() }, { tag = "die" })
	assert(pips, err)
	world.set_parent(pips, id)
	return id
end

return M
