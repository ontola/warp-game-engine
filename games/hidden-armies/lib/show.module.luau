--!strict
-- What the TV shows: figures on their cells, every move as a heavy slide,
-- every battle as a short film (approach, both figures turn face up, the
-- clash in the winner's own style, the loser topples and shatters, a last
-- look at the winner) and the camera that follows it. The rules have already
-- decided the outcome when a film starts; this only tells it. Everything
-- here runs on game time, so a replay shows the same film. lib/tv draws the
-- overlay.
local R = require("lib/rules")
local F = require("lib/figures")
local B = require("lib/board")

local v = vector.create
local sin, cos, pi, max, min, clamp = math.sin, math.cos, math.pi, math.max, math.min, math.clamp
local normalize, magnitude, cross = vector.normalize, vector.magnitude, vector.cross

local M = {}

local HIDDEN = v(0, -20, 0)
M.SCALE = F.SCALE
local UP = v(0, 1, 0)

local function key(id): string return tostring(id) end
local function ease(t: number): number
	t = clamp(t, 0, 1)
	return t * t * (3 - 2 * t)
end
local function lerp(a: any, b: any, t: number): any return a + (b - a) * t end
local function phase(t: number, a: number, b: number): number return clamp((t - a) / (b - a), 0, 1) end

local function face(d: vector): number
	return math.atan2(-d.x, -d.z)
end

function M.new()
	return {
		busy = false, ev = nil, t0 = 0, fired = {}, len = 0,
		caption = "", sub = "", caption_at = 0, tone = "",
		cam = { pos = v(0, 9, 10), target = v(0, 0, 0), fov = 42, cut = true },
		battle = false, intro_at = 0, side = v(1, 0, 0), aside = {}, rubble = {}, shake = 0, shake_at = 0, flash = nil,
	}
end

-- Put one look of a piece on show (or none).
local function show_look(state, p, look: string, pos: vector, rot: vector, size: number?)
	local f = state.figs[key(p.id)]
	if not f then return end
	local want = look
	if f.vis ~= want then
		world.set(f.hidden, { visible = want == "hidden" })
		world.set(f.patch, { visible = want == "hidden" })
		world.set(f.shown, { visible = want == "shown" })
		f.vis = want
	end
	local id = if want == "shown" then f.shown else f.hidden
	if want == "none" then return end
	world.set(id, { pos = pos, rot = rot, size = (size or 1) * F.size(if want == "shown" then p.kind else "bearer") })
end

-- The armies sway to the music like two choirs, each in its own turn. A
-- whole army moves as one, so nothing about a hidden figure shows.
local function sway(state, team: number): (number, number)
	local much = state.groove and state.groove.amount * (state.show.calm or 0) or 0
	if much <= 0 then return 0, 0 end
	local wave = sin(pi * (state.groove.beats + team))
	return 0.06 * much * max(0, wave), 0.05 * much * wave
end

local function rest(state, p)
	local f = state.figs[key(p.id)]
	if not f then return end
	if not p.alive then
		show_look(state, p, "none", HIDDEN, v(0, 0, 0))
		return
	end
	if p.revealed and not state.show.busy then f.open = true end
	local up, roll = sway(state, p.team)
	show_look(state, p, if f.open then "shown" else "hidden", B.cell(p.x, p.y) + v(0, up, 0), v(0, B.yaw(p.team), roll))
end

-- Every figure where the rules say, with no film running.
function M.settle(state)
	for _, p in state.g.pieces do
		local f = state.figs[key(p.id)]
		if f then f.open = p.revealed end
		rest(state, p)
	end
end

local function say(state, caption: string, sub: string?, tone: string?)
	local s = state.show
	s.caption, s.sub, s.caption_at, s.tone = caption, sub or "", game.time(), tone or ""
end

function M.intro(state)
	local s = state.show
	s.intro_at = game.time()
	s.busy = true
	s.ev = { kind = "intro" }
	s.t0 = game.time()
	s.len = 4.2
	s.fired = {}
	say(state, "To battle!", "The Sun army moves first", "sun")
	sound.play("next_round", { db = -6 })
end

