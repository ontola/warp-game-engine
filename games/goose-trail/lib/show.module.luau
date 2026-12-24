--!strict
-- The TV: the two dice tumble onto the island next to the goose whose turn
-- it is, then the goose hops stone by stone. On a goose square it spreads
-- its wings and flies on; the bridge is crossed in an arc, the maze spins
-- it round, the skeleton sends it flying home, the well and the prison
-- catch it. The rules decided the throw; this only tells it, on game time.
local R = require("lib/rules")
local T = require("lib/trail")
local P = require("lib/pieces")

local v = vector.create
local sin, cos, pi, clamp = math.sin, math.cos, math.pi, math.clamp
local normalize, magnitude = vector.normalize, vector.magnitude

local M = {}

local HOP = 0.3 -- seconds per stone
M.SCALE = 1.5 -- geese are modelled small; this is their size on the trail
local function ease(t: number): number t = clamp(t, 0, 1) return t * t * (3 - 2 * t) end
local function phase(t: number, a: number, b: number): number return clamp((t - a) / (b - a), 0, 1) end
local function lerp(a: any, b: any, t: number): any return a + (b - a) * t end
local function yaw_of(d: vector): number return math.atan2(-d.x, -d.z) end

function M.new()
	return { busy = false, t0 = 0, len = 0, segs = {}, fired = {}, caption = "", sub = "", caption_at = 0, tone = "",
		cam = { pos = v(0, 20, 22), target = v(0, 0, 0), fov = 45, cut = true }, dice_at = 0 }
end

local function say(state, caption: string, sub: string?, tone: string?)
	local s = state.show
	s.caption, s.sub, s.caption_at, s.tone = caption, sub or "", game.time(), tone or ""
end
M.say = say

-- Where goose i rests on a square: spread round the stone when several share it.
function M.rest_spot(state, i: number, square: number): vector
	local here = {}
	for k, p in state.g.players do
		if p.pos == square then table.insert(here, k) end
	end
	local c = T.spot(square)
	if #here <= 1 then return c end
	local idx = table.find(here, i) or 1
	local r = if square == 0 or square == R.LAST then 0.5 else 0.26
	local a = (idx - 1) / #here * pi * 2 + 0.6
	return c + v(cos(a) * r, 0, sin(a) * r)
end

