--!strict
-- The TV: a camera that follows what happens (a slow sweep over the whole
-- island, close-ups of each new building, the dice, the storm, the spot a
-- phone points at, a circle round the winner) and the overlay: number
-- tokens on the fields, harbour tags, the scores, whose turn it is, open
-- offers and the market.
local R = require("lib/rules")
local Terrain = require("lib/terrain")
local Flags = require("lib/flags")
local v = vector.create

local T = {}

local HEX = Terrain.HEX
local isl: any = nil
local show: any = nil
-- Camera: where it is, where it goes.
local cam = { pos = v(0, 230, 290), target = v(0, 0, 20), fov = 38, cut = true }
local shot: any = { kind = "overview", left = 0 }
local aim_at: vector? = nil
local number_flash = { n = 0, t = 0 }
local cache: any = { over = 0 }

function T.bind(new_isl, new_show)
	isl, show = new_isl, new_show
end

function T.reset()
	shot = { kind = "overview", left = 0 }
	aim_at = nil
	number_flash = { n = 0, t = 0 }
end

function T.eye(): vector return cam.pos end

function T.cut() cam.cut = true end

function T.focus(at: vector, dist: number, seconds: number)
	shot = { kind = "focus", at = at, dist = dist, left = seconds }
end

function T.dice(at: vector, seconds: number)
	shot = { kind = "focus", at = at + v(0, 1, 0), dist = 34, left = seconds, low = true }
end

function T.overview(seconds: number)
	shot = { kind = "overview", left = seconds }
end

-- Circle the winner's standard.
function T.win(at: vector)
	shot = { kind = "orbit", at = at, dist = 78, left = 999, t = 0 }
end

function T.aim(at: vector?)
	aim_at = at
end

function T.flash_number(n: number)
	number_flash = { n = n, t = 0 }
end

-- A close-up still running: bots wait for it.
function T.busy(): boolean
	return shot.kind == "focus" and shot.left > 0.6
end

local function overview(t: number): (vector, vector)
	local sway = math.sin(t * 0.045) * 0.32
	local c = isl.at
	local d, h = 255, 205
	return c + v(math.sin(sway) * d, h, math.cos(sway) * d), c + v(0, 0, 14)
end

local function framing(at: vector, dist: number, low: boolean?): (vector, vector)
	-- Look from the same side as the overview, so cuts never flip.
	local back = vector.normalize(v(cam.pos.x - at.x, 0, cam.pos.z - at.z))
	if back ~= back then back = v(0, 0, 1) end
	back = vector.normalize(back + v(0, 0, 0.6))
	local up = if low then 0.45 else 0.85
	return at + back * dist + v(0, dist * up, 0), at
end

function T.tick(dt: number, t: number, pid: number?)
	if not isl then return end
	shot.left -= dt
	number_flash.t += dt
	local pos, target
	if T.fixed then
		pos, target = T.fixed[1], T.fixed[2]
		cam.cut = true
	elseif shot.kind == "orbit" then
		shot.t += dt
		local a = shot.t * 0.12
		pos = shot.at + v(math.sin(a) * shot.dist, shot.dist * 0.55, math.cos(a) * shot.dist)
		target = shot.at + v(0, 11, 0)
	elseif shot.kind == "focus" and shot.left > 0 then
		pos, target = framing(shot.at, shot.dist, shot.low)
	elseif aim_at then
		pos, target = framing(aim_at, 105)
	else
		pos, target = overview(t)
	end
	if cam.cut then
		cam.pos, cam.target = pos, target
		cam.cut = false
	else
		local k = 1 - math.exp(-dt * 1.8)
		cam.pos += (pos - cam.pos) * k
		cam.target += (target - cam.target) * k
	end
	if pid then camera.set(pid, { pos = cam.pos, target = cam.target, fov = cam.fov, near = 0.5 }) end
end

-- ------------------------------------------------------------ overlay

-- The Godot game's look: cream paper in a dark green frame, Alegreya
-- lettering, kept small so the island fills the screen.
local INK = "#3a2a1c"
local SOFT = "#7a6450"
local PAPER = "#f4e8c8"
local FRAME = "#2f4a3a"
local GOLD = "#c9a24a"
local GOODS = { timber = "#3f7a2e", clay = "#c2643a", wool = "#e9e4d4", grain = "#e2b04a", ore = "#7f7c90" }

-- Panels drawn this frame: tokens and tags under them are left out (the
-- HUD draws text above every box).
local covered: { { number } } = {}
local function free(x: number, y: number, r: number): boolean
	for _, c in covered do
		if x + r > c[1] and x - r < c[1] + c[3] and y + r > c[2] and y - r < c[2] + c[4] then return false end
	end
	return true
end

local function paper(x: number, y: number, w: number, h: number, s: number, r: number?)
	table.insert(covered, { x - 4 * s, y - 4 * s, w + 10 * s, h + 12 * s })
	local rr = (r or 12) * s
	hud.box(x + 3 * s, y + 5 * s, w, h, "#00000040", rr)
	hud.box(x, y, w, h, FRAME, rr)
	hud.box(x + 3 * s, y + 3 * s, w - 6 * s, h - 6 * s, PAPER, rr - 3 * s)
