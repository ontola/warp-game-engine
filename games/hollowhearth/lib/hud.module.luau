-- What each person sees over their view: health, the hotbar, build mode,
-- the make menu, the time of day and the Rootmother's health.

local T = require("content/tiles")
local R = require("content/recipes")
local Keepers = require("lib/keepers")

local M = {}

local INK = "#203633"
local SOFT_INK = "#48564d"
local STOCK = "#e9d8b5"
local TEAL = "#254441"
local OCHRE = "#ecc27e"
local TRACK = "#c0ad89"
local MOSS = "#376349"
local CLAY = "#88372e"
local WATER = "#236482"
local SHADOW = { 0.04, 0.09, 0.08, 0.56 }

-- A square-cut scrap held off the layer beneath it by one hard shadow.
local function paper(x: number, y: number, w: number, h: number, color: string, u: number)
	hud.box(x + 2 * u, y + 3 * u, w, h, SHADOW)
	hud.box(x, y, w, h, color)
end

-- hud.text aligns inside a box from x to x + width: centre and right
-- align on x itself here.
local function txt(s: string, x: number, y: number, o: any?)
	local opts = o or {}
	if opts.align == "center" then
		local w = opts.width or 1600
		opts.width = w
		x -= w / 2
	elseif opts.align == "right" then
		local w = opts.width or 1600
		opts.width = w
		x -= w
	end
	hud.text(s, x, y, opts)
end

local function short(id: number): string
	return Keepers.item_name(id)
end

local function cost_line(k: any, cost: { [number]: number }): { any }
	local parts = {}
	for id, n in cost do
		table.insert(parts, { text = `{n} {short(id)}`, ok = (k.inv[id] or 0) >= n })
	end
	table.sort(parts, function(a, b) return a.text < b.text end)
	return parts
end

local function draw_costs(parts: { any }, x: number, y: number, size: number)
	for _, p in parts do
		local w = hud.measure(p.text, size)
		txt(p.text, x, y, { size = size, color = if p.ok then INK else CLAY })
		x += w + size * 0.8
	end
end