-- The camera films a battle from beside it, on the side with the fewest
-- figures in the way; those few step out of the shot until it is over.
local function choose_side(state, ev)
	local to = B.cell(ev.tx, ev.ty)
	local d = normalize(to - B.cell(ev.fx, ev.fy))
	local mid = to - d * 0.5
	local best, best_side = nil, cross(d, UP)
	for _, side in { cross(d, UP), -cross(d, UP) } do
		local aside, n = {}, 0
		for _, p in state.g.pieces do
			if p.alive and p.id ~= ev.id and p.id ~= ev.defender then
				local at = B.cell(p.x, p.y) - mid
				local out, along = vector.dot(at, side), math.abs(vector.dot(at, d))
				if out > 0.5 and out < 4.2 and along < 1.9 then
					aside[p.id] = true
					n += 1
				end
			end
		end
		-- From the sunny side, unless it is much more crowded.
		local cost = n * 0.35 - vector.dot(side, B.SUN) * 2
		if best == nil or cost < best then
			best, best_side = cost, side
			state.show.aside = aside
		end
	end
	state.show.side = best_side
end

local function shake(s, amount: number)
	s.shake, s.shake_at = amount, game.time()
end

-- A burst of light in the scene, gone in `life` seconds.
local function flash(s, pos: vector, color: string, intensity: number, life: number)
	s.flash = { pos = pos, color = color, intensity = intensity, life = life, at = game.time() }
end

-- The film's own lights, for lights.set.
function M.lights(state): { any }
	local f = state.show.flash
	if not f then return {} end
	local k = 1 - (game.time() - f.at) / f.life
	if k <= 0 then
		state.show.flash = nil
		return {}
	end
	return { { pos = f.pos, color = f.color, intensity = f.intensity * k * k, range = 9 } }
end

-- How long the approach takes for a run of `cells`.
local function approach(cells: number): number
	return 0.45 + 0.13 * cells
end

function M.play(state, ev)
	local s = state.show
	s.ev = ev
	s.t0 = game.time()
	s.fired = {}
	s.busy = true
	local cells = math.abs(ev.tx - ev.fx) + math.abs(ev.ty - ev.fy)
	if ev.kind == "move" then
		s.len = approach(cells) + 0.15
		s.battle = false
		sound.play(if ev.dash then "dash" else "step", { at = B.cell(ev.fx, ev.fy), db = -8 })
	else
		local a = approach(cells)
		s.a = a
		s.len = a + (if ev.why == "crown" then 8 else 5.4)
		s.battle = true
		choose_side(state, ev)
	end
end

-- ------------------------------------------------------------ lightning

-- Two jagged strands between two points, a new shape for every `beat`.
local JOINTS = 9
local function lightning(s, from: vector, to: vector, on: boolean, beat: number)
	if not on then
		if s.arcs then
			for _, id in s.arcs do world.remove(id) end
			s.arcs = nil
		end
		return
	end
	if not s.arcs then
		s.arcs = {}
		for i = 1, JOINTS * 2 do s.arcs[i] = world.spawn("cube", { pos = HIDDEN, size = 0.02, color = "#bfe6ff", emissive = 6, solid = false, surface = false, tag = "rubble" }) end
	end
	local function noise(k: number): number return (sin(k * 12.9898 + beat * 78.233) * 43758.5453) % 1 - 0.5 end
	for strand = 0, 1 do
		local a = from
		for i = 1, JOINTS do
			local u = i / JOINTS
			local wide = sin(u * pi) * (0.22 + strand * 0.16)
			local k = strand * 40 + i * 3
			local b = lerp(from, to, u) + v(noise(k), noise(k + 1), noise(k + 2)) * wide
			local d = b - a
			local l = magnitude(d)
			local thick = if strand == 0 then 0.026 else 0.012
			world.set(s.arcs[strand * JOINTS + i], { pos = (a + b) / 2, rot = v(math.asin(clamp(d.y / l, -1, 1)), face(d), 0), size = v(thick, thick, l * 1.04) })
			a = b
		end
	end
end

-- ------------------------------------------------------------ rubble

-- Stone chunks and torn plate thrown from `at`; they bounce, lie and sink away.
local function shatter(s, at: vector, team: number, seed: number)
	local plate = if team == 1 then "gold" else "silver"
	for i = 1, 11 do
		local k = seed * 11 + i
		local a = k * 2.399963
		local h = (sin(k * 12.9898) * 43758.5453) % 1
		local q = (sin(k * 78.233) * 12543.123) % 1
		local model = if i <= 4 then "shard_a" elseif i <= 8 then "shard_b" else `shard_{plate}`
		local size = 0.07 + 0.15 * h * h
		local id = world.spawn(`assets/court/{model}.glb`, { pos = at, size = size, rot = v(a, k, 0), solid = false, tag = "rubble" })
		table.insert(s.rubble, { id = id, pos = at + v(cos(a), 0.3, sin(a)) * 0.08, vel = v(cos(a) * (0.6 + 1.7 * q), 1.2 + 2.6 * h, sin(a) * (0.6 + 1.7 * q)), rot = v(a, k, 0), spin = v(9 * (h - 0.5), 8 * (q - 0.5), 9 * (q - h)) * 2, size = size, age = 0 })
	end
