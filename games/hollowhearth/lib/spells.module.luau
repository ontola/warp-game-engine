-- Wands and their spells: aimed with the right stick, cast with RT. Bolts
-- are folded paper darts and packets; what they do to
-- the world happens in the cells (cells.explode, cells.spray), so a bomb
-- throws gravel that piles up again, fire spreads through grass and wood,
-- water puts it out and turns magma to rock. Flying paper scraps are cosmetic.

local T = require("content/tiles")
local Mobs = require("lib/mobs")
local Body = require("lib/body")
local W = require("lib/weapons")
local PaperFX = require("lib/paper-fx")
local StageMagic = require("lib/stage-magic")

local v = vector.create
local sqrt, max, min = math.sqrt, math.max, math.min

local M = {}

-- Wand item ids (they sit in the inventory like anything else).
M.SPARK, M.BOMB, M.FIRE, M.BURROW, M.TIDE = 110, 111, 112, 113, 114
M.GUN, M.BOW, M.ARROW = 115, 116, 117
M.WANDS = {
	[110] = { name = "Spark wand", mana = 4, delay = 0.11 },
	[111] = { name = "Bomb wand", mana = 30, delay = 0.75 },
	[112] = { name = "Fire wand", mana = 26, delay = 0.0 }, -- mana a second while held
	[113] = { name = "Burrowing wand", mana = 6, delay = 0.16 },
	[114] = { name = "Tide wand", mana = 16, delay = 0.0 },
	[115] = { name = "Flintlock", mana = 0, delay = 0.55, model = "gun" },
	[116] = { name = "Bow", mana = 0, delay = 0.2, model = "bow", ammo = 117 },
}
-- The gem colour of each staff.
M.GEM = W.GEMS
M.ORDER = { 116, 115, 110, 113, 111, 112, 114 }
for stage, wand in StageMagic.wands do
	local id = 120 + stage
	M.WANDS[id] = wand
	table.insert(M.ORDER, id)
end

function M.stage_wand(stage: number): number
	assert(StageMagic.wands[stage], "unknown stage")
	return 120 + stage
end
function M.stage_name(stage: number): string
	return StageMagic.wands[stage].name
end
function M.stage_hint(stage: number): string
	return StageMagic.wands[stage].hint
end

M.MANA = 100
M.REGEN = 22 -- a second

-- Enough folded projectiles for four simultaneous casts at each wand's cadence.
local LOOK = {
	spark = { front = "#f1c96e", wing = "#cf8b48", count = 28, size = v(0.52, 0.27, 0.25), dart = true },
	burrow = { front = "#a9d8bd", wing = "#509e98", count = 12, size = v(0.76, 0.38, 0.35), dart = true },
	bomb = { front = "#bd6a53", wing = "#513e52", count = 12, size = v(0.54, 0.53, 0.56) },
	shot = { front = "#d6b98c", wing = "#927071", count = 8, size = v(0.36, 0.16, 0.19), dart = true },
}
local spare: { [string]: {number} } = {}

local bolts: { any } = {}
-- Arrows are small meshes, made in init and reused: in flight, then stuck
-- where they hit for a while.
local quiver: { any } = {}
local NARROWS = 24
local hurt_keeper: any = nil
local keepers_list: any = nil

function M.warm(surface: number)
	PaperFX.init(surface)
	table.clear(spare)
	for _, kind in { "spark", "burrow", "bomb", "shot" } do
		local look = LOOK[kind]
		local ids = {}
		for i = 1, look.count do ids[i] = PaperFX.fold(look.front, look.wing, "bolt", look.dart) end
		spare[kind] = ids
	end
	table.clear(quiver)
	for i = 1, NARROWS do quiver[i] = { id = W.arrow_model(), t = 0, free = true } end
	StageMagic.warm()
end

-- After a restart the engine removed every entity already.
function M.reset(on_hurt: any, list: any)
	table.clear(bolts)
	for _, a in quiver do a.free = true a.t = 0 end
	hurt_keeper = on_hurt
	keepers_list = list
end

function M.count(): number
	return #bolts + StageMagic.count()
end

local function show_bolt(b: any)
	if not b.id then return end
	local a = if b.kind == "bomb" then b.life * 5 else math.atan2(b.vy, b.vx)
	world.set(b.id, { pos = v(b.x, b.y, 0.6), rot = v(0, 0, a), size = LOOK[b.kind].size, visible = true })
end

local function spawn(kind: string, k: any, x: number, y: number, vx: number, vy: number, life: number, g: number, size: number)
	local b = { kind = kind, k = k, x = x, y = y, vx = vx, vy = vy, life = life, g = g, id = table.remove(spare[kind]), size = size, trail = 0 }
	table.insert(bolts, b)
	show_bolt(b)
end

