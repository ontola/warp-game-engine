--!strict
-- What the TV shows: figures on their cells, every move as a little hop,
-- every battle as a short film (approach, both figures turn face up, the
-- clash in the winner's own style, the loser topples and shatters), the
-- camera that follows it, and the HUD. The rules have already decided the
-- outcome when a film starts; this only tells it. Everything here runs on
-- game time, so a replay shows the same film.
local R = require("lib/rules")
local F = require("lib/figures")
local B = require("lib/board")

local v = vector.create
local sin, cos, pi, max, min, clamp = math.sin, math.cos, math.pi, math.max, math.min, math.clamp
local normalize, magnitude, cross = vector.normalize, vector.magnitude, vector.cross

local M = {}

local HIDDEN = v(0, -20, 0)
M.SCALE = 1.25 -- figures are modelled for a 0.8 m cell; the board's are 1 m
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
		battle = false, intro_at = 0, cheer = 0,
	}
end

-- Put one look of a piece on show (or none).
local function show_look(state, p, look: string, pos: vector, rot: vector, size: number?)
	local f = state.figs[key(p.id)]
	if not f then return end
	local want = look
	if f.vis ~= want then
		world.set(f.hidden, { visible = want == "hidden" })
		world.set(f.shown, { visible = want == "shown" })
		f.vis = want
	end
	local id = if want == "shown" then f.shown else f.hidden
	if want == "none" then return end
	world.set(id, { pos = pos, rot = rot, size = (size or 1) * M.SCALE })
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
	s.len = 2.6
	s.fired = {}
	say(state, "To battle!", "The Sun army moves first", "sun")
	sound.play("next_round", { db = -6 })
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
		s.len = a + (if ev.why == "crown" then 7.5 else 4.4)
		s.battle = true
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
	local contact = to - d * 0.8
	local yawA, yawD = face(d), face(-d)
	local akind, dkind = ev.akind, ev.dkind
	local winner = ev.outcome -- attacker, defender, both
	local why = ev.why
	local top = to + v(0, 0.35, 0)
	-- Approach.
	local pa = lerp(from, contact, ease(phase(t, 0, A)))
	pa += v(0, math.abs(sin(phase(t, 0, A) * pi * math.max(1, math.floor(magnitude(contact - from) / 0.5)))) * 0.06, 0)
	local pd = to
	local ra, rd = v(0, yawA, 0), v(0, if R.KINDS[dkind].moves then yawD else B.yaw(def.team), 0)
	local sa, sd = 1, 1
	-- Reveal: each figure spins and grows into its true self.
	local function reveal(f, p, at: number, where: vector)
		if once(s, "open" .. p.id, at, t) then
			f.open = true
			fx.ring(where + v(0, 0.03, 0), { color = F.TEAMS[p.team].text, emissive = 1.2, radius = 0.5, life = 0.5, width = 0.03 })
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
	if spinA > 0 and spinA < 1 then ra = v(0, yawA + (1 - ease(spinA)) * pi * 2, 0); sa = 1 + sin(spinA * pi) * 0.25 end
	if spinD > 0 and spinD < 1 then rd = v(0, rd.y + (1 - ease(spinD)) * pi * 2, 0); sd = 1 + sin(spinD * pi) * 0.25 end
	local C = A + 1.45 -- the clash starts
	local K = A + 2.55 -- the loser falls
	local loser = if winner == "attacker" then "defender" elseif winner == "defender" then "attacker" else "both"
	local wkind = if winner == "attacker" then akind elseif winner == "defender" then dkind else akind
	local hitpos = (contact + to) / 2 + v(0, 0.3, 0)
	-- The clash, in the winner's style.
	if why == "crown" then
		if once(s, "c1", C, t) then say(state, "The Crown is taken!", "", "gold") end
		pa = lerp(contact, contact + d * 0.25, sin(phase(t, C, C + 0.3) * pi))
	elseif why == "trap" then
		pa = lerp(contact, contact + d * 0.2, ease(phase(t, C, C + 0.4)))
		if once(s, "fuse", C, t) then
			sound.play("lava_sizzle", { at = to, db = -6 })
			fx.particles(to + v(0.07, 0.5, -0.04), { preset = "sparks", count = 40, duration = 0.6, speed = { 0.4, 1.2 } })
		end
		if once(s, "boom", C + 0.7, t) then
			fx.explosion(to + v(0, 0.3, 0), 0.8, 4)
			sound.play("explosion_bang", { at = to })
			sound.play("explosion_rumble", { at = to, db = -4 })
			say(state, "BOOM!", `The powder trap takes the {R.KINDS[akind].name}`, "boom")
		end
	elseif why == "defuse" then
		pa = lerp(contact, contact + d * 0.25, ease(phase(t, C, C + 0.6)))
		if once(s, "snip", C + 0.6, t) then
			fx.particles(to + v(0.07, 0.5, -0.04), { preset = "sparks", count = 25, duration = 0.3, speed = { 0.2, 0.8 } })
			fx.particles(to + v(0, 0.3, 0), { preset = "dust", count = 30, speed = { 0.3, 0.8 } })
			sound.play("hitmarker", { at = to, db = -6 })
			say(state, "Defused!", "The Sapper cuts the fuse", "win")
		end
	elseif wkind == "dragon" and winner ~= "both" then
		-- Fire breath from the dragon's head across the gap.
		local dragon_at = if winner == "attacker" then pa else pd
		local dir = if winner == "attacker" then d else -d
		local head = dragon_at + v(0, 0.55 * M.SCALE, 0) + dir * 0.3
		if once(s, "roar", C - 0.1, t) then sound.play("roar", { at = head, pitch = 0.7, db = 2 }) end
		local burn = phase(t, C, C + 1.0)
		local beat = math.floor(burn * 16)
		if burn > 0 and burn < 1 and not s.fired["f" .. beat] then
			s.fired["f" .. beat] = true
			local reach = 0.4 + burn * 0.7
			for k = 0, 5 do
				local u = k / 5 * reach
				fx.flame(head + dir * (0.1 + u) - v(0, u * 0.5, 0), 0.12 + u * 0.3, 0.22 + u * 0.4, 0.4)
			end
			if beat % 4 == 0 then fx.explosion(head + dir * (0.2 + reach) - v(0, reach * 0.5, 0), 0.22, 2) end
			fx.particles(head + dir * 0.1, { preset = "burning", count = 24, direction = dir - v(0, 0.35, 0), spread = 0.25, speed = { 1.5, 3 }, life = { 0.25, 0.5 } })
			fx.particles(head + dir * 0.5, { preset = "embers", count = 8, direction = dir, speed = { 1, 2.5 } })
		end
		if once(s, "fsnd", C, t) then sound.play("lava_sizzle", { at = head, db = 0 }) end
	elseif wkind == "wizard" and winner ~= "both" then
		-- A bolt from the staff.
		local w_at = if winner == "attacker" then pa else pd
		local dir = if winner == "attacker" then d else -d
		local staff = w_at + v(0, 0.66 * M.SCALE, 0) + cross(UP, dir) * -0.21
		local target = (if winner == "attacker" then pd else pa) + v(0, 0.32, 0)
		if once(s, "charge", C, t) then
			sound.play("ion_burst", { at = staff, db = -4 })
			fx.particles(staff, { preset = "sparks", count = 30, duration = 0.5, color = "#b98cff", speed = { 0.2, 0.6 } })
			s.bolt = world.spawn("sphere", { pos = staff, size = 0.16, color = "#d6b6ff", emissive = 6, solid = false, surface = false, tag = "fx" })
		end
		if s.bolt then
			local u = phase(t, C + 0.45, C + 0.85)
			local at = lerp(staff, target, u) + v(0, sin(u * pi) * 0.25, 0)
			world.set(s.bolt, { pos = at, size = 0.16 + sin(t * 40) * 0.03 })
			if u > 0 and u < 1 then fx.particles(at, { preset = "sparks", count = 6, color = "#c9a2ff", speed = { 0.1, 0.4 }, life = { 0.2, 0.4 } }) end
			if u >= 1 then
				world.remove(s.bolt)
				s.bolt = nil
				fx.explosion(target, 0.45, 3)
				fx.particles(target, { preset = "sparks", count = 50, color = "#c9a2ff", speed = { 1, 3 } })
				sound.play("explosion_bang", { at = target, db = -8, pitch = 1.4 })
			end
		end
	elseif why == "spy" then
		-- The spy slips under the dragon and strikes once.
		pa = lerp(contact, to - d * 0.12, ease(phase(t, C, C + 0.25)))
		if once(s, "stab", C + 0.25, t) then
			fx.particles(to + v(0, 0.35, 0), { preset = "sparks", count = 40, speed = { 1, 3 } })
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
				pa = contact + d * sin(u * pi) * 0.2
				pd = to - d * sin(u * pi) * 0.1
			end
			if once(s, "hit" .. k, at + 0.17, t) then
				fx.particles(hitpos, { preset = "sparks", count = 45, speed = { 1.5, 4 }, direction = cross(d, UP) })
				sound.play(if k == 0 then "melee" else "hit", { at = hitpos, db = -1, pitch = 0.9 + k * 0.15 })
			end
		end
	end
	-- Lean into it.
	ra = v(sin(phase(t, C, C + 0.3) * pi) * -0.25, ra.y, 0)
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
	local fall = phase(t, K, K + 0.35)
	local function topple(p, pos: vector, rot: vector, dir: vector)
		return pos + v(0, -fall * 0.05, 0), v(rot.x + fall * 1.3 * (if dir.z > 0 then 1 else -1) * (if math.abs(dir.z) > 0.5 then 1 else 0), rot.y, fall * 1.3 * (if math.abs(dir.z) <= 0.5 then (if dir.x > 0 then -1 else 1) else 0))
	end
	local showA, showD = true, true
	if loser == "attacker" or loser == "both" then
		pa, ra = topple(att, pa, ra, -d)
		if t >= K + 0.35 then showA = false end
	end
	if loser == "defender" or loser == "both" then
		pd, rd = topple(def, pd, rd, d)
		if t >= K + 0.35 then showD = false end
	end
	if once(s, "shatter", K + 0.35, t) then
		for _, who in { "attacker", "defender" } do
			if loser == who or loser == "both" then
				local p = if who == "attacker" then att else def
				local at = (if who == "attacker" then pa else pd) + v(0, 0.2, 0)
				fx.burst(at, { color = F.TEAMS[p.team].main, count = 22, speed = 2.6, life = 0.9, size = 0.07, gravity = 9 })
				fx.burst(at, { color = "#6b4428", count = 10, speed = 1.8, life = 0.8, size = 0.05, gravity = 9 })
				fx.particles(at, { preset = "dust", count = 20, speed = { 0.3, 1 } })
			end
		end
		sound.play("tumble", { at = to, db = -2 })
	end
	-- The winner steps into the cell and cheers.
	if winner == "attacker" then
		local u = ease(phase(t, K + 0.5, K + 0.9))
		if u > 0 then pa = lerp(contact, to, u) + v(0, sin(u * pi) * 0.12, 0) end
		if u >= 1 then ra = v(0, B.yaw(att.team), 0) end
	end
	local cheer = phase(t, K + 0.9, K + 1.5)
	if cheer > 0 and cheer < 1 then
		local hop = math.abs(sin(cheer * pi * 2)) * 0.12
		if winner == "attacker" then pa += v(0, hop, 0) elseif winner == "defender" then pd += v(0, hop, 0) end
	end
	if why == "crown" and t > K then
		-- Fireworks over the field.
		for k = 0, 8 do
			if once(s, "fw" .. k, K + k * 0.45, t) then
				local c = if ev.team == 1 then { "#ffcf6b", "#ff6a4a", "#fff2c2" } else { "#9cc4ff", "#e0ecff", "#6aa0ff" }
				local at = v(math.sin(k * 2.3) * 3, 3.2 + (k % 3) * 0.6, math.cos(k * 1.7) * 3)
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
	local pos = lerp(from, to, ease(u)) + v(0, math.abs(sin(u * pi * cells)) * 0.14, 0)
	local yaw = face(normalize(to - from))
	if u >= 1 then yaw = B.yaw(p.team) end
	local f = state.figs[key(p.id)]
	if ev.dash then f.open = true end
	show_look(state, p, if f.open then "shown" else "hidden", pos, v(0, yaw, 0))
