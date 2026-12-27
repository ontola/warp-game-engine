--!strict
-- A mountain biker, posed from a Bike state every tick.
--
-- The bike is a painted frame plus models (tools/bake_bike.py); the rider is
-- a Warp Human with a helmet and a pack, or a low-poly body where the device
-- has none to spare. The painted pieces are reshapeable meshes made once in
-- `init`, so dressing a rider in new colours never stalls; every tick
-- only their positions and rotations change, and the engine draws them
-- between ticks. Riding, the body has its own inertia over the bike and the
-- limbs follow by two-bone IK; in a crash the pieces follow the ragdoll.

local Bike = require("lib/bike")
local LowPoly = require("lib/lowpoly")
local Rng = require("lib/rng")

local abs, sin, cos, sqrt, exp, max, min, pi = math.abs, math.sin, math.cos, math.sqrt, math.exp, math.max, math.min, math.pi
local atan2, asin, floor, huge = math.atan2, math.asin, math.floor, math.huge
local vec = vector.create
local cross, dot, normalize, magnitude = vector.cross, vector.dot, vector.normalize, vector.magnitude
local TAU = pi * 2
local lightened, darkened = LowPoly.lightened, LowPoly.darkened

local SCALE = Bike.SCALE
-- How large the rider and bike are drawn. The physics keeps SCALE (larger
-- than life, so the riders read from the high camera); the realistic look
-- draws them closer to life size.
local LOOK = 1.45
local WHEEL = 0.27
local WHEELBASE = 0.98
local DARK = vec(0.13, 0.13, 0.15)
local SKINS = { vec(0.93, 0.76, 0.62), vec(0.62, 0.43, 0.3), vec(0.8, 0.6, 0.45), vec(0.42, 0.29, 0.21) }
local TROUSERS = { vec(0.35, 0.45, 0.65), vec(0.18, 0.18, 0.2), vec(0.72, 0.62, 0.45), vec(0.45, 0.5, 0.42) }
local ACCENTS = { vec(0.98, 0.9, 0.3), vec(0.98, 0.96, 0.9), vec(0.25, 0.9, 0.85), vec(0.98, 0.45, 0.6), vec(0.6, 0.95, 0.4), vec(1.0, 0.65, 0.2), vec(0.7, 0.55, 1.0), vec(0.95, 0.3, 0.25) }
local HAIRS = { vec(0.2, 0.13, 0.08), vec(0.08, 0.07, 0.06), vec(0.75, 0.55, 0.3), vec(0.45, 0.22, 0.1) }

local HIP = vec(0, 0.92, -0.2)
local CRANK_AT = vec(0, WHEEL + 0.06, -0.03)
local CRANK_R = 0.16
local THIGH, SHIN = 0.4, 0.42
local HEAD = vec(0, 0.66, 0.36) -- Top of the head tube.
local FRONT_AXLE = vec(0, WHEEL, WHEELBASE * 0.5)
local REAR_AXLE = vec(0, WHEEL, -WHEELBASE * 0.5)
local GRIP = vec(0.32, 0.3, -0.06) -- Left grip, relative to the head tube top.
local HEAD_AT = vec(0, 1.5, 0.12)
local BELLY = vec(0, 1.02, 0.12) -- Front of the tummy.
local DRIVE_RATIO = 2.2
local FORK_AXIS = normalize(FRONT_AXLE - HEAD)

local POSE = Bike.POSE
local PELVIS, CHEST, HEAD_J = Bike.PELVIS, Bike.CHEST, Bike.HEAD
local SHOULDER_L, SHOULDER_R, ELBOW_L, ELBOW_R, HAND_L, HAND_R = Bike.SHOULDER_L, Bike.SHOULDER_R, Bike.ELBOW_L, Bike.ELBOW_R, Bike.HAND_L, Bike.HAND_R
local HIP_L, HIP_R, KNEE_L, KNEE_R, FOOT_L, FOOT_R = Bike.HIP_L, Bike.HIP_R, Bike.KNEE_L, Bike.KNEE_R, Bike.FOOT_L, Bike.FOOT_R

local X, Y, Z = vec(1, 0, 0), vec(0, 1, 0), vec(0, 0, 1)
local ZERO = vec(0, 0, 0)

local function clamp(x: number, lo: number, hi: number): number
	return if x < lo then lo elseif x > hi then hi else x
end
local function move_toward(a: number, b: number, step: number): number
	if abs(b - a) <= step then return b end
	return a + (if b > a then step else -step)
end

-- ── Rotations as three columns ──────────────────────────────────────────────

local function rot(x: vector, y: vector, z: vector, v: vector): vector
	return x * v.x + y * v.y + z * v.z
end

local function mul(ax: vector, ay: vector, az: vector, bx: vector, by: vector, bz: vector): (vector, vector, vector)
	return rot(ax, ay, az, bx), rot(ax, ay, az, by), rot(ax, ay, az, bz)
end