-- Cast wand `wand` from (x, y) towards unit (dx, dy). Returns the mana it took.
function M.cast(k: any, wand: number, x: number, y: number, dx: number, dy: number, dt: number): number
	if StageMagic.wands[wand - 120] then
		StageMagic.cast(wand - 120, k, x, y, dx, dy)
		return M.WANDS[wand].mana
	elseif wand == M.SPARK then
		spawn("spark", k, x, y, dx * 30, dy * 30, 0.6, 0, 0.16)
		PaperFX.scatter(v(x, y, 0.58), "gold", 4, 6, 0.16, v(dx, dy, 0))
		sound.play("swing", { at = v(x, y, 0), pitch = 2.2, db = -10 })
		return M.WANDS[wand].mana
	elseif wand == M.BURROW then
		spawn("burrow", k, x, y, dx * 22, dy * 22, 0.32, 0, 0.2)
		PaperFX.scatter(v(x, y, 0.58), "aqua", 4, 4, 0.15, v(dx, dy, 0))
		sound.play("swing", { at = v(x, y, 0), pitch = 1.4, db = -12 })
		return M.WANDS[wand].mana
	elseif wand == M.BOMB then
		spawn("bomb", k, x, y, dx * 13, dy * 13 + 3, 1.6, 20, 0.36)
		sound.play("swing", { at = v(x, y, 0), pitch = 0.7, db = -6 })
		return M.WANDS[wand].mana
	elseif wand == M.FIRE then
		-- A stream of burning grains: they set what they land on alight.
		cells.spray(x + dx * 0.4, y + dy * 0.4, dx * 15, dy * 15, T.FIRE, 5, 0.14)
		k.fire_tissue = true -- shown at the gem once the Keeper has posed their hand
		-- What stands in the flame burns at once.
		local bx, by = x + dx * 1.6, y + dy * 1.6
		Mobs.hit_box(bx - 1.3, by - 1.0, bx + 1.3, by + 1.0, 40 * dt, if dx >= 0 then 1 else -1)
		return M.WANDS[wand].mana * dt
	elseif wand == M.GUN then
		-- A flintlock: one heavy ball, a flash, smoke and a kick.
		spawn("shot", k, x + dx * 0.6, y + dy * 0.6, dx * 60, dy * 60, 0.7, 3, 0.09)
		PaperFX.scatter(v(x + dx * 0.75, y + dy * 0.75, 0.58), "gold", 7, 11, 0.16, v(dx, dy, 0))
		PaperFX.scatter(v(x + dx * 0.8, y + dy * 0.8, 0.58), "ash", 5, 3, 0.25, v(dx, dy, 0))
		sound.play("crack", { at = v(x, y, 0), pitch = 1.6, db = -2 })
		k.body.vx -= dx * 3
		players.rumble(k.id, 0.5, 0.12)
		return 0
	elseif wand == M.TIDE then
		cells.spray(x + dx * 0.4, y + dy * 0.4, dx * 16, dy * 16, T.WATER, 7, 0.1)
		local now = game.time()
		if now >= (k.drop_fx_at or 0) then
			k.tide_sheet = true -- attach the launch sheet to this tick's posed gem
			k.drop_fx_at = now + 0.16
		end
		return M.WANDS[wand].mana * dt
	end
	return 0
end

-- A blast: cells fly, monsters and people near are hurt and thrown.
local function blast(b: any, x: number, y: number)
	cells.explode(x, y, 1.9, { hard = 2, debris = 0.45, speed = 12, fire = T.FIRE, fire_chance = 0.05 })
	local dir = if b.vx >= 0 then 1 else -1
	Mobs.hit_box(x - 2.4, y - 2.4, x + 2.4, y + 2.4, 45, dir)
	for _, k in (if keepers_list then keepers_list() else {}) do
		local bd = k.body
		local dx, dy = bd.x - x, bd.y + 0.9 - y
		local d = sqrt(dx * dx + dy * dy)
		if k.alive and d < 2.6 then
			if hurt_keeper then hurt_keeper(k, 16 * (1 - d / 2.6) + 4, if dx >= 0 then 1 else -1) end
			bd.vx += dx / max(d, 0.3) * 9
			bd.vy += 7
		end
	end
	PaperFX.blast(v(x, y, 0.58), 1.4)
	sound.play("crack", { at = v(x, y, 0), pitch = 0.5, db = 2 })
	players.rumble(b.k.id, 0.7, 0.25)
end

local function remove(i: number)
	local b = bolts[i]
	if b.arrow then
		b.arrow.t = 0 -- left to the stuck list
	elseif b.id then
		world.set(b.id, { visible = false })
		table.insert(spare[b.kind], b.id)
	end
	table.remove(bolts, i)
end

-- Changing sets removes active hitboxes, delayed blooms and stuck arrows.
function M.clear()
	for i = #bolts, 1, -1 do remove(i) end
	for _, a in quiver do
		a.free, a.stuck, a.t = true, false, 0
		world.set(a.id, {visible=false})
	end
	StageMagic.clear()
	PaperFX.clear()
	if keepers_list then
		for _, k in keepers_list() do
			k.fire_tissue, k.tide_sheet, k.draw = false, false, 0
		end
	end
end

