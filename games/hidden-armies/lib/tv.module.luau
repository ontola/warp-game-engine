--!strict
-- The TV's overlay, one language with the phone (phone/phone.css): plaques of
-- dark stone with cut corners in a metal frame, the army's crest on a shield,
-- Cinzel for names and titles, Alegreya Sans for the rest. Gold belongs to
-- the Sun army, silver to the Moon army, bone to nobody.
local R = require("lib/rules")
local F = require("lib/figures")
local B = require("lib/board")

local v = vector.create
local sin, cos, pi, max, min, clamp = math.sin, math.cos, math.pi, math.max, math.min, math.clamp
local TAU = pi * 2

local M = {}

local BONE, STONE, FAINT = "#efe4cc", "#15110dea", "#b9ab90"
local METAL = { "#d9a441", "#b9c6d8" }
local METAL_DARK = { "#6b4a1a", "#56627a" }
local TONES = { sun = "#f0c56e", moon = "#c6d6ee", vs = BONE, boom = "#ff9a4a", win = "#f3e2b4", tie = BONE, gold = "#f7cf72" }

local function key(id): string return tostring(id) end

-- A colour "#rrggbb" with an alpha 0..1.
local function fade(c: string, a: number): string
	local base = if #c == 9 then tonumber(string.sub(c, 8, 9), 16) :: number / 255 else 1
	return string.sub(c, 1, 7) .. string.format("%02x", clamp(math.floor(base * a * 255 + 0.5), 0, 255))
end

local function text(t: string, x: number, y: number, size: number, color: string, align: string?, width: number?, title: boolean?, outline: number?)
	hud.text(t, x, y, { size = size, color = color, align = (align or "left") :: any, width = width, font = if title then "crest" else "plain", outline = outline, outline_color = "#0c0907" } :: any)
end
local function wide(t: string, size: number, title: boolean?): number
	return (hud :: any).measure(t, size, if title then "crest" else "plain")
end

-- A rectangle with its corners cut by c.
local function notched(x: number, y: number, w: number, h: number, c: number, color: string)
	hud.polygon({ x + c, y, x + w - c, y, x + w, y + c, x + w, y + h - c, x + w - c, y + h, x + c, y + h, x, y + h - c, x, y + c }, color)
end

local function plaque(x: number, y: number, w: number, h: number, s: number, metal: string, dark: string, a: number?)
	local k = a or 1
	notched(x, y, w, h, 13 * s, fade(metal, k))
	notched(x + 2.5 * s, y + 2.5 * s, w - 5 * s, h - 5 * s, 12 * s, fade("#0d0a08", k))
	notched(x + 5 * s, y + 5 * s, w - 10 * s, h - 10 * s, 11 * s, fade(dark, k * 0.8))
	notched(x + 6.5 * s, y + 6.5 * s, w - 13 * s, h - 13 * s, 10 * s, fade("#1a1511", k))
end

-- A heater shield, point down, `w` wide, centred on x with its top at y.
local function shield(x: number, y: number, w: number, color: string)
	local h = w * 1.18
	local pts = { x - w / 2, y, x + w / 2, y, x + w / 2, y + h * 0.42 }
	for i = 1, 5 do
		local t = i / 6
		table.insert(pts, x + w / 2 * (1 - t ^ 1.9))
		table.insert(pts, y + h * (0.42 + 0.58 * t))
	end
	table.insert(pts, x)
	table.insert(pts, y + h)
	for i = 5, 1, -1 do
		local t = i / 6
		table.insert(pts, x - w / 2 * (1 - t ^ 1.9))
		table.insert(pts, y + h * (0.42 + 0.58 * t))
	end
	table.insert(pts, x - w / 2)
	table.insert(pts, y + h * 0.42)
	hud.polygon(pts, color)
end

-- The army's badge: a rayed sun, or a crescent in its dial.
local function crest(team: number, x: number, y: number, r: number, color: string, ground: string)
	if team == 1 then
		local pts = {}
		for k = 0, 23 do
			local a = k / 24 * TAU
			local q = if k % 2 == 1 then r * 0.62 elseif k % 4 == 0 then r else r * 0.86
			table.insert(pts, x + sin(a) * q)
			table.insert(pts, y - cos(a) * q)
		end
		hud.polygon(pts, color)
		hud.circle(x, y, r * 0.46, ground)
		hud.circle(x, y, r * 0.36, color)
	else
		for k = 0, 3 do
			local a = k / 4 * TAU
			local dx, dy = sin(a), -cos(a)
			hud.polygon({ x + dx * r, y + dy * r, x + dx * r * 0.7 - dy * r * 0.16, y + dy * r * 0.7 + dx * r * 0.16, x + dx * r * 0.7 + dy * r * 0.16, y + dy * r * 0.7 - dx * r * 0.16 }, color)
		end
		hud.circle(x, y, r * 0.80, color)
		hud.circle(x, y, r * 0.70, ground)
		hud.circle(x, y, r * 0.55, color)
		hud.circle(x + r * 0.12, y - r * 0.20, r * 0.44, ground)
	end
