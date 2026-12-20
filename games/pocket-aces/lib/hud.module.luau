--!strict
-- What the TV draws over the table: the board and pot at the bottom, a
-- plate per seat down both sides (face, name in the lobby colour, chips,
-- the last action, whose turn and their clock), the caption at the top.
-- It never moves with the camera, so the hand stays readable in every shot.
local R = require("lib/rules")
local H = {}

local RED, INK, PAPER = "#b61628", "#181822", "#faf7ee"
local PANEL, TEXT, MUTED, AMBER = "#0d1020e0", "#eef0fc", "#a8adc4", "#f2b84b"

H.s = 1
local function S(x: number): number return x * H.s end

-- A suit symbol `size` pixels high, centred at x, y.
function H.suit(suit: number, x: number, y: number, size: number, color: string)
	local s = size
	if suit == 1 then
		hud.polygon({ x, y - s / 2, x + s * 0.36, y, x, y + s / 2, x - s * 0.36, y }, color)
	elseif suit == 2 then
		local r = s * 0.27
		hud.circle(x - r, y - s * 0.42 + r, r, color)
		hud.circle(x + r, y - s * 0.42 + r, r, color)
		hud.polygon({ x - 2 * r + r * 0.1, y - s * 0.42 + r * 1.3, x + 2 * r - r * 0.1, y - s * 0.42 + r * 1.3, x, y + s / 2 }, color)
	elseif suit == 3 then
		local r = s * 0.25
		hud.polygon({ x, y - s / 2, x + 2 * r, y + s * 0.08, x - 2 * r, y + s * 0.08 }, color)
		hud.circle(x - r, y - s * 0.12 + r, r, color)
		hud.circle(x + r, y - s * 0.12 + r, r, color)
		hud.polygon({ x, y + s * 0.1, x + s * 0.16, y + s / 2, x - s * 0.16, y + s / 2 }, color)
	else
		local r = s * 0.2
		hud.circle(x, y - s * 0.24, r, color)
		hud.circle(x - s * 0.22, y + s * 0.04, r, color)
		hud.circle(x + s * 0.22, y + s * 0.04, r, color)
		hud.polygon({ x, y + s * 0.02, x + s * 0.16, y + s / 2, x - s * 0.16, y + s / 2 }, color)
	end
end

-- A card `w` pixels wide at x, y (top left): face up, or its back (card nil).
function H.card(card: number?, x: number, y: number, w: number, dim: boolean?)
	local h = w * 1.4
	hud.box(x - S(1), y - S(1), w + S(2), h + S(2), "#00000080", w * 0.1)
	if card == nil then
		hud.box(x, y, w, h, "#6e1220", w * 0.09)
		hud.box(x + w * 0.1, y + w * 0.1, w * 0.8, h - w * 0.2, "#841e2c", w * 0.06)
		H.suit(3, x + w / 2, y + h / 2, w * 0.34, "#d6a850")
		return
	end
	local suit = card // 13
	local color = if suit == 1 or suit == 2 then RED else INK
	hud.box(x, y, w, h, PAPER, w * 0.09)
	hud.text(R.RANKS[card % 13 + 1], x + w * 0.08, y + w * 0.04, { size = w * 0.5, color = color })
	H.suit(suit, x + w * 0.62, y + h * 0.64, w * 0.56, color)
	if dim then hud.box(x, y, w, h, "#0d102099", w * 0.09) end
end

-- Text centred on x (hud.text centres within `width` from its x).
function H.center(text: string, x: number, y: number, opts)
	local w = 2000 * H.s
	opts.width = w
	opts.align = "center"
	hud.text(text, x - w / 2, y, opts)
end

function H.panel(x: number, y: number, w: number, h: number, color: string?)
	hud.box(x, y, w, h, color or PANEL, S(18))
	hud.box(x, y, w, S(1), "#ffffff14", 0)
end

local function money(n: number): string
	local s = tostring(math.floor(n))
	local out = s:reverse():gsub("(%d%d%d)", "%1,"):reverse()
	if out:sub(1, 1) == "," then out = out:sub(2) end
	return out
end
H.money = money