end

-- ------------------------------------------------------------ camera

local function overview(state, t: number): (vector, vector, number)
	local g = state.g
	if g.phase == "setup" then
		local a = t * 0.05
		return v(sin(a) * 4, 10.5, 8.5 + cos(a) * 0.8), v(0, 0, 0.4), 44
	end
	if g.phase == "over" and g.last then
		local at = B.cell(g.last.tx, g.last.ty)
		local a = t * 0.1
		local c = at * 0.5
		return c + v(sin(a) * 7, 4.2, cos(a) * 7), c + v(0, 0.3, 0), 44
	end
	local sway = sin(t * 0.05) * 1.0
	return v(sway, 7.4, 8.6), v(sway * 0.3, 0, 0.6), 44
end

local function direct(state, dt: number)
	local s = state.show
	local t = game.time()
	local pos, target, fov = overview(state, t)
	local cut = false
	local stop, focus = 0, 0
	if s.busy and s.ev and s.ev.kind == "move" then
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
			local side = cross(d, UP)
			if side.z < 0 then side = -side end
			if math.abs(side.z) < 0.3 and side.x < 0 then side = -side end
			local mid = to - d * 0.4
			local k = (u - s.a) * 0.08
			pos = mid + side * (3.0 - k) + v(0, 1.05 + k * 0.4, 0) - d * 0.5
			target = mid + v(0, 0.42, 0)
			fov = 38
			stop, focus = 3.2, magnitude(pos - target)
			if not s.incam then
				s.incam = true
				cut = true
			end
			if s.ev.why == "crown" and u > s.a + 3 then
				local a = (u - s.a - 3) * 0.25
				pos = to + v(sin(a) * 4, 2.2 + a * 0.6, cos(a) * 4)
				target = to + v(0, 0.6, 0)
				fov = 44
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
	for _, p in players.list() do
		if stop > 0 then
			camera.set(p.id, { pos = c.pos, target = c.target, fov = c.fov, f_stop = stop, focus = focus })
		else
			camera.set(p.id, { pos = c.pos, target = c.target, fov = c.fov, f_stop = 0 })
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
	-- Everything not in a film rests on its cell.
	local skip: { [number]: boolean } = {}
	if s.busy and s.ev and s.ev.id then
		skip[s.ev.id] = true
		if s.ev.defender then skip[s.ev.defender] = true end
	end
	for _, p in g.pieces do
		if not skip[p.id] then rest(state, p) end
	end
	direct(state, dt)
