--!strict
-- One clay insect, line for line the Godot game's bug.gd: a ladybug, ant,
-- bee or beetle on a ring in its player's colour; it scuttles, squats to lay
-- a bomb, wears a purple hex while cursed, gloats in the winner's close-up,
-- and when caught in a blast flips onto its back, chars, burns and falls
-- apart. Every piece is made in `new` (init), so nothing is created during
-- play.
local Rig = require("lib/rig")
local Clay = require("lib/clay")
local Rng = require("lib/rng")

local sin, cos, abs, exp, max, min, pi, sqrt = math.sin, math.cos, math.abs, math.exp, math.max, math.min, math.pi, math.sqrt
local clamp = math.clamp
local vec = vector.create
local normalize, magnitude = vector.normalize, vector.magnitude
local hex = Clay.hex
local TAU = pi * 2
local ZERO, ONE = vec(0, 0, 0), vec(1, 1, 1)

local M = {}
M.COLORS = { hex("f1634c"), hex("bf784b"), hex("f7c74c"), hex("3ebeb0") }
M.GLOATS = { "cackle", "smug", "tilt", "gangsta", "spin", "finger guns", "disco", "flex", "bow", "headbang", "yawn" }
M.CHAR = hex("1c1612")
M.DARK = hex("382d30")
local LAY_TIME = 0.42
local CHAR, DARK = M.CHAR, M.DARK

-- Every look a bug can switch to during play, for world.warm in init.
function M.warm()
	for _, e in { 0, 0.3, 0.15 } do
		world.warm("sphere", { color = CHAR, emissive = e, roughness = 0.86, surface = Clay.ENTITY_SURFACE })
		world.warm("capsule", { color = CHAR, emissive = e, roughness = 0.86, surface = Clay.ENTITY_SURFACE })
	end
end

local function smoothstep(a: number, b: number, x: number): number
	local t = clamp((x - a) / (b - a), 0, 1)
	return t * t * (3 - 2 * t)
end

local function ease(t: number): number
	return t * t * (3.0 - 2.0 * t)
end

local function lerp_angle(a: number, b: number, t: number): number
	local d = (b - a) % TAU
	d = (2 * d) % TAU - d
	return a + d * t
end