end

local function text(t: string, x: number, y: number, size: number, color: string, font: string?, align: string?, width: number?)
	hud.text(t, x, y, { size = size, color = color, font = font or "serif", align = align :: any, width = width })
end

local function measure(t: string, size: number, font: string?): number
	return (hud.measure(t, size, font or "serif"))
end

local function phase_text(gg): string
	if gg.phase == "setup_hamlet" then return "founds a hamlet"
	elseif gg.phase == "setup_road" then return "lays a road"
	elseif gg.phase == "roll" then return "rolls the dice"
	elseif gg.phase == "storm" then return "moves the storm"
	elseif gg.phase == "build" then return "builds and trades"
	end
	return ""
end

-- Screen pixels a metre takes at world point `at`.
local function hud_scale(at: vector): number
	local _, sh = hud.size()
	return sh / (2 * math.tan(math.rad(cam.fov) / 2) * math.max(vector.magnitude(at - cam.pos), 1))
end

local function tokens(gg, s: number, pid: number?)
	if not pid then return end
	local eye = cam.pos
	-- Nothing on top of the cards that hang over the fields.
	for _, c in show.fly do
		if c.t < 0 then continue end
		local at = (world.get(c.id) :: any).pos
		local sx, sy = hud.project(at, pid)
		if sx and sy then
			local r = (world.get(c.id) :: any).size.x * hud_scale(at)
			table.insert(covered, { sx - r * 0.36, sy - r * 0.5, r * 0.72, r })
		end
	end
	-- Nor over a player's face in a close-up. From afar the numbers win.
	for _, c in Flags.pictures(isl) do
		local r = c.r * hud_scale(c.at)
		if r < 34 * s then continue end
		local sx, sy = hud.project(c.at, pid)
		if sx and sy then table.insert(covered, { sx - r, sy - r, r * 2, r * 2 }) end
	end
	local taken = {}
	for _, t in gg.tiles do
		if t.res == "" then continue end
		local x, z = t.x * HEX, t.y * HEX
		local p = isl.at + v(x, math.max(Terrain.height(isl.t, x, z), 0) + 2, z)
		local sx, sy = hud.project(p, pid)
		if not sx or not sy then continue end
		local r = math.clamp(5000 / vector.magnitude(p - eye), 11, 36) * s
		if not free(sx, sy, r * 1.3) then continue end
		table.insert(taken, { sx - r, sy - r, r * 2, r * 2 })
		local hot = number_flash.n == t.num and number_flash.t < 3.5
		if hot then hud.circle(sx, sy, r * (1.3 + 0.08 * math.sin(number_flash.t * 10)), "#ffe9a0") end
		hud.circle(sx + 1.5 * s, sy + 3 * s, r, "#00000045")
		hud.circle(sx, sy, r, "#5a4632")
		hud.circle(sx, sy, r * 0.9, if gg.storm == t.id then "#b9b3a6" else PAPER)
		local red = t.num == 6 or t.num == 8
		local ink = if red then "#a8321e" else INK
		local size = r * 1.05
		text(tostring(t.num), sx - r, sy - size * 0.72, size, ink, "caps", "center", r * 2)
		local pips = R.pips(t.num)
		for k = 1, pips do
			hud.circle(sx + (k - (pips + 1) / 2) * r * 0.2, sy + r * 0.55, r * 0.065, ink)
		end
	end
	for _, c in taken do table.insert(covered, c) end
	-- Harbour tags: small paper labels by the piers.
	for _, h in gg.harbours do
		if not h.label_at then continue end
		local sx, sy = hud.project(h.label_at, pid)
		if not sx or not sy or not free(sx, sy, 30 * s) then continue end
		local label = if h.kind == "any" then "3 : 1" else `2 : 1`
		local size = 14 * s
		local w = measure(label, size, "caps") + (if h.kind == "any" then 16 else 30) * s
		hud.box(sx - w / 2, sy - 11 * s, w, 22 * s, "#f4e8c8e8", 6 * s)
		if h.kind ~= "any" then
			hud.circle(sx - w / 2 + 11 * s, sy, 5.5 * s, "#5a4632")
			hud.circle(sx - w / 2 + 11 * s, sy, 4.5 * s, GOODS[h.kind])
		end
		text(label, sx - w / 2 + (if h.kind == "any" then 0 else 9 * s), sy - 10 * s, size, FRAME, "caps", "center", w)
	end
end

local function bundle_text(b): string
	local parts = {}
	for _, res in R.RESOURCES do
		if (b[res] or 0) > 0 then table.insert(parts, `{b[res]} {R.LABEL[res]}`) end
	end
	return table.concat(parts, " and ")
end

-- Hide the overlay (pictures for the cards, tools/make_cards.py).
local hidden = false
function T.bare(on: boolean) hidden = on end