function M.view(k: any, ctx: any)
	local vx, vy, vw, vh = hud.view(k.id)
	local u = math.min(vh / 720, vw / 520)
	local pad = 14 * u

	-- Health and tools, top left.
	paper(vx + pad, vy + pad, 198 * u, 58 * u, STOCK, u)
	hud.box(vx + pad, vy + pad, 5 * u, 58 * u, k.color)
	txt(k.name, vx + pad + 12 * u, vy + pad + 4 * u, { size = 17 * u, color = INK, width = 178 * u })
	local frac = math.clamp(k.hp / 100, 0, 1)
	hud.box(vx + pad + 12 * u, vy + pad + 28 * u, 176 * u, 10 * u, TRACK)
	if frac > 0 then
		hud.box(vx + pad + 12 * u, vy + pad + 28 * u, 176 * u * frac, 10 * u, if frac > 0.35 then MOSS else CLAY)
	end
	if (k.hurt_t or 0) > 0 and k.hp_before_hit then
		-- The lost end of the health strip peels off its backing.
		local width = 176 * u * (math.clamp(k.hp_before_hit / 100, 0, 1) - frac)
		if width > 0 then
			local fall = 1 - k.hurt_t / 0.35
			local x = vx + pad + (12 + 176 * frac) * u
			local y = vy + pad + (28 + 9 * fall) * u
			hud.tilt(x, y, 26 * fall)
			hud.box(x, y, width, 10 * u, CLAY)
			hud.box(x, y, math.min(2 * u, width), 10 * u, OCHRE)
			hud.tilt()
		end
	end
	-- Mana, for the wands.
	local mana = math.clamp((k.mana or 0) / 100, 0, 1)
	hud.box(vx + pad + 12 * u, vy + pad + 43 * u, 176 * u, 6 * u, TRACK)
	if mana > 0 then hud.box(vx + pad + 12 * u, vy + pad + 43 * u, 176 * u * mana, 6 * u, WATER) end

	-- Time of day, top right.
	local clock = ctx.clock
	local label = if ctx.night then "Night" else "Day"
	local h = math.floor(clock.hour)
	local mm = math.floor((clock.hour - h) * 6) * 10
	local stamp = `{label} {string.format("%02d:%02d", h, mm)}`
	local right = vx + vw - pad
	local timeWidth = hud.measure(stamp, 17 * u)
	local biomeWidth = hud.measure(ctx.biome, 14 * u)
	local stampWidth = math.max(timeWidth, biomeWidth) + 20 * u
	paper(right - stampWidth, vy + pad, stampWidth, 48 * u, TEAL, u)
	txt(stamp, right - 10 * u, vy + pad + 3 * u, { size = 17 * u, color = if ctx.night then "#c8cfed" else OCHRE, align = "right" })
	txt(ctx.biome, right - 10 * u, vy + pad + 25 * u, { size = 14 * u, color = STOCK, align = "right" })

	-- The Rootmother.
	local boss = ctx.boss
	if boss and not boss.dead then
		local bw = math.min(vw - 2 * pad, 420 * u)
		local bx = vx + (vw - bw) / 2
		local top = vy + pad + 64 * u
		txt("The Rootmother", vx + vw / 2, top, { size = 17 * u, color = OCHRE, align = "center", outline = 2 * u, outline_color = INK })
		paper(bx, top + 24 * u, bw, 10 * u, STOCK, u)
		hud.box(bx, top + 24 * u, bw * math.clamp(boss.hp / boss.max, 0, 1), 10 * u, CLAY)
	end

	if not k.alive then
		local width = math.min(vw - 2 * pad, 300 * u)
		local x, y = vx + (vw - width) / 2, vy + vh * 0.4
		paper(x, y - 10 * u, width, 86 * u, STOCK, u)
		txt("You are down", vx + vw / 2, y, { size = 34 * u, color = CLAY, align = "center" })
		txt(`Waking at the Hearth in {math.ceil(k.down_t)}`, vx + vw / 2, y + 44 * u, { size = 18 * u, color = INK, align = "center" })
		return
	end

	-- The make menu.
	if k.mode == "make" then
		local pw, ph = math.min(vw - 2 * pad, 460 * u), (82 + #R.recipes * 34) * u
		local px, py = vx + (vw - pw) / 2, vy + (vh - ph) / 2
		paper(px, py, pw, ph, STOCK, u)
		txt("Make", px + 16 * u, py + 12 * u, { size = 22 * u, color = INK })
		local bench = Keepers.station_near(k, T.BENCH)
		for i, r in R.recipes do
			local y = py + (48 + (i - 1) * 34) * u
			if i == k.menu then paper(px + 8 * u, y - 4 * u, pw - 16 * u, 30 * u, OCHRE, u) end
			local can = Keepers.has(k, r.cost) and (r.needs ~= "workbench" or bench)
			txt(r.name, px + 18 * u, y, { size = 16 * u, color = if can then INK else SOFT_INK })
			if r.needs == "workbench" and not bench then
				txt("Workshop", px + pw - 18 * u, y + 2 * u, { size = 13 * u, color = CLAY, align = "right" })
			else
				local parts = cost_line(k, r.cost)
				local tw = 0
				for _, p in parts do tw += hud.measure(p.text, 13 * u) + 13 * u * 0.8 end
				draw_costs(parts, px + pw - 18 * u - tw, y + 2 * u, 13 * u)
			end
		end
		hud.button(k.id, "A", px + 16 * u, py + ph - 26 * u, 20 * u)
		txt("Make", px + 42 * u, py + ph - 26 * u, { size = 14 * u, color = INK })
		hud.button(k.id, "B", px + 110 * u, py + ph - 26 * u, 20 * u)
		txt("Close", px + 136 * u, py + ph - 26 * u, { size = 14 * u, color = INK })
	end

	-- Build mode: the chosen module.
	if k.mode == "build" and k.ghost then
		local g = k.ghost
		local m = g.m
		local pw = math.min(vw - 2 * pad, 460 * u)
		local px, py = vx + (vw - pw) / 2, vy + vh - pad - 104 * u
		paper(px, py, pw, 92 * u, STOCK, u)
		local lb = hud.button(k.id, "LB", px + 12 * u, py + 10 * u, 22 * u)
		txt(m.name, px + pw / 2, py + 10 * u, { size = 20 * u, color = INK, align = "center" })
		hud.button(k.id, "RB", px + pw - 12 * u - lb, py + 10 * u, 22 * u)
		txt(m.about, px + pw / 2, py + 38 * u, { size = 13 * u, color = SOFT_INK, align = "center", width = pw - 24 * u })
		local parts = cost_line(k, m.cost)
		local tw = 0
		for _, p in parts do tw += hud.measure(p.text, 14 * u) + 14 * u * 0.8 end
		draw_costs(parts, px + (pw - tw) / 2, py + 62 * u, 14 * u)
		local sx, sy = hud.project(vector.create(g.x0 + g.w / 2, g.y0 + g.h + 0.6, 0.5), k.id)
		if sx and sy then
			local word = if g.ok then "Place" elseif g.why == "materials" then "Need materials" elseif g.why == "ground" then "Needs ground" else "Blocked"
			if g.ok then
				local bw = hud.button(k.id, "LT", sx - 40 * u, sy - 12 * u, 22 * u)
				txt(word, sx - 40 * u + bw + 6 * u, sy - 10 * u, { size = 16 * u, color = "#c6e4a7", outline = 2 * u, outline_color = INK })
			else
				txt(word, sx, sy - 10 * u, { size = 16 * u, color = "#ffba9b", align = "center", outline = 2 * u, outline_color = INK })
			end
		end
	else
		-- The hotbar.
		local sel, bar = Keepers.selected(k)
		local n = #bar
		local sw = 64 * u
		local gap = 6 * u
		local maxn = math.max(1, math.floor((vw - 2 * pad - 80 * u) / (sw + gap)))
		local first = 1
		if n > maxn then first = math.clamp(k.slot - maxn // 2, 1, n - maxn + 1) end
		local shown = math.min(n, maxn)
		local tw = shown * sw + (shown - 1) * gap
		local bx = vx + (vw - tw) / 2
		local by = vy + vh - pad - sw
		hud.button(k.id, "LB", bx - 34 * u, by + sw / 2 - 11 * u, 22 * u, 0.8)
		hud.button(k.id, "RB", bx + tw + 10 * u, by + sw / 2 - 11 * u, 22 * u, 0.8)
		for i = first, first + shown - 1 do
			local it = bar[i]
			local x = bx + (i - first) * (sw + gap)
			local on = i == k.slot
			local y = if on then by - 4 * u else by
			paper(x, y, sw, sw, if on then OCHRE else TEAL, u)
			local name, count
			if it.kind == "pick" then
				name = R.picks[k.pick]
			elseif it.kind == "blade" then
				name = R.blades[k.blade]
			else
				name, count = short(it.id), it.n
			end
			local labelSize = 12 * u * math.min(1, (sw - 8 * u) / math.max(1, hud.measure(name, 12 * u)))
			txt(name, x + sw / 2, y + 8 * u, { size = labelSize, color = if on then INK else STOCK, align = "center", width = sw - 6 * u })
			if count then
				txt(tostring(count), x + sw - 6 * u, y + sw - 20 * u, { size = 14 * u, color = if on then INK else STOCK, align = "right" })
			end
		end
		if sel then
			local what = if sel.kind == "pick" then R.picks[k.pick] elseif sel.kind == "blade" then R.blades[k.blade] else short(sel.id)
			txt(what, vx + vw / 2, by - 26 * u, { size = 15 * u, color = STOCK, align = "center", outline = 2 * u, outline_color = INK })
		end
	end

	if k.toast_t > 0 and k.toast then
		local a = math.min(1, k.toast_t * 2)
		txt(k.toast, vx + vw / 2, vy + vh * 0.62, { size = 18 * u, color = { 1, 0.93, 0.85, a }, align = "center", outline = 2 * u, outline_color = INK })
	end
end

function M.loading(frac: number)
	local w, h = hud.size()
	local u = h / 720
	hud.box(0, 0, w, h, TEAL)
	txt("Hollowhearth", w / 2, h * 0.38, { size = 46 * u, color = STOCK, align = "center" })
	txt("Raising the world", w / 2, h * 0.38 + 62 * u, { size = 18 * u, color = STOCK, align = "center" })
	local bw = 320 * u
	paper((w - bw) / 2, h * 0.38 + 96 * u, bw, 8 * u, INK, u)
	hud.box((w - bw) / 2, h * 0.38 + 96 * u, bw * math.clamp(frac, 0, 1), 8 * u, OCHRE)
end

return M