end

-- ------------------------------------------------------------ HUD

local TONES = {
	sun = "#ffcf6b", moon = "#9cc4ff", vs = "#f4ead4", boom = "#ff8a3c", win = "#7ee0a1", tie = "#e6dccb", gold = "#ffd76a",
}

local function cell_quad(x: number, y: number, inset: number): { number }?
	local c = B.cell(x, y)
	local h = 0.5 - inset
	local pts = { c + v(-h, 0.005, -h), c + v(h, 0.005, -h), c + v(h, 0.005, h), c + v(-h, 0.005, h) }
	local out = {}
	for _, p in pts do
		local sx, sy = hud.project(p)
		if not sx then return nil end
		table.insert(out, sx)
		table.insert(out, sy)
	end
	return out
end

local function badge(text: string, x: number, y: number, s: number, team: number, big: boolean)
	local T = F.TEAMS[team]
	local size = (if big then 30 else 19) * s
	local w = math.max(hud.measure(text, size) + 14 * s, size * 1.25)
	local h = size * 1.25
	hud.box(x - w / 2, y - h, w, h, "#0d1020e0", h / 2)
	hud.box(x - w / 2 + 2 * s, y - h + 2 * s, w - 4 * s, h - 4 * s, T.text .. "33", h / 2)
	hud.text(text, x - w / 2, y - h + (h - size) * 0.45, { size = size, color = T.text, align = "center", width = w })