end

local function tumble(s, dt: number)
	for i = #s.rubble, 1, -1 do
		local c = s.rubble[i]
		c.age += dt
		c.vel -= v(0, 9.8 * dt, 0)
		c.pos += c.vel * dt
		local on_dais = math.abs(c.pos.x) < 4.4 and math.abs(c.pos.z) < 4.4
		local floor = (if on_dais then B.TOP else 0) + c.size * 0.28
		if c.pos.y < floor and c.vel.y < 0 then
			c.pos = v(c.pos.x, floor, c.pos.z)
			c.vel = if c.vel.y < -0.8 then v(c.vel.x * 0.55, -c.vel.y * 0.32, c.vel.z * 0.55) else v(0, 0, 0)
			c.spin = if c.vel.y > 0 then c.spin * 0.5 else v(0, 0, 0)
		end
		c.rot += c.spin * dt
		local left = clamp((2.9 - c.age) / 0.6, 0, 1)
		if left <= 0 then
			world.remove(c.id)
			table.remove(s.rubble, i)
		else
			world.set(c.id, { pos = c.pos, rot = c.rot, size = c.size * left })
		end
	end
end

-- ------------------------------------------------------------ battle film

local function once(s, name: string, at: number, t: number): boolean
	if t >= at and not s.fired[name] then
		s.fired[name] = true
		return true
	end
	return false
end

local function kind_name(k: string): string
	local K = R.KINDS[k]
	if K.rank > 0 then return `{K.name} {K.rank}` end
	return K.name
end