end

local function crest_shield(team: number, x: number, y: number, w: number, a: number?)
	local T = F.TEAMS[team]
	local k = a or 1
	shield(x, y, w, fade(METAL[team], k))
	shield(x, y + w * 0.055, w * 0.88, fade(T.ink, k))
	crest(team, x, y + w * 0.50, w * 0.31, fade(METAL[team], k), fade(T.ink, k))
end

-- A line that thins out to both sides with a diamond in the middle.
local function rule(x: number, y: number, w: number, s: number, color: string, a: number?)
	local c = fade(color, a or 1)
	hud.polygon({ x - w / 2, y, x - 14 * s, y - 1.6 * s, x - 14 * s, y + 1.6 * s }, c)
	hud.polygon({ x + w / 2, y, x + 14 * s, y - 1.6 * s, x + 14 * s, y + 1.6 * s }, c)
	hud.polygon({ x, y - 6 * s, x + 6 * s, y, x, y + 6 * s, x - 6 * s, y }, c)
end

local function label(k: string): string
	local K = R.KINDS[k]
	if k == "crown" or k == "trap" then return "" end
	return tostring(K.rank)
end

local function glyph(k: string, x: number, y: number, r: number, color: string)
	if k == "crown" then
		hud.polygon({ x - r, y - r * 0.55, x - r * 0.45, y + r * 0.05, x, y - r * 0.9, x + r * 0.45, y + r * 0.05, x + r, y - r * 0.55, x + r * 0.75, y + r * 0.7, x - r * 0.75, y + r * 0.7 }, color)
	else
		local pts = {}
		for i = 0, 15 do
			local a = i / 16 * TAU
			local q = if i % 2 == 0 then r else r * 0.45
			table.insert(pts, x + sin(a) * q)
			table.insert(pts, y - cos(a) * q)
		end
		hud.polygon(pts, color)
	end
end

-- A rank on a small shield, its point at (x, y).
local function badge(kind: string, x: number, y: number, s: number, team: number, big: boolean)
	local w = (if big then 58 else 31) * s
	local top = y - w * 1.18
	shield(x, top - 1.5 * s, w + 5 * s, "#0b0806c0")
	shield(x, top, w, METAL[team])
	shield(x, top + w * 0.06, w * 0.84, F.TEAMS[team].ink)
	local t = label(kind)
	if t == "" then
		glyph(kind, x, top + w * 0.50, w * 0.25, BONE)
	else
		local size = w * 0.74
		text(t, x - w, top + w * 0.07, size, BONE, "center", w * 2, true)
	end
end

local function cell_quad(x: number, y: number, inset: number): { number }?
	local c = B.cell(x, y)
	local h = 0.5 - inset
	local out = {}
	for _, p in { c + v(-h, 0.005, -h), c + v(h, 0.005, -h), c + v(h, 0.005, h), c + v(-h, 0.005, h) } do
		local sx, sy = hud.project(p)
		if not sx then return nil end
		table.insert(out, sx)
		table.insert(out, sy)
	end
	return out
end

local function who(state, team: number): string
	local names = {}
	for _, id in state.teams[team].members do
		local p = players.get(id)
		if p and not p.bot then table.insert(names, p.name) end
	end
	return if #names == 0 then "House general" else table.concat(names, " & ")
end