-- One seat's plate. `seat` is the table entry, `info` what the main game
-- knows about that person (face id, away, ready, peek, remaining seconds).
function H.plate(seat, info, x: number, y: number, w: number, right: boolean, show)
	local h = S(84)
	local turn = seat.turn
	local alpha = if seat.folded and not show.over then "80" else "ff"
	if turn then
		hud.box(x - S(4), y - S(4), w + S(8), h + S(8), AMBER .. "cc", S(21))
	end
	H.panel(x, y, w, h)
	local fx = if right then x + w - S(48) else x + S(48)
	local face_ok = info.player and hud.face(info.player, fx - S(30), y + h / 2 - S(30), S(60))
	if not face_ok then
		hud.circle(fx, y + h / 2, S(28), seat.color or "#888888")
		H.center(string.upper(string.sub(seat.name, 1, 1)), fx, y + h / 2 - S(18), { size = S(30), color = "#0d1020" })
	end
	hud.circle(fx + (if right then -S(26) else S(26)), y + h / 2 + S(24), S(7), seat.color or "#888888")
	local tx = if right then x + S(16) else x + S(92)
	local tw = w - S(108)
	local align = if right then "left" else "left"
	hud.text(seat.name, tx, y + S(10), { size = S(26), color = TEXT .. alpha, width = tw, align = align })
	local line = money(seat.chips)
	if seat.paid > 0 and not show.over then line ..= `  ·  bet {money(seat.paid)}` end
	hud.text(line, tx, y + S(42), { size = S(21), color = MUTED .. alpha, width = tw, align = align })
	local tag = seat.action
	if info.away and not seat.bot then tag = if tag ~= "" then tag .. "  ·  phone away" else "phone away" end
	if info.waiting then tag = if info.ready then "Ready" else "Not ready" end
	if tag ~= "" then
		hud.text(tag, tx, y + S(64) - S(2), { size = S(16), color = (if info.waiting and info.ready then "#3ddc97" elseif turn then AMBER else MUTED) .. alpha, width = tw, align = align })
	end
	if seat.dealer then
		local dx = if right then x - S(16) else x + w + S(16)
		hud.circle(dx, y + S(18), S(14), "#f4efe2")
		H.center("D", dx, y + S(6), { size = S(20), color = "#0d1020" })
	end
	if turn and info.seconds then
		local frac = math.clamp(info.seconds / math.max(1, info.limit), 0, 1)
		hud.box(x + S(16), y + h - S(8), (w - S(32)) * frac, S(4), (if info.seconds <= 10 then "#e2574c" else AMBER), S(2))
	end
	-- Cards beside the plate: shown at a contested showdown, or peeked by
	-- their owner (Y held), else nothing.
	local cards = if #seat.cards > 0 then seat.cards elseif info.peek then info.peek else nil
	if cards then
		local cw = S(50)
		local cx = if right then x - S(16) - 2 * cw - S(8) else x + w + S(16)
		if seat.dealer then cx += if right then -S(30) else S(30) end
		for k, c in cards do H.card(c, cx + (k - 1) * (cw + S(6)), y + h / 2 - cw * 0.7, cw, seat.folded) end
	end
end

-- The board and pot, bottom centre.
function H.board(view, sw: number, sh: number)
	local cw = S(78)
	local gap = S(10)
	local n = 5
	local bw = n * cw + (n - 1) * gap
	local pw = S(220)
	local total = bw + pw + S(64)
	local x = sw / 2 - total / 2
	local y = sh - S(40) - cw * 1.4 - S(32)
	H.panel(x, y, total, cw * 1.4 + S(32))
	for k = 1, n do
		local cx = x + S(24) + (k - 1) * (cw + gap)
		local card = view.board[k]
		if card then H.card(card, cx, y + S(16), cw) else hud.box(cx, y + S(16), cw, cw * 1.4, "#00000066", cw * 0.09) end
	end
	local px = x + S(24) + bw + S(24)
	hud.text("POT", px, y + S(22), { size = S(20), color = MUTED })
	hud.text(money(view.pot), px, y + S(46), { size = S(46), color = TEXT })
	if view.street ~= "" then hud.text(view.street, px, y + S(104), { size = S(20), color = AMBER }) end
end

return H