-- Turn the throw's steps into film segments.
local function segments(ev): { any }
	local segs = {}
	local from = ev.from
	local i = 1
	local steps = ev.steps
	while i <= #steps do
		local why = steps[i][2]
		if why == "walk" or why == "bounce" then
			table.insert(segs, { kind = "hop", a = from, b = steps[i][1], dur = HOP, bounce = why == "bounce" })
			from = steps[i][1]
			i += 1
		elseif why == "goose" then
			-- One flight over every goose step in a row.
			local j = i
			while j + 1 <= #steps and steps[j + 1][2] == "goose" do j += 1 end
			local path = {}
			for k = i, j do table.insert(path, steps[k][1]) end
			table.insert(segs, { kind = "fly", a = from, b = steps[j][1], path = path, dur = 0.5 + 0.12 * #path })
			from = steps[j][1]
			i = j + 1
		else
			table.insert(segs, { kind = why, a = from, b = steps[i][1], dur = if why == "skeleton" then 2.2 elseif why == "maze" then 1.6 elseif why == "jump" then 1.6 else 1.3 })
			from = steps[i][1]
			i += 1
		end
	end
	local t = 0
	for _, sg in segs do
		sg.t = t
		t += sg.dur
	end
	return segs
end

M.DICE_TIME = 1.5

function M.play(state, ev)
	local s = state.show
	s.ev = ev
	s.t0 = game.time()
	s.busy = true
	s.fired = {}
	s.segs = segments(ev)
	local last = s.segs[#s.segs]
	local walk = if last then last.t + last.dur else 0
	s.len = M.DICE_TIME + walk + (if ev.note == "win" then 6 else 1.1)
	-- Where the dice land: beside the goose, on the outer side.
	local at = T.spot(ev.from) - T.out(ev.from) * 1.5
	s.dice_from = at - T.out(ev.from) * 4 + v(0, 3.4, 0) - T.dir(ev.from) * 1.5
	s.dice_to = at
	s.spin = { random.range(-1, 1), random.range(-1, 1), random.range(-1, 1) }
	sound.play("swing", { db = -4, pitch = 0.8 })
end

-- ------------------------------------------------------------ dice

local function dice(state, t: number)
	local s = state.show
	local ev = s.ev
	local u = phase(t, 0, M.DICE_TIME * 0.85)
	for k = 1, 2 do
		local id = state.dice[k]
		local side = v(0, 0, 0) + T.dir(ev.from) * (if k == 1 then 0.45 else -0.45)
		local from = s.dice_from + side
		local to = s.dice_to + side + v(0, P.DIE / 2, 0)
		-- A throw that lands, bounces twice and settles.
		local pos
		if u < 0.6 then
			local w = u / 0.6
			pos = lerp(from, to, w) + v(0, sin(w * pi) * 0.6, 0)
		else
			local w = (u - 0.6) / 0.4
			pos = to + v(0, math.abs(sin(w * pi * 2)) * 0.35 * (1 - w), 0) - T.dir(ev.from) * 0
		end
		local up = P.UPRIGHT[ev.dice[k]]
		local spinv = v(s.spin[1] + 3, s.spin[2] * 2, s.spin[3] + 2) * (if k == 1 then 1 else -1)
		local left = (1 - ease(u)) * 9
		local yaw = (if k == 1 then 0.3 else -0.4) + s.spin[2]
		world.set(id, { pos = pos, rot = v(up.x + spinv.x * left, yaw + spinv.y * left, up.z + spinv.z * left), visible = true })
		if t >= M.DICE_TIME * 0.5 and not s.fired["land" .. k] then
			s.fired["land" .. k] = true
			sound.play("hit", { at = to, db = -4, pitch = 1.3 + k * 0.1 })
			fx.particles(to - v(0, P.DIE / 2, 0), { preset = "dust", count = 14, speed = { 0.3, 0.9 } })
		end
	end
	if t >= M.DICE_TIME * 0.9 and not s.fired.sum then
		s.fired.sum = true
		local p = state.g.players[ev.player]
		local name = state.names[ev.player] or "?"
		say(state, `{ev.dice[1]} + {ev.dice[2]} = {ev.dice[1] + ev.dice[2]}`, name, "dice")
		sound.play("card_flip", { db = -4 })
	end
end

-- ------------------------------------------------------------ the goose

local function cue(state, name: string, fn: () -> ())
	local s = state.show
	if not s.fired[name] then
		s.fired[name] = true
		fn()
	end
end

local function film(state, t: number): (vector, number, number, vector)
	-- Returns where the moving goose is, its yaw, wing flap, and a tilt.
	local s = state.show
	local ev = s.ev
	local i = ev.player
	local pos = M.rest_spot(state, i, ev.from)
	local yaw = yaw_of(T.dir(ev.from))
	local flap = 0
	local tilt = v(0, 0, 0)
	local tt = t - M.DICE_TIME
	if tt < 0 then return pos, yaw, 0, tilt end
	local done = true
	for k, sg in s.segs do
		local u = (tt - sg.t) / sg.dur
		if u < 0 then
			done = false
			break
		end
		local a, b = T.spot(sg.a), T.spot(sg.b)
		local w = clamp(u, 0, 1)
		if sg.kind == "hop" then
			pos = lerp(a, b, ease(w)) + v(0, sin(w * pi) * 0.32, 0)
			if (b - a).x ~= 0 or (b - a).z ~= 0 then yaw = yaw_of(normalize(b - a)) end
			if u >= 0.5 then cue(state, "hop" .. k, function() sound.play("step", { at = b, db = -10, pitch = 1.2 }) end) end
		elseif sg.kind == "fly" then
			local pts = { a }
			for _, sq in sg.path do table.insert(pts, T.spot(sq)) end
			local f = w * (#pts - 1)
			local j = math.min(#pts - 1, math.floor(f) + 1)
			local lu = f - (j - 1)
			pos = lerp(pts[j], pts[j + 1], lu) + v(0, sin(w * pi) * 1.6, 0)
			local d = pts[j + 1] - pts[j]
			if magnitude(d) > 0.01 then yaw = yaw_of(normalize(d)) end
			if w < 1 then flap = 0.5 + 0.5 * sin(tt * 26) end
			tilt = v(-0.25 * sin(w * pi), 0, 0)
			cue(state, "fly" .. k, function()
				sound.play("honk", { at = a, db = 0 })
				say(state, "Goose!", "Fly on by the same throw", "goose")
				fx.burst(a + v(0, 0.4, 0), { color = "#fff8ea", count = 14, speed = 1.6, life = 0.9, size = 0.06, gravity = 1 })
			end)
		elseif sg.kind == "bridge" then
			pos = lerp(a, b, ease(w)) + v(0, sin(w * pi) * 1.1, 0)
			yaw = yaw_of(normalize(b - a))
			cue(state, "br" .. k, function() say(state, "The bridge!", "Cross over to 12", "goose"); sound.play("unfold", { at = a, db = -4 }) end)
		elseif sg.kind == "maze" then
			-- Turn round and round, then trudge back.
			local spin = phase(w, 0, 0.55)
			yaw += spin * pi * 6
			if w > 0.55 then pos = lerp(a, b, ease(phase(w, 0.55, 1))) + v(0, sin(phase(w, 0.55, 1) * pi * 3) * 0.12, 0) else pos = a end
			cue(state, "mz" .. k, function() say(state, "Lost in the maze!", "Back to 39", "bad"); sound.play("tumble", { at = a, db = -6 }) end)
		elseif sg.kind == "skeleton" then
			-- A fright, then a long flight home.
			if w < 0.25 then
				pos = a + v(0, sin(w / 0.25 * pi) * 0.5, 0)
				tilt = v(0, 0, sin(w * 80) * 0.2)
			else
				local q = phase(w, 0.25, 1)
				pos = lerp(a, b, ease(q)) + v(0, sin(q * pi) * 4, 0)
				flap = 0.5 + 0.5 * sin(tt * 30)
				yaw = yaw_of(normalize(b - a))
			end
			cue(state, "sk" .. k, function()
				say(state, "The skeleton!", "All the way back to the start", "bad")
				sound.play("explosion_bang", { at = a, db = -14, pitch = 0.6 })
				fx.particles(a + v(0, 0.4, 0), { preset = "dust", count = 40, color = "#8f8a92", speed = { 0.5, 1.5 } })
			end)
		elseif sg.kind == "jump" then
			pos = lerp(a, b, ease(w)) + v(0, sin(w * pi) * 5, 0)
			flap = if w < 1 then 0.5 + 0.5 * sin(tt * 24) else 0
			if magnitude(b - a) > 0.01 then yaw = yaw_of(normalize(b - a)) end
			cue(state, "jp" .. k, function() say(state, "A lucky first throw!", `Straight to {sg.b}`, "goose"); sound.play("honk", { at = a }) end)
		end
		if u < 1 then
			done = false
			break
		end
	end
	if done then
		pos = M.rest_spot(state, i, ev.to)
		yaw = yaw_of(T.dir(ev.to))
		local note = ev.note
		cue(state, "note", function()
			local name = state.names[ev.player] or "?"
			if note == "inn" then say(state, "A rest at the inn", `{name} misses a turn`, "calm")
			elseif note == "well" then say(state, "Into the well!", "Wait until someone falls in", "bad"); sound.play("tumble", { at = pos, db = -2, pitch = 0.7 })
			elseif note == "prison" then say(state, "Locked up!", "Wait until someone takes your place", "bad"); sound.play("hit", { at = pos, db = -2, pitch = 0.6 })
			elseif note == "win" then say(state, `{name} wins!`, "Exactly on 63", "win"); sound.play("kill_confirm", { db = 0 }); sound.play("honk", { at = pos, pitch = 1.2 })
			end
			if ev.freed > 0 then
				local fname = state.names[ev.freed] or "?"
				s.sub = `{fname} is free!`
			end
		end)
		if note == "win" then
			local wt = tt - (s.segs[#s.segs] and (s.segs[#s.segs].t + s.segs[#s.segs].dur) or 0)
			flap = math.max(0, sin(wt * 14)) * 0.8
			pos += v(0, math.abs(sin(wt * 5)) * 0.25, 0)
			for k = 0, 9 do
				if wt > k * 0.5 then
					cue(state, "fw" .. k, function()
						local c = T.spot(R.LAST) + v(sin(k * 2.1) * 2.5, 4 + (k % 3) * 0.8, cos(k * 1.3) * 2.5)
						local cols = { "#ffcf6b", "#ff6a4a", "#9cc4ff", "#7ee0a1", "#ffffff" }
						fx.particles(c, { preset = "sparks", count = 140, color = cols[(k % 5) + 1], speed = { 2, 5 }, gravity = 2, glow = 3, life = { 0.8, 1.6 } })
						sound.play("explosion_bang", { at = c, db = -14, pitch = 1.6 })
					end)
				end
			end
		end
	end
	return pos, yaw, flap, tilt
end

-- ------------------------------------------------------------ tick

-- `dance` 0..1: how much of the groove this goose shows.
local function place(g, pos: vector, yaw: number, flap: number, tilt: vector, dance: number, i: number)
	local m = music.groove()
	local a = m.amount * dance
	if a > 0 then
		-- From foot to foot, neighbours the other way; the head nods on the beat.
		tilt += v(0, 0, cos((m.beats + i) * pi) * 0.09 * a)
	end
	local dip = (1 - m.phase) * (1 - m.phase) * a
	P.nod(g, dip * 0.28)
	world.set(g.body, { pos = pos, rot = v(tilt.x, yaw, tilt.z), size = M.SCALE * (1 - 0.03 * dip) })
	P.flap(g, flap)
end

local function direct(state, dt: number)
	local s = state.show
	local g = state.g
	local t = game.time()
	local focus = g.turn
	local sq = g.players[focus] and g.players[focus].pos or 0
	local at = T.spot(sq)
	if s.busy and s.ev then
		focus = s.ev.player
		local e = world.get(state.geese[focus].body)
		at = if e then e.pos else at
		if t - s.t0 < M.DICE_TIME then at = lerp(T.spot(s.ev.from), s.dice_to, 0.5) end
	end
	local out = vector.normalize(at * v(1, 0, 1) + v(0.001, 0, 0))
	if magnitude(at * v(1, 0, 1)) < 1 then out = v(0, 0, 1) end
	-- From the island's middle, looking out over the goose to the shore.
	-- Near the pavilion the middle is in the way: look in from outside.
	local inner = magnitude(at * v(1, 0, 1)) < 5
	local side = if inner then 1 else -1
	local pos = at + out * (5.6 * side) + v(0, 3.8, 0) + vector.cross(out, v(0, 1, 0)) * 1.4
	local target = at + v(0, 0.4, 0) - out * (0.8 * side)
	local fov = 46
	if g.phase == "over" and not s.busy then
		local a = t * 0.08
		local c = T.spot(R.LAST)
		pos = c + v(sin(a) * 7, 4.2, cos(a) * 7)
		target = c + v(0, 0.8, 0)
	elseif state.attract then
		local a = t * 0.05
		pos = v(sin(a) * 20, 13, cos(a) * 20)
		target = v(0, 0, 0)
		fov = 50
	end
	local c = s.cam
	if c.cut then
		c.pos, c.target, c.fov, c.cut = pos, target, fov, false
	else
		local k = 1 - math.exp(-dt * 2.2)
		c.pos = lerp(c.pos, pos, k)
		c.target = lerp(c.target, target, k)
		c.fov = lerp(c.fov, fov, k)
	end
	for _, p in players.list() do
		camera.set(p.id, { pos = c.pos, target = c.target, fov = c.fov })
	end
end

function M.tick(state, dt: number)
	local s = state.show
	local g = state.g
	local moving = 0
	if s.busy then
		local t = game.time() - s.t0
		dice(state, t)
		moving = s.ev.player
		local pos, yaw, flap, tilt = film(state, t)
		place(state.geese[moving], pos, yaw, flap, tilt, 0, moving)
		if t >= s.len then
			s.busy = false
			s.dice_at = game.time()
		end
	end
	for i, p in g.players do
		if i ~= moving then
			local bob = 0
			local tilt = v(0, 0, 0)
			if p.stuck == "well" then bob = -0.35 end
			if i == g.turn and not s.busy and g.phase == "play" then
				-- The goose whose turn it is bobs, waiting for the throw.
				bob = math.abs(sin(game.time() * 4)) * 0.06
			end
			local yaw = yaw_of(T.dir(p.pos))
			place(state.geese[i], M.rest_spot(state, i, p.pos) + v(0, bob, 0), yaw, 0, tilt, if p.stuck == "" then 1 else 0.4, i)
		end
	end
	-- Dice lie a while after the throw, then go.
	if not s.busy and s.dice_at > 0 and game.time() - s.dice_at > 2.5 then
		for _, id in state.dice do world.set(id, { visible = false }) end
		s.dice_at = 0
	end
	direct(state, dt)
end

-- ------------------------------------------------------------ HUD

local TONES = { dice = "#fff2c2", goose = "#ffd76a", bad = "#ff8a6a", calm = "#cfe8ff", win = "#7ee0a1" }

function M.draw(state, whose: (number) -> string)
	local sw, sh = hud.size()
	local s = sh / 1080
	local g = state.g
	local sh_ = state.show
	-- Numbers on the stones near the camera.
	local cam = sh_.cam.pos
	for q = 1, R.LAST do
		local p = T.spot(q)
		local d = magnitude(p - cam)
		if d < 16 then
			local x, y = hud.project(p + v(0, 0.02, 0))
			if x and y then
				local size = math.clamp(260 / d, 12, 30) * s
				local special = R.kind(q) ~= "plain"
				hud.text(tostring(q), x - 40 * s, y - size * 0.5, { size = size, color = if special then "#5a3b22" else "#6b5a45", align = "center", width = 80 * s })
			end
		end
	end
	-- Player list down the left.
	local y = 30 * s
	for i, p in g.players do
		local turn = i == g.turn and g.phase == "play"
		local w, h = 320 * s, 52 * s
		hud.box(30 * s, y, w, h, if turn then "#0d1020f0" else "#0d1020b8", 14 * s)
		hud.circle(30 * s + 26 * s, y + h / 2, 14 * s, state.colors[i])
		local name = state.names[i] or "?"
		hud.text(name, 30 * s + 50 * s, y + 12 * s, { size = 24 * s, color = if turn then "#ffffff" else "#c9cbd8", width = w - 140 * s })
		local status = tostring(p.pos)
		if p.stuck == "well" then status = "well" elseif p.stuck == "prison" then status = "prison" elseif p.rest > 0 then status = "inn" end
		hud.text(status, 30 * s + w - 90 * s, y + 10 * s, { size = 28 * s, color = if turn then "#ffd76a" else "#eef0fc", align = "right", width = 76 * s })
		if turn then hud.box(30 * s, y + h - 4 * s, w, 4 * s, state.colors[i], 2 * s) end
		y += h + 8 * s
	end
	local age = game.time() - sh_.caption_at
	if sh_.caption ~= "" and (age < 2.6 or g.phase == "over") then
		local a = clamp(age * 5, 0, 1)
		local size = (if g.phase == "over" then 96 else 70) * s * (0.85 + 0.15 * a)
		local cy = sh * 0.14
		hud.text(sh_.caption, 0, cy, { size = size, color = TONES[sh_.tone] or "#ffffff", align = "center", width = sw, outline = 5 * s, outline_color = "#0d1020" })
		if sh_.sub ~= "" then
			hud.text(sh_.sub, 0, cy + size * 1.1, { size = 32 * s, color = "#f4ead4", align = "center", width = sw, outline = 3 * s, outline_color = "#0d1020" })
		end
	end
	local hint = ""
	if g.phase == "over" then
		hint = "Play again: tap it on a phone, or press A"
	elseif not sh_.busy then
		hint = whose(g.turn)
	end
	if hint ~= "" then
		local w = hud.measure(hint, 26 * s) + 52 * s
		hud.box((sw - w) / 2, sh - 88 * s, w, 54 * s, "#0d1020d8", 27 * s)
		hud.text(hint, (sw - w) / 2, sh - 88 * s + 13 * s, { size = 26 * s, color = "#eef0fc", align = "center", width = w })
	end
end

return M