-- Rotation by yaw `b`, then pitch `a`, then roll `c` (the engine's order).
local function euler(a: number, b: number, c: number): (vector, vector, vector)
	local sx, cx, sy, cy, sz, cz = sin(a), cos(a), sin(b), cos(b), sin(c), cos(c)
	return vec(cy * cz + sy * sx * sz, cx * sz, -sy * cz + cy * sx * sz),
		vec(-cy * sz + sy * sx * cz, cx * cz, sy * sz + cy * sx * cz),
		vec(sy * cx, -sx, cy * cx)
end

local function to_euler(x: vector, y: vector, z: vector): vector
	return vec(asin(clamp(-z.y, -1, 1)), atan2(z.x, z.z), atan2(x.y, y.y))
end

local function turn_about(k: vector, v: vector, c: number, s: number): vector
	return v * c + cross(k, v) * s + k * (dot(k, v) * (1 - c))
end

local function about(axis: vector, angle: number): (vector, vector, vector)
	local c, s = cos(angle), sin(angle)
	return turn_about(axis, X, c, s), turn_about(axis, Y, c, s), turn_about(axis, Z, c, s)
end

local function orthonormal(x: vector, y: vector, z: vector): (vector, vector, vector)
	x = normalize(x)
	y = normalize(y - x * dot(x, y))
	return x, y, cross(x, y)
end

-- A frame at `a`, y pointing at `b`, x as close to `side` as it can be.
local function joint_frame(a: vector, b: vector, side: vector): (vector, vector, vector)
	local y = normalize(b - a)
	local x = side - y * dot(side, y)
	x = if magnitude(x) > 0.001 then normalize(x) else normalize(cross(y, vec(0, 0, -1)))
	return x, y, cross(x, y)
end

-- -Z along `dir`.
local function looking(dir: vector, up: vector): (vector, vector, vector)
	local z = -normalize(dir)
	local x = normalize(cross(up, z))
	return x, cross(z, x), z
end

-- ── Meshes ──────────────────────────────────────────────────────────────────

-- world.set reads its options at once, so one table serves every part of
-- every rider: a fresh one each would be most of the game's garbage.
local PLACE = { pos = vec(0, 0, 0), rot = vec(0, 0, 0) }
local PLACE_SIZED = { pos = vec(0, 0, 0), rot = vec(0, 0, 0), size = vec(1, 1, 1) }
local function put(id: number, pos: vector, rot: vector, size: vector?)
	if size then
		PLACE_SIZED.pos, PLACE_SIZED.rot, PLACE_SIZED.size = pos, rot, size
		world.set(id, PLACE_SIZED)
	else
		PLACE.pos, PLACE.rot = pos, rot
		world.set(id, PLACE)
	end
end
local THIGH_ID = { l = "thigh_l", r = "thigh_r" }
local SHIN_ID = { l = "shin_l", r = "shin_r" }
local SHOE_ID = { l = "shoe_l", r = "shoe_r" }

local PARTS = { "frame", "helmet", "pack", "torso", "head", "upper_l", "upper_r", "fore_l", "fore_r", "thigh_l", "thigh_r", "shin_l", "shin_r", "shoe_l", "shoe_r" }
local ROOM = { frame = 2600, helmet = 900, pack = 700, torso = 130, head = 330, upper_l = 26, upper_r = 26, fore_l = 26, fore_r = 26, thigh_l = 12, thigh_r = 12, shin_l = 12, shin_r = 12, shoe_l = 24, shoe_r = 24 }
local SURFACE_PROPS = 3
-- What a Warp Human rides and wears; the other parts are the low-poly body.
local BIKE_PARTS = { frame = true, helmet = true, pack = true }
-- What has no player colour: models from tools/bake_bike.py.
local MODELS = { parts = "bike-parts", steering = "bike-steering", front = "bike-wheel-front", rear = "bike-wheel-rear", cranks = "bike-cranks", pedal_l = "bike-pedal", pedal_r = "bike-pedal" }
-- Smooth finishes (surface.wgsl).
local CLOTH, PAINT = 5, 6
local builder = LowPoly.new(3600)

-- Fewer segments on a phone.
local function round(n: number): number
	return if game.phone() then max(6, floor(n * 0.5)) else n
end

-- Points on a smooth curve through `a` and `b`, pulled towards `m`.
local function curve(a: vector, m: vector, b: vector, n: number): { vector }
	local out = table.create(n + 1)
	for i = 0, n do
		local t = i / n
		out[i + 1] = a * ((1 - t) * (1 - t)) + m * (2 * t * (1 - t)) + b * (t * t)
	end
	return out
end

-- A trail helmet about the middle of the head: lanes run from the brow over
-- the top to low on the nape, every other lane open in vents.
local function helmet(lp: any, color: vector, accent: vector)
	local LANES, ALONG = 14, round(14)
	local size = vec(0.104, 0.122, 0.137)
	local rows, normals = {}, {}
	for l = 0, LANES do
		local lat = (l / LANES * 2 - 1) * 1.5
		local row, nrow = {}, {}
		for k = 0, ALONG do
			-- From the brow (just above level) to the nape (well below it).
			local b = 0.12 + (pi + 0.55 - 0.12) * k / ALONG
			local d = vec(sin(lat), cos(lat) * sin(b), cos(lat) * cos(b))
			row[k + 1], nrow[k + 1] = d * size, normalize(d / size)
		end
		rows[l + 1], normals[l + 1] = row, nrow
	end
	local function vent(l: number, k: number): boolean
		local at = k / ALONG
		return l > 3 and l < LANES - 2 and l % 2 == 0 and ((at > 0.14 and at < 0.4) or (at > 0.48 and at < 0.78))
	end
	lp.finish(PAINT)
	lp.patch(rows, normals, false, function(l, k)
		if vent(l, k) then return vec(0.02, 0.02, 0.022) end
		return if l <= 2 or l >= LANES - 1 then accent else color
	end)
	lp.finish(CLOTH)
	-- The lower edge and the peak.
	for _, k in { 1, ALONG + 1 } do
		local edge = {}
		for l = 1, LANES + 1 do edge[l] = rows[l][k] end
		lp.pipe(edge, 0.006, 5, DARK)
	end
	local top, under, up = {}, {}, {}
	for j = 0, 3 do
		local out = j / 3
		local a, b, c = {}, {}, {}
		for i = 0, 8 do
			local x = (i / 8 * 2 - 1)
			local p = vec(x * (0.078 - 0.012 * out), 0.05 - 0.02 * x * x + 0.012 * out, sqrt(1 - x * x * 0.55) * 0.115 + 0.062 * out)
			a[i + 1], b[i + 1], c[i + 1] = p, p - vec(0, 0.005, 0), normalize(vec(x * 0.4, 1, 0.1))
		end
		top[j + 1], under[j + 1], up[j + 1] = a, b, c
	end
	local down = {}
	for j, n in up do
		down[j] = {}
		for i, v in n do down[j][i] = -v end
	end
	lp.patch(top, up, false, function() return DARK end)
	lp.patch(under, down, false, function() return DARK end)
end

-- A slim riding pack, about the middle of the back: x across, y up the
-- spine, z away from it.
local function pack(lp: any, accent: vector)
	local rows, normals = {}, {}
	local n = round(16)
	local shape = { { -0.155, 0.02, 0.01 }, { -0.15, 0.08, 0.025 }, { -0.1, 0.105, 0.042 }, { -0.03, 0.112, 0.046 }, { -0.012, 0.112, 0.046 }, { 0.1, 0.1, 0.038 }, { 0.145, 0.075, 0.024 }, { 0.153, 0.02, 0.01 } }
	for r, q in shape do
		local row, nrow = {}, {}
		for i = 0, n - 1 do
			local a = TAU * i / n
			local c, d = cos(a), sin(a)
			-- A rounded box, flatter on the spine.
			local sx, sz = (if c < 0 then -1 else 1) * sqrt(abs(c)), (if d < 0 then -0.5 else 1) * sqrt(abs(d))
			row[i + 1] = vec(sx * q[2], q[1], 0.03 + sz * q[3])
			local slope = if r == 1 then -4 elseif r == #shape then 4 else (shape[r - 1][2] - shape[r + 1][2]) * 3
			nrow[i + 1] = normalize(vec(c, slope, d))
		end
		rows[r], normals[r] = row, nrow
	end
	lp.finish(CLOTH)
	lp.patch(rows, normals, true, function(r, _) return if r >= 3 and r <= 5 then accent else vec(0.1, 0.105, 0.115) end)
end

-- Elliptical rings from waist to neck: (height 0..1, half width, half depth).
local TORSO_RINGS = { vec(0.0, 0.15, 0.1), vec(0.45, 0.16, 0.105), vec(0.8, 0.185, 0.11), vec(0.93, 0.15, 0.095), vec(1.0, 0.07, 0.06) }
local function torso(lp: any, from: vector, to: vector, col: vector)
	local axis = to - from
	local up = normalize(axis)
	local front = -normalize(cross(X, up))
	if front.z < 0.0 then front = -front end
	local n = 10
	local rings = {}
	for _, r in TORSO_RINGS do
		local ring = table.create(n)
		for i = 0, n - 1 do
			local a = TAU * i / n
			ring[i + 1] = from + axis * r.x + X * (cos(a) * r.y) + front * (sin(a) * r.z)
		end
		table.insert(rings, ring)
	end
	local centre = from + axis * 0.5
	for k = 1, #rings - 1 do
		for i = 1, n do
			local j = i % n + 1
			lp.quad(rings[k][i], rings[k][j], rings[k + 1][j], rings[k + 1][i], col, centre)
		end
	end
	local top = rings[#rings]
	for i = 2, n - 1 do
		lp.tri(rings[1][1], rings[1][i], rings[1][i + 1], col, centre)
		lp.tri(top[1], top[i], top[i + 1], col, centre)
	end
end

local function new(index: number)
	local self: any = { index = index, shown = false, color = vec(1, 1, 1), style = -1 }
	local ids: { [string]: number } = {}
	for _, name in PARTS do
		local id, err = world.mesh({ { data = buffer.create(ROOM[name] * 96), surface = SURFACE_PROPS, roughness = 0.8 } },
			{ reshape = 2.5, solid = false, visible = false, size = LOOK, pos = vec(index * 3, -1500, 0) })
		if not id then error(`rider: {err}`) end
		ids[name] = id
	end
	local suffix = if game.phone() then "-low" else ""
	for name, model in MODELS do
		ids[name] = world.spawn(`assets/props/{model}{suffix}.glb`, { size = LOOK, solid = false, visible = false, pos = vec(index * 3, -1500, 0) })
	end
	self.ids = ids
	local rng = Rng.new(index * 977 + 3)
	-- The rider is a Warp Human ([humans.riders] in game.toml), posed on the
	-- bike by the engine's "cycle" pose; the low-poly body is the fallback.
	local human: number? = humans.spawn("riders", { pos = vec(index * 3, -1500, 0), look = index - 1, scale = LOOK / 1.12 })
	self.human = human
	if human then humans.set(human, { pose = "cycle", visible = false }) end

	local function commit(name: string)
		local lp = builder
		if lp.dropped > 0 or lp.count() > ROOM[name] * 3 then error(`rider: {name} has {lp.count() / 3} triangles, room for {ROOM[name]}`) end
		local data = buffer.create(ROOM[name] * 96)
		buffer.copy(data, 0, lp.buf, 0, lp.count() * 32)
		world.reshape(ids[name], 1, data)
		lp.clear()
	end

	-- Rest frames of the pieces the ragdoll moves: the inverse of the frame
	-- at their first joint, pointing at their second.
	local side_rest = POSE[SHOULDER_L] - POSE[SHOULDER_R]
	local rest: { [string]: any } = {}
	local function add_rest(name: string, a: number, b: number)
		local x, y, z = joint_frame(POSE[a], POSE[b], side_rest)
		local ix, iy, iz = vec(x.x, y.x, z.x), vec(x.y, y.y, z.y), vec(x.z, y.z, z.z)
		rest[name] = { a = a, b = b, x = ix, y = iy, z = iz, o = -rot(ix, iy, iz, POSE[a]) }
	end
	add_rest("torso", PELVIS, CHEST)
	add_rest("head", CHEST, HEAD_J)
	add_rest("upper_l", SHOULDER_L, ELBOW_L)
	add_rest("upper_r", SHOULDER_R, ELBOW_R)
	add_rest("fore_l", ELBOW_L, HAND_L)
	add_rest("fore_r", ELBOW_R, HAND_R)
	local shoe_rest: any
	do
		local rest_up = POSE[KNEE_L] - POSE[FOOT_L]
		local x, y, z = joint_frame(vec(0, 0.08, 0), vec(0, 0.08, 0) + rest_up, X)
		local ix, iy, iz = vec(x.x, y.x, z.x), vec(x.y, y.y, z.y), vec(x.z, y.z, z.z)
		shoe_rest = { x = ix, y = iy, z = iz, o = -rot(ix, iy, iz, vec(0, 0.08, 0)) }
	end

	-- Paint the bike and dress the rider. `color` is sRGB 0..1.
	function self.dress(color: vector, style: number)
		if self.style == style and magnitude(self.color - color) < 0.004 then return end
		self.color, self.style = color, style
		-- Dyed cloth and paint reflect less than the bright colour on screen.
		color = vec(color.x ^ 1.4, color.y ^ 1.4, color.z ^ 1.4) * 0.85
		if human then humans.set(human, { shirt = color }) end
		local lp = builder
		lp.clear()
		local accent = ACCENTS[(style * 3 + 1) % #ACCENTS + 1]
		if magnitude(accent - color) < 0.35 then accent = vec(0.98, 0.97, 0.92) end
		local tone = SKINS[style % #SKINS + 1]
		local seat = vec(0, 0.7, -0.24)
		local bb = CRANK_AT
		local head_low = HEAD - vec(0, 0.13, -0.03)
		local paint = color
		local seg = round(12)
		-- Frame: a trail hardtail in hydroformed tubes that swell and bend.
		lp.finish(PAINT)
		lp.pipe(curve(bb, vec(0, bb.y + 0.06, bb.z + 0.24), head_low, 7), { 0.03, 0.031, 0.032, 0.032, 0.031, 0.029, 0.027, 0.026 }, seg, paint, 0.85) -- down tube
		lp.pipe(curve(seat - vec(0, 0.07, -0.01), vec(0, 0.6, 0.12), HEAD - vec(0, 0.03, 0.0), 6), { 0.016, 0.017, 0.018, 0.02, 0.022, 0.024, 0.025 }, seg, paint, 1.1) -- top tube
		lp.pipe({ bb, seat - vec(0, 0.02, 0) }, { 0.021, 0.018 }, seg, paint) -- seat tube
		lp.pipe({ HEAD + vec(0, 0.02, -0.003), HEAD - vec(0, 0.055, -0.012), head_low - vec(0, 0.03, -0.004) }, { 0.027, 0.023, 0.028 }, seg, paint) -- head tube
		for side = -1, 1, 2 do
			local drop = REAR_AXLE + vec(side * 0.062, 0, 0)
			lp.pipe(curve(bb + vec(side * 0.02, 0, 0), bb + vec(side * 0.07, 0.0, -0.12), drop, 5), 0.0105, round(8), paint) -- chain stays
			lp.pipe(curve(seat - vec(side * -0.012, 0.09, 0), seat - vec(side * -0.06, 0.16, 0.12), drop, 5), 0.0085, round(8), paint) -- seat stays
			lp.pipe({ drop - X * 0.006, drop + X * 0.006 }, 0.02, round(10), paint)
			-- A stripe in the second colour along the down tube.
			local stripe = curve(bb + vec(side * 0.028, 0.0, 0.02), vec(side * 0.029, bb.y + 0.065, bb.z + 0.24), head_low + vec(side * 0.024, -0.005, -0.02), 6)
			lp.pipe(stripe, { 0.001, 0.009, 0.01, 0.01, 0.009, 0.007, 0.001 }, 5, accent, 0.4)
		end
		commit("frame")
		-- Worn by the Warp Human.
		helmet(lp, color, accent)
		commit("helmet")
		pack(lp, color)
		commit("pack")
		-- Tee: one smooth torso from the waist up through sloping shoulders.
		local shoulder = vec(0, 1.3, 0.06)
		torso(lp, HIP + vec(0, -0.04, 0), shoulder + vec(0, 0.02, 0), color)
		lp.beam(shoulder, shoulder + vec(0, 0.1, 0.04), 0.08, tone)
		commit("torso")
		-- Head: a face under the lid, hair at the back and sides.
		lp.blob(HEAD_AT, vec(0.105, 0.125, 0.115), tone, nil, 4, 8, 0.0)
		for side = -1, 1, 2 do
			lp.box(HEAD_AT + vec(side * 0.042, 0.01, 0.108), vec(0.022, 0.03, 0.012), vec(0.08, 0.07, 0.07))
		end
		lp.dome(HEAD_AT + vec(0, -0.02, -0.015), vec(0.112, 0.12, 0.118), HAIRS[(style + 1) % 4 + 1], 2, 8)
		if style % 2 == 0 then
			-- Open-face lid with a short peak, the 90s BMX staple.
			lp.dome(HEAD_AT + vec(0, 0.01, -0.01), vec(0.135, 0.15, 0.145), darkened(color, 0.25), 3, 10)
			local px, py, pz = euler(0.3, 0, 0)
			lp.box(HEAD_AT + vec(0, 0.07, 0.13), vec(0.16, 0.018, 0.07), darkened(color, 0.45), px, py, pz)
			lp.box(HEAD_AT + vec(0, 0.158, -0.02), vec(0.04, 0.012, 0.12), accent)
		else
			-- Cap on backwards.
			lp.dome(HEAD_AT + vec(0, 0.03, 0), vec(0.12, 0.1, 0.125), accent, 3, 10)
			local px, py, pz = euler(-0.15, 0, 0)
			lp.box(HEAD_AT + vec(0, 0.04, -0.16), vec(0.14, 0.015, 0.1), darkened(accent, 0.3), px, py, pz)
		end
		commit("head")
		-- Shoulder, short sleeve, then bare arm out to the grips.
		for _, left in { true, false } do
			local top = POSE[if left then SHOULDER_L else SHOULDER_R]
			local elbow = POSE[if left then ELBOW_L else ELBOW_R]
			local hand = POSE[if left then HAND_L else HAND_R]
			local mid = top + (elbow - top) * 0.4
			lp.beam(top, mid, 0.105, color)
			lp.beam(mid, elbow, 0.08, tone)
			commit(if left then "upper_l" else "upper_r")
			lp.beam(elbow, hand, 0.07, tone)
			lp.box(hand, vec(0.09, 0.08, 0.09), DARK)
			commit(if left then "fore_l" else "fore_r")
		end
		-- Legs are unit-length beams stretched in place; shoes ride the pedals.
		local trousers = TROUSERS[floor(style / 2) % #TROUSERS + 1]
		for _, side in { "l", "r" } do
			lp.beam(ZERO, vec(0, 0, -1), 0.15, trousers)
			commit("thigh_" .. side)
			lp.beam(ZERO, vec(0, 0, -1), 0.13, trousers)
			commit("shin_" .. side)
			lp.box(vec(0, -0.01, 0.04), vec(0.12, 0.09, 0.25), accent)
			lp.box(vec(0, -0.05, 0.04), vec(0.13, 0.03, 0.26), vec(0.92, 0.9, 0.85))
			commit("shoe_" .. side)
		end
	end

	-- ── Pose ────────────────────────────────────────────────────────────────

	-- The rider's body moves on its own over the bike: pitch and roll have
	-- their own inertia, and the legs are a spring that soaks up the bumps.
	local pitch, pitch_v, roll, roll_v = 0.0, 0.0, 0.0, 0.0
	local squat, squat_v = 0.0, 0.0 -- Hips below the ready stance (negative = lower).
	local shift, shift_v = 0.0, 0.0 -- Weight fore (+) or aft (-) over the bike.
	local reach = 0.0 -- Extra forward lean to keep the hands on the bars, radians.
	local last_y, last_vy, last_v = huge, 0.0, 0.0
	local crank = 0.0
	local front_rate, rear_rate, front_angle, rear_angle = 0.0, 0.0, 0.0, 0.0
	local wheels_ready = false
	local was_crashed = false
	local crash_yaw = 0.0
	local kx, ky, kz = X, Y, Z -- The tumbling bike's own rotation.
	local splats_seen = 0
	local visible = false
	-- The rider's frame over the bike (in the bike's space): rotation and origin.
	local rx, ry, rz, ro = X, Y, Z, ZERO
	-- What the bike shows: each wheel's own height, so it sits on the slope
	-- under it. The physics rides one point between them.
	local HALF = WHEELBASE * 0.5 * LOOK
	local wheel_y, wheel_v = { 0.0, 0.0 }, { 0.0, 0.0 }
	local wheels_known = false
	local tilt, tilt_side, sit_y = 0.0, 0.0, 0.0 -- Pitch, roll with the side slope, height of the bike.
	self.going = vec(0, 0, 1) -- The way the wheels point, level.
	self.wet = { false, false } -- Per wheel, the point on the water it cuts.
	self.splat = nil -- Set by the game: function(s, y, d, size).
	self.head_at = ZERO -- World position above the head, for the name tag.

	local function show(on: boolean)
		if on == visible then return end
		visible = on
		for name, id in ids do
			world.set(id, { visible = on and (human == nil or BIKE_PARTS[name] == true or MODELS[name] ~= nil) })
		end
		if human then humans.set(human, { visible = on }) end
	end

	function self.hide()
		show(false)
		self.shown = false
	end

	-- Forget the last ride: after a respawn or on a new mountain.
	function self.reset()
		pitch, pitch_v, roll, roll_v, squat, squat_v, shift, shift_v, reach = 0, 0, 0, 0, 0, 0, 0, 0, 0
		last_y, last_vy, last_v = huge, 0, 0
		wheels_ready, wheels_known = false, false
		was_crashed = false
		rx, ry, rz, ro = X, Y, Z, ZERO
	end

	-- Wheel rotation is only for show: pedalling in the air spins the rear
	-- wheel and nothing else. Free wheels keep their take-off spin.
	local function drivetrain(b: any, dt: number)
		local rolling = b.v / (WHEEL * LOOK)
		if b.grounded or not wheels_ready then
			front_rate, rear_rate = rolling, rolling
			wheels_ready = true
		else
			front_rate *= exp(-0.18 * dt)
			rear_rate *= exp(-0.18 * dt)
		end
		if b.brake_locked then
			front_rate, rear_rate = 0.0, 0.0
		end
		if b.pedaling > 0.1 and not b.crashed and not b.brake_locked then
			local cadence = max(rear_rate / DRIVE_RATIO, 7.0)
			if not b.grounded then rear_rate = move_toward(rear_rate, cadence * DRIVE_RATIO, 60.0 * dt) end
			crank += cadence * dt
		else
			local level = floor((crank - pi * 0.5) / pi + 0.5) * pi + pi * 0.5
			crank = move_toward(crank, level, 4.0 * dt)
		end
		front_angle = (front_angle + front_rate * dt) % TAU
		rear_angle = (rear_angle + rear_rate * dt) % TAU
		crank %= TAU * 100.0
	end

	-- Where a grip is, in the rider's own frame.
	local function grip_at(side: number, sx: vector, sy: vector, sz: vector): vector
		local g = HEAD + rot(sx, sy, sz, vec(GRIP.x * side, GRIP.y, GRIP.z)) - ro
		return vec(dot(rx, g), dot(ry, g), dot(rz, g))
	end

	-- Body over bike. The bike follows every bump and slope; the rider's
	-- mass doesn't. Knees and elbows make up the difference.
	local function ride_body(b: any, y: number, dt: number, sx: vector, sy: vector, sz: vector)
		dt = max(dt, 1 / 240)
		local vy = if last_y == huge then 0.0 else (y - last_y) / dt
		local ay = if last_y == huge then 0.0 else clamp((vy - last_vy) / dt, -60.0, 60.0)
		local along = clamp((b.v - last_v) / dt, -30.0, 30.0)
		last_y, last_vy, last_v = y, vy, b.v
		-- Pitch: mostly level, leaning a little with the slope.
		local want_pitch = if b.grounded then tilt * 0.45 else tilt * 0.6
		pitch_v += (70.0 * (want_pitch - pitch) - 13.0 * pitch_v) * dt
		pitch += pitch_v * dt
		-- Roll: the bike leans more than the body in a turn.
		roll_v += (70.0 * ((b.lean + tilt_side) * 0.5 - roll) - 13.0 * roll_v) * dt
		roll += roll_v * dt
		-- Legs: the bike's vertical acceleration pushes the body down into them.
		local stance = -0.04 - 0.08 * clamp(abs(tilt), 0.0, 1.0)
		local jolt = if b.grounded then -ay / SCALE * 0.012 else 0.0
		if b.landed then squat_v -= clamp(0.5 + b.severity * 1.2, 0.0, 1.8) end
		squat_v += (150.0 * (stance - squat) - 14.0 * squat_v + jolt * 60.0) * dt
		squat = clamp(squat + squat_v * dt, -0.24, 0.06)
		-- Weight back down steep pitches, forward when the bike slows.
		local want_shift = clamp(tilt * 0.22 - along * 0.006, -0.16, 0.1)
		shift_v += (90.0 * (want_shift - shift) - 15.0 * shift_v) * dt
		shift += shift_v * dt
		-- The body turns about the pedals, where it stands on the bike.
		rx, ry, rz = euler(tilt - pitch + reach, 0.0, roll - (b.lean + tilt_side))
		ro = CRANK_AT + vec(0.0, squat, shift) - rot(rx, ry, rz, CRANK_AT)
		-- Bars out of reach (bike pitched far forward): lean a little further
		-- over them, easing in and out. Never so far the belly meets the bars.
		local worst = -huge
		for side = -1, 1, 2 do
			local sh, el, ha = POSE[if side > 0 then SHOULDER_L else SHOULDER_R], POSE[if side > 0 then ELBOW_L else ELBOW_R], POSE[if side > 0 then HAND_L else HAND_R]
			local arm = (magnitude(el - sh) + magnitude(ha - el)) * 0.94
			worst = max(worst, magnitude(grip_at(side, sx, sy, sz) - sh) - arm)
		end
		-- In proportion, so it settles instead of rocking back and forth.
		reach = clamp(reach + clamp(worst * 10.0, -1.0, 1.0) * dt, 0.0, 0.35)
		local belly = rot(rx, ry, rz, BELLY) + ro
		local crowding = belly.z - (HEAD.z + GRIP.z - 0.12)
		if crowding > 0.0 then
			reach = max(0.0, reach - min(crowding * 3.0, 2.0 * dt))
			shift -= min(crowding, 3.0 * dt)
			shift_v = min(shift_v, 0.0)
		end
	end

	-- Turn a body so its up axis lies flat, along whichever way it is falling.
	local function lie_down(rate: number)
		local u = normalize(ky)
		local flat = vec(u.x, 0.0, u.z)
		if magnitude(flat) < 0.05 then flat = vec(kz.x, 0, kz.z) end
		if magnitude(flat) < 0.001 then return end
		flat = normalize(flat)
		local axis = cross(u, flat)
		local len = magnitude(axis)
		if len < 1e-5 then return end
		local angle = atan2(len, dot(u, flat)) * min(1.0, rate)
		local ax, ay, az = about(axis / len, angle)
		kx, ky, kz = orthonormal(mul(ax, ay, az, kx, ky, kz))
	end

	-- The tumbling bike is one ball to the physics, but its wheels and bars
	-- reach well beyond it: these points must stay above the ground.
	local EXTENTS = {
		vec(0, 0, WHEELBASE * 0.5), vec(0, 0, -WHEELBASE * 0.5),
		vec(0, WHEEL * 2.0, WHEELBASE * 0.5), vec(0, WHEEL * 2.0, -WHEELBASE * 0.5),
		vec(0, WHEEL, WHEELBASE * 0.5 + WHEEL), vec(0, WHEEL, -WHEELBASE * 0.5 - WHEEL),
		vec(0.34, 0.96, 0.3), vec(-0.34, 0.96, 0.3), vec(0, 0.66, -0.2),
		vec(0.2, WHEEL, WHEELBASE * 0.5), vec(-0.2, WHEEL, -WHEELBASE * 0.5),
	}

	local SIZE = vec(SCALE, SCALE, SCALE)

	-- Pose the Warp Human: its feet at `root` facing `yaw`, the ends of its
	-- body at these world points.
	local RIDE: any = { pelvis = ZERO, chest = ZERO, hand_l = ZERO, hand_r = ZERO, foot_l = ZERO, foot_r = ZERO }
	local HUMAN_SET: any = { pos = ZERO, yaw = 0.0, ride = RIDE }
	local function place_human(root: vector, yaw: number, pelvis: vector, chest: vector, hl: vector, hr: vector, fl: vector, fr: vector, thrown: boolean)
		if not human then return end
		local cy, sy = cos(yaw), sin(yaw)
		local function lo(v: vector): vector
			local d = v - root
			return vec(d.x * cy - d.z * sy, d.y, d.x * sy + d.z * cy)
		end
		RIDE.pelvis, RIDE.chest, RIDE.hand_l, RIDE.hand_r, RIDE.foot_l, RIDE.foot_r = lo(pelvis), lo(chest), lo(hl), lo(hr), lo(fl), lo(fr)
		RIDE.loose = thrown
		HUMAN_SET.pos, HUMAN_SET.yaw = root, yaw
		humans.set(human, HUMAN_SET)
		-- The helmet sits on the head as it is posed now: level with the
		-- eyes, which look down the trail, or along the neck when thrown off.
		local head, neck = humans.joint(human, "head"), humans.joint(human, "neck")
		if head and neck then
			local spine = normalize(head - neck)
			local ahead = vec(sin(yaw), 0, cos(yaw))
			local up = if thrown then spine else normalize(Y * 0.9 + ahead * 0.22 + spine * 0.15)
			local x = normalize(cross(up, ahead))
			local z = cross(x, up)
			put(ids.helmet, head + up * 0.02 + z * 0.012, to_euler(x, up, z))
		end
		-- The pack lies along the back, from the hips to between the shoulders.
		local chest_at, hips_at = humans.joint(human, "chest"), humans.joint(human, "hips")
		if chest_at and hips_at and neck then
			local up = normalize(neck - hips_at)
			local x = normalize(cross(up, vec(sin(yaw), 0, cos(yaw))))
			local back = cross(up, x)
			put(ids.pack, chest_at - up * 0.07 + back * 0.085, to_euler(-x, up, back))
		end
	end

	-- Stand the bike on the ground: a wheel is held up by the ground under it
	-- and otherwise falls like anything else, so it tips over a ledge instead
	-- of snapping down it. In the air both ease to the line the physics flies.
	local function stand(b: any, c: any, sit: vector, yaw: number, dt: number)
		dt = max(dt, 1 / 240)
		local fx, fz = c.forward(b.s)
		local gx, gz = c.right(b.s)
		local hx, hz = sin(yaw), cos(yaw)
		local scale = Bike.path_scale(c, b.s, b.d)
		local rocks = Bike.rocks_by(c, b.s, b.d)
		-- Rocks lift the whole bike the way the physics has it.
		local lift = if #rocks > 0 then Bike.riding_height(b, c, b.s, b.d, rocks) - c.height(b.s, b.d) else 0.0
		local function ground_at(ox: number, oz: number): number
			return c.height(b.s + (ox * fx + oz * fz) * scale, b.d + ox * gx + oz * gz) + lift
		end
		local reach = HALF * cos(tilt)
		self.going = vec(hx, 0, hz)
		for w = 1, 2 do
			local k = if w == 1 then reach else -reach
			local line = b.y + (if w == 1 then HALF else -HALF) * sin(b.pitch)
			local ground = ground_at(hx * k, hz * k)
			local y = line
			if wheels_known then
				if b.grounded then
					y = wheel_y[w] + (wheel_v[w] - Bike.G * dt) * dt
				else
					local flown = wheel_y[w] + b.vy * dt
					y = line + (flown - line) * exp(-9.0 * dt)
				end
			end
			y = max(y, ground)
			wheel_v[w] = if wheels_known then clamp((y - wheel_y[w]) / dt, -40.0, 40.0) else 0.0
			wheel_y[w] = y
			-- Where this wheel cuts the water, for wakes and spray.
			local top = c.water_top(b.s + (hx * k * fx + hz * k * fz) * scale, b.d + hx * k * gx + hz * k * gz)
			self.wet[w] = if top and top > y + 0.03 then vec(sit.x + hx * k, top, sit.z + hz * k) else false
		end
		tilt = asin(clamp((wheel_y[1] - wheel_y[2]) / (2.0 * HALF), -1.0, 1.0))
		sit_y = (wheel_y[1] + wheel_y[2]) * 0.5
		-- Across: the bike gives in part to a side slope, the rider balancing
		-- the rest. (cos, -sin) is the bike's left.
		local side = 0.0
		if b.grounded then
			side = atan2(ground_at(hz * 0.3, -hx * 0.3) - ground_at(-hz * 0.3, hx * 0.3), 0.6) * 0.45
		end
		tilt_side = if wheels_known then tilt_side + (side - tilt_side) * (1.0 - exp(-12.0 * dt)) else side
		wheels_known = true
	end

	function self.pose(b: any, c: any, dt: number)
		self.shown = true
		local px, py, pz = c.world(b.s, b.d, b.y)
		-- Our track frame has +d on the right, so heading turns the other way.
		local yaw = c.heading(b.s) - b.psi - b.yaw
		local crashing = b.crashed and b.rider_body ~= nil
		-- Bars turn about the head tube, which leans back like a real one.
		local sx, sy, sz = about(FORK_AXIS, b.steer_angle)
		drivetrain(b, dt)
		if not b.crashed then
			stand(b, c, vec(px, py, pz), yaw, dt)
			py = sit_y
			ride_body(b, py, dt, sx, sy, sz)
		else
			wheels_known = false
			self.wet[1], self.wet[2] = false, false
		end

		-- The bike's rotation in the world, and where its ground point is.
		local bx, by, bz
		if crashing then
			local rag, bb = b.rider_body, b.bike_body
			if not was_crashed then
				crash_yaw = yaw
				kx, ky, kz = euler(-tilt, 0, b.lean + tilt_side)
				splats_seen = 0
			end
			local spin = bb.spin * dt
			local ex, ey, ez = euler(spin.x, spin.y, spin.z)
			kx, ky, kz = orthonormal(mul(kx, ky, kz, ex, ey, ez))
			if bb.grounded then lie_down(dt * 6.0) end
			local yx, yy, yz = euler(0, crash_yaw, 0)
			bx, by, bz = mul(yx, yy, yz, kx, ky, kz)
			-- Lift the bike so no part of it ends up under the ground.
			local fx, fz = c.forward(b.s)
			local gx, gz = c.right(b.s)
			local lift = 0.0
			for _, q in EXTENTS do
				local off = rot(bx, by, bz, q) * LOOK
				local ground = c.height(b.s + off.x * fx + off.z * fz, b.d + off.x * gx + off.z * gz)
				lift = max(lift, ground + 0.03 - (py + off.y))
			end
			py += lift
		else
			local yx, yy, yz = euler(0, yaw, 0)
			local ex, ey, ez = euler(-tilt, 0, b.lean + tilt_side)
			bx, by, bz = mul(yx, yy, yz, ex, ey, ez)
		end
		local origin = vec(px, py, pz)
		local function W(q: vector): vector
			return origin + rot(bx, by, bz, q) * LOOK
		end

		-- Bike.
		put(ids.frame, origin, to_euler(bx, by, bz))
		put(ids.parts, origin, to_euler(bx, by, bz))
		local wx, wy, wz = mul(bx, by, bz, sx, sy, sz)
		put(ids.steering, W(HEAD), to_euler(wx, wy, wz))
		local tx, ty, tz = euler(front_angle, 0, 0)
		local ax, ay, az = mul(wx, wy, wz, tx, ty, tz)
		put(ids.front, W(HEAD + rot(sx, sy, sz, FRONT_AXLE - HEAD)), to_euler(ax, ay, az))
		tx, ty, tz = euler(rear_angle, 0, 0)
		ax, ay, az = mul(bx, by, bz, tx, ty, tz)
		put(ids.rear, W(REAR_AXLE), to_euler(ax, ay, az))
		tx, ty, tz = euler(crank, 0, 0)
		ax, ay, az = mul(bx, by, bz, tx, ty, tz)
		put(ids.cranks, W(CRANK_AT), to_euler(ax, ay, az))
		local level = to_euler(bx, by, bz)
		local cy, cz = cos(crank) * CRANK_R, sin(crank) * CRANK_R
		put(ids.pedal_l, W(CRANK_AT + vec(0.13, cy, cz)), level)
		put(ids.pedal_r, W(CRANK_AT + vec(-0.13, -cy, -cz)), level)

		if crashing then
			-- The rider is a ragdoll: every piece follows its two joints.
			local rag = b.rider_body
			local w = table.create(Bike.NPTS)
			for i, q in rag.pts do
				local x, y, z = c.world(rag.os + q.x, rag.od + q.z, rag.oy + q.y)
				w[i] = vec(x, y, z)
			end
			local side = w[SHOULDER_L] - w[SHOULDER_R]
			if human then
				-- The ragdoll is as large as the physics rider: shrink it to
				-- the drawn size about the hips.
				local k = LOOK / SCALE
				local o = w[PELVIS]
				local function sh(q: vector): vector
					return o + (q - o) * k
				end
				local fwd = cross(Y, side)
				local hyaw = if magnitude(fwd) > 0.01 then atan2(-fwd.x, -fwd.z) else crash_yaw
				place_human(o - vec(0, 0.9 * LOOK, 0), hyaw, o, sh(w[CHEST]), sh(w[HAND_L]), sh(w[HAND_R]), sh(w[FOOT_L]), sh(w[FOOT_R]), true)
			end
			for name, r in rest do
				local jx, jy, jz = joint_frame(w[r.a], w[r.b], side)
				local ox, oy, oz = mul(jx, jy, jz, r.x, r.y, r.z)
				put(ids[name], w[r.a] + rot(jx, jy, jz, r.o) * SCALE, to_euler(ox, oy, oz))
			end
			for leg = 1, 2 do
				local left = leg == 1
				local hip, knee, ankle = w[if left then HIP_L else HIP_R], w[if left then KNEE_L else KNEE_R], w[if left then FOOT_L else FOOT_R]
				local n = if left then "l" else "r"
				for k = 1, 2 do
					local from, to = if k == 1 then hip else knee, if k == 1 then knee else ankle
					local dir = to - from
					local len = max(magnitude(dir), 0.01)
					local lx, ly, lz = looking(dir, if abs(dir.y / len) < 0.9 then Y else X)
					put(ids[if k == 1 then THIGH_ID[n] else SHIN_ID[n]], from, to_euler(lx, ly, lz), vec(SCALE, SCALE, len))
				end
				local jx, jy, jz = joint_frame(ankle, knee, side)
				local ox, oy, oz = mul(jx, jy, jz, shoe_rest.x, shoe_rest.y, shoe_rest.z)
				put(ids[SHOE_ID[n]], ankle + rot(jx, jy, jz, shoe_rest.o) * SCALE, to_euler(ox, oy, oz))
			end
			self.head_at = w[HEAD_J] + vec(0, 0.8, 0)
			-- A little blood where you hit the ground hard.
			while splats_seen < #rag.splats do
				splats_seen += 1
				local sp = rag.splats[splats_seen]
				if self.splat then self.splat(sp.s, sp.y, sp.d, sp.size) end
			end
		else
			if was_crashed then
				pitch, pitch_v, squat, squat_v = tilt, 0.0, -0.2, 0.0
				rx, ry, rz = euler(tilt - pitch + reach, 0.0, roll - b.lean - tilt_side)
				ro = CRANK_AT + vec(0.0, squat, shift) - rot(rx, ry, rz, CRANK_AT)
			end
			-- The rider's rotation in the world.
			local qx, qy, qz = mul(bx, by, bz, rx, ry, rz)
			local qrot = to_euler(qx, qy, qz)
			local function R(q: vector): vector
				return W(ro + rot(rx, ry, rz, q))
			end
			local at = R(ZERO)
			put(ids.torso, at, qrot)
			put(ids.head, at, qrot)
			self.head_at = R(HEAD_AT) + vec(0, 0.9, 0)
			if human then
				local function pedal_at(side: number): vector
					local a = crank + (if side > 0 then 0.0 else pi)
					return W(CRANK_AT + vec(side * 0.13, cos(a) * CRANK_R + 0.07, sin(a) * CRANK_R - 0.02))
				end
				local function grip_w(side: number): vector
					return W(HEAD + rot(sx, sy, sz, vec(side * 0.3, GRIP.y, GRIP.z + 0.038)))
				end
				place_human(origin, yaw, R(POSE[PELVIS]), R(POSE[CHEST]), grip_w(1), grip_w(-1), pedal_at(1), pedal_at(-1), false)
			end
			-- Hands on the grips: two-bone IK from each shoulder, elbows out
			-- and back.
			for side = -1, 1, 2 do
				local left = side > 0
				local sh, el, ha = POSE[if left then SHOULDER_L else SHOULDER_R], POSE[if left then ELBOW_L else ELBOW_R], POSE[if left then HAND_L else HAND_R]
				local l1, l2 = magnitude(el - sh), magnitude(ha - el)
				local to = grip_at(side, sx, sy, sz) - sh
				local dist = clamp(magnitude(to), 0.05, l1 + l2 - 0.005)
				local dir = normalize(to)
				local along = (l1 * l1 - l2 * l2 + dist * dist) / (2.0 * dist)
				local rise = sqrt(max(0.0, l1 * l1 - along * along))
				local pole = normalize(vec(side, 0.35, -0.5))
				local bend = normalize(pole - dir * dot(pole, dir))
				local elbow = sh + dir * along + bend * rise
				local hand = sh + dir * dist
				for k = 1, 2 do
					local name = if k == 1 then (if left then "upper_l" else "upper_r") else (if left then "fore_l" else "fore_r")
					local from, to2 = if k == 1 then sh else elbow, if k == 1 then elbow else hand
					local r = rest[name]
					local jx, jy, jz = joint_frame(from, to2, side_rest)
					-- joint frame * rest, in the rider's frame.
					local ox, oy, oz = mul(jx, jy, jz, r.x, r.y, r.z)
					local o = from + rot(jx, jy, jz, r.o)
					local gx, gy, gz = mul(qx, qy, qz, ox, oy, oz)
					put(ids[name], R(o), to_euler(gx, gy, gz))
				end
			end
			-- Feet on the pedals, knees found by two-bone IK, bent forward
			-- and a little out.
			for side = -1, 1, 2 do
				local n = if side > 0 then "l" else "r"
				local a = crank + (if side > 0 then 0.0 else pi)
				-- The pedal sits on the bike; the hips ride on the body.
				local pedal = CRANK_AT + vec(side * 0.13, cos(a) * CRANK_R, sin(a) * CRANK_R) - ro
				local foot = vec(dot(rx, pedal), dot(ry, pedal), dot(rz, pedal))
				local hip = HIP + vec(side * 0.1, 0, 0)
				local to_foot = foot - hip
				local dist = clamp(magnitude(to_foot), 0.1, THIGH + SHIN - 0.01)
				local dir = normalize(to_foot)
				local along = (THIGH * THIGH - SHIN * SHIN + dist * dist) / (2.0 * dist)
				local rise = sqrt(max(0.0, THIGH * THIGH - along * along))
				local bend = normalize(vec(0, -dir.z, dir.y))
				if bend.z < 0.0 then bend = -bend end
				local knee = hip + dir * along + bend * rise + vec(side * 0.06, 0, 0)
				for k = 1, 2 do
					local from, to2 = if k == 1 then hip else knee, if k == 1 then knee else foot + vec(0, 0.08, 0)
					local d = to2 - from
					local len = max(magnitude(d), 0.01)
					local lx, ly, lz = looking(d, if abs(d.x / len) < 0.9 then X else Y)
					local gx, gy, gz = mul(qx, qy, qz, lx, ly, lz)
					put(ids[if k == 1 then THIGH_ID[n] else SHIN_ID[n]], R(from), to_euler(gx, gy, gz), vec(SCALE, SCALE, SCALE * len))
				end
				put(ids[SHOE_ID[n]], R(foot), qrot)
			end
		end
		was_crashed = crashing
		show(b.invulnerable <= 0.0 or b.crashed or floor(b.invulnerable * 10.0) % 2 == 0)
	end

	return self
end

return { new = new, SCALE = SCALE, WHEEL = WHEEL }
