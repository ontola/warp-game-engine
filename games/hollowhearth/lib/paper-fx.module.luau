-- Cosmetic paper pieces. Each has a crease, two dyed faces and a lighter reverse.
-- The pools are fixed at startup; older scraps can be reused without changing a spell.
local Body = require("lib/body")
local T = require("content/tiles")
local v = vector.create
local M = {}

local inks = {
	foliage = { "#739354", "#a9bc64", "#ecd27e", 16 },
	kraft = { "#b67a46", "#e4b578", "#dbc397", 12 }, ash = { "#827f92", "#b1acb8", "#d8c8b5", 7 },
	ember = { "#d7503d", "#ec9351", "#f4b670", 10 }, aqua = { "#4da6ae", "#9ad7c7", "#d2dfb6", 9 },
	tide = { "#38b4be", "#246c9c", "#e3b478", 8 },
	gold = { "#dea154", "#f1cb85", "#eaca96", 10 }, ring = { "#bd8958", "#e3b680", "#f0d7ae", 12 },
}
local streams: { any } = {}
local pools: { [string]: any } = {}
local scraps: { any } = {}
local sequence = 1

local function sample(): number
	sequence = (sequence * 48271) % 2147483647
	return sequence / 2147483647
end

local function paper(color: string, surface: number): any
	return { positions = {}, normals = {}, indices = {}, color = color, surface = surface, roughness = 1 }
end

-- A long ridge joins two pressed facets. The visibility pass draws both
-- windings, so the differently dyed reverse sits behind the front faces.
local function folded_mesh(upper: {vector}, lower: {vector}, front: string, wing: string, reverse: string, tag: string, surface: number): number
	local parts = { paper(front, surface), paper(wing, surface), paper(reverse, surface) }
	local back = parts[3]
	for i, polygon in { upper, lower } do
		local p = parts[i]
		local n = vector.normalize(vector.cross(polygon[2] - polygon[1], polygon[3] - polygon[1]))
		local backStart = #back.positions
		for _, point in polygon do
			table.insert(p.positions, point)
			table.insert(p.normals, n)
			table.insert(back.positions, point - v(0, 0, 0.016))
			table.insert(back.normals, -n)
		end
		for j = 2, #polygon - 1 do
			for _, index in { 1, j, j + 1 } do table.insert(p.indices, index) end
			for _, index in { 1, j + 1, j } do table.insert(back.indices, backStart + index) end
		end
	end
	local id, err = world.mesh(parts, { visible = false, solid = false, tag = tag })
	assert(id, err)
	return id
end

M.fold_nose = v(0.58, 0, 0.08)

function M.fold(front: string, wing: string, tag: string, dart: boolean?): number
	local tail = if dart then v(-0.2, 0, 0.21) else v(-0.5, 0.03, 0.19)
	local nose = M.fold_nose
	local top = if dart then v(-0.55, 0.46, 0) else v(-0.18, 0.48, 0)
	local bottom = if dart then v(-0.51, -0.45, 0) else v(0.12, -0.43, -0.035)
	return folded_mesh({tail, nose, top}, {tail, bottom, nose}, front, wing, "#d4c2a0", tag, 75)
end

local function offcut(ink: any, variant: number): number
	local a, b = v(-0.61, 0, 0.15), v(0.65, 0, 0.15)
	local upper, lower
	if variant == 1 then -- a clipped corner and a long torn point
		upper = { a, b, v(0.25, 0.38, 0), v(-0.49, 0.25, 0.05) }
		lower = { a, v(-0.30, -0.25, 0.05), b }
	elseif variant == 2 then -- the broad end of a roll torn diagonally
		upper = { a, b, v(-0.60, 0.48, -0.04) }
		lower = { a, v(-0.67, -0.39, 0), v(0.13, -0.20, 0.07), b }
	else -- an irregular chip folded across the long axis
		upper = { a, b, v(0.13, 0.55, -0.07) }
		lower = { a, v(-0.42, -0.17, 0.08), v(0.18, -0.46, -0.03), b }
	end
	return folded_mesh(upper, lower, ink[1], ink[2], ink[3], "paper-fx", 76)
end

