--!strict
-- Warm enamel and brass, attached to the table in overview shots.
local R = require("lib/rules")
local H = {}

local RED, INK, PAPER = "#b61628", "#181822", "#faf7ee"
local PANEL, TEXT, MUTED, AMBER = "#20150ee6", "#f9edd4", "#cfb995", "#eac382"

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
	hud.box(x, y, w, h, color or PANEL, S(11))
	hud.box(x + S(9), y, w - S(18), S(1.5), "#ebbd7464", 0)
end

local function money(n: number): string
	local s = tostring(math.floor(n))
	local out = s:reverse():gsub("(%d%d%d)", "%1,"):reverse()
	if out:sub(1, 1) == "," then out = out:sub(2) end
	return out
end
H.money = money

-- Screen-facing brass plates use a point on the felt as their anchor.
-- Reserve a little space around each plate for foreshortened views.
local function clear(used, x, y, w, h, sw, sh)
	if not x or not y or x - w / 2 < S(12) or x + w / 2 > sw - S(12)
		or y < S(105) or y + h / 2 > sh - S(20) then return false end
	for _, r in used do
		if math.abs(x - r.x) < (r.w + w) / 2 + S(6) and math.abs(y - r.y) < (r.h + h) / 2 + S(7) then return false end
	end
	table.insert(used, { x = x, y = y, w = w, h = h })
	return true
end

-- The lobby colour stays visible around the portrait even on the gold
-- turn plate. House players get a suit instead of a human profile.
local function portrait(seat, x, y, size)
	hud.circle(x, y, size * 0.53, "#180f09")
	hud.circle(x, y, size * 0.48, seat.color or AMBER)
	local r = size * 0.37
	if seat.bot or seat.id <= 0 or not hud.face(seat.id, x - r, y - r, r * 2) then
		hud.circle(x, y, r, "#25170f")
		H.suit(3, x, y, size * 0.54, TEXT)
	end
end

function H.plate(used, sw, sh, anchor, seat, note, clock)
	local x, y = hud.project(anchor)
	local name = seat.name
	local size = S(24)
	local label = note or money(seat.chips)
	local price = hud.measure(label, size)
	local nw = math.min(S(114), (hud.measure(name, size)))
	if hud.measure(name, size) > nw then
		local n = utf8.len(name) or 0
		while n > 1 and hud.measure(name, size) > nw do
			name = string.sub(seat.name, 1, (utf8.offset(seat.name, n) or 1) - 1) .. "…"
			n -= 1
		end
	end
	local d = if seat.dealer then S(32) else 0
	local w, h = nw + price + S(78) + d, S(50)
	if not clear(used, x, y, w, h, sw, sh) then return false end
	local l, top = x - w / 2, y - h / 2
	local hot = seat.turn
	local rim = if hot then "#f5d69c" else "#966338"
	local ink = if hot then "#27190e" elseif seat.folded then "#b99f84" else TEXT
	-- Cast shadow, bevel, enamel, brass divider and a dealer's medallion.
	hud.box(l - S(2), top + S(5), w + S(4), h, "#10080070", S(8))
	hud.box(l, top, w, h, rim, S(6))
	hud.box(l + S(2), top + S(2), w - S(4), h - S(4), if hot then AMBER else "#25170ff7", S(5))
	portrait(seat, l + S(24), y, S(39))
	local tx = l + S(50)
	if seat.dealer then
		local dx = l + w - S(20)
		hud.circle(dx, y, S(13), if hot then "#402516" else AMBER)
		H.center("D", dx, y - S(12), {size = S(20), color = if hot then TEXT else "#24150f"})
	end
	hud.text(name, tx, top + S(10), {size = size, width = nw + S(2), color = ink})
	hud.box(tx + nw + S(8), y - S(10), S(1.6), S(20), if hot then "#815228" else rim)
	hud.text(label, tx + nw + S(17), top + S(10), {size = size, color = if hot then ink elseif seat.folded then MUTED else AMBER})
	if hot and clock then
		hud.box(l + S(6), top + h - S(5), (w - S(12)) * clock, S(4), "#764120", S(1))
	end
	return true
end

-- Keep the pot with its chips. During portraits the phone has the full
-- betting information and a single, quiet caption identifies the turn.
function H.pot(used, sw, sh, view)
	if view.pot <= 0 or view.over then return end
	local label = "POT   " .. money(view.pot)
	local w = hud.measure(label, S(25)) + S(14)
	-- A long name can fill the gap between the near plates.
	for _, z in { 0.30, 0.49 } do
		local x, y = hud.project(vector.create(0, 0.764, z))
		if clear(used, x, y, w, S(36), sw, sh) then
			H.center(label, x, y - S(15), { size = S(25), color = TEXT, outline = S(2), outline_color = "#173727" })
			return
		end
	end
end

function H.caption(sw, title, sub, seat)
	local badge = if seat then S(50) else 0
	local line = hud.measure(title, S(30)) + badge
	local w = math.min(sw - S(50), math.max(line, if sub then hud.measure(sub, S(23)) else 0) + S(64))
	H.panel((sw - w) / 2, S(30), w, S(if sub then 92 else 59))
	if seat then portrait(seat, (sw - line) / 2 + S(19), S(59), S(41)) end
	H.center(title, (sw + badge) / 2, S(40), {size = S(30), color = TEXT})
	if sub then H.center(sub, sw / 2, S(80), {size = S(23), color = AMBER}) end
end

return H
