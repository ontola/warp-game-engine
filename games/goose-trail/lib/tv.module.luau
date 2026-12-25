--!strict
-- The TV's overlay, one language with the phone (phone/phone.css): boards of
-- dark oak in a brass frame with cut corners, Cinzel for names and numbers as
-- they are inlaid in the stones, Alegreya Sans for the rest. A player's own
-- colour is only ever their scarf: a disc on their board and over their goose.
local R = require("lib/rules")
local Show = require("lib/show")

local v = vector.create
local max, clamp = math.max, math.clamp

local M = {}

local CREAM, FAINT = "#f4e8cd", "#c3b08c"
local BRASS, BRASS_DARK, OAK = "#d9a441", "#6b4a1a", "#1d130b"
local TONES = { dice = "#f7d98a", goose = "#f7cf72", bad = "#ff9d7a", calm = "#d6e4ee", win = "#f7d98a" }

local function fade(c: string, a: number): string
	local base = if #c == 9 then tonumber(string.sub(c, 8, 9), 16) :: number / 255 else 1
	return string.sub(c, 1, 7) .. string.format("%02x", clamp(math.floor(base * a * 255 + 0.5), 0, 255))
end

local function text(t: string, x: number, y: number, size: number, color: string, align: string?, width: number?, title: boolean?, outline: number?)
	hud.text(t, x, y, { size = size, color = color, align = (align or "left") :: any, width = width, font = if title then "crest" else "plain", outline = outline, outline_color = "#120a05" } :: any)
end
local function wide(t: string, size: number, title: boolean?): number
	return (hud :: any).measure(t, size, if title then "crest" else "plain")
end

local function notched(x: number, y: number, w: number, h: number, c: number, color: string)
	hud.polygon({ x + c, y, x + w - c, y, x + w, y + c, x + w, y + h - c, x + w - c, y + h, x + c, y + h, x, y + h - c, x, y + c }, color)
end

-- An oak board in its brass frame.
local function board(x: number, y: number, w: number, h: number, s: number, bright: boolean, a: number?)
	local k = a or 1
	if bright then notched(x - 4 * s, y - 4 * s, w + 8 * s, h + 8 * s, 14 * s, fade(BRASS, (0.30 + 0.14 * math.sin(game.time() * 3)) * k)) end
	notched(x, y, w, h, 12 * s, fade(if bright then BRASS else "#8f6c30", k))
	notched(x + 2.5 * s, y + 2.5 * s, w - 5 * s, h - 5 * s, 11 * s, fade("#0d0704", k))
	notched(x + 5 * s, y + 5 * s, w - 10 * s, h - 10 * s, 10 * s, fade(BRASS_DARK, k * 0.8))
	notched(x + 6.5 * s, y + 6.5 * s, w - 13 * s, h - 13 * s, 9 * s, fade(OAK, k))
end

local function rule(x: number, y: number, w: number, s: number, color: string, a: number)
	local c = fade(color, a)
	hud.polygon({ x - w / 2, y, x - 14 * s, y - 1.6 * s, x - 14 * s, y + 1.6 * s }, c)
	hud.polygon({ x + w / 2, y, x + 14 * s, y - 1.6 * s, x + 14 * s, y + 1.6 * s }, c)
	hud.polygon({ x, y - 6 * s, x + 6 * s, y, x, y + 6 * s, x - 6 * s, y }, c)
end

local function status(p, pos: number, settled: boolean): string
	if not settled then return if pos == 0 then "At the gate" else "On the way" end
	if p.stuck == "well" then return "In the well" end
	if p.stuck == "prison" then return "Locked up" end
	if p.rest > 0 then return "Resting at the inn" end
	if pos == 0 then return "At the gate" end
	if pos == R.LAST then return "Home" end
	return `{R.LAST - pos} to go`
end

local function player(state, i: number, y: number, s: number)
	local g = state.g
	local p = g.players[i]
	local pos, settled = Show.shown(state, i)
	local sv = state.show
	local turn = if sv.busy then i == sv.ev.player else i == g.turn and g.phase == "play"
	local x, w, h = 40 * s, 372 * s, 74 * s
	board(x, y, w, h, s, turn)
	local cx, cy = x + 45 * s, y + h / 2
	hud.circle(cx, cy, 27 * s, BRASS)
	hud.circle(cx, cy, 24.5 * s, "#0d0704")
	hud.circle(cx, cy, 23 * s, state.colors[i])
	hud.circle(cx, cy, 17.5 * s, "#150d07")
	text(tostring(pos), cx - 40 * s, cy - 14 * s, 23 * s, CREAM, "center", 80 * s, true)
	text(state.names[i] or "?", x + 86 * s, y + 11 * s, 26 * s, if turn then CREAM else "#ddceae", "left", w - 100 * s, true)
	text(status(p, pos, settled), x + 86 * s, y + 39 * s, 20 * s, if settled and p.stuck ~= "" then "#ff9d7a" else FAINT, "left", w - 100 * s)
	-- The way still to go, a thin line along the bottom of the board.
	local lx, lw, ly = x + 14 * s, w - 28 * s, y + h - 10.5 * s
	hud.box(lx, ly, lw, 2.5 * s, "#4a3417")
	if pos > 0 then hud.box(lx, ly, lw * pos / R.LAST, 2.5 * s, BRASS) end
