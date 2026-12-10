--!strict
-- Everything drawn over the mountain, in a sticker-and-signpaint style: ink
-- outlines, paper cards a little askew, sun-yellow for the shouting.
--
-- Nothing hangs straight: every sticker has its own tilt (`hud.tilt`), the
-- score cards sway a little, and a card jumps when something happens to its
-- rider (a place gained, a life lost, a round won).
--
-- `tick` moves what is animated (cards sliding into race order, text that
-- lands with a bounce); `draw` only paints.

local Course = require("lib/course")

local abs, min, max, sin, cos, exp, floor, ceil = math.abs, math.min, math.max, math.sin, math.cos, math.exp, math.floor, math.ceil
local clamp = math.clamp
local vec = vector.create

local INK = vec(0.11, 0.1, 0.14)
local PAPER = vec(0.99, 0.96, 0.88)
local SUN = vec(1.0, 0.78, 0.25)
local GREY = vec(0.55, 0.55, 0.58)
local OUT_LINES = { "%s GOT DROPPED!", "BYE BYE %s!", "%s IS TOAST!", "%s ATE DIRT!", "SO LONG, %s!", "%s WENT HOME!" }
local WIN_LINES = { "%s SURVIVES!", "%s SENDS IT!", "%s RULES THE HILL!", "%s TAKES IT!" }

local function rgba(c: vector, a: number): any
	return { r = c.x, g = c.y, b = c.z, a = a }
end
local function lighter(c: vector, t: number): vector
	return c + (vec(1, 1, 1) - c) * t
end