local function battle(state, t: number)
	local s = state.show
	local ev = s.ev
	local g = state.g
	local att = R.piece(g, ev.id)
	local def = R.piece(g, ev.defender)
	local fa, fd = state.figs[key(att.id)], state.figs[key(def.id)]
	local from, to = B.cell(ev.fx, ev.fy), B.cell(ev.tx, ev.ty)
	local d = normalize(to - from)
	local A = s.a
	local contact = to - d * 0.98
	local yawA, yawD = face(d), face(-d)
	local akind, dkind = ev.akind, ev.dkind
	local winner = ev.outcome -- attacker, defender, both
	local why = ev.why
	local top = to + v(0, 0.9, 0)
	-- Approach.
	local pa = lerp(from, contact, ease(phase(t, 0, A)))
	pa += v(0, math.abs(sin(phase(t, 0, A) * pi * math.max(1, math.floor(magnitude(contact - from) / 0.5)))) * 0.05, 0)
	local pd = to
	local ra, rd = v(0, yawA, 0), v(0, if R.KINDS[dkind].moves then yawD else B.yaw(def.team), 0)
	local sa, sd = 1, 1
	-- Reveal: each figure spins and grows into its true self.
	local function reveal(f, p, at: number, where: vector)
		if once(s, "open" .. p.id, at, t) then
			f.open = true
			fx.ring(where + v(0, 0.03, 0), { color = F.TEAMS[p.team].text, emissive = 1.2, radius = 0.8, life = 0.6, width = 0.04 })
			fx.particles(where + v(0, 0.1, 0), { preset = "dust", count = 24, speed = { 0.5, 1.4 } })
			flash(s, where + v(0, 1.2, 0) + s.side * 0.8, F.TEAMS[p.team].ember, 6000, 0.7)
			sound.play("card_flip", { at = top, db = -2 })
		end
	end
	if ev.kind == "battle" then
		if once(s, "say0", A * 0.5, t) then say(state, `{F.TEAMS[ev.team].name} attacks!`, "", if ev.team == 1 then "sun" else "moon") end
		reveal(fa, att, A + 0.15, contact)
		reveal(fd, def, A + 0.65, to)
		if once(s, "say1", A + 0.7, t) then say(state, `{kind_name(akind)}  vs  {kind_name(dkind)}`, "", "vs") end
	end
	-- Turning to face each other on reveal.
	local spinA = phase(t, A + 0.15, A + 0.45)
	local spinD = phase(t, A + 0.65, A + 0.95)
	if spinA > 0 and spinA < 1 then ra = v(0, yawA + (1 - ease(spinA)) * pi * 2, 0); sa = 1 + sin(spinA * pi) * 0.12 end
	if spinD > 0 and spinD < 1 then rd = v(0, rd.y + (1 - ease(spinD)) * pi * 2, 0); sd = 1 + sin(spinD * pi) * 0.12 end
	local C = A + 1.45 -- the clash starts
	local K = A + 2.55 -- the loser falls
	local loser = if winner == "attacker" then "defender" elseif winner == "defender" then "attacker" else "both"
	local wkind = if winner == "attacker" then akind elseif winner == "defender" then dkind else akind
	local hitpos = (contact + to) / 2 + v(0, 0.85, 0)
	-- The clash, in the winner's style.
	if why == "crown" then
		if once(s, "c1", C, t) then say(state, "The Crown is taken!", "", "gold") end
		pa = lerp(contact, contact + d * 0.25, sin(phase(t, C, C + 0.3) * pi))
	elseif why == "trap" then
		pa = lerp(contact, contact + d * 0.2, ease(phase(t, C, C + 0.4)))
		if once(s, "fuse", C, t) then
			sound.play("lava_sizzle", { at = to, db = -6 })
			fx.particles(to + v(0, 0.80, 0), { preset = "sparks", size = { 0.014, 0.005 }, count = 60, duration = 0.7, speed = { 0.5, 1.6 } })
			flash(s, to + v(0, 1, 0), "#ffb060", 2500, 0.8)
		end
		if once(s, "boom", C + 0.7, t) then
			-- The kegs go: a fireball, burning splinters, a cloud of black smoke.
			local heart = to + v(0, 0.45, 0)
			B.fire(heart, UP, { count = 420, radius = 0.22, spread = 1.6, speed = { 1.0, 6.5 }, life = { 0.3, 0.95 }, size = { 0.24, 0.62 }, glow = 16000 })
			fx.particles(heart, { preset = "burning", count = 46, spread = 1.4, speed = { 2, 6.5 }, life = { 0.6, 1.4 }, size = { 0.022, 0.010 }, direction = UP })
			fx.particles(heart, { preset = "dust", count = 150, radius = 0.25, spread = 1.5, speed = { 0.6, 2.6 }, life = { 1.2, 2.8 }, size = { 0.22, 0.75 }, color = "#2b2622c0", color_end = "#4a443e00", gravity = -0.7 })
			for k = 0, 1 do shatter(s, heart, def.team, 5 + k) end
			fx.particles(to + v(0, 0.4, 0), { preset = "embers", count = 60, speed = { 2, 6 }, life = { 0.8, 1.8 } })
			flash(s, to + v(0, 1.2, 0), "#ffa050", 16000, 0.9)
			shake(s, 0.16)
			sound.play("explosion_bang", { at = to })
			sound.play("explosion_rumble", { at = to, db = -4 })
			say(state, "BOOM!", `The powder trap takes the {R.KINDS[akind].name}`, "boom")
		end
	elseif why == "defuse" then
		pa = lerp(contact, contact + d * 0.25, ease(phase(t, C, C + 0.6)))
		if once(s, "snip", C + 0.6, t) then
			fx.particles(to + v(0, 0.80, 0), { preset = "sparks", size = { 0.014, 0.005 }, count = 25, duration = 0.3, speed = { 0.2, 0.8 } })
			fx.particles(to + v(0, 0.3, 0), { preset = "dust", count = 30, speed = { 0.3, 0.8 } })
			sound.play("hitmarker", { at = to, db = -6 })
			say(state, "Defused!", "The Sapper cuts the fuse", "win")
		end
	elseif wkind == "dragon" and winner ~= "both" then
		-- Fire breath from the dragon's head across the gap.
		local dragon_at = if winner == "attacker" then pa else pd
		local dir = if winner == "attacker" then d else -d
		local head = dragon_at + v(0, 1.62 * F.size("dragon"), 0) + dir * 0.44
		if once(s, "roar", C - 0.1, t) then sound.play("roar", { at = head, pitch = 0.7, db = 2 }); shake(s, 0.05) end
		local burn = phase(t, C, C + 1.0)
		local beat = math.floor(burn * 16)
		if burn > 0 and burn < 1 and not s.fired["f" .. beat] then
			s.fired["f" .. beat] = true
			local reach = 0.35 + burn * 0.55
			B.fire(head + dir * 0.06, normalize(dir - v(0, 0.42, 0)), { count = 70, radius = 0.05, spread = 0.13, speed = { 2.2, 2.6 + reach * 2.2 }, life = { 0.3, 0.6 }, size = { 0.07, 0.30 }, duration = 0.06, glow = 11000 })
			if burn > 0.3 then B.fire(head + dir * 0.8 - v(0, 0.55, 0), UP, { count = 26, radius = 0.28, spread = 0.5, speed = { 0.5, 1.6 }, life = { 0.4, 0.9 }, size = { 0.28, 0.05 } }) end
			flash(s, head + dir * 0.6 + s.side * 0.5, "#ff8a35", 7000, 0.4)
			fx.particles(head + dir * 0.5, { preset = "embers", count = 6, size = { 0.03, 0.01 }, direction = dir, speed = { 1, 2.5 }, life = { 0.6, 1.4 } })
		end
		if once(s, "fsnd", C, t) then sound.play("lava_sizzle", { at = head, db = 0 }) end
	elseif wkind == "wizard" and winner ~= "both" then
		-- A bolt from the staff.
		local w_at = if winner == "attacker" then pa else pd
		local dir = if winner == "attacker" then d else -d
		local staff = w_at + v(0, 2.34 * M.SCALE, 0) + cross(dir, UP) * 0.24 + dir * 0.21
		local target = (if winner == "attacker" then pd else pa) + v(0, 0.85, 0)
		if once(s, "charge", C, t) then
			sound.play("ion_burst", { at = staff, db = -4 })
			fx.particles(staff, { preset = "sparks", size = { 0.014, 0.005 }, count = 30, duration = 0.5, color = "#8fd0ff", speed = { 0.2, 0.6 } })
			s.bolt = world.spawn("sphere", { pos = staff, size = 0.16, color = "#bfe6ff", emissive = 6, solid = false, surface = false, tag = "fx" })
			flash(s, staff + s.side * 0.4, "#8fd0ff", 5000, 0.9)
		end
		if s.bolt then
			-- The light gathers, then jumps the gap as lightning.
			local u = phase(t, C, C + 0.5)
			world.set(s.bolt, { pos = staff + v(0, 0.02, 0), size = 0.04 + u * 0.07 + sin(t * 40) * 0.012 })
			local strike = t >= C + 0.5 and t < C + 1.0
			lightning(s, staff, target, strike, math.floor(t * 20))
			if once(s, "strike", C + 0.5, t) then
				sound.play("explosion_bang", { at = target, db = -6, pitch = 1.4 })
				shake(s, 0.10)
			end
			if strike then
				local beat = math.floor(t * 20)
				if once(s, "z" .. beat, 0, t) then
					flash(s, (staff + target) / 2 + s.side * 0.7, "#8fd0ff", 9000, 0.16)
					fx.particles(target, { preset = "sparks", size = { 0.014, 0.005 }, count = 26, color = "#a8dcff", speed = { 1, 3.4 } })
				end
			end
			if t >= C + 1.0 then
				lightning(s, staff, target, false, 0)
				world.remove(s.bolt)
				s.bolt = nil
				fx.particles(target, { preset = "dust", count = 40, speed = { 0.3, 1.2 }, size = { 0.08, 0.26 }, gravity = -0.6 })
			end
		end
	elseif why == "spy" then
		-- The spy slips under the dragon and strikes once.
		pa = lerp(contact, to - d * 0.55, ease(phase(t, C, C + 0.25)))
		if once(s, "stab", C + 0.25, t) then
			fx.particles(to + v(0, 0.75, 0), { preset = "sparks", size = { 0.014, 0.005 }, count = 60, speed = { 1, 3 } })
			shake(s, 0.06)
			sound.play("melee", { at = to, db = 0 })
			sound.play("roar", { at = to, pitch = 1.3, db = -4 })
			say(state, "The Spy slays the Dragon!", "", "win")
		end
	else
		-- Steel on steel: two lunges.
		for k = 0, 1 do
			local at = C + k * 0.45
			local u = phase(t, at, at + 0.35)
			if u > 0 and u < 1 then
				pa = contact + d * sin(u * pi) * 0.16
				pd = to - d * sin(u * pi) * 0.08
			end
			if once(s, "hit" .. k, at + 0.17, t) then
				fx.particles(hitpos, { preset = "sparks", size = { 0.014, 0.005 }, count = 45, speed = { 1.5, 4 }, direction = s.side + UP * 0.6 })
				flash(s, hitpos + s.side * 0.5, "#ffe2a8", 5000, 0.25)
				shake(s, 0.035 + k * 0.025)
				sound.play(if k == 0 then "melee" else "hit", { at = hitpos, db = -1, pitch = 0.9 + k * 0.15 })
			end
		end
	end
	-- Lean into it.
	ra = v(sin(phase(t, C, C + 0.3) * pi) * -0.14, ra.y, 0)
	-- The verdict and the fall.
	if why == "rank" or why == "tie" or why == "spy" then
		if once(s, "verdict", K - 0.1, t) then
			if winner == "both" then
				say(state, "Both fall!", "Equal ranks", "tie")
			elseif why == "rank" then
				local wk = if winner == "attacker" then akind else dkind
				say(state, `{R.KINDS[wk].name} wins!`, "", if (winner == "attacker") == (ev.team == 1) then "sun" else "moon")
			end
		end
	end
	local fall = phase(t, K, K + 0.5) ^ 2 -- like a falling tree: slow, then fast
	local function topple(p, pos: vector, rot: vector, dir: vector)
		return pos + v(0, -fall * 0.05, 0), v(rot.x + fall * 1.3 * (if dir.z > 0 then 1 else -1) * (if math.abs(dir.z) > 0.5 then 1 else 0), rot.y, fall * 1.3 * (if math.abs(dir.z) <= 0.5 then (if dir.x > 0 then -1 else 1) else 0))
	end
	local showA, showD = true, true
	if loser == "attacker" or loser == "both" then
		pa, ra = topple(att, pa, ra, -d)
		if t >= K + 0.5 then showA = false end
	end
	if loser == "defender" or loser == "both" then
		pd, rd = topple(def, pd, rd, d)
		if t >= K + 0.5 then showD = false end
	end
	if once(s, "shatter", K + 0.5, t) then
		for _, who in { "attacker", "defender" } do
			if loser == who or loser == "both" then
				local p = if who == "attacker" then att else def
				local base = if who == "attacker" then pa else pd
				local along = if who == "attacker" then -d else d
				-- It lies along its fall: stone and torn metal fly from all of it.
				for k = 0, 3 do
					local at = base + along * (0.15 + k * 0.33) + v(0, 0.2, 0)
					shatter(s, at, p.team, k)
					fx.particles(at, { preset = "dust", count = 90, radius = 0.12, speed = { 0.5, 2.2 }, size = { 0.10, 0.34 }, life = { 0.7, 1.7 }, gravity = 0.4 })
				end
				fx.particles(base + along * 0.6 + v(0, 0.3, 0), { preset = "sparks", size = { 0.014, 0.005 }, count = 40, speed = { 1.5, 4 } })
			end
		end
		shake(s, 0.09)
		sound.play("tumble", { at = to, db = -2 })
	end
	-- The winner steps into the cell and cheers.
	if winner == "attacker" then
		local u = ease(phase(t, K + 0.8, K + 1.3))
		if u > 0 then pa = lerp(contact, to, u) + v(0, sin(u * pi) * 0.05, 0) end
		if u >= 1 then ra = v(0, B.yaw(att.team), 0) end
	end
	if why == "crown" and t > K then
		-- Fireworks over the field.
		for k = 0, 8 do
			if once(s, "fw" .. k, K + k * 0.45, t) then
				local c = if ev.team == 1 then { "#ffcf6b", "#ff6a4a", "#fff2c2" } else { "#9cc4ff", "#e0ecff", "#6aa0ff" }
				local at = to + v(math.sin(k * 2.3) * 4, 4.5 + (k % 3) * 1.2, math.cos(k * 1.7) * 4)
				flash(s, at, c[1], 12000, 0.8)
				fx.particles(at, { preset = "sparks", count = 120, color = c[(k % 3) + 1], speed = { 2, 5 }, gravity = 2, glow = 3, life = { 0.8, 1.6 } })
				sound.play("explosion_bang", { at = at, db = -12, pitch = 1.6 })
			end
		end
	end
	show_look(state, att, if not showA then "none" elseif fa.open then "shown" else "hidden", pa, ra, sa)
	show_look(state, def, if not showD then "none" elseif fd.open then "shown" else "hidden", pd, rd, sd)