local function tide_sheet(ink: any, variant: number, surface: number): number
	-- Each cross section gives X, lower cut and upper cut. An offset
	-- duplicate of the front exposes the cardboard along the lower edge.
	local function layer(inkColor: string, depth: number, sections: {vector}, offset: number)
		local part = paper(inkColor, 82 + surface)
		for i, section in sections do
			table.insert(part.positions, v(section.x, section.y + offset, depth))
			table.insert(part.positions, v(section.x, section.z + offset, depth))
			table.insert(part.normals, v(0, 0, 1))
			table.insert(part.normals, v(0, 0, 1))
			if i > 1 then
				local j = i * 2 - 3
				for _, index in { j, j + 2, j + 1, j + 1, j + 2, j + 3 } do
					table.insert(part.indices, index)
				end
			end
		end
		return part
	end
	local lift = 0.035 * (variant - 2)
	local lap = {
		v(-0.68, -0.03, -0.01), v(-0.42, -0.20, 0.08), v(-0.18, -0.27, 0.06),
		v(0.08, -0.25, 0.02), v(0.32, -0.15, 0.07), v(0.49, 0.11, 0.14),
	}
	local wave = {
		v(-0.57, -0.09, -0.07), v(-0.36, -0.13, -0.01), v(-0.17, -0.16, 0.16),
		v(0.02, -0.14, 0.24 + lift), v(0.18, -0.06, 0.25 + lift),
		v(0.35, 0.13, 0.22 + lift), v(0.56, 0.16 + lift, 0.18 + lift),
	}
	local brush = {
		v(-0.28, 0.00, 0.01), v(-0.13, 0.10, 0.13), v(0.02, 0.16 + lift, 0.20 + lift),
		v(0.15, 0.19 + lift, 0.22 + lift), v(0.29, 0.19 + lift, 0.20 + lift),
	}
	local id, err = world.mesh({
		layer(ink[2], 0, lap, 0), layer(ink[3], 0.042, wave, -0.022),
		layer(ink[1], 0.060, wave, 0), layer("#c1eee0", 0.078, brush, 0),
	}, { visible = false, solid = false, tag = "tide-sheet" })
	assert(id, err)
	return id
end

-- Each active caster has three continuous strips. Each strip twists around
-- its long axis, exposing a warm reverse as folds travel from grip to tip.
local ROWS = 13
local REACH = 3.6
local tissue = {
	{ front = "#d44331", back = "#f1904f", length = 1.0, width = 0.39, bend = 0.55 },
	{ front = "#ed7e35", back = "#b83b35", length = 0.86, width = 0.31, bend = -0.43 },
	{ front = "#f5c55d", back = "#dc6639", length = 0.72, width = 0.20, bend = 0.12 },
}

local function make_stream(): any
	local faces, buffers = {}, {}
	for _, layer in tissue do
		for side, ink in { layer.front, layer.back } do
			local indices = {}
			for row = 0, ROWS - 2 do
				local i = row * 2 + 1
				local corners = if side == 1 then { i, i + 2, i + 1, i + 1, i + 2, i + 3 } else { i + 1, i + 2, i, i + 3, i + 2, i + 1 }
				for _, j in corners do table.insert(indices, j) end
			end
			local data = buffer.create(ROWS * 2 * 32)
			table.insert(buffers, data)
			table.insert(faces, { data = data, indices = indices, color = ink, surface = 76, roughness = 1 })
		end
	end
	local id, err = world.mesh(faces, { visible = false, solid = false, tag = "fire-ribbon", reshape = REACH + 1 })
	assert(id, err)
	return { id = id, buffers = buffers, live = false, reach = 0, trim = 0, phase = 0 }
end

local function ribbon_vertex(data: buffer, offset: number, x: number, y: number, z: number, normalY: number, normalZ: number)
	buffer.writef32(data, offset, x)
	buffer.writef32(data, offset + 4, y)
	buffer.writef32(data, offset + 8, z)
	buffer.writef32(data, offset + 16, normalY)
	buffer.writef32(data, offset + 20, normalZ)
end

local function draw_stream(s: any)
	local growth = math.min(1, s.reach * 1.5)
	for i, layer in tissue do
		local frontPart, backPart = i * 2 - 1, i * 2
		local front, back = s.buffers[frontPart], s.buffers[backPart]
		local phase = s.phase + (i - 1) * 2.3
		local length = s.reach * layer.length
		for row = 0, ROWS - 1 do
			local t = s.trim + (1 - s.trim) * row / (ROWS - 1)
			local flap = math.sin(8.7 * t - phase)
			local twist = 0.2 + t * (2.05 * flap + (i - 2) * 0.45)
			local ny, nz = -math.sin(twist), math.cos(twist)
			local hull = math.max(0, math.sin(math.pi * t)) ^ 0.70
			local width = (0.008 + layer.width * hull * (0.6 + 0.65 * t)) * growth
			local x = length * t
			local curl = t * t * (layer.bend + 0.12 * t * flap)
			local y = (curl + (0.03 + 0.28 * t) * hull * flap) * s.up * growth
			local z = (i - 2) * 0.095 * math.min(1, 4 * t) + 0.055 * hull * math.cos(6.6 * t - phase)
			for edge = 0, 1 do
				local lateral = if edge == 0 then -width else width * (0.9 + 0.1 * flap)
				local offset = (row * 2 + edge) * 32
				local py, pz = y + nz * lateral, z - ny * lateral
				ribbon_vertex(front, offset, x, py, pz, ny, nz)
				ribbon_vertex(back, offset, x, py - ny * 0.012, pz - nz * 0.012, -ny, -nz)
			end
		end
		world.reshape(s.id, frontPart, front)
		world.reshape(s.id, backPart, back)
	end
	world.set(s.id, { pos = s.origin, rot = v(0, 0, s.angle), visible = true })