end

local function label(k: string): string
	local K = R.KINDS[k]
	if k == "crown" then return "CROWN" end
	if k == "trap" then return "TRAP" end
	return tostring(K.rank)
end

local function plate(state, team: number, x: number, y: number, s: number, right: boolean, mover)
	local g = state.g
	local T = F.TEAMS[team]
	local alive = 0
	for _, p in g.pieces do
		if p.alive and p.team == team then alive += 1 end
	end
	local active = g.phase == "play" and g.turn == team
	local w, h = 330 * s, 74 * s
	local x0 = if right then x - w else x
	hud.box(x0, y, w, h, "#0d1020d8", 16 * s)
	if active then hud.box(x0, y + h - 5 * s, w, 5 * s, T.text, 3 * s) end
	hud.text(string.upper(T.name), x0 + 18 * s, y + 9 * s, { size = 30 * s, color = T.text })
	local who = ""
	if team == 1 or team == 2 then
		local names = {}
		for _, id in state.teams[team].members do
			local p = players.get(id)
			if p and not p.bot then table.insert(names, p.name) end
		end
		who = if #names == 0 then "House general" else table.concat(names, " & ")
	end
	hud.text(who, x0 + 18 * s, y + 44 * s, { size = 20 * s, color = "#c9cbd8", width = w - 120 * s })
	hud.text(`{alive}`, x0 + w - 110 * s, y + 8 * s, { size = 34 * s, color = "#f4ead4", align = "right", width = 92 * s })
	hud.text("pieces", x0 + w - 110 * s, y + 46 * s, { size = 16 * s, color = "#a8adc4", align = "right", width = 92 * s })
	if g.phase == "setup" then
		local ready = state.teams[team].ready
		hud.text(if ready then "Ready" else "Setting up…", x0, y + h + 8 * s, { size = 20 * s, color = if ready then "#3ddc97" else "#ffb454", align = if right then "right" else "left", width = w })
	elseif active and not state.show.busy then
		local m = mover(team)
		hud.text(if m then `{m.name} to move` else "Thinking…", x0, y + h + 8 * s, { size = 20 * s, color = T.text, align = if right then "right" else "left", width = w })
	end