-- Loose an arrow: draw 0..1 sets its speed and its hurt.
function M.loose(k: any, x: number, y: number, dx: number, dy: number, draw: number)
	local a
	for _, q in quiver do if q.free then a = q break end end
	if not a then
		-- Every arrow is out: take back the one stuck longest.
		local best = nil
		for _, q in quiver do if q.stuck and (not best or q.t < best.t) then best = q end end
		a = best
	end
	if not a then return end
	a.free, a.stuck, a.t = false, false, 12
	local sp = 14 + draw * 24
	table.insert(bolts, { kind = "arrow", k = k, x = x, y = y, vx = dx * sp, vy = dy * sp, life = 3, g = 14, id = a.id, size = 0.05,
		arrow = a, dmg = 8 + draw * 26 })
	world.set(a.id, { visible = true })
	sound.play("swing", { at = v(x, y, 0), pitch = 1.8 + draw * 0.4, db = -8 })
end

function M.tick(dt: number)
	PaperFX.tick(dt)
	StageMagic.tick(dt)
	-- Stuck arrows stay a while, then go back in the quiver.
	for _, a in quiver do
		if a.stuck then
			a.t -= dt
			if a.t <= 0 then a.stuck, a.free = false, true world.set(a.id, { visible = false }) end
		end
	end
	for i = #bolts, 1, -1 do
		local b = bolts[i]
		b.life -= dt
		b.vy -= b.g * dt
		local nx, ny = b.x + b.vx * dt, b.y + b.vy * dt
		local dir = if b.vx >= 0 then 1 else -1
		local r = b.size * 0.5 + 0.1
		if b.kind == "burrow" then
			-- Eats a tunnel through anything the pick could dig, then fades.
			local dug = cells.explode(nx, ny, 0.5, { hard = b.k.pick + 1, debris = 0.2, speed = 3 })
			b.trail -= dt
			if b.trail <= 0 then
				PaperFX.scatter(v(nx, ny, 0.58), if next(dug) then "kraft" else "aqua", 2, 2, 0.15)
				b.trail = 0.05
			end
			b.x, b.y = nx, ny
			show_bolt(b)
			if b.life <= 0 then remove(i) end
			continue
		end
		local hx, hy = cells.ray(b.x, b.y, nx, ny, Body.SOLID)
		local struck = Mobs.hit_box(nx - r, ny - r, nx + r, ny + r, if b.kind == "spark" then 7 else 0, dir) > 0
		if b.kind == "spark" then
			if hx or struck or b.life <= 0 then
				local ix, iy = hx or nx, hy or ny
				if hx then cells.explode(ix, iy, 0.26, { hard = 0, debris = 0.8, speed = 4 }) end
				PaperFX.scatter(v(ix, iy, 0.58), "gold", 10, 7, 0.18)
				remove(i)
				continue
			end
		elseif b.kind == "shot" then
			local hit = Mobs.hit_box(nx - r, ny - r, nx + r, ny + r, 26, dir) > 0
			if hx or hit or b.life <= 0 then
				local ix, iy = hx or nx, hy or ny
				if hx then cells.explode(ix, iy, 0.2, { hard = 1, debris = 0.9, speed = 6 }) end
				PaperFX.scatter(v(ix, iy, 0.58), "gold", 6, 6, 0.16)
				PaperFX.scatter(v(ix, iy, 0.58), "kraft", 7, 4, 0.22)
				remove(i)
				continue
			end
		elseif b.kind == "arrow" then
			local hit = Mobs.hit_box(nx - r, ny - r, nx + r, ny + r, b.dmg, dir) > 0
			local sp = sqrt(b.vx * b.vx + b.vy * b.vy)
			if hx or hit or b.life <= 0 then
				local a = b.arrow
				if hx and not hit then
					-- Sticks in the ground, tip in.
					local ux, uy = b.vx / sp, b.vy / sp
					a.stuck, a.t = true, 12
					local _, rot = W.frame(ux, uy)
					world.set(a.id, { pos = v(hx + ux * 0.1, hy + uy * 0.1, 0.3), rot = rot })
					PaperFX.scatter(v(hx, hy, 0.58), "kraft", 4, 2, 0.14)
					sound.play("hit", { at = v(hx, hy, 0), pitch = 1.6, db = -10 })
				else
					a.free = true
					world.set(a.id, { visible = false })
				end
				remove(i)
				continue
			end
			local _, rot = W.frame(b.vx / sp, b.vy / sp)
			b.x, b.y = nx, ny
			world.set(b.id, { pos = v(nx, ny, 0.3), rot = rot })
			continue
		elseif b.kind == "bomb" then
			if struck or b.life <= 0 then
				blast(b, nx, ny)
				remove(i)
				continue
			end
			if hx then
				-- Bounce: off a floor or ceiling if it came mostly down or up.
				if math.abs(b.vy) > math.abs(b.vx) then b.vy = -b.vy * 0.35 b.vx *= 0.6 else b.vx = -b.vx * 0.35 end
				nx, ny = b.x, b.y
			end
		end
		b.x, b.y = nx, ny
		show_bolt(b)
	end
end

return M