end

function M.stop_fire(slot: number)
	local s = streams[slot]
	if s and s.live then
		s.live, s.firing = false, false
		world.set(s.id, { visible = false })
	end
end

function M.fire(slot: number, tip: vector, direction: vector, chestX: number, chestY: number)
	local s = streams[slot]
	if not s then return end
	local mask = Body.SOLID + Body.LIQUID
	-- A staff can poke through a thin wall. Keep its stream on the caster's side.
	if cells.ray(chestX, chestY, tip.x, tip.y, mask) then
		M.stop_fire(slot)
		return
	end
	if s.live and (vector.magnitude(tip - s.origin) > REACH or vector.dot(direction, s.direction) < 0) then
		M.stop_fire(slot)
	end
	if not s.live then s.reach, s.phase = 0, 0 end
	s.live, s.firing, s.trim = true, true, 0
	s.origin, s.direction = tip, direction
	s.angle = math.atan2(direction.y, direction.x)
	s.up = if direction.x < 0 then -1 else 1
	local endpoint = tip + direction * REACH
	local hx, hy = cells.ray(tip.x, tip.y, endpoint.x, endpoint.y, mask)
	s.limit = if hx then math.clamp((hx - tip.x) * direction.x + (hy - tip.y) * direction.y - 0.06, 0.02, REACH) else REACH
end

function M.init(surface: number)
	table.clear(pools)
	table.clear(scraps)
	table.clear(streams)
	for i = 1, 4 do streams[i] = make_stream() end
	sequence = 1
	for _, kind in { "foliage", "kraft", "ash", "ember", "aqua", "gold", "ring", "tide" } do
		local ink = inks[kind]
		local pool = { slots = {}, next = 1 }
		pools[kind] = pool
		for i = 1, ink[4] do
			local variant = (i - 1) % 3 + 1
			local piece = { id = if kind == "tide" then tide_sheet(ink, variant, surface) else offcut(ink, variant), left = 0, tide = kind == "tide" }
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
	local pos = if p.tide and T.plastic then v(p.pos.x, p.pos.y, 0) else p.pos
	world.set(p.id, { pos = pos, rot = v(p.tilt, p.turn, p.angle), size = p.scale, visible = true })
end

-- A broad lap of board leaves the gem before the separated airborne plates.
function M.tide(tip: vector, direction: vector, chestX: number, chestY: number)
	local origin = tip + direction * 0.42
	local ahead = origin + direction * 0.38
	if cells.ray(chestX, chestY, ahead.x, ahead.y, Body.SOLID + Body.LIQUID) then return end
	local p = take("tide")
	local shape = sample()
	p.pos = v(origin.x, origin.y, math.max(0.60, tip.z + 0.06))
	p.vel = direction * (8.5 + 2.0 * shape)
	p.angle = math.atan2(direction.y, direction.x) + 0.23 * (shape - 0.5)
	p.spin = 1.3 * (sample() - 0.5)
	p.turn, p.tilt = 0.12 * (shape - 0.5), 0.14
	p.scale = v(1.02 + 0.18 * shape, 0.88 + 0.18 * sample(), 1)
	p.left = 0.22
	show(p)
end

