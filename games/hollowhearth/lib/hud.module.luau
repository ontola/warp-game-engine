-- What each person sees over their view: health, the hotbar, build mode,
-- the make menu, the time of day and the Rootmother's health.

local T = require("content/tiles")
local R = require("content/recipes")
local Keepers = require("lib/keepers")

local M = {}

local INK = "#0d1020"
local PANEL = { 0.05, 0.06, 0.12, 0.82 }
local TEXT = "#eef0fc"
local MUTED = "#a8adc4"
local AMBER = "#ffb454"
local GREEN = "#3ddc97"
local RED = "#e2574c"
local EMBER = "#ff8a4c"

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
		txt(p.text, x, y, { size = size, color = if p.ok then TEXT else RED })
		x += w + size * 0.8
	end
end

function M.view(k: any, ctx: any)
	local vx, vy, vw, vh = hud.view(k.id)
	local u = vh / 720
	local pad = 14 * u

	-- Health and tools, top left.
	hud.box(vx + pad, vy + pad, 240 * u, 66 * u, PANEL, 8 * u)
	txt(k.name, vx + pad + 10 * u, vy + pad + 6 * u, { size = 17 * u, color = k.color })
	local frac = math.clamp(k.hp / 100, 0, 1)
	hud.box(vx + pad + 10 * u, vy + pad + 30 * u, 220 * u, 12 * u, { 1, 1, 1, 0.12 }, 6 * u)
	if frac > 0 then
		hud.box(vx + pad + 10 * u, vy + pad + 30 * u, 220 * u * frac, 12 * u, if frac > 0.35 then GREEN else RED, 6 * u)
	end
	-- Mana, for the wands.
	local mana = math.clamp((k.mana or 0) / 100, 0, 1)
	hud.box(vx + pad + 10 * u, vy + pad + 47 * u, 220 * u, 7 * u, { 1, 1, 1, 0.12 }, 3.5 * u)
	if mana > 0 then hud.box(vx + pad + 10 * u, vy + pad + 47 * u, 220 * u * mana, 7 * u, "#6ea8ff", 3.5 * u) end

	-- Time of day, top right.
	local clock = ctx.clock
	local label = if ctx.night then "Night" else "Day"
	local h = math.floor(clock.hour)
	local mm = math.floor((clock.hour - h) * 6) * 10
	txt(`{label} {string.format("%02d:%02d", h, mm)}`, vx + vw - pad, vy + pad, { size = 18 * u, color = if ctx.night then "#a78bfa" else AMBER, align = "right", outline = 2 * u })
	txt(ctx.biome, vx + vw - pad, vy + pad + 24 * u, { size = 14 * u, color = MUTED, align = "right", outline = 2 * u })

	-- The Rootmother.
	local boss = ctx.boss
	if boss and not boss.dead then
		local bw = math.min(vw - 2 * pad, 420 * u)
		local bx = vx + (vw - bw) / 2
		local top = vy + pad + 64 * u
		txt("The Rootmother", vx + vw / 2, top, { size = 17 * u, color = EMBER, align = "center", outline = 2 * u })
		hud.box(bx, top + 24 * u, bw, 10 * u, { 0, 0, 0, 0.5 }, 5 * u)
		hud.box(bx, top + 24 * u, bw * math.clamp(boss.hp / boss.max, 0, 1), 10 * u, EMBER, 5 * u)
	end

	if not k.alive then
		hud.box(vx, vy, vw, vh, { 0.05, 0.02, 0.02, 0.45 })
		txt("You are down", vx + vw / 2, vy + vh * 0.4, { size = 34 * u, color = TEXT, align = "center", outline = 3 * u })
		txt(`Waking at the Hearth in {math.ceil(k.down_t)}`, vx + vw / 2, vy + vh * 0.4 + 44 * u, { size = 18 * u, color = MUTED, align = "center", outline = 2 * u })
		return
	end
	if k.hurt_t and k.hurt_t > 0 then
		hud.box(vx, vy, vw, vh, { 0.8, 0.1, 0.05, k.hurt_t * 0.6 })
	end

	-- The make menu.
	if k.mode == "make" then
		local pw, ph = math.min(vw - 2 * pad, 420 * u), (60 + #R.recipes * 34) * u
		local px, py = vx + (vw - pw) / 2, vy + (vh - ph) / 2
		hud.box(px, py, pw, ph, { 0.05, 0.06, 0.12, 0.94 }, 10 * u)
		txt("Make", px + 16 * u, py + 12 * u, { size = 22 * u, color = AMBER })
		local bench = Keepers.station_near(k, T.BENCH)
		for i, r in R.recipes do
			local y = py + (48 + (i - 1) * 34) * u
			if i == k.menu then hud.box(px + 8 * u, y - 4 * u, pw - 16 * u, 32 * u, { 0.49, 0.36, 1, 0.35 }, 6 * u) end
			local can = Keepers.has(k, r.cost) and (r.needs ~= "workbench" or bench)
			txt(r.name, px + 18 * u, y, { size = 16 * u, color = if can then TEXT else MUTED })
			if r.needs == "workbench" and not bench then
				txt("Workshop", px + pw - 18 * u, y + 2 * u, { size = 13 * u, color = RED, align = "right" })
			else
				local parts = cost_line(k, r.cost)
				local tw = 0
				for _, p in parts do tw += hud.measure(p.text, 13 * u) + 13 * u * 0.8 end
				draw_costs(parts, px + pw - 18 * u - tw, y + 2 * u, 13 * u)
			end
		end
		hud.button(k.id, "A", px + 16 * u, py + ph - 26 * u, 20 * u)
		txt("Make", px + 42 * u, py + ph - 26 * u, { size = 14 * u, color = MUTED })
		hud.button(k.id, "B", px + 110 * u, py + ph - 26 * u, 20 * u)
		txt("Close", px + 136 * u, py + ph - 26 * u, { size = 14 * u, color = MUTED })
	end

	-- Build mode: the chosen module.
	if k.mode == "build" and k.ghost then
		local g = k.ghost
		local m = g.m
		local pw = math.min(vw - 2 * pad, 460 * u)
		local px, py = vx + (vw - pw) / 2, vy + vh - pad - 104 * u
		hud.box(px, py, pw, 92 * u, PANEL, 10 * u)
		local lb = hud.button(k.id, "LB", px + 12 * u, py + 10 * u, 22 * u)
		txt(m.name, px + pw / 2, py + 10 * u, { size = 20 * u, color = AMBER, align = "center" })
		hud.button(k.id, "RB", px + pw - 12 * u - lb, py + 10 * u, 22 * u)
		txt(m.about, px + pw / 2, py + 38 * u, { size = 13 * u, color = MUTED, align = "center", width = pw - 24 * u })
		local parts = cost_line(k, m.cost)
		local tw = 0
		for _, p in parts do tw += hud.measure(p.text, 14 * u) + 14 * u * 0.8 end
		draw_costs(parts, px + (pw - tw) / 2, py + 62 * u, 14 * u)
		local sx, sy = hud.project(vector.create(g.x0 + g.w / 2, g.y0 + g.h + 0.6, 0.5), k.id)
		if sx and sy then
			local word = if g.ok then "Place" elseif g.why == "materials" then "Need materials" elseif g.why == "ground" then "Needs ground" else "Blocked"
			if g.ok then
				local bw = hud.button(k.id, "LT", sx - 40 * u, sy - 12 * u, 22 * u)
				txt(word, sx - 40 * u + bw + 6 * u, sy - 10 * u, { size = 16 * u, color = GREEN, outline = 2 * u })
			else
				txt(word, sx, sy - 10 * u, { size = 16 * u, color = RED, align = "center", outline = 2 * u })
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
			hud.box(x, by, sw, sw, if on then { 0.49, 0.36, 1, 0.55 } else PANEL, 8 * u)
			local name, count
			if it.kind == "pick" then
				name = R.picks[k.pick]
			elseif it.kind == "blade" then
				name = R.blades[k.blade]
			else
				name, count = short(it.id), it.n
			end
			txt(name, x + sw / 2, by + 8 * u, { size = 11 * u, color = if on then TEXT else MUTED, align = "center", width = sw - 6 * u })
			if count then
				txt(tostring(count), x + sw - 6 * u, by + sw - 20 * u, { size = 14 * u, color = TEXT, align = "right" })
			end
		end
		if sel then
			local what = if sel.kind == "pick" then R.picks[k.pick] elseif sel.kind == "blade" then R.blades[k.blade] else short(sel.id)
			txt(what, vx + vw / 2, by - 24 * u, { size = 15 * u, color = TEXT, align = "center", outline = 2 * u })
		end
	end

	if k.toast_t > 0 and k.toast then
		local a = math.min(1, k.toast_t * 2)
		txt(k.toast, vx + vw / 2, vy + vh * 0.62, { size = 18 * u, color = { 1, 0.93, 0.85, a }, align = "center", outline = 2 * u })
	end
end

function M.loading(frac: number)
	local w, h = hud.size()
	local u = h / 720
	hud.box(0, 0, w, h, "#0d1020")
	txt("Hollowhearth", w / 2, h * 0.38, { size = 46 * u, color = AMBER, align = "center" })
	txt("Raising the world", w / 2, h * 0.38 + 62 * u, { size = 18 * u, color = MUTED, align = "center" })
	local bw = 320 * u
	hud.box((w - bw) / 2, h * 0.38 + 96 * u, bw, 8 * u, { 1, 1, 1, 0.12 }, 4 * u)
	hud.box((w - bw) / 2, h * 0.38 + 96 * u, bw * math.clamp(frac, 0, 1), 8 * u, "#7c5cff", 4 * u)
end

return M