end

local function move_film(state, t: number)
	local s = state.show
	local ev = s.ev
	local p = R.piece(state.g, ev.id)
	local from, to = B.cell(ev.fx, ev.fy), B.cell(ev.tx, ev.ty)
	local cells = math.abs(ev.tx - ev.fx) + math.abs(ev.ty - ev.fy)
	local u = phase(t, 0, approach(cells))
	local pos = lerp(from, to, ease(u)) + v(0, math.abs(sin(u * pi * cells)) * 0.10, 0)
	local yaw = face(normalize(to - from))
	if u >= 1 then yaw = B.yaw(p.team) end
	local f = state.figs[key(p.id)]
	if ev.dash then f.open = true end
	show_look(state, p, if f.open then "shown" else "hidden", pos, v(0, yaw, 0))
end

-- ------------------------------------------------------------ marks

-- Lit tiles just over the slabs: where the last move came from, and for
-- somebody on a controller (tv_team) the cursor and where a piece may go.
local GLOW = { sun = "#f2b24a", moon = "#9cc4ff", hit = "#ff4a22", bone = "#fff0d0" }

-- Every look that first shows during play: a new one rebuilds the renderer,
-- which stalls the game for seconds.
function M.warm()
	for _, c in GLOW do world.warm("cube", { color = c, emissive = 2.5, surface = false }) end
	for _, t in F.TEAMS do world.warm("cube", { color = t.text, emissive = 1.2 }) end