end

function M.draw(state, tv_team: number, mover)
	local sw, sh = hud.size()
	local s = sh / 1080
	local g = state.g
	local sh_ = state.show
	-- Rank badges over figures that are face up (and the controller army's own).
	for _, p in g.pieces do
		if p.alive then
			local f = state.figs[key(p.id)]
			local known = (f and f.open) or p.team == tv_team
			if known then
				local id = if f and f.open then f.shown else f.hidden
				local e = world.get(id)
				local at = if e then e.pos else B.cell(p.x, p.y)
				local x, y = hud.project(at + v(0, F.top(if f.open then p.kind else "bearer") * M.SCALE + 0.1, 0))
				if x and y then
					local big = sh_.busy and sh_.battle and (sh_.ev.id == p.id or sh_.ev.defender == p.id)
					badge(label(p.kind), x, y, s, p.team, big)
					if big then
						hud.text(R.KINDS[p.kind].name, x - 150 * s, y + 4 * s, { size = 24 * s, color = "#f4ead4", align = "center", width = 300 * s, outline = 3 * s, outline_color = "#0d1020" })
					end
				end
			end
		end
	end
	-- Controller cursor and the selected piece's moves.
	if tv_team > 0 and g.phase == "play" and g.turn == tv_team and not sh_.busy then
		local c = state.cursor
		if c.sel ~= 0 then
			local p = R.piece(g, c.sel)
			if p then
				for _, m in R.moves(g, p) do
					local q = cell_quad(m[1], m[2], 0.3)
					if q then hud.polygon(q, if m[3] then "#ff6a4a88" else "#ffffff55") end
				end
				local q = cell_quad(p.x, p.y, 0.04)
				if q then hud.polygon(q, "#ffcf6b55") end
			end
		end
		local q = cell_quad(c.x, c.y, 0.02)
		if q then
			hud.polygon(q, "#ffffff40")
		end
	end
	-- Last move: a faint mark on where it came from.
	if g.last and not sh_.busy and g.phase == "play" then
		local q = cell_quad(g.last.fx, g.last.fy, 0.36)
		if q then hud.polygon(q, F.TEAMS[g.last.team].text .. "55") end
	end
	plate(state, 1, 36 * s, 30 * s, s, false, mover)
	plate(state, 2, sw - 36 * s, 30 * s, s, true, mover)
	-- The caption.
	local age = game.time() - sh_.caption_at
	if sh_.caption ~= "" and (age < 3.2 or g.phase == "over") then
		local a = clamp(age * 5, 0, 1) * (if g.phase == "over" then 1 else clamp((3.2 - age) * 3, 0, 1))
		local size = (if sh_.tone == "boom" then 96 elseif g.phase == "over" then 92 else 64) * s * (0.85 + 0.15 * a)
		local col = TONES[sh_.tone] or "#f4ead4"
		local y = if sh_.battle and sh_.busy then sh * 0.09 else sh * 0.2
		hud.text(sh_.caption, 0, y, { size = size, color = col, align = "center", width = sw, outline = 5 * s, outline_color = "#0d1020" })
		if sh_.sub ~= "" then
			hud.text(sh_.sub, 0, y + size * 1.1, { size = 32 * s, color = "#f4ead4", align = "center", width = sw, outline = 3 * s, outline_color = "#0d1020" })
		end
	end
	-- Setup and end panels.
	local hint = ""
	if g.phase == "setup" then
		hud.text("Hidden Armies", 0, sh * 0.16, { size = 84 * s, color = "#ffe6b0", align = "center", width = sw, outline = 5 * s, outline_color = "#2a170c" })
		hud.text("Arrange your army on your phone. Only you see your ranks.", 0, sh * 0.16 + 100 * s, { size = 30 * s, color = "#f4ead4", align = "center", width = sw, outline = 3 * s, outline_color = "#0d1020" })
		if tv_team > 0 then hint = "No phone? A: ready   Y: new setup" end
	elseif g.phase == "over" then
		hint = "Play again: tap it on a phone, or press A"
	elseif tv_team > 0 and g.turn == tv_team and not sh_.busy then
		hint = "Move the cursor, A: pick a piece, A: where it goes, B: drop"
	end
	if hint ~= "" then
		local w = hud.measure(hint, 24 * s) + 48 * s
		hud.box((sw - w) / 2, sh - 84 * s, w, 50 * s, "#0d1020d0", 25 * s)
		hud.text(hint, (sw - w) / 2, sh - 84 * s + 12 * s, { size = 24 * s, color = "#eef0fc", align = "center", width = w })
	end
end

return M