-- An army's plaque: crest, name, who leads it and a pip for every piece.
local function army(state, team: number, sw: number, s: number, mover, a: number)
	local g = state.g
	local alive = 0
	for _, p in g.pieces do
		if p.alive and p.team == team then alive += 1 end
	end
	local active = g.phase == "play" and g.turn == team
	local w, h = 372 * s, 96 * s
	local right = team == 2
	local x = if right then sw - 40 * s - w else 40 * s
	local y = 32 * s
	if active then
		local glow = 0.35 + 0.15 * sin(game.time() * 3)
		notched(x - 4 * s, y - 4 * s, w + 8 * s, h + 8 * s, 15 * s, fade(METAL[team], glow * a))
	end
	plaque(x, y, w, h, s, if active then METAL[team] else METAL_DARK[team], METAL_DARK[team], a)
	crest_shield(team, if right then x + w - 50 * s else x + 50 * s, y - 9 * s, 78 * s, a)
	local tx = if right then x + 20 * s else x + 104 * s
	local tw = w - 124 * s
	local al = if right then "right" else "left"
	text(F.TEAMS[team].name .. " Army", tx, y + 9 * s, 28 * s, fade(F.TEAMS[team].text, a), al, tw, true)
	local line, col = who(state, team), FAINT
	if g.phase == "setup" then
		line = line .. (if state.teams[team].ready then " · ready" else " · setting up")
	elseif active and not state.show.busy then
		local m = mover(team)
		line = if m then `{m.name} to move` else "Planning a move"
		col = BONE
	end
	text(line, tx, y + 41 * s, 21 * s, fade(col, a), al, tw)
	local step = tw / 16
	for k = 0, 15 do
		local px = if right then tx + tw - (k + 0.5) * step else tx + (k + 0.5) * step
		local py = y + 77 * s
		local r = 5.2 * s
		hud.polygon({ px, py - r * 1.25, px + r, py, px, py + r * 1.25, px - r, py }, fade(if k < alive then METAL[team] else "#3a322a", a))
	end
end

-- The battle card along the bottom: who fights whom, the loser fades.
local function versus(state, sw: number, sh: number, s: number)
	local sv = state.show
	local ev = sv.ev
	local t = game.time() - sv.t0
	local A = sv.a or 0
	local a = clamp((t - A * 0.7) * 4, 0, 1) * clamp((sv.len - 0.2 - t) * 4, 0, 1)
	if a <= 0 then return end
	local def = 3 - ev.team
	-- The side of the screen each stands on.
	local att_x = hud.project(B.cell(ev.fx, ev.fy)) or 0
	local def_x = hud.project(B.cell(ev.tx, ev.ty)) or 1
	local left = if att_x <= def_x then ev.team else def
	local fell = t > A + 2.6
	for side = 1, 2 do
		local team = if side == 1 then left else 3 - left
		local attacking = team == ev.team
		local kind = if attacking then ev.akind else ev.dkind
		local open = clamp((t - (A + if attacking then 0.2 else 0.7)) * 5, 0, 1)
		local lost = fell and (ev.outcome == "both" or (ev.outcome == "attacker") ~= attacking)
		local k = a * (if lost then 0.45 else 1)
		local w, h = 560 * s, 92 * s
		local slide = (1 - a) * 80 * s
		local x = if side == 1 then sw / 2 - 52 * s - w - slide else sw / 2 + 52 * s + slide
		local y = sh - 150 * s
		plaque(x, y, w, h, s, METAL[team], METAL_DARK[team], k)
		local cx = if side == 1 then x + 62 * s else x + w - 62 * s
		local cw = 92 * s
		shield(cx, y - 14 * s, cw, fade(METAL[team], k))
		shield(cx, y - 9 * s, cw * 0.87, fade(F.TEAMS[team].ink, k))
		local tx = if side == 1 then x + 126 * s else x + 24 * s
		local tw = w - 150 * s
		local al = if side == 1 then "left" else "right"
		if open > 0.5 then
			local rank = label(kind)
			if rank == "" then glyph(kind, cx, y + 32 * s, 22 * s, fade(BONE, k)) else text(rank, cx - 60 * s, y - 8 * s, 68 * s, fade(BONE, k), "center", 120 * s, true) end
			text(R.KINDS[kind].name, tx, y + 14 * s, 42 * s, fade(F.TEAMS[team].text, k), al, tw, true)
		else
			text("?", cx - 60 * s, y - 8 * s, 68 * s, fade(BONE, k), "center", 120 * s, true)
			text("Unknown", tx, y + 14 * s, 42 * s, fade(FAINT, k), al, tw, true)
		end
		text(if lost then "Fallen" elseif attacking then "Attacks" else "Defends", tx, y + 61 * s, 20 * s, fade(FAINT, k), al, tw)
	end
	local cy = sh - 104 * s
	local r = 40 * s
	hud.polygon({ sw / 2, cy - r, sw / 2 + r, cy, sw / 2, cy + r, sw / 2 - r, cy }, fade(BONE, a))
	hud.polygon({ sw / 2, cy - r * 0.92, sw / 2 + r * 0.92, cy, sw / 2, cy + r * 0.92, sw / 2 - r * 0.92, cy }, fade("#1a1511", a))
	text("vs", sw / 2 - 50 * s, cy - 17 * s, 28 * s, fade(BONE, a), "center", 100 * s, true)
end