end

function M.marks(state, tv_team: number)
	local g, s = state.g, state.show
	local want = {}
	local function mark(x: number, y: number, size: number, color: string)
		table.insert(want, { pos = B.cell(x, y) + v(0, 0.006, 0), size = v(size, 0.012, size), color = color })
	end
	if g.phase == "play" and not s.busy then
		if g.last then mark(g.last.fx, g.last.fy, 0.34, if g.last.team == 1 then GLOW.sun else GLOW.moon) end
		if tv_team > 0 and g.turn == tv_team then
			local c = state.cursor
			local p = if c.sel ~= 0 then R.piece(g, c.sel) else nil
			if p then
				for _, m in R.moves(g, p) do
					mark(m[1], m[2], if m[3] then 0.94 else 0.5, if m[3] then GLOW.hit elseif tv_team == 1 then GLOW.sun else GLOW.moon)
				end
				mark(p.x, p.y, 0.96, if tv_team == 1 then GLOW.sun else GLOW.moon)
			end
			mark(c.x, c.y, 0.90, GLOW.bone)
		end
	end
	s.marks = s.marks or {}
	for i = 1, max(#want, #s.marks) do
		local w = want[i]
		if not s.marks[i] then
			s.marks[i] = world.spawn("cube", { pos = HIDDEN, size = v(0.3, 0.012, 0.3), color = GLOW.bone, emissive = 2.5, surface = false, solid = false, visible = false, tag = "mark" })
		end
		if w then
			world.set(s.marks[i], { pos = w.pos, size = w.size, color = w.color, visible = true })
		else
			world.set(s.marks[i], { visible = false })
		end
	end
end

-- ------------------------------------------------------------ camera

local function overview(state, t: number): (vector, vector, number)
	local g = state.g
	if g.phase == "setup" then
		-- Low behind the Sun army, the Moon castle across the field.
		local a = sin(t * 0.07) * 0.5
		return v(sin(a) * 9.4, 3.3, cos(a) * 9.4), v(0, 1.2, -1.5), 46
	end
	if g.phase == "over" and g.last then
		local at = B.cell(g.last.tx, g.last.ty)
		local a = t * 0.1
		local c = at * 0.5
		return c + v(sin(a) * 7.6, 3.6, cos(a) * 7.6), c + v(0, 1.0, 0), 46
	end
	local sway = sin(t * 0.05) * 1.0
	return v(sway, 7.7, 10.3), v(sway * 0.3, 0.2, -0.75), 45
end

local function direct(state, dt: number)
	local s = state.show
	local t = game.time()
	local pos, target, fov = overview(state, t)
	local cut = false
	local stop, focus = 0, 0
	if s.busy and s.ev and s.ev.kind == "intro" then
		-- Along the Sun army's line, then up to the overview.
		local u = ease((t - s.t0 - 0.9) / 3.0)
		local w = t - s.t0
		pos = lerp(v(-4.6 + w * 0.5, 1.35, 5.4), pos, u)
		target = lerp(v(1.5 + w * 0.5, 1.5, -2.5), target, u)
		if not s.incam then
			s.incam = true
			cut = true
		end
	elseif s.busy and s.ev and s.ev.kind == "move" then
		local p = R.piece(state.g, s.ev.id)
		local at = B.cell(p.x, p.y)
		target = lerp(target, at, 0.35)
	elseif s.busy and s.battle then
		local ev = s.ev
		local from, to = B.cell(ev.fx, ev.fy), B.cell(ev.tx, ev.ty)
		local d = normalize(to - from)
		local u = t - s.t0
		if u < s.a * 0.8 then
			target = lerp(target, to, 0.5)
		else
			local side = s.side
			local mid = to - d * 0.49
			local k = (u - s.a) * 0.10
			local floor = v(0, B.TOP, 0)
			local ground = mid - v(0, mid.y, 0) + floor
			pos = ground + side * (3.35 - k) + v(0, 0.62 + k * 0.3, 0) - d * 0.55
			target = ground + v(0, 0.84, 0)
			fov = 36
			stop, focus = if game.phone() then 0 else 3.2, magnitude(pos - target)
			-- A last look up at whoever is left standing.
			if u > s.a + 3.75 and ev.outcome ~= "both" and ev.why ~= "crown" then
				local w = to
				local ahead = v(0, 0, if (ev.outcome == "attacker") == (ev.team == 1) then -1 else 1)
				local h = (u - s.a - 3.75) * 0.12
				pos = w + side * (1.75 - h) + ahead * 1.15 + v(0, 0.42, 0)
				target = w + v(0, 0.92, 0)
				fov = 40
				focus = magnitude(pos - target)
			end
			if not s.incam then
				s.incam = true
				cut = true
			end
			if s.ev.why == "crown" and u > s.a + 3 then
				local a = (u - s.a - 3) * 0.25
				pos = to + v(sin(a) * 5.5, 1.2 + a * 1.2, cos(a) * 5.5)
				target = to + v(0, 1.8, 0)
				fov = 50
				stop = 0
			end
		end
	end
	if not s.busy then s.incam = false end
	local c = s.cam
	if cut or c.cut then
		c.pos, c.target, c.fov = pos, target, fov
		c.cut = false
		cut = true
	else
		local k = 1 - math.exp(-dt * 2.6)
		c.pos = lerp(c.pos, pos, k)
		c.target = lerp(c.target, target, k)
		c.fov = lerp(c.fov, fov, k)
	end
	-- A fixed shot for pictures: state.look = {pos, target, fov} from the console.
	if state.look then c.pos, c.target, c.fov, stop = state.look.pos, state.look.target, state.look.fov, 0 end
	-- Blows and blasts jolt the picture, not the camera's own path.
	local j = s.shake * math.exp(-(t - s.shake_at) * 7)
	local jolt = v(sin(t * 71) * j, sin(t * 83 + 1) * j, sin(t * 67 + 2) * j)
	for _, p in players.list() do
		if stop > 0 then
			camera.set(p.id, { pos = c.pos + jolt, target = c.target + jolt * 0.5, fov = c.fov, f_stop = stop, focus = focus })
		else
			camera.set(p.id, { pos = c.pos + jolt, target = c.target + jolt * 0.5, fov = c.fov, f_stop = 0 })
		end
		if cut then camera.cut(p.id) end
	end
end

function M.tick(state, dt: number)
	local s = state.show
	local g = state.g
	-- They stand still to watch a battle.
	state.groove = music.groove()
	local calm = if s.busy and s.ev and s.ev.kind == "battle" then 0 else 1
	s.calm = (s.calm or 0) + (calm - (s.calm or 0)) * (1 - math.exp(-6 * dt))
	if s.busy then
		local t = game.time() - s.t0
		if s.ev.kind == "battle" then
			battle(state, t)
		elseif s.ev.kind == "move" then
			move_film(state, t)
		end
		if t >= s.len then
			s.busy = false
			s.ev = s.ev and s.ev.kind ~= "intro" and s.ev or nil
			if s.bolt then world.remove(s.bolt); s.bolt = nil end
			lightning(s, HIDDEN, HIDDEN, false, 0)
			for _, p in g.pieces do
				local f = state.figs[key(p.id)]
				if f then f.open = p.revealed end
			end
			if g.phase == "over" then
				-- The game is over: every army shows what it was.
				for _, p in g.pieces do p.revealed = true end
				if g.winner == 0 then
					say(state, "A draw", if g.reason == "calm" then "No battle for 120 moves" else "Nobody can move", "tie")
				else
					local w, l = F.TEAMS[g.winner].name, F.TEAMS[3 - g.winner].name
					say(state, `{w} wins!`, if g.reason == "crown" then `The {l} Crown is taken` else `The {l} army cannot move`, if g.winner == 1 then "sun" else "moon")
				end
				sound.play("kill_confirm", { db = -2 })
			elseif s.battle then
				sound.play("pling", { db = -10 })
			end
			s.battle = false
		end
	end
	tumble(s, dt)
	-- Everything not in a film rests on its cell.
	local skip: { [number]: boolean } = {}
	if s.busy and s.ev and s.ev.id then
		skip[s.ev.id] = true
		if s.ev.defender then skip[s.ev.defender] = true end
	end
	for _, p in g.pieces do
		if skip[p.id] then
			continue
		elseif s.busy and s.battle and s.incam and s.aside[p.id] then
			show_look(state, p, "none", HIDDEN, v(0, 0, 0))
		else
			rest(state, p)
		end
	end
	direct(state, dt)
end

return M