-- Rotation of a node about a world axis by angle (Godot's Node3D.rotate on a top-level node).
local function axis_angle(axis: vector, angle: number): any
	local x, y, z = axis.x, axis.y, axis.z
	local c, s = cos(angle), sin(angle)
	local t = 1 - c
	return {
		x = vec(t * x * x + c, t * x * y + s * z, t * x * z - s * y),
		y = vec(t * x * y - s * z, t * y * y + c, t * y * z + s * x),
		z = vec(t * x * z + s * y, t * y * z - s * x, t * z * z + c),
	}
end

function M.new(index: number)
	local kind = (index - 1) % 4
	local self: any = {
		kind = kind, phase = 0.0, dead_time = -1.0, cursed = false, lay_time = -1.0,
		gloating = false, gloat_time = 0.0, gloat_style = 1, fire_left = 0.0, fire_at = ZERO,
		eyes = {}, legs = {}, wings = {}, pieces = {}, all = {},
	}
	local root = Rig.node(nil)
	self.root = root
	local body = Rig.node(root)
	self.body = body
	local color = M.COLORS[kind + 1]
	-- Marker uses the host's player colour; insect species retain recognisable colours.
	self.marker = Rig.ring(root, vec(0, 0.035, 0), 0.37, 0.06, "#ffffff")
	if kind == 1 then
		Rig.ball(body, vec(0, 0.37, -0.25), vec(0.39, 0.38, 0.48), color)
		Rig.ball(body, vec(0, 0.34, 0.02), vec(0.24, 0.27, 0.27), Clay.darkened(color, 0.12))
	else
		Rig.ball(body, vec(0, 0.37, -0.12), vec(0.64, 0.47, 0.70), color)
		if kind == 0 then
			for _, p in { vec(-0.18, 0.52, -0.26), vec(0.18, 0.52, -0.26), vec(-0.22, 0.49, -0.01), vec(0.22, 0.49, -0.01) } do
				Rig.ball(body, p, vec(0.16, 0.055, 0.16), DARK)
			end
			Rig.rod(body, vec(0, 0.605, -0.37), vec(0, 0.605, 0.11), 0.014, DARK)
		elseif kind == 2 then
			for _, z in { -0.25, -0.01 } do Rig.ball(body, vec(0, 0.38, z), vec(0.65, 0.48, 0.12), DARK) end
			for _, side in { -1, 1 } do
				local wing = Rig.ball(body, vec(side * 0.25, 0.65, -0.18), vec(0.45, 0.08, 0.27), hex("f4eecb"))
				wing.rot = vec(0, 0, side * 0.2)
				table.insert(self.wings, wing)
			end
		else
			Rig.rod(body, vec(0, 0.61, -0.39), vec(0, 0.61, 0.13), 0.014, hex("237a78"))
			Rig.ball(body, vec(-0.12, 0.58, -0.24), vec(0.16, 0.035, 0.24), hex("88d7bd"))
		end
	end
	local head_color = if kind == 0 then DARK else color
	Rig.ball(body, vec(0, 0.42, 0.29), vec(0.45, 0.44, 0.41), head_color)
	for _, side in { -1, 1 } do
		-- Each eye sits in its own pivot so it can squint shut.
		local eye = Rig.node(body, vec(side * 0.125, 0.505, 0.47))
		table.insert(self.eyes, eye)
		Rig.ball(eye, vec(0, -0.005, -0.016), vec(0.15, 0.18, 0.08), hex("fff5d9"))
		eye.pupil = Rig.ball(eye, vec(0, 0.005, 0.023), vec(0.071, 0.09, 0.035), DARK)
		eye.glint = Rig.ball(eye, vec(-0.013, 0.035, 0.043), vec(0.025, 0.025, 0.012), "#ffffff")
		Rig.rod(body, vec(side * 0.12, 0.59, 0.27), vec(side * 0.22, 0.82, 0.3), 0.023, DARK)
		Rig.ball(body, vec(side * 0.22, 0.83, 0.3), vec(0.07, 0.07, 0.07), DARK)
		for j = 0, 2 do
			local pivot = Rig.node(body, vec(side * 0.19, 0.25, 0.12 - j * 0.19))
			Rig.rod(pivot, ZERO, vec(side * 0.21, -0.1, 0.06), 0.034, DARK)
			Rig.ball(pivot, vec(side * 0.23, -0.16, 0.08), vec(0.13, 0.10, 0.14), DARK)
			table.insert(self.legs, pivot)
		end
	end
	self.mouth = Rig.ball(body, vec(0, 0.345, 0.485), vec(0.115, 0.065, 0.025), DARK)
	-- The close-up's props, made now and shown when a gloat needs them.
	local props = Rig.node(body)
	props.visible = false
	self.props = props
	local function prop(name: string): any
		local n = Rig.node(props)
		n.visible = false
		self[name] = n
		return n
	end
	local grin = Rig.ball(prop("grin"), vec(0.07, 0.33, 0.49), vec(0.15, 0.035, 0.03), DARK)
	grin.rot = vec(0, 0, 0.35)
	self.brow = Rig.rod(prop("browp"), vec(-0.2, 0.63, 0.47), vec(-0.06, 0.66, 0.49), 0.02, DARK)
	self.brow_y = self.brow.pos.y
	Rig.ball(prop("stare"), vec(0, 0.33, 0.49), vec(0.22, 0.05, 0.03), hex("fff5d9"))
	local shades = prop("shades")
	for _, side in { -1, 1 } do Rig.ball(shades, vec(side * 0.125, 0.51, 0.505), vec(0.17, 0.11, 0.04), hex("15120f")) end
	Rig.rod(shades, vec(-0.05, 0.53, 0.51), vec(0.05, 0.53, 0.51), 0.018, hex("15120f"))
	local tongue = prop("tonguep")
	self.tongue = Rig.ball(tongue, vec(0.04, 0.29, 0.52), vec(0.12, 0.04, 0.2), hex("e8697a"))
	self.tongue.rot = vec(0.7, 0, 0)
	-- Little purple wisps circle the head of a cursed bug.
	local hexn = Rig.node(root, vec(0, 0.95, 0))
	hexn.visible = false
	for i = 0, 2 do Rig.ball(hexn, vec(cos(i * TAU / 3) * 0.3, 0, sin(i * TAU / 3) * 0.3), ONE * 0.11, hex("8a5cc4"), 1.5) end
	self.hex = hexn
	-- The head the husk drops when it falls apart (filled then).
	self.head = Rig.node(nil, vec(0, 0.44, 0.33))

	-- Remember the tree as built, so every round starts from it.
	local function remember(n: any)
		table.insert(self.all, n)
		n.home = { parent = n.parent, pos = n.pos, rot = n.rot, scale = n.scale, size = n.size, visible = n.visible, kids = table.clone(n.kids) }
		for _, k in n.kids do remember(k) end
	end
	remember(root)
	remember(self.head)
	self.leaves = {}
	for _, n in self.all do
		if n.id then table.insert(self.leaves, n) end
	end
	-- Pupil scale for the tilt stare.
	for _, eye in self.eyes do eye.pupil_size = eye.pupil.size end
	self.mouth_size = self.mouth.size

	function self.reset(player_color: vector)
		for _, n in self.all do
			local h = n.home
			n.parent, n.pos, n.rot, n.scale, n.visible = h.parent, h.pos, h.rot, h.scale, h.visible
			if h.size then n.size = h.size end
			n.kids = table.clone(h.kids)
		end
		for _, l in self.leaves do
			if l.charred then
				world.set(l.id, { color = l.look.color, emissive = l.look.emissive or 0 })
				l.charred = nil
			end
		end
		world.set(self.marker.id, { color = player_color })
		self.marker.look.color = player_color
		self.phase, self.dead_time, self.lay_time = 0.0, -1.0, -1.0
		self.gloating, self.gloat_time = false, 0.0
		self.cursed = false
		self.fire_left = 0.0
		table.clear(self.pieces)
		self.yaw = 0.0
	end

	-- Where the bug stands (world metres) and which way it faces.
	function self.place(pos: vector)
		root.pos = vec(pos.x, root.pos.y, pos.z)
	end

	function self.lay()
		if self.dead_time < 0 then self.lay_time = 0.0 end
	end

	local function look(i: number, l: vector)
		local eye = self.eyes[i]
		eye.pupil.pos = vec(0, 0.005, 0.023) + l
		eye.glint.pos = vec(-0.013, 0.035, 0.043) + l
	end

	-- Lifts leg i (1-3 left, 4-6 right) by `up` and swings it forward by `fwd`.
	local function leg(i: number, up: number, fwd: number?)
		local side = if i <= 3 then -1 else 1
		self.legs[i].rot = vec(0, side * (fwd or 0), side * up)
	end

	local function show(name: string)
		props.visible = true
		self[name].visible = true
	end

	local G: { [string]: (number) -> () } = {}

	-- Dreamworks smirk: heavy lids, one brow up, chin up, a lopsided grin, slow "heh".
	function G.smug(g: number)
		show("grin")
		show("browp")
		self.mouth.visible = false
		local k = ease(clamp(g / 0.6, 0, 1))
		self.eyes[1].scale = vec(1, 1.0 - 0.45 * k, 1)
		self.eyes[2].scale = vec(1, 1.0 - 0.6 * k, 1)
		for i = 1, 2 do look(i, vec(0.018, -0.02, 0) * k) end
		self.brow.pos = vec(self.brow.pos.x, self.brow_y + 0.03 * k + 0.012 * sin(g * 2.2), self.brow.pos.z)
		body.rot = vec(-0.16 * k + 0.03 * sin(g * 1.6), 0, 0.08 * k)
		body.pos = vec(0, 0.02 * abs(sin(g * 3.2)) * k, 0)
		for _, l in self.legs do l.rot = ZERO end
	end

	-- The Shining: wide unblinking eyes on the camera, the head sinks slowly
	-- sideways, then a slow, knowing nod. Too slow. Far too slow.
	function G.tilt(g: number)
		show("stare")
		self.mouth.visible = false
		local k = ease(clamp(g / 2.6, 0, 1))
		for i = 1, 2 do
			local eye = self.eyes[i]
			eye.scale = ONE * (1.0 + 0.25 * k)
			eye.pupil.size = eye.pupil_size * (1.0 - 0.45 * k)
			look(i, ZERO)
		end
		body.rot = vec(0.1 * sin(max(g - 2.6, 0) * 1.3) * k, 0, 0.5 * k)
		body.pos = ZERO
		for _, l in self.legs do l.rot = ZERO end
	end

	-- Shades drop in, lean back, front legs folded, a slow cool bob on the beat.
	function G.gangsta(g: number)
		show("shades")
		local drop = ease(clamp(g / 0.45, 0, 1))
		self.shades.pos = vec(0, 0.7 * (1.0 - drop), 0)
		local lean = ease(clamp((g - 0.3) / 0.5, 0, 1))
		local beat = abs(sin(g * pi * 1.9))
		body.rot = vec(-0.22 * lean, 0.35 * lean, -0.05 * lean + 0.03 * beat * lean)
		body.pos = vec(0, 0.025 * beat * lean, 0)
		-- Front legs crossed over the chest; the rest planted wide.
		leg(1, 0.9 * lean, 0.9 * lean)
		leg(4, 0.9 * lean, 0.9 * lean)
		for _, i in { 2, 3, 5, 6 } do leg(i, -0.15 * lean) end
	end

	-- A victory pirouette that slows into a wobbly stop facing the camera.
	function G.spin(g: number)
		local k = clamp(g / 1.4, 0, 1)
		local wob = exp(-max(g - 1.4, 0) * 3.0) * (if g > 1.4 then 1.0 else 0.0)
		body.rot = vec(0, TAU * 2.0 * (1.0 - math.pow(1.0 - k, 3.0)), sin(g * 16.0) * 0.12 * wob)
		body.pos = vec(0, 0.12 * sin(k * pi), 0)
		for i = 1, 6 do leg(i, 0.7 * sin(k * pi)) end
		for i = 1, 2 do look(i, vec(sin(g * 20.0), cos(g * 17.0), 0) * 0.02 * sin(k * pi)) end
	end

	-- Wink, wink, pew pew: front legs point at the camera and fire.
	G["finger guns"] = function(g: number)
		local aim = ease(clamp(g / 0.35, 0, 1))
		local recoil = max(0.0, sin(g * TAU * 1.3))
		recoil = recoil * recoil * recoil
		leg(1, 1.1 * aim + 0.3 * recoil, 0.7 * aim)
		leg(4, 1.1 * aim + 0.3 * recoil, 0.7 * aim)
		local wink = g % 1.6
		self.eyes[1].scale = vec(1, if wink > 0.9 and wink < 1.25 then 0.12 else 1.0, 1)
		self.eyes[2].scale = ONE * 1.08
		body.rot = vec(-0.18 * aim - 0.06 * recoil, 0, 0.1 * aim)
		body.pos = ZERO
	end

	-- Hips (well, abdomen) sway, legs kick in turn, eyes roll with the beat.
	function G.disco(g: number)
		-- To the music when there is some, a full sway in two beats.
		local m = music.groove()
		local b = if m.amount > 0.5 then m.beats * pi + pi / 2 else g * TAU * 1.1
		body.rot = vec(0, sin(b * 0.5) * 0.4, sin(b) * 0.22)
		body.pos = vec(0, abs(sin(b)) * 0.07, 0)
		for i = 1, 6 do leg(i, max(0.0, sin(b + (i - 1) * 1.05)) * 0.9) end
		for i = 1, 2 do look(i, vec(sin(b) * 0.025, 0.015, 0)) end
	end

	-- Puffs up and flexes: squinting with the effort, legs up like biceps.
	function G.flex(g: number)
		local k = ease(clamp(g / 0.5, 0, 1))
		local pump = 0.5 + 0.5 * sin(g * TAU * 0.9)
		body.scale = ONE * (1.0 + 0.18 * k + 0.06 * pump * k)
		for i = 1, 2 do self.eyes[i].scale = vec(1, 1.0 - 0.55 * k * pump, 1) end
		for i = 1, 6 do leg(i, (if (i - 1) % 3 == 0 then 1.2 else 0.5) * k * (0.8 + 0.2 * pump)) end
		body.pos = vec(0, 0.03 * k, 0)
		body.rot = vec(-0.08 * k, 0, 0)
	end

	-- A deep, theatrical bow, held a beat, then back up. Repeat for the crowd.
	function G.bow(g: number)
		local c = g % 2.4
		local k = ease(clamp(c / 0.7, 0, 1)) * (1.0 - ease(clamp((c - 1.4) / 0.6, 0, 1)))
		body.rot = vec(0.55 * k, 0, 0)
		body.pos = vec(0, -0.04 * k, 0)
		leg(1, 0.6 * k, 0.8 * k)
		leg(4, 0.3 * k, -0.4 * k)
		for i = 1, 2 do self.eyes[i].scale = vec(1, 1.0 - 0.8 * k, 1) end
	end

	-- Headbanging to music only it can hear.
	function G.headbang(g: number)
		local b = sin(g * TAU * 2.4)
		body.rot = vec(0.28 * b, 0, 0.06 * sin(g * TAU * 0.6))
		body.pos = vec(0, 0.03 * abs(b), 0)
		for i = 1, 2 do self.eyes[i].scale = vec(1, 0.15, 1) end
		for i = 1, 6 do leg(i, if (i - 1) % 3 == 0 then 0.25 * abs(b) else 0.0) end
	end

	-- Can't even be bothered: a long stretch and an enormous yawn, then sleepy lids.
	function G.yawn(g: number)
		local c = g % 3.2
		local k = sin(clamp(c / 1.6, 0, 1) * pi)
		self.mouth.size = self.mouth_size * vec(1.0 + 0.6 * k, 1.0 + 2.2 * k, 1.0 + 1.5 * k)
		self.mouth.pos = vec(0, 0.345 - 0.04 * k, 0.485)
		body.scale = vec(1.0 - 0.04 * k, 1.0 + 0.12 * k, 1.0 - 0.04 * k)
		body.rot = vec(-0.2 * k, 0, 0)
		for i = 1, 2 do self.eyes[i].scale = vec(1, max(0.1, 0.55 - 0.5 * k), 1) end
		for i = 1, 6 do leg(i, if (i - 1) % 3 == 0 then 0.6 * k else 0.0) end
	end

	-- Original: bulging rolling eyes, tongue out, a wheezing cackle.
	function G.cackle(g: number)
		show("tonguep")
		-- Mismatched eyes bulge and roll on their own, a little cross-eyed.
		for i = 1, 2 do
			local e = self.eyes[i]
			local j = i - 1
			e.scale = ONE * (if j == 0 then 1.45 else 1.95) * (1.0 + 0.07 * sin(g * 9.0 + j * 2.0))
			look(i, vec((if j == 0 then 0.022 else -0.018) + sin(g * (5.0 + j * 3.1)) * 0.025, cos(g * (4.0 + j * 2.3)) * 0.03, 0))
		end
		self.tongue.size = vec(0.12, 0.04, 0.2 + 0.07 * abs(sin(g * 6.0)))
		-- A wheezing cackle: bounce, sway and squash.
		local squash = sin(g * 14.0) * 0.05
		body.pos = vec(0, abs(sin(g * 7.0)) * 0.06, 0)
		body.rot = vec(0, 0, sin(g * 3.5) * 0.12)
		body.scale = vec(1.0 + squash, 1.0 - squash, 1.0 + squash)
		for i, l in self.legs do l.rot = vec(l.rot.x, sin(g * 11.0 + (i - 1)) * 0.35, l.rot.z) end
	end

	local function gloat(dt: number)
		self.gloat_time += dt
		local name = M.GLOATS[(self.gloat_style - 1) % #M.GLOATS + 1]
		G[name](self.gloat_time)
	end

	local function lay_step(dt: number)
		if self.lay_time < 0 then return end
		self.lay_time += dt
		-- Down into the knees, a brief squeeze, back up: a bell curve over LAY_TIME.
		local k = clamp(self.lay_time / LAY_TIME, 0, 1)
		local squat = sin(k * pi) * sin(k * pi)
		body.pos -= vec(0, 0.06 * squat, 0)
		body.scale = vec(1.0 + 0.05 * squat, 1.0 - 0.08 * squat, 1.0 + 0.05 * squat)
		body.rot = vec(-0.12 * squat, body.rot.y, body.rot.z)
		for i, l in self.legs do l.rot = vec(l.rot.x, l.rot.y, (if i <= 3 then -1 else 1) * 0.35 * squat) end
		for _, eye in self.eyes do eye.scale = vec(eye.scale.x, 1.0 - 0.82 * clamp(squat * 1.6, 0, 1), eye.scale.z) end
		if k >= 1.0 then
			self.lay_time = -1.0
			body.scale = ONE
			body.rot = vec(0, body.rot.y, body.rot.z)
			for _, l in self.legs do l.rot = vec(l.rot.x, l.rot.y, 0) end
			for _, eye in self.eyes do eye.scale = vec(eye.scale.x, 1.0, eye.scale.z) end
		end
	end

	local function start_dying()
		self.dead_time = 0.0
		self.marker.visible = false
		self.lay_time = -1.0
		body.scale = ONE
		body.rot = vec(0, body.rot.y, body.rot.z)
		for _, l in self.legs do l.rot = vec(l.rot.x, l.rot.y, 0) end
		for _, eye in self.eyes do eye.scale = vec(eye.scale.x, 1.0, eye.scale.z) end
	end

	-- The burnt husk crumbles: legs, wings and head drop off gently and stay where they land.
	local function fall_apart()
		local rng = Rng.new(kind * 977 + math.floor(root.pos.x * 31.0 + root.pos.z * 17.0))
		local head = self.head
		head.parent = body
		head.kids = {}
		table.insert(body.kids, head)
		for i = #body.kids, 1, -1 do
			local n = body.kids[i]
			if n ~= head and (n.id or table.find(self.eyes, n)) and n.pos.z > 0.2 and n.pos.y > 0.3 then
				table.remove(body.kids, i)
				n.parent = head
				n.pos = n.pos - head.pos
				table.insert(head.kids, n)
			end
		end
		local loose = { head }
		for _, l in self.legs do table.insert(loose, l) end
		for _, w in self.wings do table.insert(loose, w) end
		for _, n in loose do
			Rig.detach(n)
			local out = n.pos - root.pos
			out = vec(out.x, 0, out.z)
			if magnitude(out) > 0.01 then
				out = normalize(out)
			else
				local a = rng.float() * TAU
				out = vec(cos(a), 0, -sin(a))
			end
			local speed = rng.range(0.12, 0.35) * (if n == head then 0.6 else 1.0)
			table.insert(self.pieces, {
				node = n, v = out * speed + vec(0, rng.range(0.1, 0.4), 0),
				spin = vec(rng.range(-1.5, 1.5), rng.range(-1, 1), rng.range(-1.5, 1.5)), floor = if n == head then 0.2 else 0.08,
			})
		end
	end

	local function die(dt: number)
		if self.dead_time < 0 then start_dying() end
		self.dead_time += dt
		local t = self.dead_time
		-- Blown up and over: a hop with a half somersault, landing on its back.
		local flip = smoothstep(0.0, 0.5, t)
		local angle = pi * flip
		-- Once the fire dies down the husk sags flat.
		local slump = smoothstep(2.9, 4.2, t)
		body.rot = vec(body.rot.x, body.rot.y, angle)
		body.pos = vec(0.37 * sin(angle), 0.37 - 0.37 * cos(angle) - 0.14 * flip + sin(clamp(t / 0.5, 0, 1) * pi) * 0.55 - 0.1 * slump, 0)
		body.scale = vec(1.0 + 0.1 * slump, 1.0 - 0.22 * slump, 1.0 + 0.1 * slump)
		-- Scorched black within a blink; the embers in the char glow out.
		local glow = if t < 0.8 then 0.3 elseif t < 1.6 then 0.15 else 0
		if (self.char_glow or -1) ~= glow then
			self.char_glow = glow
			for _, l in self.leaves do
				if l == self.marker or l.parent == self.hex then continue end
				world.set(l.id, { color = CHAR, emissive = glow })
				l.charred = true
			end
		end
		for i, l in self.legs do
			if l.parent ~= body then continue end
			l.rot = vec(sin(t * 28.0 + (i - 1) * 1.7) * 0.7 * clamp(t - 0.45, 0, 1) * exp(-t * 1.3), l.rot.y, l.rot.z)
		end
		-- The upturned belly burns: the game draws its fire from fire_left.
		self.fire_left = clamp((3.6 - t) / 1.0, 0, 1) * smoothstep(0.3, 0.6, t)
		self.smoke_left = clamp((4.6 - t) / 1.2, 0, 1) * smoothstep(0.4, 0.8, t)
		self.fire_at = root.pos + Rig.mul(Rig.euler(root.rot), vec(0, 0.52 - 0.1 * slump, 0))
		if t >= 3.0 and #self.pieces == 0 then fall_apart() end
		for _, p in self.pieces do
			local n = p.node
			local v: vector = p.v
			if v == ZERO then continue end
			v -= vec(0, 5.0 * dt, 0)
			n.pos += v * dt
			local len = magnitude(p.spin)
			if len > 0 then
				local m = axis_angle(p.spin / len, len * dt)
				local r = Rig.euler(n.rot)
				n.rot = Rig.to_euler({ x = Rig.mul(m, r.x), y = Rig.mul(m, r.y), z = Rig.mul(m, r.z) })
			end
			if n.pos.y < p.floor then
				n.pos = vec(n.pos.x, p.floor, n.pos.z)
				v = if abs(v.y) < 1.2 then ZERO else vec(v.x * 0.4, -v.y * 0.3, v.z * 0.4)
			end
			p.v = v
		end
	end

	-- How big the dance is. Joep (25 December 2026): at 1 the bugs moved too
	-- wildly.
	local DANCE = 0.4
	-- A walking bug sways from side to side, one way on every beat: metres, and
	-- radians of roll.
	local SWAY, ROLL = 0.035, 0.07
	-- To the music (`music.groove`): into the knees on every beat, the weight
	-- from side to side, and the legs of a walking bug on the beat.
	local function dance(g: any, moving: boolean, who: number)
		local a = g.amount * DANCE
		if a <= 0 then return end
		local dip = (1 - g.phase) * (1 - g.phase) * a
		local side = cos(g.beats * pi + who * pi) * a
		if moving then
			local sway = cos(g.beats * pi + who * pi) * g.amount
			body.pos -= vec(sway * SWAY, 0.025 * dip, 0)
			body.rot = vec(body.rot.x, body.rot.y, body.rot.z + sway * ROLL)
			return
		end
		body.pos -= vec(side * 0.03, 0.05 * dip, 0)
		body.rot = vec(body.rot.x, body.rot.y, body.rot.z + side * 0.09)
		if self.lay_time < 0 then body.scale = vec(1 + 0.04 * dip, 1 - 0.08 * dip, 1 + 0.04 * dip) end
		-- Three legs tap while the other three stand.
		for i, l in self.legs do
			local tap = if (i % 2 == 0) == (side > 0) then abs(side) else 0
			l.rot = vec(l.rot.x + tap * 0.25, l.rot.y, l.rot.z)
		end
	end

	function self.animate(dt: number, moving: boolean, heading: number, alive: boolean, g: any, who: number)
		-- A walk is two steps a turn of the phase: to music, the tempo nearest
		-- to its own pace, so the feet land on the beat.
		local pace = 18.0
		if g.amount > 0 then
			local turns = max(1, math.floor(pace * g.period / TAU + 0.5))
			pace += (turns * TAU / g.period - pace) * g.amount
		end
		self.phase += dt * (if moving then pace else 2.4)
		if moving and g.amount > 0.5 then
			-- And in step with it: slide the feet onto the beat, never a jump.
			local turns = max(1, math.floor(18.0 * g.period / TAU + 0.5))
			local off = (g.beats * turns * TAU - self.phase + pi) % TAU - pi
			self.phase += clamp(off, -2.0 * dt, 2.0 * dt)
		end
		if not alive then
			self.hex.visible = false
			die(dt)
			return
		end
		self.hex.visible = self.cursed
		if self.cursed then
			self.hex.rot = vec(0, self.hex.rot.y + dt * 4.0, 0)
			self.hex.pos = vec(0, 0.95 + sin(self.phase * 0.3) * 0.04, 0)
		end
		root.rot = vec(0, lerp_angle(root.rot.y, heading, 1.0 - exp(-dt * 14)), 0)
		local ph = self.phase
		body.pos = vec(0, sin(ph) * (if moving then 0.035 else 0.012), 0)
		body.rot = vec(body.rot.x, body.rot.y, sin(ph * 0.5) * (if moving then 0.055 else 0.015))
		for i, l in self.legs do l.rot = vec(l.rot.x, sin(ph + ((i - 1) % 2) * pi) * (if moving then 0.5 else 0.04), l.rot.z) end
		for i, w in self.wings do w.rot = vec(w.rot.x, w.rot.y, (if i == 1 then 1 else -1) * (0.15 + sin(ph * 2) * 0.12)) end
		if not self.gloating then
			if self.lay_time < 0 then body.scale = ONE end
			dance(g, moving, who)
		end
		lay_step(dt)
		if self.gloating then gloat(dt) end
	end

	-- Move every piece's entity (and every loose piece of a husk).
	function self.flush(shown: boolean)
		Rig.flush(root, shown)
		for _, p in self.pieces do Rig.flush(p.node, shown) end
	end

	function self.hide()
		Rig.hide(root)
		Rig.hide(self.head)
		for _, l in self.legs do Rig.hide(l) end
		for _, w in self.wings do Rig.hide(w) end
	end

	return self
end

return M