local function headline(state, sw: number, sh: number, s: number)
	local g, sv = state.g, state.show
	local age = game.time() - sv.caption_at
	if sv.caption == "" or (age > 3.2 and g.phase ~= "over") then return end
	local over = g.phase == "over" and not sv.busy
	local a = clamp(age * 4, 0, 1) * (if over then 1 else clamp((3.2 - age) * 3, 0, 1))
	local size = (if sv.tone == "boom" then 104 elseif over then 118 else 72) * s
	local col = TONES[sv.tone] or BONE
	local y = if over then sh * 0.15 else sh * 0.075
	text(sv.caption, 0, y, size, fade(col, a), "center", sw, true, 5 * s)
	rule(sw / 2, y + size * 1.24, (420 + 260 * a) * s, s, col, a)
	if sv.sub ~= "" then text(sv.sub, 0, y + size * 1.34, 34 * s, fade(BONE, a), "center", sw, false, 3 * s) end
end

local function hint(t: string, sw: number, sh: number, s: number)
	local w = wide(t, 26 * s) + 64 * s
	plaque((sw - w) / 2, sh - 92 * s, w, 56 * s, s, "#8a7a5e", "#3c3327")
	text(t, (sw - w) / 2, sh - 80 * s, 26 * s, BONE, "center", w)
end

function M.draw(state, tv_team: number, mover)
	local sw, sh = hud.size()
	local s = sh / 1080
	local g, sv = state.g, state.show
	local film = sv.busy and sv.battle and sv.ev ~= nil
	local ft = if film then game.time() - sv.t0 else 0
	local in_film = if film then clamp((ft - sv.a * 0.7) * 4, 0, 1) * clamp((sv.len - ft) * 4, 0, 1) else 0
	-- Bars close in while a battle plays.
	if in_film > 0 then
		local h = 58 * s * in_film
		hud.box(0, 0, sw, h, "#070504")
		hud.box(0, sh - h, sw, h, "#070504")
	end
	-- Where the last move came from, and the controller's cursor.
	if g.last and not sv.busy and g.phase == "play" then
		local q = cell_quad(g.last.fx, g.last.fy, 0.34)
		if q then hud.polygon(q, fade(METAL[g.last.team], 0.30)) end
	end
	if tv_team > 0 and g.phase == "play" and g.turn == tv_team and not sv.busy then
		local c = state.cursor
		local p = if c.sel ~= 0 then R.piece(g, c.sel) else nil
		if p then
			for _, m in R.moves(g, p) do
				local q = cell_quad(m[1], m[2], 0.26)
				if q then hud.polygon(q, if m[3] then "#e2502e90" else fade(METAL[tv_team], 0.45)) end
			end
			local q = cell_quad(p.x, p.y, 0.04)
			if q then hud.polygon(q, fade(METAL[tv_team], 0.40)) end
		end
		local q = cell_quad(c.x, c.y, 0.02)
		if q then hud.polygon(q, "#efe4cc48") end
	end
	-- Ranks over the figures that are known.
	if not film then
		for _, p in g.pieces do
			local f = state.figs[key(p.id)]
			if p.alive and f and (f.open or p.team == tv_team) then
				local e = world.get(if f.open then f.shown else f.hidden)
				local at = if e then e.pos else B.cell(p.x, p.y)
				local x, y = hud.project(at + v(0, F.top(if f.open then p.kind else "bearer") * F.SCALE + 0.06, 0))
				if x and y then badge(p.kind, x, y, s, p.team, false) end
			end
		end
	end
	local quiet = 1 - in_film
	if quiet > 0.02 then
		army(state, 1, sw, s, mover, quiet)
		army(state, 2, sw, s, mover, quiet)
	end
	if film then versus(state, sw, sh, s) end
	if g.phase == "setup" then
		text("Hidden Armies", 0, sh * 0.155, 112 * s, "#f3e2b4", "center", sw, true, 6 * s)
		rule(sw / 2, sh * 0.155 + 140 * s, 760 * s, s, METAL[1])
		text("Arrange your army on your phone. Only you can see your ranks.", 0, sh * 0.155 + 156 * s, 34 * s, BONE, "center", sw, false, 3 * s)
		if tv_team > 0 then hint("No phone?  A: ready   Y: new setup", sw, sh, s) end
	else
		headline(state, sw, sh, s)
		if g.phase == "over" and not sv.busy then
			hint("Play again: tap it on a phone, or press A", sw, sh, s)
		elseif tv_team > 0 and g.turn == tv_team and not sv.busy and g.phase == "play" then
			hint("Pick a piece with A, then where it goes. B lets go.", sw, sh, s)
		end
	end
end

return M