function M.scatter(pos: vector, kind: string, count: number, speed: number, size: number, direction: vector?)
	local direction_angle = if direction then math.atan2(direction.y, direction.x) else 0
	for _ = 1, math.min(math.ceil(count * 0.65), #pools[kind].slots) do
		local angle = if direction then direction_angle + (sample() - 0.5) * 0.85 else sample() * math.pi * 2
		local pace = speed * (0.28 + 0.72 * sample())
		local p = take(kind)
		p.pos = v(pos.x, pos.y, math.max(0.58, pos.z) + 0.09 * sample())
		p.vel = v(math.cos(angle) * pace, math.sin(angle) * pace + 0.55, 0)
		p.spin = (sample() - 0.5) * 11
		p.flutter = (sample() - 0.5) * 3.4
		p.angle, p.turn, p.tilt = angle, sample() * 2, sample() * 0.7
		p.left = 0.31 + 0.36 * sample()
		p.ring = false
		local length = size * (1.45 + 1.25 * sample())
		p.scale = v(length, length * (0.42 + sample() * 0.46), length)
		show(p)
	end
end

-- Two spreading fans of coloured folds. Stay out of the ring pool so a
-- simultaneous Keeper effect never erases a guardian's warning.
function M.wave(pos: vector, radius: number, kind: string)
	for _,side in {-1,1} do
		for i=-2,2 do
			local p = take(if i==0 then "gold" else kind)
			local angle = i*.34
			local radial = v(side*math.cos(angle),math.sin(angle),0)
			p.pos = pos + radial*.32
			p.vel = radial*(radius/.32)
			p.angle,p.turn,p.tilt = side*angle+math.pi/2,.12,0
			p.scale = v(radius*.29,radius*.073,.11)
			p.left,p.ring = .32,true
			show(p)
		end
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
		p.scale = v(radius * 0.34, 0.21, 0.20)
		p.left, p.ring = life, true
		show(p)
	end
end

-- The blast peels five larger sheets from the rim. Separate launch sectors
-- keep their silhouettes readable ahead of the smaller shreds at its centre.
local blastRim = {
	{ kind = "kraft", angle = -0.31 }, { kind = "ember", angle = 0.48 },
	{ kind = "gold", angle = 1.40 }, { kind = "kraft", angle = 2.45 }, { kind = "ember", angle = 3.18 },
}

function M.blast(pos: vector, radius: number)
	M.scatter(pos, "kraft", 5, radius * 4.0, 0.15 * radius)
	M.scatter(pos, "ember", 4, radius * 4.3, 0.18 * radius)
	M.scatter(pos, "gold", 3, radius * 5.0, 0.13 * radius)
	for i, sector in blastRim do
		local p = take(sector.kind)
		local angle = sector.angle + (sample() - 0.5) * 0.18
		local radial = v(math.cos(angle), math.sin(angle), 0)
		p.pos = v(pos.x, pos.y, math.max(0.65, pos.z)) + radial * (0.34 * radius)
		p.vel = radial * ((10.8 + 1.6 * sample()) * radius) + v(0, 1, 0)
		p.angle, p.turn, p.tilt = angle + 0.3, if i % 3 == 1 then math.pi else 0, 0.12
		p.spin, p.flutter = (sample() - 0.5) * 5, (sample() - 0.5) * 3.4
		p.left, p.ring = 0.47 + 0.15 * sample(), false
		local length = radius * (0.42 + 0.13 * sample())
		p.scale = v(length, length * (0.70 + 0.15 * sample()), length)
		show(p)
	end
end

function M.clear()
	for slot = 1, #streams do M.stop_fire(slot) end
	for _, piece in scraps do
		if piece.left > 0 then
			piece.left = 0
			world.set(piece.id, {visible=false})
		end
	end
end

function M.tick(dt: number)
	for _, s in streams do
		if not s.live then continue end
		if s.firing then
			s.reach = math.min(s.limit, s.reach + 13 * dt)
		else
			s.trim = math.min(1, s.trim + dt * 4.5)
		end
		s.phase += dt * 9
		s.firing = false
		if s.trim == 1 then
			s.live = false
			world.set(s.id, { visible = false })
		else
			draw_stream(s)
		end
	end
	for _, p in scraps do
		if p.left <= 0 then continue end
		p.left -= dt
		if p.left <= 0 then
			world.set(p.id, { visible = false })
		else
			if p.tide then
				p.angle += p.spin * dt
				p.tilt = 0.19 * math.sin(p.left * 16)
				p.vel += v(0, -22 * dt, 0)
				local nose = p.pos + p.vel * dt + vector.normalize(p.vel) * (0.56 * p.scale.x)
				if cells.ray(p.pos.x, p.pos.y, nose.x, nose.y, Body.SOLID + Body.LIQUID) then
					p.left = 0
					world.set(p.id, { visible = false })
					continue
				end
			elseif not p.ring then
				p.turn += (p.spin + 4 * math.sin(p.left * 14 + p.flutter)) * dt
				p.angle += p.spin * dt * 0.55
				p.vel = p.vel * (1 - 2 * dt) + v(p.flutter * math.sin(p.turn) * dt, -7 * dt, 0)
			end
			p.pos += p.vel * dt
			show(p)
		end
	end
end

return M
