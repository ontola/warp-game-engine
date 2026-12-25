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

local HOP = 0.34 -- seconds per stone
M.SCALE = 1.0 -- geese on the trail, metres tall
local function ease(t: number): number t = clamp(t, 0, 1) return t * t * (3 - 2 * t) end
local function phase(t: number, a: number, b: number): number return clamp((t - a) / (b - a), 0, 1) end
local function lerp(a: any, b: any, t: number): any return a + (b - a) * t end
local function yaw_of(d: vector): number return math.atan2(-d.x, -d.z) end

function M.new()
	return { busy = false, t0 = 0, len = 0, segs = {}, fired = {}, caption = "", sub = "", caption_at = 0, tone = "",
		cam = { pos = v(0, 20, 22), target = v(0, 0, 0), fov = 45, cut = true, turn = nil }, dice_at = 0, intro = game.time(), shake = 0, rise = 0, cage = 0,
		takes = 0, shot = "", wait_at = game.time(), honk_at = game.time() + 9, honked = 0, told = false }
end

local function say(state, caption: string, sub: string?, tone: string?)
	local s = state.show
	s.caption, s.sub, s.caption_at, s.tone = caption, sub or "", game.time(), tone or ""
end
M.say = say

-- Where goose i rests on a square: spread round the stone when several share it.
function M.rest_spot(state, i: number, square: number): vector
	local here = {}
	if state.g.players[i].stuck == "well" and square == 31 then return T.WELL + v(0, 0.06, 0) end
	for k, p in state.g.players do
		if p.pos == square and p.stuck ~= "well" then table.insert(here, k) end
	end
	local c = T.spot(square)
	if #here <= 1 then return c end
	local idx = table.find(here, i) or 1
	local r = if square == 0 or square == R.LAST then 0.58 else 0.36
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
			table.insert(segs, { kind = "fly", a = from, b = steps[j][1], path = path, dur = 0.9 + 0.35 * #path })
			from = steps[j][1]
			i = j + 1
		else
			table.insert(segs, { kind = why, a = from, b = steps[i][1], dur = if why == "skeleton" then 4.4 elseif why == "maze" then 4.2 elseif why == "jump" then 2.0 else 2.6 })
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

-- How far a square's outer side the dice lie from the goose.
local ASIDE = 1.35

-- The shot of a throw from `from` that ends at `to`, with the dice now at
-- `dice`: from above, so the pips on top can be read. Middle, eye, distance, height.
function M.dice_shot(from: number, to: vector, dice: vector): (vector, vector, number, number)
	local goose = T.spot(from)
	local far = magnitude((to - goose) * v(1, 0, 1))
	local back, up = 3.0 + 0.36 * far, 3.5 + 0.32 * far
	local at = lerp(goose, dice, 0.6)
	local d = T.eye(from, T.SHOT[from + 1])
	return at, at + d * back + v(0, up, 0) + vector.cross(d, v(0, 1, 0)) * 0.9, back, up
end

-- Where dice thrown with `power` (0..1) and `aim` (-1..1, to the camera's
-- side) come to rest: further along the trail the harder the throw, and on
-- open ground.
local function landing(from: number, power: number, aim: number): vector
	local d = T.eye(from, T.SHOT[from + 1])
	local goose = T.spot(from) * v(1, 0, 1)
	local along = T.dir(from) * v(1, 0, 1)
	-- Room for both dice, in sight of the camera; where the trail bends in
	-- the way, off it a little.
	local o = T.out(from) * v(1, 0, 1)
	for k = 10, 0, -1 do
		for _, near in { d, -o, o } do
			for aside = ASIDE, ASIDE + 0.9, 0.3 do
				for turn = 0, if k == 0 then 0 else 6 do
					local a = turn * 0.2 + aim * 0.15
					local to = goose + near * aside + (along * cos(a) + near * sin(a)) * (power * k / 10 * 4.4)
					if T.open(to, 0.85) then
						local _, eye = M.dice_shot(from, to, to)
						if T.sees(eye, to) and T.sees(eye, goose) then return to end
					end
				end
			end
		end
	end
	return goose + d * ASIDE
end

-- For the tests: how far the dice go from each square, soft and hard.
function M.rolls(power: number): { number }
	local out = {}
	for q = 0, R.LAST - 1 do table.insert(out, magnitude(landing(q, power, 0) - landing(q, 0, 0))) end
	return out
end

-- How long the dice of the running throw take.
function M.dice_time(state): number return state.show.dice_time or 1.5 end

function M.play(state, ev, power: number, aim: number)
	local s = state.show
	s.dice_time = 1.4 + 0.9 * power
	s.ev = ev
	s.t0 = game.time()
	s.busy = true
	s.told = false
	s.takes += 1
	s.fired = {}
	s.segs = segments(ev)
	local last = s.segs[#s.segs]
	local walk = if last then last.t + last.dur else 0
	s.len = s.dice_time + walk + (if ev.note == "win" then 8 elseif ev.note == "well" or ev.note == "prison" then 2.4 elseif ev.note == "inn" then 1.8 else 1.0)
	-- The hand is beside the goose, off the picture on the near side.
	local to = landing(ev.from, power, aim)
	s.dice_from = T.spot(ev.from) * v(1, 0, 1) + T.eye(ev.from, T.SHOT[ev.from + 1]) * (ASIDE + 1.1) - T.dir(ev.from) * (1.6 + power)
	s.dice_to = to
	s.power = power
	s.yaw = { random.range(-0.5, 0.5), random.range(-0.5, 0.5) }
	sound.play("swing", { db = -7 + 5 * power, pitch = 0.75 + 0.3 * power })
end

-- ------------------------------------------------------------ dice

-- A die that still has `angle` to roll about `axis` before it lies with
-- rotation `rest`: the engine's pitch, yaw and roll.
local function rolled(rest: vector, axis: vector, angle: number): vector
	local cx, sx, cy, sy, cz, sz = cos(rest.x), sin(rest.x), cos(rest.y), sin(rest.y), cos(rest.z), sin(rest.z)
	-- The die's own axes as it will lie: yaw after pitch after roll.
	local function placed(p: vector): vector
		local x, y = p.x * cz - p.y * sz, p.x * sz + p.y * cz
		local y2, z = y * cx - p.z * sx, y * sx + p.z * cx
		return v(x * cy + z * sy, y2, z * cy - x * sy)
	end
	local c, k = cos(-angle), sin(-angle)
	local function back(p: vector): vector
		return p * c + vector.cross(axis, p) * k + axis * (vector.dot(axis, p) * (1 - c))
	end
	local x, y, z = back(placed(v(1, 0, 0))), back(placed(v(0, 1, 0))), back(placed(v(0, 0, 1)))
	return v(math.asin(clamp(-z.y, -1, 1)), math.atan2(z.x, z.z), math.atan2(x.y, y.y))
end

-- The dice fall from the hand, bounce, and roll on over their edges until
-- they lie: a harder throw bounces higher and rolls further.
local FALL, BOUNCE, BOUNCE2 = 0.26, 0.5, 0.66
local function dice(state, t: number)
	local s = state.show
	local ev = s.ev
	local travel = (s.dice_to - s.dice_from) * v(1, 0, 1)
	local along = vector.normalize(travel)
	local axis = vector.cross(v(0, 1, 0), along)
	for k = 1, 2 do
		local side = if k == 1 then 1 else -1
		-- The second die is a little behind.
		local u = clamp(t / (s.dice_time * (if k == 1 then 0.8 else 0.88)), 0, 1)
		local left = (1 - u) ^ 2
		local spread = 0.2 + 0.28 * (1 - left)
		local to = s.dice_to + axis * side * spread + along * side * 0.22
		local angle = magnitude(travel) * left * (pi / 2) / P.DIE
		local pos = to - travel * left
		-- On its edge a die stands higher than on its face.
		local high = P.DIE / 2 * (math.abs(cos(angle)) + math.abs(sin(angle)))
		local function hop(a: number, b: number, h: number): number
			local w = (u - a) / (b - a)
			return if w > 0 and w < 1 then 4 * w * (1 - w) * h else 0
		end
		high += if u < FALL then (1 - (u / FALL) ^ 2) * 1.7 else hop(FALL, BOUNCE, 0.3 + 0.75 * s.power) + hop(BOUNCE, BOUNCE2, 0.08 + 0.25 * s.power)
		world.set(state.dice[k], { pos = v(pos.x, 0.02 + high, pos.z), rot = rolled(P.UPRIGHT[ev.dice[k]] + v(0, s.yaw[k], 0), axis, angle), visible = true })
		for i, at in { FALL, BOUNCE, BOUNCE2 } do
			local name = `land{k}{i}`
			if u >= at and not s.fired[name] then
				s.fired[name] = true
				sound.play("hit", { at = pos, db = -3 - i * 3 + 3 * s.power, pitch = 1.3 + k * 0.1 + i * 0.08 })
				if i < 3 then fx.particles(v(pos.x, 0.03, pos.z), { preset = "dust", count = math.floor(8 + 14 * s.power), speed = { 0.3, 0.9 } }) end
			end
		end
	end
	if t >= M.dice_time(state) * 0.9 and not s.fired.sum then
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
	local tt = t - M.dice_time(state)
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
			pos = lerp(pts[j], pts[j + 1], lu) + v(0, sin(w * pi) * 1.5, 0)
			local d = pts[j + 1] - pts[j]
			if magnitude(d) > 0.01 then yaw = yaw_of(normalize(d)) end
			if w < 1 then flap = 0.501 + 0.5 * sin(tt * 26) end
			tilt = v(-0.25 * sin(w * pi), 0, 0)
			cue(state, "fly" .. k, function()
				sound.play("honk", { at = a, db = 0 })
				say(state, "Goose!", "Fly on by the same throw", "goose")
				fx.particles(a + v(0, 0.5, 0), { preset = "dust", count = 26, color = "#fffaf0", color_end = "#fffaf000", radius = 0.25, speed = { 0.5, 1.7 }, life = { 0.8, 1.7 }, size = { 0.045, 0.03 }, gravity = 0.7, drag = 2 })
			end)
		elseif sg.kind == "bridge" then
			-- Trot over the bridge.
			local z = ease(w)
			pos = T.bridge(z) + v(0, math.abs(sin(z * pi * 9)) * 0.10, 0)
			local d = (T.bridge(math.min(1, z + 0.02)) - T.bridge(math.max(0, z - 0.02))) * v(1, 0, 1)
			if magnitude(d) > 0.001 then yaw = yaw_of(normalize(d)) end
			cue(state, "br" .. k, function() say(state, "The bridge!", "Cross over to 12", "goose"); sound.play("unfold", { at = a, db = -4 }) end)
		elseif sg.kind == "maze" then
			-- Into the hedges, round and round with only a neck above them,
			-- then out again and back down the trail.
			local mid = T.MAZE + v(0, 0.02, 0)
			local th = w * 14
			local lost = mid + v(cos(th), 0, sin(th)) * 0.62
			if w < 0.18 then
				pos = lerp(a, lost, ease(w / 0.18)) + v(0, sin(w / 0.18 * pi) * 0.9, 0)
				yaw = yaw_of(normalize((mid - a) * v(1, 0, 1)))
			elseif w < 0.72 then
				pos = lost + v(0, math.abs(sin(w * 60)) * 0.05, 0)
				yaw = -th - pi + sin(w * 30) * 0.7
			else
				local q = phase(w, 0.72, 1)
				local from = mid + v(cos(14 * 0.72), 0, sin(14 * 0.72)) * 0.62
				pos = lerp(from, b, ease(q)) + v(0, sin(q * pi) * 1.5, 0)
				yaw = yaw_of(normalize((b - from) * v(1, 0, 1)))
				if w < 1 then flap = 0.501 + 0.5 * sin(tt * 22) end
			end
			cue(state, "mz" .. k, function() say(state, "Lost in the maze!", "Back to 39", "bad"); sound.play("tumble", { at = a, db = -6 }) end)
		elseif sg.kind == "skeleton" then
			-- The grave opens; a fright, then a long flight home.
			local out = T.out(58)
			if w < 0.48 then
				local jump = phase(w, 0.22, 0.34)
				pos = a - out * 0.25 * ease(jump) + v(0, sin(jump * pi) * 0.7, 0)
				yaw = yaw_of(out)
				if w > 0.22 then
					tilt = v(0, 0, sin(w * 190) * 0.06)
					if jump < 1 then flap = 0.501 + 0.5 * sin(tt * 34) end
				end
				s.rise = ease(phase(w, 0.10, 0.30))
			else
				local q = phase(w, 0.48, 1)
				pos = lerp(a, b, ease(q)) + v(0, sin(q * pi) * 4.6, 0)
				if q < 1 then flap = 0.501 + 0.5 * sin(tt * 26) end
				yaw = yaw_of(normalize(b - a))
				s.rise = 1 - ease(phase(q, 0.25, 0.6))
			end
			if w > 0.04 and w < 0.30 then
				s.shake = math.max(s.shake, 0.35)
				if game.tick() % 5 == 0 then fx.particles(T.GRAVE + v(0, 0.12, 0), { preset = "dust", count = 10, radius = 0.35, color = "#5a4632", speed = { 0.4, 1.6 }, size = { 0.10, 0.02 } }) end
			end
			cue(state, "skh" .. k, function() sound.play("tumble", { at = a, db = -4, pitch = 0.5 }) end)
			if w > 0.20 then cue(state, "skk" .. k, function() sound.play("honk", { at = a, db = 2, pitch = 1.25 }) end) end
			cue(state, "sk" .. k, function()
				say(state, "The skeleton!", "All the way back to the start", "bad")
				sound.play("explosion_bang", { at = a, db = -14, pitch = 0.6 })
			end)
		elseif sg.kind == "jump" then
			pos = lerp(a, b, ease(w)) + v(0, sin(w * pi) * 5, 0)
			flap = if w < 1 then 0.501 + 0.5 * sin(tt * 24) else 0
			if magnitude(b - a) > 0.01 then yaw = yaw_of(normalize(b - a)) end
			cue(state, "jp" .. k, function() say(state, "A lucky first throw!", `Straight to {sg.b}`, "goose"); sound.play("honk", { at = a }) end)
		end
		if u < 1 then
			done = false
			break
		end
	end
	if done then
		local after = tt - (s.segs[#s.segs] and (s.segs[#s.segs].t + s.segs[#s.segs].dur) or 0)
		pos = lerp(T.spot(ev.to), M.rest_spot(state, i, ev.to), ease(after / 0.3))
		yaw = yaw_of(T.dir(ev.to))
		local note = ev.note
		local since = tt - (s.segs[#s.segs] and (s.segs[#s.segs].t + s.segs[#s.segs].dur) or 0)
		if note == "well" then
			-- Up over the rim and down between the stones.
			local w = clamp(since / 0.8, 0, 1)
			local a = T.spot(31)
			pos = lerp(a, T.WELL + v(0, 0.06, 0), ease(w)) + v(0, sin(w * pi) * 1.3, 0)
			yaw = yaw_of(if w < 1 then T.out(31) else -T.out(31))
			if w < 1 then flap = 0.501 + 0.5 * sin(since * 30) end
			if w >= 1 then cue(state, "plunge", function()
				sound.play("tumble", { at = pos, db = 0, pitch = 0.6 })
				fx.particles(pos + v(0, 0.75, 0), { preset = "sparks", count = 60, color = "#bfe4ea", glow = 0, speed = { 1, 2.8 }, direction = v(0, 1, 0), spread = 0.5, gravity = 7, size = { 0.03, 0.01 } })
			end) end
		elseif note == "prison" then
			if since >= 0.45 then cue(state, "clang", function()
				s.shake = 0.6
				sound.play("hit", { at = pos, db = 2, pitch = 0.5 })
				fx.particles(pos, { preset = "dust", count = 40, radius = 0.45, speed = { 0.4, 1.4 } })
			end) end
		end
		cue(state, "note", function()
			local name = state.names[ev.player] or "?"
			if note == "inn" then say(state, "A rest at the inn", `{name} misses a turn`, "calm")
			elseif note == "well" then say(state, "Into the well!", "Wait until someone falls in", "bad")
			elseif note == "prison" then say(state, "Locked up!", "Wait until someone takes your place", "bad")
			elseif note == "win" then say(state, `{name} wins!`, "Exactly on 63", "win"); sound.play("kill_confirm", { db = 0 }); sound.play("honk", { at = pos, pitch = 1.2 })
			end
			if ev.freed > 0 then
				local fname = state.names[ev.freed] or "?"
				s.sub = `{fname} is free!`
			end
		end)
		if note == "win" then
			local wt = since
			-- A lap of honour round the dome, then down on the last stone.
			local lap = phase(wt, 0.5, 5.5)
			if lap > 0 and lap < 1 then
				local c0 = T.spot(R.LAST)
				local th = lap * pi * 4
				local r = 2.6 * ease(phase(lap, 0, 0.15)) * (1 - ease(phase(lap, 0.88, 1)))
				pos = c0 + v(cos(th) * r, 2.3 * ease(phase(lap, 0, 0.3)) * (1 - ease(phase(lap, 0.8, 1))), sin(th) * r)
				yaw = -th - pi
				tilt = v(0, 0, 0.35)
				flap = 0.501 + 0.5 * sin(wt * 20)
			end
			for k = 0, 9 do
				if wt > k * 0.5 then
					cue(state, "fw" .. k, function()
						local c = T.spot(R.LAST) + v(sin(k * 2.1) * 4, 6 + (k % 3) * 1.1, cos(k * 1.3) * 4)
						local cols = { "#ffcf6b", "#ff6a4a", "#9cc4ff", "#7ee0a1", "#ffffff" }
						fx.particles(c, { preset = "sparks", count = 220, color = cols[(k % 5) + 1], speed = { 2.5, 5 }, gravity = 2, glow = 9000, life = { 0.9, 1.9 }, size = { 0.05, 0.015 } })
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
		-- From foot to foot, neighbours the other way; a bow on the beat.
		tilt += v(0, 0, cos((m.beats + i) * pi) * 0.09 * a)
	end
	local dip = (1 - m.phase) * (1 - m.phase) * a
	world.set(g.body, { pos = pos, rot = v(tilt.x - 0.12 * dip, yaw, tilt.z), size = M.SCALE * (1 - 0.03 * dip) })
	P.flap(g, if flap > 0 then flap * 2 - 1 else nil)
end

-- The wide shots between the ones that follow a goose. Each gives the eye,
-- what it looks at and the lens; `w` is the time since it was cut to and
-- `n` the count of throws, so the same shot comes back from another side.
local WIDE: { [string]: (at: vector, sq: number, w: number, n: number) -> (vector, vector, number) } = {
	-- Slowly round the whole island, high up.
	island = function(_, _, w, n)
		local a = n * 2.4 + w * 0.07
		return v(sin(a) * 18.5, 11.5, cos(a) * 18.5), v(0, 0.2, 0), 46
	end,
	-- From above, the trail as on the old board.
	board = function(at, _, w, n)
		local a = n * 1.7 + w * 0.03
		return v(sin(a) * 7, 21, cos(a) * 7) + at * 0.15, at * v(0.15, 0, 0.15), 50
	end,
	-- Over the shore, along the goose at what lies ahead of it.
	crane = function(at, sq, w, _)
		local o = T.out(sq)
		local eye = at * v(1, 0, 1) + o * (7.5 - w * 0.12) - T.dir(sq) * 4 + v(0, 6.4 + w * 0.10, 0)
		return eye, at + T.dir(sq) * 1.2 + v(0, 0.3, 0), 40
	end,
	-- Close, from ahead on the trail: the goose looks into the lens.
	portrait = function(at, sq, w, n)
		local side = vector.cross(T.dir(sq), v(0, 1, 0)) * (if n % 2 == 0 then 0.55 else -0.55)
		return at + T.dir(sq) * (2.5 - w * 0.05) + side + v(0, 0.95, 0), at + v(0, 0.70, 0), 34
	end,
}
-- While the table waits for a throw: first the goose, then round these.
local WAITING = { "portrait", "island", "follow", "crane", "follow", "board" }
local WALKING = { "follow", "crane", "follow", "board", "follow", "island" }

-- Which shot now; "follow" is the one beside the goose.
local function choose(state): string
	local s, g = state.show, state.g
	if state.look or g.phase == "over" then return "follow" end
	if not s.busy then
		if g.revision == 0 and game.time() - s.intro < 13 then return "follow" end
		local w = game.time() - s.wait_at
		-- Every third turn opens on the whole island.
		if s.takes % 3 == 2 and w < 4.5 then return "island" end
		if w < 7 then return "follow" end
		return WAITING[(s.takes + math.floor((w - 7) / 6.5)) % #WAITING + 1]
	end
	local tt = game.time() - s.t0 - M.dice_time(state) - 0.35
	local last = s.segs[#s.segs]
	local walk = if last then last.t + last.dur else 0
	-- A walk long enough for a cut away and one back for the landing.
	if tt < 0 or walk < 2.6 or tt > walk - 1.1 then return "follow" end
	for _, sg in s.segs do
		if sg.kind ~= "hop" and sg.kind ~= "fly" then return "follow" end
	end
	return WALKING[s.takes % #WALKING + 1]
end

local function direct(state, dt: number)
	local s = state.show
	local g = state.g
	local t = game.time()
	local focus = g.turn
	local sq = g.players[focus] and g.players[focus].pos or 0
	local at = T.spot(sq)
	if g.players[focus] then at = M.rest_spot(state, focus, sq) end
	local c = s.cam
	local ev = if s.busy then s.ev else nil
	local tt = t - s.t0
	local back, up, fov, lift = T.BACK, T.UP, 42, 0.55
	local speed = 2.2
	local stop = 0
	if ev then
		focus = ev.player
		local e = world.get(state.geese[focus].body)
		at = if e then e.pos else at
		-- The square the goose is nearest to sets the side to look from.
		local best = 1e9
		for q = 0, R.LAST do
			local d = magnitude((T.spot(q) - at) * v(1, 0, 1))
			if d < best then best, sq = d, q end
		end
		if tt < M.dice_time(state) then
			-- Along with the dice.
			local roll = (s.dice_to - s.dice_from) * v(1, 0, 1)
			sq = ev.from
			at, _, back, up = M.dice_shot(sq, s.dice_to, s.dice_to - roll * (1 - clamp(tt / (s.dice_time * 0.84), 0, 1)) ^ 2)
			fov, lift, speed = 38, 0.35, 3.2
		else
			for _, sg in s.segs do
				local u = (tt - M.dice_time(state) - sg.t) / sg.dur
				if u >= 0 and u < 1 then
					if sg.kind == "skeleton" and u < 0.48 then
						-- Low, over the goose's shoulder at the grave.
						sq, back, up, fov, lift = 58, 2.9, 1.25, 44, 0.75
						at = T.spot(58) + T.out(58) * 0.8
						stop = 3.5
					elseif sg.kind == "maze" and u < 0.72 then
						sq, back, up, fov = 42, 5.0, 2.9, 38
						at = lerp(T.spot(42), T.MAZE, 0.8)
					elseif sg.kind == "bridge" then
						back, up = 5.6, 1.9
						sq = 9
					elseif sg.kind == "fly" or sg.kind == "skeleton" or sg.kind == "jump" then
						back, up, fov, lift = 6.0, 2.9, 46, 0.2
						speed = 3.4
					end
				end
			end
			local last = s.segs[#s.segs]
			local since = tt - M.dice_time(state) - (if last then last.t + last.dur else 0)
			if since > 0 then
				if ev.note == "well" or ev.note == "prison" or ev.note == "inn" then
					back, up, fov, lift = (if ev.note == "inn" then 5.0 else 3.7), 1.7, 42, (if ev.note == "inn" then 1.05 else 0.7)
					sq = ev.to
				end
			end
		end
	end
	local want = T.SHOT[sq + 1]
	if ev and tt >= M.dice_time(state) and (ev.note == "win") and sq >= 60 then want = c.turn or want end
	-- Turn the short way round.
	local turn = c.turn or want
	turn += (((want - turn + pi) % (2 * pi)) - pi) * (1 - math.exp(-dt * 2.4))
	c.turn = turn
	local d = T.eye(sq, turn)
	local pos = at + d * back + v(0, up, 0) + vector.cross(d, v(0, 1, 0)) * 0.9
	local target = at + v(0, lift, 0)
	local over = g.phase == "over" and (not s.busy or (ev and ev.note == "win" and tt > s.len - 7.6))
	local since_new = t - s.intro
	local fresh = not s.busy and g.revision == 0
	if over then
		local a = t * 0.10
		local mid = T.spot(R.LAST)
		pos = mid + v(sin(a) * 7.6, 3.6, cos(a) * 7.6)
		target = mid + v(0, 1.9, 0)
		fov = 44
		speed = 1.6
	elseif fresh and since_new < 7 then
		-- A new game opens high over the island and comes down to the gate.
		local w = ease(since_new / 7)
		local gate = math.atan2(-T.spot(0).x, -T.spot(0).z)
		local a = gate + (1 - w) * 2.3
		pos = lerp(v(sin(a) * 19, 11.5, cos(a) * 19), pos, w)
		target = lerp(v(0, 0.6, 0), target, w)
		fov = 46
		speed = 30
	end
	local shot = if over or (fresh and since_new < 7) then "follow" else choose(state)
	if shot == "portrait" or shot == "crane" then
		-- Only from where nothing stands in the way, at its start and its end;
		-- the portrait may take the goose's other side.
		local n = s.takes
		if s.shot ~= shot then
			local function clear(k: number): boolean
				return T.sees((WIDE[shot](at, sq, 0, k)), at) and T.sees((WIDE[shot](at, sq, 6.5, k)), at)
			end
			s.shot_n = if clear(n) then n elseif shot == "portrait" and clear(n + 1) then n + 1 else nil
		end
		if not s.shot_n then shot = "follow" end
	end
	if shot ~= s.shot then
		-- Cut to a wide shot and back; only the shots beside a goose glide.
		if s.shot ~= "" then c.cut = true end
		s.shot, s.shot_at = shot, t
	end
	if shot ~= "follow" then
		pos, target, fov = WIDE[shot](at, sq, t - s.shot_at, if shot == "portrait" then s.shot_n else s.takes)
		speed = if shot == "island" or shot == "board" then 30 else 5
	elseif not over and magnitude((pos - c.pos) * v(1, 0, 1)) > 7 then
		-- The next goose is far off: cut there, not across the island.
		c.cut = true
	end
	if not over then
		pos = T.outside(pos)
		-- Something in the way of the goose: look over it.
		if shot == "follow" then
			local up2 = 0
			while up2 < 3.5 and not T.sees(pos + v(0, up2, 0), at) do up2 += 0.7 end
			pos = T.outside(pos + v(0, up2, 0))
		end
	end
	if c.cut then
		c.pos, c.target, c.fov, c.cut = pos, target, fov, false
	else
		local k = 1 - math.exp(-dt * speed)
		c.pos = lerp(c.pos, pos, k)
		c.target = lerp(c.target, target, 1 - math.exp(-dt * speed * 1.5))
		c.fov = lerp(c.fov, fov, k)
	end
	if not over then c.pos = T.outside(c.pos) end
	-- A fixed shot for pictures: state.look = {pos, target, fov} from the console.
	if state.look then c.pos, c.target, c.fov = state.look.pos, state.look.target, state.look.fov end
	s.shake = math.max(0, s.shake - dt * 1.6)
	local q = s.shake * s.shake * 0.12
	local jolt = v(sin(t * 71) * q, sin(t * 83 + 1) * q, sin(t * 67 + 2) * q)
	for _, p in players.list() do
		camera.set(p.id, { pos = c.pos + jolt, target = c.target + jolt * 0.5, fov = c.fov, f_stop = if game.phone() then 0 else stop, focus = magnitude(c.pos - target) })
	end
end

-- The cage of the gaol, the skeleton in its grave and the inn's smoke.
local function stage(state, dt: number)
	local s = state.show
	local locked = false
	for i, p in state.g.players do
		if p.stuck == "prison" and not (s.busy and s.ev.player == i) then locked = true end
	end
	if s.busy and s.ev.note == "prison" and s.fired.clang then locked = true end
	if s.busy and s.ev.note == "prison" and not s.fired.clang then
		local last = s.segs[#s.segs]
		local since = game.time() - s.t0 - M.dice_time(state) - (if last then last.t + last.dur else 0)
		s.cage = clamp((since - 0.1) / 0.35, 0, 1) ^ 2
	else
		s.cage = clamp(s.cage + (if locked then 1 else -1) * dt * 2.2, 0, 1)
	end
	world.set(state.cage, { pos = T.PRISON + v(0, T.TOP + (1 - s.cage) * 5, 0), visible = s.cage > 0.001 })
	if not s.busy then s.rise = math.max(0, s.rise - dt) end
	local o = T.out(58)
	local w = s.rise
	world.set(state.skeleton, {
		pos = T.GRAVE + v(0, -1.35 + 1.28 * w + (if w > 0.9 then sin(game.time() * 23) * 0.012 else 0), 0),
		rot = v(0.10 * sin(game.time() * 3) * w, math.atan2(-o.x, -o.z) + sin(game.time() * 5) * 0.12 * w, 0), size = 1.25, visible = w > 0.001,
	})
	if game.tick() % 14 == 0 then
		fx.particles(T.CHIMNEY, { preset = "dust", shape = "soft", count = 2, color = "#c9c4bc50", color_end = "#d8d4ce00", direction = v(0.25, 1, 0.1), spread = 0.15, speed = { 0.35, 0.6 }, life = { 3, 5 }, size = { 0.16, 0.7 }, gravity = -0.12, drag = 0.4, turbulence = 0.4 })
	end
	local flick = 0.9 + 0.1 * sin(game.time() * 9)
	local lamps = {}
	for _, l in T.LAMPS do table.insert(lamps, { pos = l, color = "#ff9a48", intensity = 900 * flick, range = 4.5 }) end
	lights.set(lamps)
end

-- What the boards may tell: while a throw plays out, the square its goose
-- has reached so far, not where it will end.
function M.shown(state, i: number): (number, boolean)
	local s, p = state.show, state.g.players[i]
	if not s.busy or s.ev.player ~= i then return p.pos, true end
	local tt = game.time() - s.t0 - M.dice_time(state)
	local at = s.ev.from
	for _, sg in s.segs do
		if tt >= sg.t + sg.dur then at = sg.b
		elseif tt > sg.t and sg.path then at = sg.path[math.floor((tt - sg.t) / sg.dur * #sg.path)] or at end
	end
	local last = s.segs[#s.segs]
	return at, last == nil or tt > last.t + last.dur + 0.6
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
			s.wait_at = game.time()
			s.honk_at = math.min(s.honk_at, game.time() + random.range(1.2, 6))
		end
	end
	for i, p in g.players do
		if i ~= moving then
			-- The goose whose turn it is cannot wait: it treads from foot to
			-- foot and waddles, in bouts, faster at first.
			local much = 0
			if i == g.turn and not s.busy and g.phase == "play" then
				local w = game.time() - s.wait_at
				local bout = w % 4.2
				much = clamp(bout * 5, 0, 1) * clamp((2.9 - bout) * 4, 0, 1)
			end
			local roll, turn = P.tread(state.geese[i], game.time() * 4.6, much)
			local tilt = v(-0.05 * much, 0, roll)
			-- Standing geese look about.
			local yaw = yaw_of(T.dir(p.pos)) + sin(game.time() * 0.7 + i * 2.4) * 0.16 + turn
			if p.stuck == "well" then yaw = yaw_of(-T.out(31)) + sin(game.time() * 1.1) * 0.5 end
			place(state.geese[i], M.rest_spot(state, i, p.pos) , yaw, 0, tilt, if much > 0 then 0 elseif p.stuck == "" then 1 else 0.4, i)
			P.idle(state.geese[i], dt, if p.stuck ~= "" or p.rest > 0 then 0.5 else 1)
		else
			P.tread(state.geese[i], 0, 0)
			P.idle(state.geese[i], dt, 0.35)
		end
	end
	-- Now and then a goose honks: one of the flock, or, when the table waits
	-- long, the one whose turn it is.
	if not s.busy and g.phase == "play" and game.time() >= s.honk_at then
		local i = random.int(1, #g.players)
		if game.time() - s.wait_at > 10 then i = g.turn
		elseif i == s.honked and #g.players > 1 then i = i % #g.players + 1 end
		s.honked = i
		s.honk_at = game.time() + random.range(7, 18)
		-- Each goose has a voice of its own.
		P.honk(state.geese[i])
		sound.play("honk", { at = M.rest_spot(state, i, g.players[i].pos) + v(0, 0.9, 0), db = -5, pitch = 0.86 + (i * 0.37 % 1) * 0.4 })
	end
	-- Dice lie a while after the throw, then go.
	if not s.busy and s.dice_at > 0 and game.time() - s.dice_at > 2.5 then
		for _, id in state.dice do world.set(id, { visible = false }) end
		s.dice_at = 0
	end
	stage(state, dt)
	direct(state, dt)
end

return M