end

-- The rules know the winner at the throw; the TV only once the film has told it.
local function won(state): boolean
	return state.g.phase == "over" and state.show.tone == "win"
end

local function tags(state, s: number)
	-- A name over every goose the camera is near, unless a headline is there.
	local sv = state.show
	local over = sv.caption ~= "" and game.time() - sv.caption_at < 3 or won(state) or state.g.revision == 0
	local _, sh = hud.size()
	local cam = state.show.cam.pos
	local two = {}
	for i, p in state.g.players do
		local e = world.get(state.geese[i].body)
		if e and p then
			local head = e.pos + v(0, 1.12, 0)
			local d = vector.magnitude(head - cam)
			local x, y = hud.project(head)
			if x and y and d < 13 and not (over and y < sh * 0.30) then
				local near = clamp((13 - d) / 3, 0, 1)
				-- One size: text whose size follows the camera is drawn anew every frame.
				local size = 23 * s
				local name = state.names[i] or "?"
				local w = wide(name, size) + size * 1.9
				-- Tags that would overlap step up.
				for _, o in two do
					if math.abs(o.x - x) < (o.w + w) / 2 and math.abs(o.y - y) < size * 1.6 then y = o.y - size * 1.7 end
				end
				table.insert(two, { x = x, y = y, w = w })
				notched(x - w / 2, y - size * 0.75, w, size * 1.5, size * 0.3, fade("#120b06", 0.78 * near))
				hud.circle(x - w / 2 + size * 0.72, y, size * 0.33, fade(state.colors[i], near))
				text(name, x - w / 2 + size * 1.25, y - size * 0.55, size, fade(CREAM, near), "left", w)
			end
		end
	end
end

local function headline(state, sw: number, sh: number, s: number)
	local sv = state.show
	local age = game.time() - sv.caption_at
	local over = won(state)
	if sv.caption == "" or (age > 3 and not over) then return end
	local a = clamp(age * 5, 0, 1) * (if over then 1 else clamp((3 - age) * 3, 0, 1))
	local size = (if over then 112 elseif sv.tone == "dice" then 92 else 76) * s
	local col = TONES[sv.tone] or CREAM
	local y = sh * 0.075
	text(sv.caption, 0, y, size, fade(col, a), "center", sw, true, 5 * s)
	rule(sw / 2, y + size * 1.24, (380 + 240 * a) * s, s, col, a)
	if sv.sub ~= "" then text(sv.sub, 0, y + size * 1.34, 34 * s, fade(CREAM, a), "center", sw, false, 3 * s) end
end

function M.draw(state, whose: (number) -> string)
	local sw, sh = hud.size()
	local s = sh / 1080
	local g, sv = state.g, state.show
	tags(state, s)
	local y = 32 * s
	for i in g.players do
		player(state, i, y, s)
		y += 84 * s
	end
	local since = game.time() - sv.intro
	if g.revision == 0 and not sv.busy then
		local a = clamp(since * 1.5, 0, 1) * clamp((9 - since) * 1.5, 0, 1)
		if a > 0 then
			text("Goose Trail", 0, sh * 0.13, 124 * s, fade("#f7e3ae", a), "center", sw, true, 6 * s)
			rule(sw / 2, sh * 0.13 + 154 * s, 760 * s, s, BRASS, a)
			text("Throw the dice and follow the stones. First exactly on 63 wins.", 0, sh * 0.13 + 170 * s, 34 * s, fade(CREAM, a), "center", sw, false, 3 * s)
		end
	else
		headline(state, sw, sh, s)
	end
	local hint = ""
	if g.phase == "over" then
		if not sv.busy then hint = "Play again: tap it on a phone, or press A" end
	elseif not sv.busy then
		hint = whose(g.turn)
	end
	if hint ~= "" then
		local w = max(320 * s, wide(hint, 27 * s) + 68 * s)
		board((sw - w) / 2, sh - 98 * s, w, 60 * s, s, false)
		text(hint, (sw - w) / 2, sh - 85 * s, 27 * s, CREAM, "center", w)
	end
end

return M