function T.draw(st, pid: number?, bot_plays, connected, grace: number)
	if not isl or hidden then return end
	local gg = st.g
	local sw, sh = hud.size()
	local s = math.min(sh / 1080, sw / 1700)
	covered = {}

	-- Scores, top left: small.
	local x, y = 26 * s, 24 * s
	local row = 42 * s
	local w = 300 * s
	local h = 50 * s + row * #gg.players + 10 * s
	paper(x, y, w, h, s)
	text("Hexstead", x + 20 * s, y + 12 * s, 22 * s, INK, "caps")
	text(`round {gg.round} · first to {R.GOAL}`, x, y + 17 * s, 14 * s, SOFT, "serif", "right", w - 18 * s)
	hud.box(x + 18 * s, y + 44 * s, w - 36 * s, 1.5 * s, "#2f4a3a60")
	for k, p in gg.players do
		local ry = y + 52 * s + (k - 1) * row
		if gg.turn == k and st.phase == "play" then
			hud.polygon({ x + 7 * s, ry + 9 * s, x + 15 * s, ry + 15 * s, x + 7 * s, ry + 21 * s }, "#b0482a")
		end
		hud.circle(x + 36 * s, ry + 16 * s, 10 * s, "#00000050")
		hud.circle(x + 36 * s, ry + 15 * s, 10 * s, p.color)
		if not p.bot then hud.face(p.id, x + 20 * s, ry - 1 * s, 32 * s) end
		text(p.name, x + 54 * s, ry + 1 * s, 20 * s, INK, "caps")
		local note = if p.bot then "bot" elseif not connected(p.id) then "no phone yet" else `{R.cards(p)} cards`
		if gg.long_road == k then note ..= " · Long Road" end
		text(note, x + 54 * s, ry + 22 * s, 13 * s, SOFT)
		text(tostring(R.vp(gg, p)), x, ry + 1 * s, 28 * s, INK, "caps", "right", w - 20 * s)
	end

	-- Market day, top right: one small tag.
	local market = `Market day: {R.LABEL[gg.market]} 2 for 1`
	local mw = measure(market, 17 * s) + 52 * s
	paper(sw - mw - 26 * s, 24 * s, mw, 40 * s, s, 10)
	hud.circle(sw - mw - 26 * s + 24 * s, 44 * s, 8 * s, "#5a4632")
	hud.circle(sw - mw - 26 * s + 24 * s, 44 * s, 7 * s, GOODS[gg.market])
	text(market, sw - mw - 26 * s + 38 * s, 33 * s, 17 * s, INK)

	-- Whose turn, bottom middle.
	if st.phase == "play" then
		local p = gg.players[gg.turn]
		local line = `{p.name} {phase_text(gg)}`
		local note = gg.messages[1] or ""
		if not p.bot and not connected(p.id) and not bot_plays(gg.turn) then
			note = `Open Hexstead on your phone, or a bot plays in {math.max(0, math.ceil(grace - st.away))} s`
		end
		local bw = math.max(measure(line, 28 * s, "caps"), measure(note, 17 * s)) + 96 * s
		local bx, by = sw / 2 - bw / 2, sh - 108 * s
		paper(bx, by, bw, 80 * s, s)
		hud.circle(bx + 34 * s, by + 40 * s, 15 * s, "#00000050")
		hud.circle(bx + 34 * s, by + 39 * s, 15 * s, p.color)
		if not p.bot then hud.face(p.id, bx + 11 * s, by + 16 * s, 46 * s) end
		text(line, bx + 60 * s, by + 10 * s, 28 * s, INK, "caps")
		text(note, bx + 60 * s, by + 46 * s, 17 * s, SOFT)

		-- An open offer, just above.
		if gg.offer then
			local o = gg.offer
			local from = gg.players[o.from]
			local offer = `{from.name} offers {bundle_text(o.give)} for {bundle_text(o.get)}`
			local names = {}
			for _, q in gg.players do
				if q.index ~= o.from then
					table.insert(names, `{q.name} {if R.contains(o.declined, q.index) then "says no" else "thinks"}`)
				end
			end
			local who = table.concat(names, " · ")
			local ow = math.max(measure(offer, 19 * s), measure(who, 15 * s)) + 40 * s
			local oy = by - 78 * s
			paper(sw / 2 - ow / 2, oy, ow, 66 * s, s, 10)
			text(offer, sw / 2 - ow / 2, oy + 9 * s, 19 * s, INK, "serif", "center", ow)
			text(who, sw / 2 - ow / 2, oy + 36 * s, 15 * s, SOFT, "serif", "center", ow)
		end
	end

	-- The winner.
	if st.phase == "over" and gg.winner ~= 0 then
		local p = gg.players[gg.winner]
		local line = `{p.name} wins!`
		local bw = measure(line, 60 * s, "caps") + 140 * s
		local by = sh * 0.14
		paper(sw / 2 - bw / 2, by, bw, 136 * s, s, 16)
		hud.box(sw / 2 - bw / 2 + 3 * s, by + 3 * s, bw - 6 * s, 12 * s, p.color, 10 * s)
		text(line, sw / 2 - bw / 2, by + 22 * s, 60 * s, INK, "caps", "center", bw)
		text("A new island rises soon", sw / 2 - bw / 2, by + 94 * s, 20 * s, SOFT, "serif", "center", bw)
	end
	tokens(gg, s, pid)
	local _ = GOLD
end

return T
