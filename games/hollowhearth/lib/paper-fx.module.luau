-- Cosmetic paper pieces. Each has a crease, two dyed faces and a lighter reverse.
-- The pools are fixed at startup; older scraps can be reused without changing a spell.
local v = vector.create
local M = {}

local inks = {
	kraft = { "#bd8958", "#e7c491", 16 }, ash = { "#88959c", "#c2bbb3", 10 },
	ember = { "#db5b46", "#f2a358", 18 }, aqua = { "#56acb7", "#aedbce", 12 },
	gold = { "#e8ad54", "#f2d89b", 14 },
	ring = { "#d8ad76", "#f0d7ae", 16 },
}
local pools: { [string]: any } = {}
local scraps: { any } = {}
local sequence = 1

local function sample(): number
	sequence = (sequence * 48271) % 2147483647
	return sequence / 2147483647
end

-- A long ridge joins both wings. A scrap has a clipped corner; the darts
-- have swept-back points. The back is unprinted straw-coloured paper.
function M.fold(front: string, wing: string, tag: string, dart: boolean?): number
	local tail = if dart then v(-0.2, 0, 0.21) else v(-0.5, 0.03, 0.19)
	local nose = v(0.58, 0, 0.08)
	local top = if dart then v(-0.55, 0.46, 0) else v(-0.18, 0.48, 0)
	local bottom = if dart then v(-0.51, -0.45, 0) else v(0.12, -0.43, -0.035)
	local face1 = vector.normalize(vector.cross(nose - tail, top - tail))
	local face2 = vector.normalize(vector.cross(bottom - tail, nose - tail))
	-- The visibility pass draws both windings. Give the reverse a real
	-- depth and keep both wings joined along the back of the crease.
	local stock = v(0, 0, 0.016)
	local parts = {
		{ positions = { tail, nose, top }, normals = { face1, face1, face1 }, indices = { 1, 2, 3 }, color = front, surface = 75, roughness = 1 },
		{ positions = { tail, bottom, nose }, normals = { face2, face2, face2 }, indices = { 1, 2, 3 }, color = wing, surface = 75, roughness = 1 },
		{ positions = { top - stock, nose - stock, tail - stock, nose - stock, bottom - stock, tail - stock }, normals = { -face1, -face1, -face1, -face2, -face2, -face2 }, indices = { 1, 2, 3, 4, 5, 6 }, color = "#d4c2a0", surface = 75, roughness = 1 },
	}
	local id, err = world.mesh(parts, { visible = false, solid = false, tag = tag })
	assert(id, err)
	return id
end

function M.init()
	table.clear(pools)
	table.clear(scraps)
	sequence = 1
	for _, kind in { "kraft", "ash", "ember", "aqua", "gold", "ring" } do
		local ink = inks[kind]
		local pool = { slots = {}, next = 1 }
		pools[kind] = pool
		for i = 1, ink[3] do
			local piece = { id = M.fold(ink[1], ink[2], "paper-fx"), left = 0 }
			pool.slots[i] = piece
			table.insert(scraps, piece)
		end
	end
end

local function take(kind: string): any
	local pool = pools[kind]
	local piece = pool.slots[pool.next]
	-- Starting a new renderer slot prevents a recycled piece interpolating
	-- all the way from another player's effect in split screen.
	if piece.left > 0 then world.set(piece.id, { visible = false }) end
	pool.next = pool.next % #pool.slots + 1
	return piece
end

local function show(p: any)
	world.set(p.id, { pos = p.pos, rot = v(p.tilt, p.turn, p.angle), size = p.scale, visible = true })
end

function M.scatter(pos: vector, kind: string, count: number, speed: number, size: number, direction: vector?)
	local direction_angle = if direction then math.atan2(direction.y, direction.x) else 0
	for _ = 1, math.min(count, #pools[kind].slots) do
		local angle = if direction then direction_angle + (sample() - 0.5) * 0.85 else sample() * math.pi * 2
		local pace = speed * (0.28 + 0.72 * sample())
		local p = take(kind)
		p.pos = v(pos.x, pos.y, math.max(0.58, pos.z) + 0.09 * sample())
		p.vel = v(math.cos(angle) * pace, math.sin(angle) * pace + 0.55, 0)
		p.spin = (sample() - 0.5) * 14
		p.angle, p.turn, p.tilt = angle, sample() * 2, sample() * 0.7
		p.left = 0.22 + 0.28 * sample()
		p.ring = false
		local length = size * (0.85 + sample())
		p.scale = v(length, length * (0.35 + sample() * 0.4), length)
		show(p)
	end
end

-- A broken oval of card shows the ground range of the Rootmother's slam.
function M.ring(pos: vector, radius: number, life: number)
	local count = #pools.ring.slots
	for i = 1, count do
		local p = take("ring")
		local angle = i * 2 * math.pi / count
		p.pos = v(pos.x, pos.y, math.max(0.62, pos.z))
		p.vel = v(math.cos(angle) * radius / life, math.sin(angle) * 0.16 * radius / life, 0)
		p.angle, p.turn, p.tilt = math.atan2(math.cos(angle) * 0.16, -math.sin(angle)), 0, 0
		p.scale = v(radius * 0.24, 0.13, 0.16)
		p.left, p.ring = life, true
		show(p)
	end
end

function M.blast(pos: vector, radius: number)
	M.scatter(pos, "kraft", 14, radius * 3.8, 0.16 * radius)
	M.scatter(pos, "ember", 12, radius * 3.3, 0.20 * radius)
	M.scatter(pos, "gold", 10, radius * 4.7, 0.11 * radius)
end

function M.tick(dt: number)
	for _, p in scraps do
		if p.left <= 0 then continue end
		p.left -= dt
		if p.left <= 0 then
			world.set(p.id, { visible = false })
		else
			if not p.ring then
				p.turn += p.spin * dt
				p.angle += p.spin * dt * 0.55
				p.vel = p.vel * (1 - 2 * dt) + v(0, -8 * dt, 0)
			end
			p.pos += p.vel * dt
			show(p)
		end
	end
end

return M
