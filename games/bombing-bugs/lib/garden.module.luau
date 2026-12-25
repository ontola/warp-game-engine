--!strict
-- The garden, after the Godot game's garden.gd: a sand pit inside an eroded
-- bank, a meadow of tall clay grass, clovers, daisies, mushrooms and a snail
-- that set the tiny scale, rocks and sand mounds on the cells, bombs with
-- burning fuses, bobbing power-ups and scorch marks.
--
-- Nothing is made during play (a new mesh would rebuild the renderer).
-- Everything is a pool made in `new`: two scenery sets (one shows while the
-- next round's garden is built into the other, a little each tick), one
-- mesh per rock, mound and pickup slot, and bomb rigs.
local Clay = require("lib/clay")
local Rig = require("lib/rig")
local Rng = require("lib/rng")
local Icons = require("lib/icons")

local floor, sin, cos, sqrt, abs, pi, max, min, tan, rad, atan2, exp = math.floor, math.sin, math.cos, math.sqrt, math.abs, math.pi, math.max, math.min, math.tan, math.rad, math.atan2, math.exp
local clamp = math.clamp
local vec = vector.create
local normalize, magnitude, dot, cross = vector.normalize, vector.magnitude, vector.dot, vector.cross
local hex, mix, pack = Clay.hex, Clay.mix, Clay.pack
local TAU = pi * 2
local ZERO, ONE, UP = vec(0, 0, 0), vec(1, 1, 1), vec(0, 1, 0)

local M = {}

-- Straight-on view tilted down CAM_PITCH degrees: not top-down, so the garden
-- reads as a little diorama. Joep found any CAM_YAW turn unnatural; keep it 0.
M.CAM_PITCH = 54.0
M.CAM_YAW = 0.0
M.SUN_ANGLES = vec(-52, -32, 0)
local CAM_PITCH = M.CAM_PITCH

M.POWER_COLORS = {
	capacity = hex("438c78"), range = hex("d1a34d"), speed = hex("5d9db8"), kick = hex("c4704c"), ghost = hex("9a86c9"), mega = hex("c8382c"),
	remote = hex("c95454"), pierce = hex("a46aae"), square = hex("d19a3e"), line = hex("5f9e62"), skull = hex("4f4066"),
}

-- Meadow moods: each round draws one and jitters it, so no two gardens look alike.
local MOODS = {
	{ soil = hex("5c4a30"), moss = hex("4f7d2c"), base = hex("1f5a1c"), tip = hex("9fd63c"), flowers = { hex("fffaf0"), hex("ffe05a") } }, -- spring
	{ soil = hex("6b5230"), moss = hex("6f8430"), base = hex("3c5f1a"), tip = hex("d3d24a"), flowers = { hex("fffaf0"), hex("ff9457") } }, -- late summer
	{ soil = hex("4d3d2a"), moss = hex("3f7a3a"), base = hex("17513a"), tip = hex("7fd36a"), flowers = { hex("ffb3d2"), hex("ffffff") } }, -- after rain
	{ soil = hex("66502f"), moss = hex("5f8a30"), base = hex("2b5f1c"), tip = hex("bfdc4e"), flowers = { hex("c794f2"), hex("fff6dc") } }, -- high meadow
}

-- Sizes of the pools (the largest garden is 15 x 13).
local SET_GROUND = 9000
local SET_FLORA = 9000
local BLADES = 7000
local FLOWERS = 22
local FLOWER_TRIS = 480
-- Together these fill the world's geometry budget (116 mounds did not fit). Of
-- 250 large gardens the fullest had 48 rocks, and 77 mounds at 55% sand, 97 at 75%.
local MOUNDS = 90
local ROCKS = 50
local BANK_TRIS, WATER_TRIS = 2400, 1600
local PICKUPS = 24
local PICKUP_TRIS = 1200
-- Share of a full explosion's smoke for the centre of a bomb's cross (the arms get
-- none): these are tiny arcade blasts, the full plume covered whole rows.
local SMOKE = 0.3
-- How hot the fire burns (1 is white hot).
local HEAT = 0.5
local BOMBS = 26
local SCORCHES = 40
local FUSE_LENGTH = 0.242
-- Grain past 1 marks loose sand: surface.wgsl adds ripples and damp patches.
local SAND_GRAIN = 1.14
local SCENERY_RADIUS = 60.0
-- How the sun stands (towards the sun), from Godot's light rotation.
function M.sun_dir(): vector
	local a, b = rad(M.SUN_ANGLES.x), rad(M.SUN_ANGLES.y)
	-- Godot's light shines along its basis' -Z.
	local d = vec(0, sin(a), -cos(a))
	d = vec(d.z * sin(b), d.y, d.z * cos(b))
	return -d
end

-- ── Small value noise for the meadow's patches ─────────────────────────────

local function hash2(x: number, y: number): number
	local h = sin(x * 127.1 + y * 311.7) * 43758.5453
	return h - floor(h)
end
local function noise(x: number, y: number): number
	local ix, iy = floor(x), floor(y)
	local fx, fy = x - ix, y - iy
	fx = fx * fx * (3 - 2 * fx)
	fy = fy * fy * (3 - 2 * fy)
	local a, b = hash2(ix, iy), hash2(ix + 1, iy)
	local c, d = hash2(ix, iy + 1), hash2(ix + 1, iy + 1)
	return (a + (b - a) * fx) + ((c + (d - c) * fx) - (a + (b - a) * fx)) * fy
end
local function smoothstep(a: number, b: number, x: number): number
	local t = clamp((x - a) / (b - a), 0, 1)
	return t * t * (3 - 2 * t)
end

-- ── Bombs ──────────────────────────────────────────────────────────────────

local function new_bomb(): any
	local root = Rig.node(nil)
	local b: any = { root = root }
	b.body = Rig.ball(root, vec(0, 0.25, 0), vec(0.55, 0.51, 0.55), hex("49322d"))
	Rig.ball(root, vec(0, 0.46, 0), vec(0.34, 0.14, 0.34), hex("97623b"))
	-- The fuse burns down into the bomb; the spark rides its tip.
	local fuse = Rig.node(root, vec(0, 0.5, 0))
	fuse.rot = vec(0, 0, -atan2(0.10, 0.22))
	b.fuse = Rig.rod(fuse, ZERO, vec(0, FUSE_LENGTH, 0), 0.032, hex("d6b47b"))
	b.spark = Rig.ball(fuse, vec(0, FUSE_LENGTH, 0), ONE * 0.11, hex("ffbd41"), 2)
	-- Bomb kinds read at a glance: an antenna for remote, purple spikes for
	-- pierce, amber corners for square.
	b.remote = Rig.node(root)
	Rig.rod(b.remote, vec(-0.12, 0.45, 0), vec(-0.2, 0.82, 0), 0.022, hex("3b3b3b"))
	b.blink = Rig.ball(b.remote, vec(-0.2, 0.84, 0), ONE * 0.1, hex("ff3a2a"), 3)
	b.pierce = Rig.node(root)
	b.square = Rig.node(root)
	for i = 0, 3 do
		local a = i * TAU / 4 + pi / 4
		Rig.rod(b.pierce, vec(cos(a) * 0.22, 0.25, sin(a) * 0.22), vec(cos(a) * 0.4, 0.25, sin(a) * 0.4), 0.045, hex("b06ad0"))
		Rig.ball(b.square, vec(cos(a) * 0.42, 0.06, sin(a) * 0.42), vec(0.16, 0.08, 0.16), hex("ffb347"), 1.2)
	end
	return b
end

function M.new()
	local self: any = {
		size = vec(0, 0, 0), hx = 5.5, hz = 4.5, shake = 0.0, clock = 0.0,
		obstacles = {}, bombs = {}, pickups = {}, scorches = {}, timers = {},
	}

	-- ── Pools ─────────────────────────────────────────────────────────────
	local grass_index = table.create(BLADES * 24)
	for b = 0, BLADES - 1 do
		local base = b * 9
		for r = 0, 1 do
			local i0 = base + r * 3
			for k = 0, 1 do
				for _, v in { i0 + k, i0 + 3 + k, i0 + k + 1, i0 + k + 1, i0 + 3 + k, i0 + 4 + k } do table.insert(grass_index, v + 1) end
			end
		end
	end
	local function scenery_set(): any
		local set: any = { flowers = {} }
		set.ground = Clay.mesh(SET_GROUND, SCENERY_RADIUS)
		set.flora = Clay.mesh(SET_FLORA, SCENERY_RADIUS)
		local id, err = world.mesh({ { data = buffer.create(BLADES * 9 * 32), indices = grass_index, surface = Clay.SURFACE, roughness = 0.8 } },
			{ reshape = SCENERY_RADIUS, solid = false, visible = false })
		if not id then error(`grass: {err}`) end
		set.grass = id
		for i = 1, FLOWERS do
			set.flowers[i] = { id = Clay.mesh(FLOWER_TRIS, 4.0), used = false }
		end
		return set
	end
	self.sets = { scenery_set(), scenery_set() }
	self.shown = 0 -- which set is on screen (0 none)

	-- Rocks and mounds: one mesh each, shaped once; a round only places them.
	local lp = Clay.new(400)
	local function shaped(seed: number, sand: boolean): number
		lp.clear()
		lp.stone(ZERO, seed, sand)
		-- Sized to the shape: 146 of these share the world's geometry budget.
		local verts = lp.count()
		local id = Clay.mesh(verts // 3, 1.5)
		local exact = buffer.create(verts * 32)
		buffer.copy(exact, 0, lp.buf, 0, verts * 32)
		world.reshape(id, 1, exact)
		return id
	end
	self.mound_pool = {}
	for i = 1, MOUNDS do self.mound_pool[i] = shaped(i * 7919 + 37, true) end
	self.rock_pool = {}
	for i = 1, ROCKS do self.rock_pool[i] = shaped(i * 104729 + 11, false) end
	self.pickup_pool = {}
	for i = 1, PICKUPS do self.pickup_pool[i] = { id = Clay.mesh(PICKUP_TRIS, 1.0), kind = "" } end
	-- The ponds: a wet bank with lily pads in clay, and the water itself.
	self.bank_mesh = Clay.mesh(BANK_TRIS, SCENERY_RADIUS)
	do
		local id, err = world.mesh({ { data = buffer.create(WATER_TRIS * 96), color = "#2c7f8c", roughness = 0.07 } },
			{ reshape = SCENERY_RADIUS, solid = false, visible = false })
		if not id then error(`water: {err}`) end
		self.water_mesh = id
	end
	self.scorch_mesh = Clay.mesh(SCORCHES * 36, SCENERY_RADIUS)
	self.bomb_pool = {}
	for i = 1, BOMBS do self.bomb_pool[i] = new_bomb() end

	-- The snail spectator: its shell, body and stalked eyes.
	do
		local sn = Clay.new(1500)
		sn.ball(vec(0, 0.22, 0), vec(1.4, 0.4, 0.6), hex("cbac70"))
		sn.ball(vec(-0.2, 0.65, 0), vec(0.9, 0.95, 0.8), hex("9c653e"))
		for i = 0, 2 do sn.torus(vec(-0.2, 0.65, 0.4), 0.14 + i * 0.08, 0.17 + i * 0.08, hex("d4a16b"), vec(0, 0, 1)) end
		for _, s in { -1, 1 } do
			sn.rod(vec(0.4, 0.3, s * 0.16), vec(0.7, 0.75, s * 0.22), 0.035, hex("cbac70"))
			sn.ball(vec(0.7, 0.77, s * 0.22), vec(0.12, 0.12, 0.12), hex("382d30"))
		end
		sn.close()
		self.snail = Clay.mesh(1500, 2.0)
		world.reshape(self.snail, 1, sn.buf)
	end

	-- Builders the scenery job fills, then hands to world.reshape.
	local ground_b = Clay.new(SET_GROUND)
	local flora_b = Clay.new(SET_FLORA)
	local flower_b = Clay.new(FLOWER_TRIS)
	local grass_buf = buffer.create(BLADES * 9 * 32)

	-- ── Coordinates ───────────────────────────────────────────────────────
	function self.world(c: vector): vector
		return vec(c.x - (self.size.x - 1) * 0.5, 0, c.y - (self.size.y - 1) * 0.5)
	end

	-- ── The scenery job ───────────────────────────────────────────────────
	-- Building a garden takes a few hundred thousand buffer writes: it runs a
	-- slice each tick (`step`), into the set that is not on screen.
	local job: any = nil

	-- Approximate height of the bank and meadow at a point.
	local function meadow_height(p: vector, hx: number, hz: number): number
		local d = max(abs(p.x) - hx, abs(p.z) - hz)
		if d < 0.68 then return 0.53 end
		if d < 1.15 then return 0.53 + (0.49 - 0.53) * (d - 0.68) / 0.47 end
		return 0.49 + (0.43 - 0.49) * clamp((d - 1.15) / 14.85, 0, 1)
	end

	-- How tall something standing at `at` may be (leaning `lean` per unit of
	-- height) before its top, seen from the camera, overlaps the sand pit.
	local function cover_limit(at: vector, lean: vector, hx: number, hz: number): number
		local px, pz = 0 + lean.x, -1 / tan(rad(CAM_PITCH)) + lean.z
		local half = { hx + 0.62, hz + 0.62 }
		local t_in, t_out = -math.huge, math.huge
		for axis = 1, 2 do
			local o = if axis == 1 then at.x else at.z
			local d = if axis == 1 then px else pz
			if abs(d) < 0.0001 then
				if abs(o) >= half[axis] then return math.huge end
				continue
			end
			local t1, t2 = (-half[axis] - o) / d, (half[axis] - o) / d
			t_in = max(t_in, min(t1, t2))
			t_out = min(t_out, max(t1, t2))
		end
		if t_in >= t_out or t_out <= 0 then return math.huge end
		return max(t_in, 0.0) * 0.92
	end

	-- Is anything at ground point p with this height on screen? The camera
	-- frames the pit and a band round it (see main's frame_camera).
	local function on_screen(p: vector, height: number, view: any): boolean
		local s, c = sin(rad(CAM_PITCH)), cos(rad(CAM_PITCH))
		-- The camera is a narrow perspective one 60 m away, so what lies further
		-- back shows a little wider than the ortho half sizes say.
		local k = (60 + (view.tz - p.z) * c - p.y * s) / 60
		if abs(p.x) > (view.half_w + 0.6) * k then return false end
		local base = -(p.z - view.tz) * s + p.y * c
		local top = base + height * c
		return top > (-view.half_h - 0.3) * k and base < (view.half_h + 0.3) * k
	end

	local function build(set: any, w: number, h: number, seed: number, view: any, q: (() -> ()) -> ())
		-- The window may go fullscreen on a wider screen after the garden is
		-- built: plant out to 21:9 (a wider screen frames no more height), so
		-- grass always reaches the screen's sides.
		view = { half_w = max(view.half_w, view.half_h * 64 / 27), half_h = view.half_h, tz = view.tz }
		local hx, hz = (w - 2) * 0.5, (h - 2) * 0.5
		local rng = Rng.new(seed * 7919 + w * 31 + h)
		local base = MOODS[rng.int(1, #MOODS)]
		local mood: any = { flowers = base.flowers }
		for _, k in { "soil", "moss", "base", "tip" } do
			local hh, ss, vv = Clay.hsv(base[k])
			mood[k] = Clay.from_hsv(hh + rng.range(-0.025, 0.025), clamp(ss * rng.range(0.85, 1.1), 0, 1), clamp(vv * rng.range(0.92, 1.06), 0, 1))
		end
		set.mood = mood
		local off_x, off_z = rng.range(0, 100), rng.range(0, 100)
		local function meadow_color(x: number, z: number): vector
			local px, pz = x + off_x, z + off_z
			local patches = noise(px * 0.45, pz * 0.45) * 0.6 + noise(px * 1.3, pz * 1.3) * 0.3 + noise(px * 5, pz * 5) * 0.1
			return mix(mood.soil, mood.moss, smoothstep(0.22, 0.58, patches))
		end

		-- The pit and its bank: rings of a rounded rectangle.
		q(function()
		ground_b.clear()
		local profiles = { vec(hx + 0.03, -0.04, hz + 0.03), vec(hx + 0.13, 0.13, hz + 0.13), vec(hx + 0.27, 0.27, hz + 0.27), vec(hx + 0.38, 0.42, hz + 0.38), vec(hx + 0.62, 0.53, hz + 0.62), vec(hx + 1.15, 0.49, hz + 1.15) }
		local count = 112
		local rings: { { vector } } = {}
		for r, profile in profiles do
			local ring = {}
			for i = 0, count - 1 do
				local a = i * TAU / count
				local rough = sin(a * 19) * 0.025 + sin(a * 31 + 0.8) * 0.018
				local ca, sa = cos(a), sin(a)
				local x = (if ca < 0 then -1 else 1) * math.pow(abs(ca), 0.20) * (profile.x + rough)
				local z = (if sa < 0 then -1 else 1) * math.pow(abs(sa), 0.20) * (profile.z + rough)
				table.insert(ring, vec(x, profile.y + (if r > 1 then rough else 0), z))
			end
			table.insert(rings, ring)
		end
		local sand = hex("c09a68")
		-- The pit floor: a fan, sand coloured.
		do
			local k = pack(sand)
			local c = vec(0, -0.04, 0)
			for i = 1, count do
				local a, b = rings[1][i], rings[1][i % count + 1]
				ground_b.tri(c, b, a, UP, UP, UP, k, k, k, SAND_GRAIN)
			end
		end
		-- The bank: damp sand at the foot, bands of earth, then the meadow from
		-- the crest out.
		local BANK = { hex("a8804c"), hex("94683a"), hex("a97b45"), hex("7a5530") }
		local function bank_color(r: number, p: vector): vector
			local earth = BANK[r]
			if not earth then return meadow_color(p.x, p.z) end
			return earth * (0.92 + 0.16 * noise(p.x * 2.3 + off_x, p.z * 2.3 + off_z))
		end
		local colors: { { vector } } = {}
		for r = 1, #rings do
			colors[r] = {}
			for i = 1, count do colors[r][i] = bank_color(r, rings[r][i]) end
		end
		-- Normals from the ring grid.
		local normals: { { vector } } = {}
		for r = 1, #rings do
			normals[r] = {}
			for i = 1, count do
				local prev, nxt = rings[r][(i - 2) % count + 1], rings[r][i % count + 1]
				local inner, outer = rings[max(r - 1, 1)][i], rings[min(r + 1, #rings)][i]
				if r == 1 then inner = vec(0, -0.04, 0) end
				local n = cross(nxt - prev, outer - inner)
				if n.y < 0 then n = -n end
				normals[r][i] = normalize(n)
			end
		end
		for r = 1, #rings - 1 do
			for i = 1, count do
				local j = i % count + 1
				local a, b, c, d = rings[r][i], rings[r][j], rings[r + 1][i], rings[r + 1][j]
				local ka, kb, kc, kd = pack(colors[r][i]), pack(colors[r][j]), pack(colors[r + 1][i]), pack(colors[r + 1][j])
				local na, nb, nc, nd = normals[r][i], normals[r][j], normals[r + 1][i], normals[r + 1][j]
				ground_b.tri(a, c, b, na, nc, nb, ka, kc, kb, 0.14)
				ground_b.tri(b, c, d, nb, nc, nd, kb, kc, kd, 0.14)
			end
		end
		end)
		-- The meadow beyond the crest: a grid over what the camera sees.
		do -- the meadow grid, a few rows a slice
			local step = 0.42
			local x0, x1 = -(view.half_w + 5.0), view.half_w + 5.0
			local z0, z1 = -(hz + 13.0), hz + 4.0
			local nx, nz = math.ceil((x1 - x0) / step), math.ceil((z1 - z0) / step)
			local function at(i: number, j: number): vector
				local x, z = x0 + i * step, z0 + j * step
				local p = vec(x, 0, z)
				return vec(x, meadow_height(p, hx, hz) - 0.012, z)
			end
			local row: { vector } = {}
			for j0 = 0, nz - 1, 6 do q(function() for j = j0, min(j0 + 5, nz - 1) do
				for i = 0, nx - 1 do
					local a, b, c, d = at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)
					local mid = (a + d) * 0.5
					-- Only past the crest, and only what the camera can see.
					-- "Past" follows the crest's own rounded outline: a square test left
					-- holes to the void at the pit's corners.
					local function inside(p: vector): boolean
						return math.pow(abs(p.x) / (hx + 1.1), 10) + math.pow(abs(p.z) / (hz + 1.1), 10) < 1
					end
					if inside(a) and inside(b) and inside(c) and inside(d) then continue end
					if not on_screen(mid, 0.5, view) and not on_screen(a, 0.5, view) then continue end
					local ka, kb, kc, kd = pack(meadow_color(a.x, a.z)), pack(meadow_color(b.x, b.z)), pack(meadow_color(c.x, c.z)), pack(meadow_color(d.x, d.z))
					ground_b.tri(a, c, b, UP, UP, UP, ka, kc, kb, 0.14)
					ground_b.tri(b, c, d, UP, UP, UP, kb, kc, kd, 0.14)
				end
			end end) end
		end
		q(function()
			-- Under it all, a wide plain in the meadow's colour, so no corner of the
			-- screen ever shows the sky past the grid.
			local y = -0.6 -- below the pit floor, which it must never cover
			local col = pack(mix(mood.soil, mood.moss, 0.6))
			local a, b, c, d = vec(-40, y, -40), vec(40, y, -40), vec(-40, y, 40), vec(40, y, 40)
			ground_b.tri(a, c, b, UP, UP, UP, col, col, col, 0.14)
			ground_b.tri(b, c, d, UP, UP, UP, col, col, col, 0.14)
			if ground_b.dropped > 0 then print("garden: ground dropped " .. ground_b.dropped .. " triangles") end
			ground_b.close()
			world.reshape(set.ground, 1, ground_b.buf)
		end)

		-- Thousands of curved, folded blades in clumps, so soil shows between tufts.
		local blades = 0
		local function put(o: number, p: vector, n: vector, col: number)
			buffer.writef32(grass_buf, o, p.x)
			buffer.writef32(grass_buf, o + 4, p.y)
			buffer.writef32(grass_buf, o + 8, p.z)
			buffer.writef32(grass_buf, o + 12, n.x)
			buffer.writef32(grass_buf, o + 16, n.y)
			buffer.writef32(grass_buf, o + 20, n.z)
			buffer.writef32(grass_buf, o + 24, col)
			buffer.writef32(grass_buf, o + 28, 0.06)
		end
		local to_cam = vec(0, sin(rad(CAM_PITCH)), cos(rad(CAM_PITCH)))
		-- Out to every screen edge (a wide window sees further to the sides;
		-- the far edge is further back than the near one), skipping clumps
		-- the camera cannot see.
		local reach_x, reach_z = view.half_w * 1.35 + 2, hz + 12
		-- Denser than the Godot game (660): its lower camera saw the blades
		-- side on, which hid the soil between the tufts; ours looks down. The
		-- camera backs off for a bigger garden, so keep the tufts per screen
		-- (not per metre) the same: about 6,000 blades for every size, within
		-- the mesh's BLADES. 5.48 m is the half height a 15 x 13 garden frames.
		local per_screen = (5.48 / view.half_h) ^ 2
		local clumps = floor(650 * per_screen * (reach_x * reach_z) / (11.5 * 9.0))
		for c0 = 1, clumps, 40 do q(function() for c = c0, min(c0 + 39, clumps) do
			local center = vec(rng.range(-reach_x, reach_x), 0.47, rng.range(-reach_z, reach_z - 1.2))
			local radius = rng.range(0.25, 0.7)
			local lush = rng.range(0.65, 1.2)
			local n_blades = rng.int(7, 18)
			if abs(center.x) < hx + 0.45 and abs(center.z) < hz + 0.45 then continue end
			if not on_screen(center, 1.6, view) then continue end
			for _ = 1, n_blades do
				local ang = rng.float() * TAU
				local rr = sqrt(rng.float()) * radius
				local off = vec(cos(ang) * rr, 0, sin(ang) * rr)
				local p0 = center + off
				-- Blades start right at the bank's crest (0.68 out), so the meadow
				-- meets the sand with no bare band.
				if abs(p0.x) < hx + 0.74 and abs(p0.z) < hz + 0.74 then continue end
				-- Grass towers over a bug: blades stand three to four bugs tall.
				local height = rng.range(1.4, 3.6) * lush
				local width = rng.range(0.07, 0.15) * (0.7 + height * 0.2)
				local a = rng.float() * TAU
				local side = vec(cos(a), 0, sin(a))
				local facing = vec(-sin(a), 0, cos(a))
				local lean = facing * rng.range(0.1, 0.4) * height + off * 0.4
				-- Blades beside the arena lean away from it, never over it.
				if abs(p0.x) > hx + 0.62 and abs(p0.z) < hz + 1.5 then lean = vec(abs(lean.x) * (if p0.x < 0 then -1 else 1), lean.y, lean.z) end
				-- Blades between the camera and the sand stay short enough that
				-- their tips never hide it.
				local reach = cover_limit(p0, lean / height, hx, hz)
				if height > reach then
					local k = max(0.12, reach) / height
					height *= k
					lean *= k
				end
				local shade = rng.float()
				local low_c = mix(mood.base, mood.soil, rng.float() * 0.25)
				local high_c = mix(mood.tip, mood.base, shade * 0.35)
				if blades >= BLADES then continue end
				p0 = vec(p0.x, meadow_height(p0, hx, hz) - 0.03, p0.z)
				if not on_screen(p0, height, view) then continue end
				-- The fold faces the camera, so every blade is lit from the front.
				local nrm = normalize(facing + vec(0, 0.4, 0))
				if dot(nrm, to_cam) < 0 then
					facing = -facing
					nrm = normalize(facing + vec(0, 0.4, 0))
				end
				nrm = normalize(mix(nrm, UP, 0.65))
				local o = blades * 9 * 32
				for r = 0, 2 do
					local t = r / 2
					local wdt = width * (1.0 - math.pow(t, 1.6))
					local p = p0 + vec(0, height * t, 0) + lean * t * t
					-- Roots sit in the shade of the clump; tips catch the sun.
					local col = pack(mix(low_c, high_c, t) * (0.45 + 0.63 * smoothstep(0.0, 0.75, t)))
					for k = -1, 1 do
						put(o, p + side * wdt * k + facing * (if k == 0 then wdt * 0.45 else 0.0), nrm, col)
						o += 32
					end
				end
				blades += 1
			end
		end end) end
		q(function()
		-- The rest collapse to a point.
		if blades >= BLADES then print("garden: grass reached its " .. BLADES .. " blades") end
		if blades < BLADES then buffer.fill(grass_buf, blades * 9 * 32, 0, (BLADES - blades) * 9 * 32) end
		world.reshape(set.grass, 1, grass_buf)
		set.blades = blades
		end)

		-- Specks of sand, clovers and the back edge's prop.
		local sways = {}
		set.sways = sways
		q(function()
		flora_b.clear()
		for _, f in set.flowers do f.used = false end
		table.clear(sways)
		for _ = 1, floor(150 * hx * hz / 24.75) do
			local x, z = rng.range(-hx + 0.1, hx - 0.1), rng.range(-hz + 0.1, hz - 0.1)
			local speck = rng.range(0.025, 0.06)
			flora_b.ball(vec(x, -0.03, z), vec(speck, speck * 0.45, speck), mix(hex("8e7049"), hex("d1ad78"), rng.float()), 0.1, 4)
		end
		end)
		local slot = 0
		local flower_colors = mood.flowers
		local leaf_color = mix(mood.moss, hex("6c9b48"), 0.6)


		local function sway_slot(at: vector, strength: number): any
			if slot >= FLOWERS then return nil end
			slot += 1
			local f = set.flowers[slot]
			f.used = true
			f.at = at
			f.strength = strength
			f.phase = rng.float() * TAU
			table.insert(sways, f)
			return f
		end
		local function finish_slot(f: any)
			flower_b.close()
			world.reshape(f.id, 1, flower_b.buf)
		end
		for i0 = 1, 110, 10 do q(function() for i = i0, i0 + 9 do
			local at = vec(rng.range(-hx - 4, hx + 4), 0.45, rng.range(-hz - 3.5, hz + 2.8))
			if abs(at.x) < hx + 1.3 and abs(at.z) < hz + 1.3 then continue end
			local leaf_size = rng.range(0.5, 1.1)
			local visible = on_screen(at, 0.4, view)
			for k = 0, 2 do
				local a = k * TAU / 3
				if visible then
					flora_b.ball(at + vec(cos(a) * leaf_size * 0.2, 0.14, sin(a) * leaf_size * 0.2), vec(leaf_size * 0.5, 0.12, leaf_size * 0.4), leaf_color, 0.1, 6, vec(0, -a, 0))
				end
			end
			if rng.float() < 0.3 then
				local stem_at = at + vec(rng.range(-0.3, 0.3), 0, rng.range(-0.3, 0.3))
				-- Daisies stand taller than the bugs, except along the front edge where they'd hide the sand.
				local height = rng.range(1.1, 2.3)
				height = min(height, cover_limit(stem_at, ZERO, hx, hz) - 0.5)
				local petals = flower_colors[rng.int(1, #flower_colors)]
				local lean = vec(rng.range(-0.15, 0.15), 0, rng.range(-0.1, 0.1)) * height
				local tilt = vec(rng.range(0.15, 0.4), rng.float() * TAU, 0)
				local span = rng.range(0.38, 0.5)
				if height > 0.5 and on_screen(stem_at, height + 0.3, view) then
					local f = sway_slot(stem_at, 1.0)
					if f then
						flower_b.clear()
						flower_b.rod(ZERO, vec(0, height, 0) + lean, 0.045, hex("5e8535"))
						flower_b.ball(vec(0.12, height * 0.35, 0), vec(0.32, 0.07, 0.14), hex("6c9b48"), 0.1, 6, vec(0, 0, 0.5))
						local head = vec(0, height, 0) + lean
						-- The head is tilted: petals ring its local up.
						local m = Rig.euler(tilt)
						for p = 0, 8 do
							local a = p * TAU / 9
							local local_at = Rig.mul(m, vec(cos(a) * span, 0, sin(a) * span))
							flower_b.ball(head + local_at, vec(span * 1.25, 0.1, span * 0.55), petals, 0.06, 6, Rig.to_euler({ x = Rig.mul(m, Rig.euler(vec(0, -a, 0)).x), y = Rig.mul(m, Rig.euler(vec(0, -a, 0)).y), z = Rig.mul(m, Rig.euler(vec(0, -a, 0)).z) }))
						end
						flower_b.ball(head + Rig.mul(m, vec(0, 0.06, 0)), vec(span, 0.22, span), if petals == hex("f7d34f") then hex("c9862f") else hex("e6b73f"), 0.08, 8, tilt)
						finish_slot(f)
					end
				end
			end
		end end) end
		q(function()
		-- One back-edge prop: a fallen twig, a row of pebbles or nothing at all.
		local prop = rng.int(0, 2)
		if prop == 0 then
			flora_b.rod(vec(-hx - 2.5, 0.25, -hz - 2.3), vec(hx + 1.5, 0.6, -hz - 3.1), 0.3, hex("74513b"), 0.12, 10)
			for i = 0, floor((2 * hx + 2) / 3) do
				flora_b.rod(vec(-hx - 0.5 + i * 3, 0.5, -hz - 2.5), vec(-hx + 0.5 + i * 3, 0.7, -hz - 3.7), 0.1, hex("74513b"), 0.12)
			end
		elseif prop == 1 then
			for _ = 1, 9 do
				local at = vec(rng.range(-hx - 2, hx + 2), 0.45, -hz - rng.range(2.2, 3.4))
				flora_b.stone(at, rng.int(1, 99999), false, rng.float() * TAU, rng.range(0.5, 0.9))
			end
		end
		flora_b.close()
		world.reshape(set.flora, 1, flora_b.buf)
		end)
		q(function()
		-- A snail spectator and mushrooms establish the tiny scale.
		local side = if rng.float() < 0.7 then 1.0 else -1.0
		set.snail_home = vec(side * (hx + 2.1), 0.43, rng.range(-hz + 0.5, hz - 1.0))
		set.snail_side = side
		local cap = if rng.float() < 0.6 then hex("dd7350") else hex("c8a46a")
		local mx, mz = -side * (hx + rng.range(1.8, 2.6)), rng.range(-hz + 0.5, hz - 0.5)
		for i = 1, rng.int(1, 3) do
			local at = vec(mx - side * i * 0.8, 0.45, mz + rng.range(-0.3, 0.3))
			local height = min(rng.range(0.9, 1.6), cover_limit(at, ZERO, hx, hz) - 0.7)
			local scale = rng.range(0.8, 1.15)
			if height < 0.5 then continue end
			local f = sway_slot(at, 0.6)
			if f then
				flower_b.clear()
				flower_b.rod(ZERO, vec(0, height, 0), 0.11, hex("e5ce99"))
				flower_b.ball(vec(0, height, 0), vec(1.2, 0.45, 1.2) * scale, cap, 0.1, 12)
				finish_slot(f)
			end
		end
		set.ready = true
		end)
	end

	-- Start building the garden for a round of w x h cells from `seed` into
	-- the hidden set. view: what the camera frames (half_w, half_h, tz).
	function self.prepare(w: number, h: number, seed: number, view: any)
		local want = { w = w, h = h, seed = seed }
		if job and job.w == w and job.h == h and job.seed == seed then return end
		local set = if self.shown == 1 then self.sets[2] else self.sets[1]
		set.ready = false
		set.key = want
		local tasks: { () -> () } = {}
		job = { w = w, h = h, seed = seed, set = set, tasks = tasks, next = 1 }
		build(set, w, h, seed, view, function(fn: () -> ()) table.insert(tasks, fn) end)
	end

	-- Work on the hidden garden for a few slices. Returns true when it is done.
	function self.step(slices: number): boolean
		if not job then return true end
		for _ = 1, slices do
			local fn = job.tasks[job.next]
			if not fn then break end
			job.next += 1
			fn()
		end
		return job.next > #job.tasks
	end

	function self.ready_for(w: number, h: number, seed: number): boolean
		return job ~= nil and job.w == w and job.h == h and job.seed == seed and job.next > #job.tasks
	end

	-- Show the finished hidden set and hide the old one.
	local function swap()
		local set = job.set
		local old = if self.shown > 0 then self.sets[self.shown] else nil
		if old and old ~= set then
			world.set(old.ground, { visible = false })
			world.set(old.flora, { visible = false })
			world.set(old.grass, { visible = false })
			for _, f in old.flowers do world.set(f.id, { visible = false }) end
		end
		world.set(set.ground, { visible = true })
		world.set(set.flora, { visible = true })
		world.set(set.grass, { visible = true })
		for _, f in set.flowers do world.set(f.id, { visible = f.used, pos = f.at or ZERO }) end
		self.shown = if set == self.sets[1] then 1 else 2
		self.set = set
		world.set(self.snail, { visible = true, pos = set.snail_home, rot = vec(0, if set.snail_side > 0 then 0 else pi, 0) })
	end

	-- ── A round ───────────────────────────────────────────────────────────

	local function hide_bomb(b: any)
		Rig.hide(b.root)
		b.used = false
	end

	-- The round's ponds: the water cells' own outline, rounded off and a little
	-- ragged, cut out of a fine grid; the bank is the same a bit wider.
	local bank_b = Clay.new(BANK_TRIS)
	local water_buf = buffer.create(WATER_TRIS * 96)
	local function pour(m: any)
		local wet: { [number]: boolean } = {}
		local any = false
		for k, v in m.cells do
			if v == 3 then wet[k] = true any = true end
		end
		world.set(self.bank_mesh, { visible = any })
		world.set(self.water_mesh, { visible = any })
		if not any then return end
		bank_b.clear()
		local used = 0
		local origin = self.world(ZERO)
		local FINE = 4
		local function cut(level: number, y: number, put: (a: vector, b: vector, c: vector) -> ())
			for cy = 0, m.h - 2 do
				for cx = 0, m.w - 2 do
					local f00, f10 = if wet[cx + cy * 64] then 1 else 0, if wet[cx + 1 + cy * 64] then 1 else 0
					local f01, f11 = if wet[cx + (cy + 1) * 64] then 1 else 0, if wet[cx + 1 + (cy + 1) * 64] then 1 else 0
					if f00 + f10 + f01 + f11 == 0 then continue end
					local solid = f00 + f10 + f01 + f11 == 4
					local step = if solid then FINE else 1
					local at, fs = {}, {}
					for j = 0, FINE, step do
						for i = 0, FINE, step do
							local u, v = i / FINE, j / FINE
							local x, z = cx + u, cy + v
							local f = (f00 * (1 - u) + f10 * u) * (1 - v) + (f01 * (1 - u) + f11 * u) * v
							at[i + j * 8] = vec(origin.x + x, y, origin.z + z)
							fs[i + j * 8] = f + 0.05 * sin(x * 5.3 + z * 2.1) * sin(z * 4.7 - x * 1.3) - level
						end
					end
					for j = 0, FINE - 1, step do
						for i = 0, FINE - 1, step do
							local k = i + j * 8
							local k1, k2, k3 = k + step * 8, k + step * 9, k + step
							if fs[k] >= 0 and fs[k1] >= 0 and fs[k2] >= 0 and fs[k3] >= 0 then
								put(at[k], at[k1], at[k2])
								put(at[k], at[k2], at[k3])
								continue
							end
							if fs[k] < 0 and fs[k1] < 0 and fs[k2] < 0 and fs[k3] < 0 then continue end
							local ring = { k, k1, k2, k3 }
							local out: { vector } = {}
							for n = 1, 4 do
								local p, fp = at[ring[n]], fs[ring[n]]
								local o, fo = at[ring[n % 4 + 1]], fs[ring[n % 4 + 1]]
								if fp >= 0 then table.insert(out, p) end
								if (fp >= 0) ~= (fo >= 0) then table.insert(out, p + (o - p) * (fp / (fp - fo))) end
							end
							for n = 2, #out - 1 do put(out[1], out[n], out[n + 1]) end
						end
					end
				end
			end
		end
		local wet_sand, deep = pack(hex("8d6c45")), vec(0, 0, 0)
		cut(0.24, -0.03, function(a, b, c) bank_b.tri(a, b, c, UP, UP, UP, wet_sand, wet_sand, wet_sand, 0.12) end)
		cut(0.42, -0.018, function(a, b, c)
			if used >= WATER_TRIS then return end
			for n, p in { a, b, c } do
				local at = (used * 3 + n - 1) * 32
				buffer.writef32(water_buf, at, p.x)
				buffer.writef32(water_buf, at + 4, p.y)
				buffer.writef32(water_buf, at + 8, p.z)
				buffer.writef32(water_buf, at + 12, deep.x)
				buffer.writef32(water_buf, at + 16, 1)
				buffer.writef32(water_buf, at + 20, 0)
			end
			used += 1
		end)
		buffer.fill(water_buf, used * 96, 0, (WATER_TRIS - used) * 96)
		world.reshape(self.water_mesh, 1, water_buf)
		-- Lily pads, some with a flower.
		local rng = Rng.new(m.seed_value * 17 + 3)
		for k in wet do
			if rng.float() > 0.45 or bank_b.room() < 200 then continue end
			local at = self.world(vec(k % 64, k // 64, 0)) + vec(rng.range(-0.2, 0.2), 0, rng.range(-0.2, 0.2))
			local size = rng.range(0.26, 0.4)
			bank_b.ball(at, vec(size, 0.035, size * 0.9), mix(hex("4f7f34"), hex("7fa04a"), rng.float()), 0.08, 10)
			if rng.float() < 0.4 then
				bank_b.ball(at + vec(0.03, 0.05, 0), vec(0.15, 0.09, 0.15), hex("f2b6cf"), 0.05, 6)
				bank_b.ball(at + vec(0.03, 0.1, 0), vec(0.06, 0.05, 0.06), hex("f5d25a"), 0.05, 6)
			end
		end
		bank_b.close()
		world.reshape(self.bank_mesh, 1, bank_b.buf)
	end

	-- Put the round's rocks and sand on the cells. The garden for this size
	-- and seed must be ready (`ready_for`).
	function self.reset(m: any)
		self.size = vec(m.w, m.h, 0)
		self.hx, self.hz = (m.w - 2) * 0.5, (m.h - 2) * 0.5
		swap()
		for _, id in self.mound_pool do world.set(id, { visible = false }) end
		for _, id in self.rock_pool do world.set(id, { visible = false }) end
		table.clear(self.obstacles)
		local rng = Rng.new(m.seed_value * 31 + 7)
		local mi, ri = 0, 0
		-- Every cell needs a mesh of its own: one placed twice leaves the first
		-- cell blocked with nothing to see (20 Dec: 14 cells in a large garden).
		local taken: { [number]: boolean } = {}
		for y = 0, m.h - 1 do
			for x = 0, m.w - 1 do
				local c = vec(x, y, 0)
				local value = m.cells[x + y * 64]
				if value == 1 and m.inside(c) then
					ri += 1
					if ri > ROCKS then
						m.cells[x + y * 64] = 0
						continue
					end
					local id = self.rock_pool[ri]
					world.set(id, { visible = true, pos = self.world(c), rot = vec(0, rng.float() * TAU, 0), size = rng.range(0.92, 1.05) })
					self.obstacles[x + y * 64] = id
				elseif value == 2 then
					mi += 1
					-- Pick a mound by the cell, as the Godot game did, so the same garden shows the same mounds.
					local slot, tries = (x + y * 13 + mi * 7) % MOUNDS + 1, 1
					while taken[slot] and tries < MOUNDS do
						slot = slot % MOUNDS + 1
						tries += 1
					end
					if taken[slot] then
						m.cells[x + y * 64] = 0 -- none left: open ground, never an invisible wall
						continue
					end
					taken[slot] = true
					local id = self.mound_pool[slot]
					world.set(id, { visible = true, pos = self.world(c), rot = vec(0, rng.float() * TAU, 0) })
					self.obstacles[x + y * 64] = id
				end
			end
		end
		pour(m)
		for _, b in self.bombs do hide_bomb(b) end
		table.clear(self.bombs)
		for _, b in self.bomb_pool do hide_bomb(b) end
		for _, p in self.pickup_pool do
			world.set(p.id, { visible = false })
			p.cell = nil
		end
		table.clear(self.pickups)
		table.clear(self.scorches)
		self.scorch_dirty = true
		table.clear(self.timers)
		self.shake = 0.0
	end

	local pickup_b = Clay.new(PICKUP_TRIS)
	local function shape_pickup(slot: any, kind: string)
		pickup_b.clear()
		-- A clay token facing the camera, the icon raised on its face.
		local tilt = vec(-rad(CAM_PITCH), 0, 0)
		local m = Rig.euler(tilt)
		pickup_b.ball(ZERO, vec(0.78, 0.78, 0.19), M.POWER_COLORS[kind], 0.08, 12, vec(-rad(CAM_PITCH), 0, 0))
		local back = hex(Icons.BACK[kind])
		local r = 0.3
		local z = 0.1
		pickup_b.ball(Rig.mul(m, vec(0, 0, z - 0.03)), vec(r * 2, r * 2, 0.05), back, 0.05, 10, vec(-rad(CAM_PITCH), 0, 0))
		local layer = 0
		for _, p in Icons.SHAPES[kind] do
			layer += 1
			local zz = z + layer * 0.003
			if p[1] == "c" or p[1] == "e" then
				local rx = p[4] * r
				local ry = if p[1] == "e" then p[5] * r else rx
				local col = hex(if p[1] == "e" then p[6] else p[5])
				pickup_b.ball(Rig.mul(m, vec(p[2] * r, p[3] * r, zz)), vec(rx * 2, ry * 2, 0.035), col, 0.04, 8, vec(-rad(CAM_PITCH), 0, 0))
			else
				local a = Rig.mul(m, vec(p[2] * r, p[3] * r, zz))
				local b = Rig.mul(m, vec(p[4] * r, p[5] * r, zz))
				pickup_b.rod(a, b, p[6] * r * 0.5, hex(p[7]), 0.04, 6)
			end
		end
		if pickup_b.dropped > 0 then print("garden: pickup " .. kind .. " dropped " .. pickup_b.dropped .. " triangles") end
		pickup_b.close()
		world.reshape(slot.id, 1, pickup_b.buf)
		slot.kind = kind
	end

	local function bomb_view(b: any): any
		local v = self.bombs[b.id]
		if v then return v end
		for _, cand in self.bomb_pool do
			if not cand.used then
				v = cand
				break
			end
		end
		if not v then return nil end
		v.used = true
		v.phase = 0.0
		v.full = max(b.time, 0.01)
		v.remote.visible = b.remote
		v.pierce.visible = b.pierce
		v.square.visible = b.square
		v.root.scale = ONE
		self.bombs[b.id] = v
		return v
	end

	-- A burst of clay crumbs (a mound cracking, a bug going out).
	function self.burst(at: vector, color: vector)
		fx.burst(at + vec(0, 0.35, 0), { color = color, count = 8, speed = 2.6, life = 0.65, size = 0.16, gravity = 7, roughness = 0.9, emissive = 0, shape = "sphere" })
	end

	-- After `delay` seconds, run fn (game time).
	local function later(delay: number, fn: () -> ())
		table.insert(self.timers, { t = delay, fn = fn })
	end

	-- One bomb's blast, as the Godot game drew it: a bang in the middle, fire
	-- along every burning cell, spreading out from the bomb, and a scorch mark
	-- on each. `merge = false` keeps the cells from merging into one cloud, and
	-- HEAT keeps the fire orange: at full heat a cross of flashes went white.
	local function blast(e: any, rng: any, m: any)
		local center = e.cell
		local n = #e.cells
		for _, c in e.cells do
			local at = self.world(c)
			local is_center = c == center
			local steps = abs(c.x - center.x) + abs(c.y - center.y)
			local function go()
				fx.explosion(at + vec(0, 0.3, 0), if is_center then 1.4 else 1.1, if is_center then 4.0 else 2.0, { merge = false, smoke = if is_center then SMOKE else 0, heat = HEAT })
			end
			if steps == 0 then go() else later(steps * 0.035, go) end
			if m.cells[c.x + c.y * 64] == 3 then
				self.burst(at, hex("a9dbe0")) -- a splash, and nothing to scorch
				continue
			end
			table.insert(self.scorches, { pos = at, age = 0.0, seed = c.x * 71 + c.y * 13 + rng.int(0, 999), size = if is_center then 0.55 else 0.4 })
		end
		while #self.scorches > SCORCHES do table.remove(self.scorches, 1) end
		self.scorch_dirty = true
		self.shake = min(self.shake + 0.05 + n * 0.012, 0.5)
	end


	local scorch_b = Clay.new(SCORCHES * 36)
	local scorch_clock = 0.0
	local function draw_scorches(dt: number)
		scorch_clock += dt
		for _, s in self.scorches do s.age += dt end
		if not self.scorch_dirty and scorch_clock < 0.5 then return end
		scorch_clock = 0.0
		self.scorch_dirty = false
		scorch_b.clear()
		local sand = hex("c09a68")
		for _, s in self.scorches do
			-- Dark soot that fades back towards the sand over half a minute.
			local fade = clamp(s.age / 30.0, 0, 1)
			local col = mix(hex("2a2018"), sand, 0.15 + 0.85 * fade)
			if fade >= 1 then continue end
			local rng = Rng.new(s.seed)
			local k = pack(col)
			local mid, edge = pack(mix(col, sand, 0.45)), pack(sand)
			local center = s.pos + vec(0, 0.012, 0)
			local sides = 12
			local pts = {}
			for i = 0, sides - 1 do
				local a = i * TAU / sides
				local r = s.size * rng.range(0.7, 1.15)
				table.insert(pts, center + vec(cos(a) * r, 0, sin(a) * r))
			end
			-- A burnt heart, a softer ring, and an edge the colour of the sand.
			for i = 1, sides do
				local a, b = pts[i], pts[i % sides + 1]
				local ia, ib = center + (a - center) * 0.55, center + (b - center) * 0.55
				scorch_b.tri(center, ib, ia, UP, UP, UP, k, mid, mid, SAND_GRAIN)
				scorch_b.tri(ia, ib, b, UP, UP, UP, mid, mid, edge, SAND_GRAIN)
				scorch_b.tri(ia, b, a, UP, UP, UP, mid, edge, edge, SAND_GRAIN)
			end
		end
		scorch_b.close()
		world.reshape(self.scorch_mesh, 1, scorch_b.buf)
		world.set(self.scorch_mesh, { visible = true })
	end

	-- Follow the round: rocks and mounds, bombs, pickups, blasts.
	function self.sync(m: any, dt: number)
		self.clock += dt
		local clock = self.clock
		for k, id in self.obstacles do
			if m.cells[k] == 0 then
				world.set(id, { visible = false })
				self.obstacles[k] = nil
			end
		end
		local ids: { [number]: boolean } = {}
		for _, b in m.bombs do
			ids[b.id] = true
			local v = bomb_view(b)
			if not v then continue end
			-- Kicked bombs glide between cells instead of hopping.
			v.root.pos = self.world(b.cell + b.slide * b.glide)
			-- Burnt share of the fuse: 0 when planted, 1 as it goes off. Remote bombs never burn.
			local burnt = if b.remote then 0.0 else clamp(1.0 - b.time / v.full, 0, 1)
			-- The pulse speeds up smoothly the closer the bomb gets to going off.
			v.phase += dt * (4.5 + (30.0 - 4.5) * math.pow(burnt, 1.6))
			local pulse = 1.0 + sin(v.phase) * (0.035 + (0.09 - 0.035) * burnt)
			v.root.scale = vec(pulse, 2 - pulse, pulse)
			local left = max(1.0 - burnt, 0.001)
			v.fuse.pos = vec(0, FUSE_LENGTH * left * 0.5, 0)
			v.fuse.size = vec(0.064, max(0.064, FUSE_LENGTH * left) * 0.5, 0.064)
			v.spark.pos = vec(0, FUSE_LENGTH * left, 0)
			v.spark.size = ONE * 0.11 * (1.0 + 0.35 * burnt) * (0.85 + 0.3 * abs(sin(clock * 37.0 + b.id)))
			v.remote.visible = b.remote
			v.blink.visible = b.remote and clock % 0.6 < 0.3
			Rig.flush(v.root)
		end
		for id, v in self.bombs do
			if not ids[id] then
				hide_bomb(v)
				self.bombs[id] = nil
			end
		end
		-- Pickups show once their blast has ended.
		local live: { [number]: boolean } = {}
		for k, pk in m.pickups do
			if pk.wait > 0 then continue end
			live[k] = true
			local slot = self.pickups[k]
			if not slot then
				for _, s in self.pickup_pool do
					if not s.cell then
						slot = s
						break
					end
				end
				if not slot then continue end
				slot.cell = k
				self.pickups[k] = slot
				shape_pickup(slot, pk.kind)
				slot.at = self.world(pk.cell)
			end
			local c = pk.cell
			world.set(slot.id, { visible = true, pos = slot.at + vec(0, 0.48 + sin(clock * 3 + c.x) * 0.055, 0), rot = vec(0, sin(clock * 1.8 + c.y) * 0.16, 0) })
		end
		for k, slot in self.pickups do
			if not live[k] then
				world.set(slot.id, { visible = false })
				slot.cell = nil
				self.pickups[k] = nil
			end
		end
		local rng = Rng.new(floor(clock * 1000) + 17)
		for _, e in m.events do
			if e.type == "boom" then blast(e, rng, m) end
			if e.type == "crack" or e.type == "out" then
				self.burst(self.world(e.cell), if e.type == "crack" then hex("b99561") else hex("3a302a"))
			end
		end
		for i = #self.timers, 1, -1 do
			local t = self.timers[i]
			t.t -= dt
			if t.t <= 0 then
				table.remove(self.timers, i)
				t.fn()
			end
		end
		draw_scorches(dt)
	end

	-- Flowers and mushrooms lean with the breeze; the snail inches along.
	function self.sway(t: number)
		local set = self.set
		if not set then return end
		for _, f in set.sways or {} do
			local at = f.at
			-- Two slow waves plus a travelling gust, as the Godot grass shader had.
			local wave = sin(t * 1.7 + at.x * 0.55 + at.z * 0.35) * 0.6 + sin(t * 2.9 + at.x * 1.3 - at.z * 0.9 + f.phase) * 0.25
			local gust = math.pow(max(sin(t * 0.45 - at.x * 0.18 + at.z * 0.07), 0.0), 3.0)
			world.set(f.id, { rot = vec((wave * 0.03 + gust * 0.06) * f.strength, 0, -(wave * 0.06 + gust * 0.16) * f.strength) })
		end
		if set.snail_home then
			local home = set.snail_home
			world.place(self.snail, vec(home.x, home.y + abs(sin(t * 1.1)) * 0.015, home.z + sin(t * 0.07) * 0.9), if set.snail_side > 0 then 0 else pi)
		end
	end

	-- Fast forward a hidden build (tests, the first round).
	function self.finish_now()
		while not self.step(1000) do end
	end

	return self
end

return M
