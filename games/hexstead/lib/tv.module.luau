--!strict
-- The TV: a camera that follows what happens (a slow sweep over the whole
-- island, close-ups of each new building, the dice, the storm, the spot a
-- phone points at, a circle round the winner) and the overlay: number
-- tokens on the fields, harbour tags, the scores, whose turn it is, open
-- offers and the market.
local R = require("lib/rules")
local Terrain = require("lib/terrain")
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

function T.win(points: { vector })
	local c = v(0, 0, 0)
	for _, p in points do c += p end
	c /= math.max(#points, 1)
	shot = { kind = "orbit", at = c, dist = 120, left = 999, t = 0 }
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
		target = shot.at + v(0, 4, 0)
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

local INK = "#2a2018"
local PAPER = "#f6eeda"
local PAPER_2 = "#e5d6b2"
local GOODS = { timber = "#3f7a2e", clay = "#c2643a", wool = "#e9e4d4", grain = "#e2b04a", ore = "#7f7c90" }

local function panel(x: number, y: number, w: number, h: number, s: number)
	hud.box(x + 3 * s, y + 5 * s, w, h, "#00000055", 14 * s)
	hud.box(x, y, w, h, PAPER, 14 * s)
end

local function phase_text(gg, i: number): string
	if gg.phase == "setup_hamlet" then return "founds a hamlet"
	elseif gg.phase == "setup_road" then return "lays a road"
	elseif gg.phase == "roll" then return "rolls the dice"
	elseif gg.phase == "storm" then return "moves the storm"
	elseif gg.phase == "build" then return "builds and trades"
	end
	return ""
end

local function tokens(gg, s: number, pid: number?, sw: number, sh: number)
	if not pid then return end
	local eye = cam.pos
	for _, t in gg.tiles do
		if t.res == "" then continue end
		local x, z = t.x * HEX, t.y * HEX
		local p = isl.at + v(x, math.max(Terrain.height(isl.t, x, z), 0) + 2, z)
		local sx, sy = hud.project(p, pid)
		if not sx or not sy then continue end
		local dist = vector.magnitude(p - eye)
		local r = math.clamp(5200 / dist, 12, 40) * s
		local hot = number_flash.n == t.num and number_flash.t < 3.5
		local blocked = gg.storm == t.id
		if hot then hud.circle(sx, sy, r * (1.35 + 0.08 * math.sin(number_flash.t * 10)), "#fff2a8") end
		hud.circle(sx, sy + 2 * s, r, "#00000066")
		hud.circle(sx, sy, r, if blocked then "#8f8f96" else PAPER)
		local red = t.num == 6 or t.num == 8
		local size = r * 1.05
		hud.text(tostring(t.num), sx - r, sy - size * 0.62, { size = size, color = if red then "#b8291e" else INK, align = "center", width = r * 2 })
		-- Pips: how likely the number is.
		local pips = R.pips(t.num)
		for k = 1, pips do
			hud.circle(sx + (k - (pips + 1) / 2) * r * 0.22, sy + r * 0.58, r * 0.075, if red then "#b8291e" else INK)
		end
	end
	-- Harbour tags.
	for _, h in gg.harbours do
		if not h.label_at then continue end
		local sx, sy = hud.project(h.label_at, pid)
		if not sx or not sy then continue end
		local label = if h.kind == "any" then "3:1" else `2:1 {R.LABEL[h.kind]}`
		local w = hud.measure(label, 15 * s) + 22 * s
		hud.box(sx - w / 2, sy - 13 * s, w, 26 * s, "#1d2a33dd", 8 * s)
		if h.kind ~= "any" then hud.circle(sx - w / 2 + 11 * s, sy, 5 * s, GOODS[h.kind]) end
		hud.text(label, sx - w / 2 + (if h.kind == "any" then 0 else 9 * s), sy - 10 * s, { size = 15 * s, color = "#f4ead2", align = "center", width = w })
	end
end

local function bundle_text(b): string
	local parts = {}
	for _, res in R.RESOURCES do
		if (b[res] or 0) > 0 then table.insert(parts, `{b[res]} {R.LABEL[res]}`) end
	end
	return table.concat(parts, " + ")
end

function T.draw(st, pid: number?, bot_plays, connected, grace: number)
	if not isl then return end
	local gg = st.g
	local sw, sh = hud.size()
	local s = math.min(sh / 1080, sw / 1600)
	tokens(gg, s, pid, sw, sh)

	-- Scores, top left.
	local x, y = 28 * s, 26 * s
	local row = 50 * s
	local w = 380 * s
	panel(x, y, w, 58 * s + row * #gg.players, s)
	hud.text("HEXSTEAD", x + 20 * s, y + 14 * s, { size = 22 * s, color = "#8a6a3a" })
	hud.text(`first to {R.GOAL}`, x, y + 18 * s, { size = 16 * s, color = "#8a7a62", align = "right", width = w - 20 * s })
	for k, p in gg.players do
		local ry = y + 50 * s + (k - 1) * row
		local on = gg.turn == k and st.phase == "play"
		if on then hud.box(x + 8 * s, ry, w - 16 * s, row - 6 * s, "#fff6d0", 10 * s) end
		hud.circle(x + 30 * s, ry + row / 2 - 3 * s, 12 * s, p.color)
		local tag = ""
		if p.bot then tag = " · bot" elseif not connected(p.id) then tag = " · no phone" end
		hud.text(p.name .. tag, x + 52 * s, ry + 8 * s, { size = 21 * s, color = INK })
		local vp = R.vp(gg, p)
		hud.text(tostring(vp), x, ry + 4 * s, { size = 28 * s, color = INK, align = "right", width = w - 24 * s })
		local extra = `{R.cards(p)} cards`
		if gg.long_road == k then extra ..= " · Long Road" end
		hud.text(extra, x + 230 * s, ry + 14 * s, { size = 14 * s, color = "#7a6a52" })
	end

	-- Whose turn, top middle.
	if st.phase == "play" then
		local p = gg.players[gg.turn]
		local line = `{p.name} {phase_text(gg, gg.turn)}`
		local note = gg.messages[1] or ""
		local bw = math.max(hud.measure(line, 30 * s), hud.measure(note, 18 * s)) + 80 * s
		local bx = sw / 2 - bw / 2
		panel(bx, 22 * s, bw, 84 * s, s)
		hud.box(bx, 22 * s, 14 * s, 84 * s, p.color, 7 * s)
		hud.text(line, bx, 32 * s, { size = 30 * s, color = INK, align = "center", width = bw })
		hud.text(note, bx, 72 * s, { size = 18 * s, color = "#6a5a42", align = "center", width = bw })
		-- A person without a phone: how long until a bot steps in.
		if not p.bot and not connected(p.id) and not bot_plays(gg.turn) then
			local left = math.max(0, math.ceil(grace - st.away))
			local hint = `Open Hexstead on your phone. A bot plays for you in {left} s.`
			local hw = hud.measure(hint, 18 * s) + 40 * s
			hud.box(sw / 2 - hw / 2, 114 * s, hw, 34 * s, "#1d2a33dd", 10 * s)
			hud.text(hint, sw / 2 - hw / 2, 121 * s, { size = 18 * s, color = "#f4ead2", align = "center", width = hw })
		end
	end

	-- An open offer, under the banner.
	if gg.offer and st.phase == "play" then
		local o = gg.offer
		local from = gg.players[o.from]
		local line = `{from.name} offers {bundle_text(o.give)} for {bundle_text(o.get)}`
		local ow = hud.measure(line, 22 * s) + 60 * s
		local oy = 160 * s
		panel(sw / 2 - ow / 2, oy, ow, 78 * s, s)
		hud.text(line, sw / 2 - ow / 2, oy + 10 * s, { size = 22 * s, color = INK, align = "center", width = ow })
		local names = {}
		for _, p in gg.players do
			if p.index ~= o.from then
				local said = if R.contains(o.declined, p.index) then "no" else "…"
				table.insert(names, `{p.name}: {said}`)
			end
		end
		hud.text(table.concat(names, "   "), sw / 2 - ow / 2, oy + 44 * s, { size = 17 * s, color = "#6a5a42", align = "center", width = ow })
	end

	-- Market and costs, bottom left.
	local by = sh - 132 * s
	panel(x, by, 380 * s, 104 * s, s)
	hud.circle(x + 30 * s, by + 28 * s, 10 * s, GOODS[gg.market])
	hud.text(`Market: {R.LABEL[gg.market]} at 2 for 1`, x + 50 * s, by + 15 * s, { size = 20 * s, color = INK })
	hud.text("Road: timber + clay   Hamlet: + wool + grain", x + 20 * s, by + 50 * s, { size = 14 * s, color = "#6a5a42" })
	hud.text("Town: 2 grain + 3 ore   Festival: wool, grain, ore", x + 20 * s, by + 72 * s, { size = 14 * s, color = "#6a5a42" })

	-- The winner.
	if st.phase == "over" and gg.winner ~= 0 then
		local p = gg.players[gg.winner]
		local line = `{p.name} wins!`
		local bw = hud.measure(line, 64 * s) + 120 * s
		panel(sw / 2 - bw / 2, sh * 0.16, bw, 150 * s, s)
		hud.box(sw / 2 - bw / 2, sh * 0.16, bw, 16 * s, p.color, 8 * s)
		hud.text(line, sw / 2 - bw / 2, sh * 0.16 + 26 * s, { size = 64 * s, color = INK, align = "center", width = bw })
		hud.text("A new island rises soon", sw / 2 - bw / 2, sh * 0.16 + 104 * s, { size = 22 * s, color = "#6a5a42", align = "center", width = bw })
	end
	local _ = PAPER_2
end

return T