local function new()
	local self: any = { mountain = "", centre = "", centre_color = SUN, centre_size = 150, centre_sub = "", loading = nil }
	local toasts: { any } = {}
	local poofs: { any } = {}
	local order: { any } = {} -- Riders, top card first.
	local pop = 0.0
	local time = 0.0
	local pick = 0
	local last_count = -1
	local cards_seen = 0

	local function k(): number
		local _, h = hud.size()
		return h / 900
	end

	-- Text with an ink outline, anchored left (0), centre (0.5) or right (1).
	local function label(text: string, x: number, y: number, size: number, color: any, anchor: number?, outline: boolean?)
		local w = hud.measure(text, size)
		local x0 = x - w * (anchor or 0)
		if x0 ~= x0 or y ~= y or abs(x0) > 1e5 or abs(y) > 1e5 or size < 1 then
			if not self.bad then
				self.bad = true
				print(`hud: bad label {text} x {x} y {y} size {size} w {w}`)
			end
			return
		end
		if outline == false then
			hud.text(text, x0, y, { size = size, color = color })
			return
		end
		-- A real stroke round the letters, and the same again in ink a little
		-- lower: the sticker's drop shadow.
		local o = max(2, size / 14)
		local ink = rgba(INK, if type(color) == "table" then color.a else 1)
		hud.text(text, x0, y + o * 0.9, { size = size, color = ink, outline = o, outline_color = ink })
		hud.text(text, x0, y, { size = size, color = color, outline = o, outline_color = ink })
	end

	-- A rounded, ink-bordered card with a drop shadow. Returns nothing; the
	-- caller writes on it.
	local function card(x: number, y: number, w: number, h: number, bg: any, alpha: number?)
		local s = k()
		local a = alpha or 1
		hud.box(x + 4 * s, y + 5 * s, w, h, rgba(vec(0, 0, 0), 0.3 * a), 12 * s)
		hud.box(x, y, w, h, rgba(INK, a), 12 * s)
		hud.box(x + 4 * s, y + 4 * s, w - 8 * s, h - 8 * s, rgba(bg, a), 9 * s)
	end

	local function heart(cx: number, cy: number, r: number, color: any)
		hud.circle(cx - r * 0.5, cy - r * 0.25, r * 0.56, color)
		hud.circle(cx + r * 0.5, cy - r * 0.25, r * 0.56, color)
		-- Steps that overlap, so a tilted heart shows no seams.
		for i = 0, 4 do
			local t = i / 5
			local w = r * 2.05 * (1 - t)
			hud.box(cx - w / 2, cy + r * (-0.05 + t * 1.05), w, r * (if i < 4 then 0.4 else 0.24), color)
		end
	end

	function self.toast(text: string, color: vector)
		table.insert(toasts, { text = text, color = color, age = 0.0, tilt = if #toasts % 2 == 0 then -2.5 else 2.0 })
		if #toasts > 5 then table.remove(toasts, 1) end
	end

	function self.eliminated(name: string, color: vector)
		pick += 1
		self.toast(string.format(OUT_LINES[pick % #OUT_LINES + 1], string.upper(name)), color)
	end

	-- A puff where a rider dropped off the screen; x and y are 0..1.
	function self.poof(x: number, y: number, color: vector)
		table.insert(poofs, { x = x, y = y, color = color, t = 0.0 })
	end

	function self.win_line(name: string): string
		pick += 1
		return string.format(WIN_LINES[pick % #WIN_LINES + 1], string.upper(name))
	end

	-- Big text in the middle lands with a little bounce.
	function self.shout(text: string, color: vector, size: number, sub: string?)
		if text ~= self.centre then pop = 0.0 end
		self.centre, self.centre_color, self.centre_size, self.centre_sub = text, color, size, sub or ""
	end

	function self.tick(dt: number, g: any)
		time += dt
		pop += dt
		for i = #toasts, 1, -1 do
			toasts[i].age += dt
			if toasts[i].age > 3.0 then table.remove(toasts, i) end
		end
		for i = #poofs, 1, -1 do
			poofs[i].t += dt
			if poofs[i].t > 0.8 then table.remove(poofs, i) end
		end
		-- Riders in race order: whoever is furthest down the mountain on top,
		-- the ones who are out at the bottom. They swap places only when one
		-- is clearly ahead, so a tight pack doesn't make the cards flicker.
		local riders = g.riders
		for i = #order, 1, -1 do
			if not table.find(riders, order[i]) then table.remove(order, i) end
		end
		for _, r in riders do
			if not table.find(order, r) then
				table.insert(order, r)
				r.card_y = nil
				-- Each card hangs at its own angle and slides in from the side.
				cards_seen += 1
				r.card_tilt = (if cards_seen % 2 == 0 then 1 else -1) * (2.6 + (cards_seen * 37 % 10) * 0.26)
				r.card_in, r.card_pop, r.card_hit = 0.0, 9.0, 9.0
				r.card_lives, r.card_wins, r.card_out = r.lives, r.wins, r.out
			end
			r.card_in = min(1.0, r.card_in + dt * 2.5)
			r.card_pop += dt
			r.card_hit += dt
			-- A life lost shakes the card, a round won or going out makes it jump.
			if r.lives < r.card_lives then r.card_hit = 0.0 end
			if r.wins > r.card_wins or (r.out and not r.card_out) then r.card_pop = 0.0 end
			r.card_lives, r.card_wins, r.card_out = r.lives, r.wins, r.out
		end
		local rank: { [any]: number } = {}
		for i, r in order do rank[r] = i end
		table.sort(order, function(a, b)
			if a.out ~= b.out then return not a.out end
			if a.out then return a.out_rank > b.out_rank end
			return rank[a] < rank[b]
		end)
		for i = 2, #order do
			local a, b = order[i - 1], order[i]
			if not a.out and not b.out and b.bike.s > a.bike.s + 1.0 then
				order[i - 1], order[i] = b, a
				b.card_pop = 0.0
			end
		end
		local y = 0.0
		for _, r in order do
			r.card_y = if r.card_y then r.card_y + (y - r.card_y) * (1.0 - exp(-dt * 14.0)) else y
			y += 1
		end
		-- The countdown and the shout at the gate.
		if g.phase == "countdown" then
			local left = g.COUNTDOWN - g.phase_time
			local n = ceil(left)
			if n ~= last_count then
				last_count = n
				pop = 0.0
			end
			self.centre = if left > 0 then tostring(n) else ""
			self.centre_color = ({ vec(0.6, 0.95, 0.4), SUN, vec(0.98, 0.45, 0.4) })[clamp(n, 1, 3)]
			self.centre_size, self.centre_sub = 150, ""
		elseif g.phase == "race" then
			if g.phase_time < 0.9 then
				self.shout("SEND IT!", SUN, 150)
			else
				self.centre = ""
			end
			last_count = -1
		end
	end

	local function draw_progress(g: any, w: number, s: number)
		local c = g.course
		local sw = w * 0.4
		local x0, y = (w - sw) * 0.5, 46 * s
		local function at(ss: number): number
			return x0 + sw * clamp((ss - Course.START_LINE) / (c.length - Course.START_LINE), 0, 1)
		end
		hud.box(x0 - 6 * s, y - 6 * s, sw + 12 * s, 12 * s, rgba(vec(0.12, 0.13, 0.17), 0.7), 6 * s)
		hud.box(x0 - 3 * s, y - 3 * s, sw + 6 * s, 6 * s, rgba(vec(0.99, 0.97, 0.92), 0.9), 3 * s)
		-- Cliff bands as small ticks so the run's shape is visible.
		for _, band in c.bands do
			hud.box(at(band.s) - 1.5 * s, y - 9 * s, 3 * s, 18 * s, rgba(vec(1.0, 0.55, 0.2), 0.9))
		end
		-- Finish flag.
		for i = 0, 3 do
			for j = 0, 1 do
				hud.box(x0 + sw + (8 + i * 6) * s, y + (-12 + j * 6) * s, 6 * s, 6 * s, if (i + j) % 2 == 0 then vec(1, 1, 1) else vec(0.12, 0.13, 0.17))
			end
		end
		for _, r in g.riders do
			local px = at(r.bike.s)
			hud.circle(px, y, 11 * s, vec(0.12, 0.13, 0.17))
			hud.circle(px, y, 8 * s, if r.out then rgba(GREY, 0.8) else r.color)
		end
	end

	local function draw_scores(g: any, w: number, s: number)
		local step = 0.0
		for _, r in order do
			local name = string.upper(r.name)
			local size = 22 * s
			local nw = hud.measure(name, size)
			local pips = g.rounds_to_win
			local note = if r.respawn_left > 0 and not r.out then "BACK IN " .. max(1, ceil(r.respawn_left)) else ""
			local hearts_w = max(1, r.lives) * 24 * s + (if note ~= "" then hud.measure(note, 18 * s) + 8 * s else 0)
			local cw = max(nw + 12 * s + pips * 14 * s, hearts_w) + 34 * s
			local ch = 68 * s
			-- In from the right, past its place and back.
			local t_in = r.card_in or 1.0
			local slide = (1.0 - t_in) ^ 2 * (1.0 - 2.6 * t_in)
			local hit = r.card_hit or 9.0
			local x = w - 30 * s - cw + slide * (cw + 60 * s) + 9 * s * exp(-hit * 7.0) * sin(hit * 46.0)
			local y = 22 * s + (r.card_y or step) * (ch + 8 * s)
			local alpha = if r.out then 0.7 else 1
			-- Its own tilt, a slow sway while riding, a jump and a wobble on news.
			local jump = r.card_pop or 9.0
			local sway = if r.out then 0.0 else 0.9 * sin(time * 1.7 + step * 1.9)
			local angle = (r.card_tilt or 0.0) * (if r.out then 1.6 else 1.0) + sway + 7.0 * exp(-jump * 5.0) * sin(jump * 17.0)
			hud.tilt(x + cw / 2, y + ch / 2, angle, 1.0 + 0.2 * exp(-jump * 6.0) * cos(jump * 15.0))
			card(x, y, cw, ch, if r.out then GREY else r.color, alpha)
			hud.text(name, x + 17 * s, y + 8 * s, { size = size, color = rgba(INK, alpha) })
			-- Rounds won: filled pips.
			for i = 1, pips do
				local px = x + 17 * s + nw + 14 * s + (i - 1) * 14 * s
				if i <= r.wins then
					hud.circle(px, y + 22 * s, 5.5 * s, rgba(INK, alpha))
				else
					hud.circle(px, y + 22 * s, 2.5 * s, rgba(INK, alpha * 0.6))
				end
			end
			for i = 1, r.lives do
				heart(x + 27 * s + (i - 1) * 24 * s, y + 49 * s, 8.5 * s, rgba(INK, alpha))
			end
			if note ~= "" then hud.text(note, x + 21 * s + max(1, r.lives) * 24 * s, y + 38 * s, { size = 18 * s, color = rgba(INK, alpha) }) end
			-- Out: crossed through.
			if r.out then hud.box(x + 12 * s, y + 20 * s, nw + 10 * s, 4 * s, rgba(INK, 0.85)) end
			hud.tilt()
			step += 1
		end
	end

	-- A full-screen card while the next mountain is put together.
	local function draw_loading(g: any, w: number, h: number, s: number)
		local l = self.loading
		hud.box(0, 0, w, h, vec(0.16, 0.2, 0.3))
		hud.box(0, h * 0.74, w, h * 0.26, vec(0.13, 0.16, 0.25))
		hud.tilt(w / 2, h * 0.4, -3.0)
		label(l.kicker, w / 2, h * 0.26, 34 * s, PAPER, 0.5)
		label(string.upper(l.title), w / 2, h * 0.33, 110 * s, SUN, 0.5)
		hud.tilt(w / 2, h * 0.52, 1.5)
		if l.sub ~= "" then label(l.sub, w / 2, h * 0.5, 30 * s, vec(0.98, 0.55, 0.45), 0.5) end
		hud.tilt()
		local bw = 420 * s
		hud.box(w / 2 - bw / 2 - 5 * s, h * 0.6 - 5 * s, bw + 10 * s, 26 * s, INK, 13 * s)
		hud.box(w / 2 - bw / 2, h * 0.6, max(16 * s, bw * clamp(l.progress, 0, 1)), 16 * s, SUN, 8 * s)
	end

	-- `g` is the game: riders, course, phase, round numbers. `tags` lists
	-- {text, pos (world), color} name tags, `warnings` riders near the edge.
	function self.draw(g: any)
		local w, h = hud.size()
		local s = k()
		if self.loading then
			draw_loading(g, w, h, s)
			return
		end
		if not g.course then return end
		-- Rain: slanted streaks falling across the picture, under everything.
		if self.rain then
			local now = game.time()
			for i = 1, 70 do
				local fall = 0.9 + (i % 7) * 0.09
				local u = (i * 0.618034 + now * 0.16 * fall) % 1.0
				local v = (i * 0.754877 + now * 1.5 * fall) % 1.0
				local x, y = (u * 1.2 - 0.1) * w, (v * 1.2 - 0.1) * h
				local len = (26 + (i % 5) * 9) * s
				hud.tilt(x, y, 12)
				hud.box(x - 1 * s, y - len * 0.5, 2 * s, len, "#e6f1f755", 1 * s)
			end
			hud.tilt()
		end
		-- Name tags over the riders.
		for _, r in g.riders do
			if r.tag and not r.out and r.respawn_left <= 0 then
				local x, y = hud.project(r.view.head_at)
				if x and y then label(r.name, x, y - 26 * s, 24 * s, lighter(r.color, 0.25), 0.5) end
			end
		end
		-- Riders falling behind get a pulsing marker in their colour at the edge.
		if g.phase == "race" then
			for _, r in g.riders do
				if not r.out and r.respawn_left <= 0 and r.danger > 0 then
					local x, y = hud.project(r.at)
					if x and y then
						local pulse = 0.6 + 0.4 * sin(time * 14.0)
						local px, py = clamp(x, 34 * s, w - 34 * s), clamp(y, 34 * s, h - 34 * s)
						hud.circle(px, py, 30 * s, rgba(INK, r.danger * pulse))
						hud.circle(px, py, 24 * s, rgba(r.color, r.danger * pulse))
						label("!", px, py - 22 * s, 34 * s, rgba(INK, r.danger * pulse), 0.5, false)
					end
				end
			end
		end
		for _, p in poofs do
			local a = 1.0 - p.t / 0.8
			local radius = (20.0 + p.t * 140.0) * s
			hud.circle(p.x * w, p.y * h, radius, rgba(p.color, a * 0.55))
			hud.circle(p.x * w, p.y * h, radius * 0.45, rgba(vec(1, 1, 1), a * 0.6))
		end
		draw_progress(g, w, s)
		-- The mountain's name on a sticker, the round under it.
		local title = string.upper(self.mountain)
		local tw = hud.measure(title, 30 * s)
		hud.tilt(34 * s + (tw + 36 * s) / 2, 52 * s, -3.5)
		card(34 * s, 26 * s, tw + 36 * s, 52 * s, SUN)
		hud.text(title, 52 * s, 36 * s, { size = 30 * s, color = INK })
		if g.round_number > 0 then label(string.format("Round %d", g.round_number), 44 * s, 90 * s, 22 * s, PAPER) end
		hud.tilt()
		draw_scores(g, w, s)
		for i, t in toasts do
			-- Slapped on: lands large, shrinks to size, each at its own angle.
			local a = clamp(3.0 - t.age, 0.0, 1.0)
			local size = 26 * s
			local tw2 = hud.measure(t.text, size)
			local y = (138 + (i - 1) * 58) * s
			hud.tilt(34 * s + (tw2 + 36 * s) / 2, y + 24 * s, t.tilt + 6.0 * exp(-t.age * 6.0) * sin(t.age * 18.0), 1.0 + 0.3 * exp(-t.age * 10.0))
			card(34 * s, y, tw2 + 36 * s, 48 * s, t.color, a)
			hud.text(t.text, 52 * s, y + 9 * s, { size = size, color = rgba(INK, a) })
			hud.tilt()
		end
		if self.centre ~= "" then
			-- Lands with a bounce and a wobble, never level. The bounce scales
			-- the drawn text; its size stays the same.
			local bounce = 1.0 + 0.35 * exp(-pop * 9.0) * cos(pop * 22.0)
			local size = self.centre_size * s
			local y = h * 0.28 - size * 0.1
			local lean = if tonumber(self.centre) and tonumber(self.centre) % 2 == 0 then 5.0 else -4.0
			hud.tilt(w / 2, y + size * 0.6, lean + 9.0 * exp(-pop * 6.0) * sin(pop * 19.0), bounce)
			for line in string.gmatch(self.centre, "[^\n]+") do
				label(line, w / 2, y, size, lighter(self.centre_color, 0.15), 0.5)
				y += size * 1.05
			end
			if self.centre_sub ~= "" then
				y += 14 * s
				for line in string.gmatch(self.centre_sub, "[^\n]+") do
					label(line, w / 2, y, 36 * s, PAPER, 0.5)
					y += 44 * s
				end
			end
			hud.tilt()
		end
	end

	return self
end

return { new = new, INK = INK, PAPER = PAPER, SUN = SUN }
