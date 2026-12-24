-- The Hearthkeepers: one per person. Movement on the tile grid, the
-- cursor (right stick, or the smart cursor when the stick rests), digging,
-- placing, the blade, build mode and the make menu.

local T = require("content/tiles")
local R = require("content/recipes")
local Stores = require("lib/stores")
local MODULES = require("content/modules")
local World = require("lib/world")
local Body = require("lib/body")
local Build = require("lib/build")
local Mobs = require("lib/mobs")
local Spells = require("lib/spells")
local Weapons = require("lib/weapons")
local Mantle = require("lib/mantle")
local PaperFX = require("lib/paper-fx")
local Cards = require("lib/strike-cards")
local Handwork = require("lib/handwork")
local Gear = require("lib/heirlooms")
local Outfits = require("lib/outfits")
local Effects = require("lib/outfit-effects")
local Mods = require("lib/mod-content")
local Travel = require("lib/travel")
local Parcel = require("lib/parcel")
local TravelCards = require("lib/travel-cards")

local v = vector.create
local floor, abs, min, max = math.floor, math.abs, math.min, math.max

local M = {}
M.zoom = 1 -- camera distance factor (the zoom command, for close-up shots)

-- @knobs
local SPEED = 7.0 -- run speed, tiles a second
local STEP_DISTANCE = 1.65 -- metres between foot scuffs
local ACCEL = 60.0 -- how fast you reach it on the ground
local AIR_ACCEL = 35.0 -- and in the air
local JUMP = 15.5 -- jump speed (about 3.3 tiles high)
local GRAVITY = 36.0 -- tiles/s2
local MAX_FALL = 30.0
local REACH = 4.6 -- tiles from your chest you can dig or place
local CLIMB = 4.5 -- ladder speed
local HP = 100
local RESPAWN = 5.0 -- seconds down before you wake at the Hearth
-- @end

-- Items a hotbar shows, in this order, when you have them.
local HOTBAR_ITEMS = {
	T.TORCH, T.LOG, T.DIRT, T.STONE, T.SAND, T.SANDSTONE, T.SNOW, T.ICE, T.MUD,
	T.GLOWCAP, T.BASALT, T.AMBER, T.VERDIGRIS, T.IRONBLOOM, T.SUNSTEEL, T.EMBERSILVER, T.CRYSTAL,
	R.items.POULTICE, R.items.IDOL,
}
-- What a carried item puts down.
local PLACES: { [number]: number } = { [T.LOG] = T.PLANKS }
local NOT_PLACEABLE: { [number]: boolean } = { [R.items.POULTICE] = true, [R.items.IDOL] = true,
	[T.VERDIGRIS] = true, [T.IRONBLOOM] = true, [T.SUNSTEEL] = true, [T.EMBERSILVER] = true, [T.CRYSTAL] = true, [T.AMBER] = true }

local BUILDABLE = {}
for _, m in MODULES do
	if not m.free_once then table.insert(BUILDABLE, m) end
end
M.BUILDABLE = BUILDABLE

local keepers: { any } = {}
local spawn_at = v(1024, 410, 0)

function M.list(): { any }
	return keepers
end
function M.set_spawn(p: vector)
	spawn_at = p
end

local CURSOR, FITS, BLOCKED = "#f4d284", "#78cd9b", "#e36f61"
function M.warm(clock: number)
	Mantle.init(clock)
	Cards.init(clock)
	TravelCards.init(clock)
	Parcel.init(clock,HOTBAR_ITEMS)
	for _, color in { CURSOR, FITS, BLOCKED } do
		world.warm("cube", { color = color, surface = 75, roughness = 1 })
	end
end

local function frame_cubes(color: string): { number }
	local ids = {}
	for i = 1, 4 do
		ids[i] = world.spawn("cube", { pos = v(0, -50, 0), size = 0.06, color = color, surface = 75, roughness = 1, solid = false, visible = false, tag = "cursor" })
	end
	return ids
end

-- Each seat gets one starter kit per world. Leaving and rejoining cannot
-- create fresh supplies or make a second bag of construction materials.
local issuedKit: {[number]: boolean} = {}

local function safe_spawn(x: number, except: any?): vector
	for up=0,4 do
		local y = spawn_at.y+up
		for _,offset in {0,-0.4,0.4,-0.9,0.9,-1.8,1.8,-2.7,2.7} do
			local px = x+offset
			if Body.hits(px-.35,y+.01,px+.35,y+1.8,true) then continue end
			if not Body.hits(px-.3,y-.13,px+.3,y-.01,false) then continue end
			local free = true
			for _,other in keepers do
				if other~=except and other.alive and Body.overlaps(other.body,px-.35,y,px+.35,y+1.8) then free=false break end
			end
			if free then return v(px,y,0) end
		end
	end
	return v(x,spawn_at.y,0)
end

function M.add(p: any): any
	for _, k in keepers do
		if k.id == p.id then return k end
	end
	local spawn = safe_spawn(spawn_at.x + (#keepers - 1.5) * 0.9)
	local x = spawn.x
	local k = {
		id = p.id, name = p.name, color = p.color, bot = p.bot,
		body = Body.new(x, spawn.y, 0.7, 1.8),
		place = #keepers, face = 1, hp = HP, alive = true, down_t = 0.0, invuln = 1.0,
		human = humans.spawn("keeper", { pos = spawn, yaw = 1.2 }),
		inv = { [Spells.SPARK] = 1, [Spells.BURROW] = 1, [Spells.BOW] = 1 },
		mana = Spells.MANA, cast_cd = 0.0, aim = { 1, 0 }, draw = 0.0,
		bits = {},
		pick = 1, blade = 1, slot = 3,
		hasHook = false, wings = false, charge = 1, flying = false, lift = 0, flap = 0, coast = 0,
		mine = { x = 0, y = 0, p = 0.0 }, swing = 0.0, swing_cd = 0.0, place_cd = 0.0, roll = 0.0, roll_cd = 0.0,
		cursor = nil, mode = "play", module = 1, menu = 1, toast = nil, toast_t = 0.0,
		cam = v(x, spawn.y + 2, 0), mined = 0, taps = 0, placed = 0, built = 0, kills = 0,
	}
	-- The hidden physics rig drives the fallen marionette.
	if k.human then humans.set(k.human, { visible = false }) end
	-- The weapon models of the first free player slot.
	local used = {}
	for _, o in keepers do used[o.wslot] = true end
	for i = 1, Weapons.SLOTS do if not used[i] then k.wslot = i break end end
	Outfits.join(k)
	if k.wslot and not issuedKit[k.wslot] then
		issuedKit[k.wslot] = true
		k.inv[T.TORCH], k.inv[Spells.ARROW] = 6, 20
	end
	k.frame = frame_cubes(FITS)
	k.reticle = world.spawn("cube", { pos = v(0, -50, 0), size = v(0.13, 0.13, 0.023), rot = v(0, 0.22, math.pi / 4), color = CURSOR, surface = 75, roughness = 1, solid = false, visible = false, tag = "cursor" })
	table.insert(keepers, k)
	return k
end

function M.remove(id: number)
	for i, k in keepers do
		if k.id == id then
			if k.human then humans.remove(k.human) end
			if k.wslot then
				Weapons.show(k.wslot, nil, 0, 0, 0, 1, 0)
				Mantle.hide(k.wslot)
				Parcel.show(k.wslot,nil)
				Cards.hide(k.wslot)
				TravelCards.hide(k.wslot)
				PaperFX.stop_fire(k.wslot)
			end
			world.remove(k.reticle)
			for _, f in k.frame do world.remove(f) end
			table.remove(keepers, i)
			return
		end
	end
end

function M.clear()
	for i = #keepers, 1, -1 do M.remove(keepers[i].id) end
end

-- After a restart the engine has removed every entity already.
function M.forget()
	Outfits.reset()
	table.clear(issuedKit)
	table.clear(keepers)
end

local function toast(k: any, text: string)
	k.toast = text
	k.toast_t = 2.2
end
M.toast = toast

-- The hotbar: pick, blade, then what you carry.
function M.hotbar(k: any): { any }
	local bar = { { kind = "pick" }, { kind = "blade" } }
	for _, id in Spells.ORDER do
		if (k.inv[id] or 0) > 0 then
			local ammo = Spells.WANDS[id].ammo
			table.insert(bar, { kind = "wand", id = id, n = if ammo then k.inv[ammo] or 0 else nil })
		end
	end
	for _, id in HOTBAR_ITEMS do
		local n = k.inv[id] or 0
		if n > 0 then table.insert(bar, { kind = "item", id = id, n = n }) end
	end
	return bar
end

function M.item_name(id: number): string
	return R.names[id] or (Spells.WANDS[id] and Spells.WANDS[id].name) or T.def(id).name
end

local function give(k: any, id: number, n: number)
	k.inv[id] = (k.inv[id] or 0) + n
end

M.has = Stores.has

function M.hurt(k: any, dmg: number, dir: number)
	if not k.alive or k.invuln > 0 then return end
	if dmg>0 and Effects.guard(k) then return end
	k.hp_before_hit = k.hp
	k.hp -= dmg
	k.invuln = 0.7
	k.hurt_t = 0.35
	k.body.vx = dir * 7
	k.body.vy = 6
	PaperFX.scatter(v(k.body.x, k.body.y + 0.95, 0.64), "kraft", 5, 3.2, 0.12, v(dir, 0.5, 0))
	players.rumble(k.id, 0.5, 0.2)
	if k.human then humans.hit(k.human, v(dir * 0.9, 0, 0)) end
	sound.play("hurt", { at = v(k.body.x, k.body.y + 1, 0) })
	if k.hp <= 0 then
		Travel.reset(k)
		if k.wslot then TravelCards.hide(k.wslot) end
		k.alive = false
		k.combo,k.weave,k.draw,k.rootTime = 0,0,0,0
		k.down_t = RESPAWN
		k.hp = 0
		if k.human then humans.ragdoll(k.human, v(dir * 4, 3, 0)) end
		sound.play("down", { at = v(k.body.x, k.body.y, 0) })
		game.log(`{k.name} went down`)
	end
end

local function chest(k: any): (number, number)
	return k.body.x, k.body.y + 1.1
end

local function in_reach(k: any, tx: number, ty: number): boolean
	local cx, cy = chest(k)
	local dx, dy = tx + 0.5 - cx, ty + 0.5 - cy
	return dx * dx + dy * dy <= REACH * REACH
end

local function minable(id: number): boolean
	local d = T.def(id)
	return id ~= T.AIR and d.hard ~= nil and d.hard < math.huge
end

local function body_boxes(): { any }
	local list = {}
	for _, k in keepers do
		if k.alive then
			local b = k.body
			table.insert(list, { b.x - b.w / 2, b.y, b.x + b.w / 2, b.y + b.h })
		end
	end
	for _, m in Mobs.list() do
		local b = m.body
		table.insert(list, { b.x - b.w / 2, b.y, b.x + b.w / 2, b.y + b.h })
	end
	return list
end
M.body_boxes = body_boxes

local function can_place_at(tx: number, ty: number): boolean
	local t = World.get(tx, ty)
	if not (t == T.AIR or t == T.LEAVES or t == T.PINE) then return false end
	for _, b in body_boxes() do
		if b[3] > tx and b[1] < tx + 1 and b[4] > ty and b[2] < ty + 1 then return false end
	end
	-- Something to hold on to: a neighbour or a back wall.
	if World.wall(tx, ty) ~= 0 then return true end
	for _, d in { { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 } } do
		local n = World.get(tx + d[1], ty + d[2])
		if n ~= T.AIR and n ~= T.LEAVES and n ~= T.PINE then return true end
	end
	return false
end

-- The smart cursor: what you most likely mean to dig or place.
local function smart(k: any, inp: any, want: string): (number?, number?)
	local b = k.body
	local fx = floor(b.x)
	local foot = floor(b.y + 0.05)
	local up, down = inp.move_y > 0.55, inp.move_y < -0.55
	if want == "dig" then
		local cand = {}
		if down then
			table.insert(cand, { fx, foot - 1 })
			table.insert(cand, { floor(b.x + k.face * 0.45), foot - 1 })
		elseif up then
			table.insert(cand, { fx, foot + 2 })
			table.insert(cand, { fx + k.face, foot + 2 })
		end
		for d = 1, 4 do
			local x = floor(b.x + k.face * (b.w / 2 + d - 0.5))
			table.insert(cand, { x, foot + 1 })
			table.insert(cand, { x, foot })
		end
		for _, c in cand do
			local t = World.get(c[1], c[2])
			if minable(t) and in_reach(k, c[1], c[2]) then return c[1], c[2] end
		end
		return nil, nil
	else
		local cand = {}
		if down or not b.grounded then
			table.insert(cand, { fx, foot - 1 })
		end
		local x = floor(b.x + k.face * (b.w / 2 + 0.5))
		if up then table.insert(cand, { x, foot + 2 }) end
		table.insert(cand, { x, foot - 1 }) -- a gap at your feet
		table.insert(cand, { x, foot })
		table.insert(cand, { x, foot + 1 })
		for _, c in cand do
			if can_place_at(c[1], c[2]) and in_reach(k, c[1], c[2]) then return c[1], c[2] end
		end
		return nil, nil
	end
end

local function aim_cursor(k: any, inp: any): (number?, number?)
	local ax, ay = inp.aim_x or 0, inp.aim_y or 0
	local m = math.sqrt(ax * ax + ay * ay)
	if m < 0.35 then return nil, nil end
	local cx, cy = chest(k)
	local r = REACH * min(1, (m - 0.2) / 0.7)
	return floor(cx + ax / m * r), floor(cy + ay / m * r)
end

local function selected(k: any): any
	local bar = M.hotbar(k)
	if k.slot > #bar then k.slot = #bar end
	if k.slot < 1 then k.slot = 1 end
	return bar[k.slot], bar
end
M.selected = selected

local function swing(k: any)
	if k.swing_cd > 0 then return end
	local blade = selected(k).kind == "blade"
	local dmg = if blade then R.blade_damage[k.blade] else 6
	k.swing = 0.32
	k.swing_cd = 0.42
	local b = k.body
	local x0 = if k.face > 0 then b.x - 0.2 else b.x - 2.1
	local n = Mobs.hit_box(x0, b.y - 0.2, x0 + 2.3, b.y + 2.1, dmg, k.face)
	sound.play(if n > 0 then "hit" else "swing", { at = v(b.x, b.y + 1, 0) })
	if n > 0 then players.rumble(k.id, 0.25, 0.08) end
	if blade then Effects.swing(k,keepers,HP) end
end

local function dig(k: any, tx: number, ty: number, dt: number)
	local id = World.get(tx, ty)
	local d = T.def(id)
	if d.tier and d.tier > k.pick then
		if k.mine.warned ~= id then toast(k, `{d.name}: needs a better pick`) k.mine.warned = id end
		return
	end
	if k.mine.x ~= tx or k.mine.y ~= ty or k.mine.id ~= id or k.mine.p == 0 then
		-- Moving straight on to the next cut starts from the planted pose.
		local chained = k.mine.p == 0 and k.stroke and k.stroke.drive > .95
		k.mine = { x = tx, y = ty, id = id, p = 0.0, hits = 0, chained = chained }
		if k.wslot then Cards.clear(k.wslot) end
	end
	local power = (1 + 0.6 * (k.pick - 1)) * (1 + .15*Gear.mitt.rank + .01*Mods.bonus.dig)
	local hard = max(0.05, d.hard)
	k.mine.p += dt * power / hard
	Handwork.dig(k, hard / power)
	if k.mine.p >= 1 then
		local got
		if id == T.LOG or id == T.STEM then
			-- A cut through a standing trunk brings down its connected stem.
			local n, top = 0, ty
			while top<ty+20 and World.get(tx,top)==id do
				n += cells.rect(tx,top,tx+1,top+1,T.AIR,id)
				top += 1
			end
			if id == T.LOG then
				-- The two short forks on a coppiced tree fall with its crown.
				for _,side in {-1,1} do
					local x=tx+side
					if World.get(x,top-3)==T.LOG and World.get(x,top-4)~=T.LOG then
						cells.rect(x,top-3,x+1,top-2,T.AIR,T.LOG)
					end
				end
				local leaves = 0
				for _,leaf in {T.LEAVES,T.PINE} do
					leaves += cells.rect(tx-2,top-2,tx+3,top+3,T.AIR,leaf)
				end
				if leaves>0 then
					for _,side in {-1,1} do
						PaperFX.scatter(v(tx+.5+side*.8,top-1,.64),"foliage",6,4,.28,v(side,-1,0))
					end
				end
			end
			got = {[id]=n*3}
		elseif id == T.STONE then
			got = cells.circle(tx+.5,ty+.5,if Gear.mitt.rank==3 then 1.2 else 1,T.AIR,{hard=k.pick,only=T.STONE})
		else
			got = cells.circle(tx+.5,ty+.5,.62,T.AIR,{hard=k.pick})
		end
		for mat,n in got do
			local drop = T.drop(mat)
			if not drop then continue end
			-- Built masonry and joinery yield scraps, never a module's full price.
			if mat==T.BRICK or mat==T.DOOR or mat==T.LADDER or mat==T.PLATFORM or mat==T.PLANKS then n=n/4 end
			local bits=(k.bits[drop] or 0)+n
			local items=floor(bits/64)
			k.bits[drop]=bits-items*64
			if items>0 then
				give(k,drop,items)
				Handwork.collect(k)
				if drop==T.STONE or drop==T.LOG or (drop>=T.VERDIGRIS and drop<=T.AMBER) then
					toast(k,`+{items} {M.item_name(drop)}   ({k.inv[drop]} carried)`)
				end
			end
		end
		k.mined += 1
		Mods.mined()
		Gear.train(Gear.mitt,1,k)
		k.mine.p = 0
	end
end

local function place(k: any, item: number, tx: number, ty: number)
	if k.place_cd > 0 then return end
	if not can_place_at(tx, ty) then return end
	local put = PLACES[item] or item
	if type(T.def(put).shape) == "table" then
		World.set(tx, ty, put)
	elseif next(cells.circle(tx + 0.5, ty + 0.5, 0.55, put, { only = T.AIR })) == nil then
		return
	end
	k.inv[item] -= 1
	k.placed += 1
	k.place_cd = 0.16
	Handwork.fit(k,tx,ty,1,1)
end

-- Build mode: where the chosen module goes.
local function build_spot(k: any, inp: any): (any, number, number, boolean, string?)
	local m = BUILDABLE[k.module]
	local w, h = Build.size(m)
	local ax, ay = aim_cursor(k, inp)
	local x0, y0
	if ax then
		x0, y0 = ax - w // 2, ay
	elseif m.id == "ladder" then
		x0, y0 = floor(k.body.x), floor(k.body.y + 0.05)
		if inp.move_y < -0.5 then y0 -= h end
	elseif m.id == "bridge" then
		x0 = if k.face > 0 then floor(k.body.x + 0.5) + 1 else floor(k.body.x - 0.5) - w
		y0 = floor(k.body.y + 0.05) - 1
	else
		x0 = if k.face > 0 then floor(k.body.x + 0.5) + 1 else floor(k.body.x - 0.5) - w
		y0 = floor(k.body.y + 0.05)
	end
	local ok, why
	x0, y0, ok, why = Build.settle(m, x0, y0, body_boxes(), if ax then nil else k.face)
	return m, x0, y0, ok, why
end

local function station_near(k: any, id: number): boolean
	return Build.near(id, k.body.x, k.body.y + 1, 6)
end
M.station_near = station_near

-- A single verdict for a recipe ticket and the button that spends the
-- materials. Making always checks the shared stock again on this tick.
function M.recipeStatus(k,r,bench)
	local g=r.gives
	if g.gear and k[g.gear] then return "Equipped",true end
	if g.charm then
		local item=Mods.items[g.charm]
		if item.rank>=#item.effects then return "Equipped by everyone",true end
	end
	if (g.pick and k.pick>=g.pick) or (g.blade and k.blade>=g.blade) then return "Already upgraded",true end
	local station=r.needs=="workbench" and not bench
	if r.requires and not k[r.requires] then
		return if station then "Needs Spool hook + Workshop" else "Make a Spool hook first",false
	end
	if station then return "Stand by a Workshop",false end
	if not Stores.has(k,r.cost) then return "Gather more supplies",false end
	return nil,false
end

local function craft(k: any, r: any): boolean
	local gear = r.gives.gear
	-- Two seats confirming the same rank together pay for one upgrade.
	if r.gives.charm and r.madeAt==game.time() then return false end
	local reason = M.recipeStatus(k,r,r.needs and station_near(k,T.BENCH))
	if reason then toast(k,reason) return false end
	if not Stores.pay(k, r.cost) then return false end
	if r.gives.item then give(k, r.gives.item, r.gives.count) end
	if r.gives.pick then k.pick = r.gives.pick end
	if r.gives.blade then k.blade = r.gives.blade end
	if r.gives.charm then
		r.madeAt = game.time()
		Mods.grant(r.gives.charm)
	elseif gear then
		k[gear] = true
		toast(k, if gear=="hasHook" then "Hold LT with a tool to hook" else "In air, press A again and hold")
	else
		toast(k, "Made "..r.name)
	end
	k.made = k.menu
	Handwork.craft(k)
	return true
end

-- Put the matching tool in hand on a hat change. Keep a favourite
-- magic staff, and leave the beekeeper free to work with any tool.
local function dress(k)
	if not Outfits.choose(k) or k.look~=k.hat then return end
	local family = Outfits.list[k.hat].family
	local sel,bar = selected(k)
	if family=="lion" then k.slot=2 return end
	if family=="hive" then return end
	if family=="prism" and sel.kind=="wand" and Spells.WANDS[sel.id].mana>0 then return end
	local wanted = if family=="swift" then Spells.BOW else Spells.SPARK
	for i,item in bar do
		if item.id==wanted then k.slot=i break end
	end
end

-- One tick of one keeper. hooks: { summon = function(k) -> bool }
function M.tick(k: any, inp: any, dt: number, hooks: any)
	local b = k.body
	k.invuln = max(0, k.invuln - dt)
	k.toast_t = max(0, k.toast_t - dt)
	k.swing = max(0, k.swing - dt)
	k.swing_cd = max(0, k.swing_cd - dt)
	k.place_cd = max(0, k.place_cd - dt)
	k.roll_cd = max(0, k.roll_cd - dt)
	k.hurt_t = max(0, (k.hurt_t or 0) - dt)
	k.cursor = nil
	k.ghost = nil
	local pressed = inp.pressed
	local held = inp.held

	if not k.alive then
		k.step_distance, k.stride = 0, 0
		k.down_t -= dt
		if k.down_t <= 0 then
			k.alive = true
			k.hp = HP
			k.invuln = 2.0
			local spawn = safe_spawn(spawn_at.x,k)
			b.x, b.y, b.vx, b.vy = spawn.x, spawn.y, 0, 0
			if k.human then humans.set(k.human, { pos = v(b.x, b.y, 0), pose = "walk" }) end
			toast(k, "You wake by the Hearth")
		end
		return
	end

	Effects.tick(k,keepers,dt,HP)
	-- A conversation only takes over the speaker's controls. The floor
	-- can still fall away and knock the Keeper out of talking range.
	if k.mode=="talk" then
		b.vx *= .65
		b.vy = max(-MAX_FALL,b.vy-GRAVITY*dt)
		Body.move(b,dt)
		return
	end

	-- Menus take the stick and the face buttons.
	if k.mode == "make" then
		if pressed.left_shoulder or pressed.right_shoulder then
			k.gearPage = not k.gearPage
			k.menuAge,k.nav,k.navStep,k.made = 0,0,0,nil
		end
		local n = #R.recipes
		local x,y = inp.move_x, inp.move_y
		local step = 0
		if pressed.left then step = -1
		elseif pressed.right then step = 1
		elseif pressed.up then step = -R.columns
		elseif pressed.down then step = R.columns
		elseif held.left or held.right then step = if held.left then -1 else 1
		elseif held.up or held.down then step = if held.up then -R.columns else R.columns
		elseif abs(x) > .6 and abs(x) >= abs(y) then step = math.sign(x)
		elseif abs(y) > .6 then step = -math.sign(y) * R.columns end
		k.menuAge += dt
		k.nav -= dt
		if step ~= 0 and (step ~= k.navStep or k.nav <= 0 or pressed.up or pressed.down or pressed.left or pressed.right) then
			if k.gearPage then
				Outfits.move(k,if abs(step)==1 then step else 0,if abs(step)>1 then math.sign(step) else 0)
			else
				-- Vertical navigation skips unused spaces in the last row.
				local slots = if abs(step) == 1 then n else math.ceil(n/R.columns)*R.columns
				repeat
					k.menu = (k.menu - 1 + step) % slots + 1
				until k.menu <= n
			end
			k.menuAge, k.nav, k.made = 0, .18, nil
		end
		k.navStep = step
		if pressed.south then
			if k.gearPage then dress(k) else craft(k, R.recipes[k.menu]) end
		end
		if pressed.east or pressed.north then k.mode = "play" end
		b.vx *= 0.8
		b.vy -= GRAVITY * dt
		Body.move(b, dt)
		return
	end

	-- Hotbar or module choice.
	if pressed.right_shoulder and not held.right then
		if k.mode == "build" then k.module = (k.module % #BUILDABLE) + 1 else k.slot += 1 end
	end
	if pressed.left_shoulder and not held.right then
		if k.mode == "build" then k.module = ((k.module - 2) % #BUILDABLE) + 1 else k.slot -= 1 end
	end
	local bar
	local sel
	sel, bar = selected(k)
	if k.slot > #bar then k.slot = 1 end
	if k.slot < 1 then k.slot = #bar end
	sel = bar[k.slot]
	if sel.id~=Spells.BOW then k.draw=0 end

	if pressed.west then
		k.mode = if k.mode == "build" then "play" else "build"
		if k.mode == "build" then toast(k, BUILDABLE[k.module].name) end
	end
	if pressed.north then
		-- At a Beacon with an idol: wake the Rootmother. Else the make menu.
		if (k.inv[R.items.IDOL] or 0) > 0 and station_near(k, T.BEACON) and hooks.summon(k) then
			k.inv[R.items.IDOL] -= 1
		else
			Travel.reset(k)
			k.mode = "make"
			k.gearPage,k.draw = false,0
			k.menuAge, k.nav, k.navStep, k.made = 0, 0, 0, nil
			return
		end
	end

	-- Running and jumping.
	local mx = inp.move_x
	if abs(mx) < 0.15 then mx = 0 end
	if mx ~= 0 then k.face = if mx > 0 then 1 else -1 end
	local ladder = Body.on_ladder(b)
	local swim = bit32.band(Body.flags(b), Body.LIQUID) ~= 0
	local spring = pressed.south and not b.grounded and not ladder and not swim
		and not k.hook and not k.sprung and not k.flying and Effects.pin(k,"spring")
	local pushed = k.hasHook and Travel.controls(k,inp,dt,sel.kind~="item",swim,ladder,spring)
	local hanging = k.hook and k.hook.attached
	k.working = held.right_trigger
	if k.roll > 0 then
		k.roll -= dt
		b.vx = k.face * 13
	elseif not hanging and not k.flying then
		local target = mx * SPEED * (1 + .1*Gear.boot.rank + .01*Mods.bonus.speed)
		if Effects.pin(k,"shell") then target *= .85 end
		local a = if b.grounded then ACCEL elseif k.coast>0 and b.vx*mx>=0 then 4 else AIR_ACCEL
		b.vx += math.clamp(target - b.vx, -a * dt, a * dt)
	end
	if pressed.east and k.roll_cd <= 0 and k.mode == "play" then
		Travel.reset(k)
		Handwork.push(k,true)
		k.roll = 0.26
		k.roll_cd = 0.85
		Effects.roll(k)
		k.invuln = max(k.invuln, 0.34)
	end
	if not pushed and pressed.south and (b.grounded or ladder or swim or spring) then
		if not swim then Handwork.push(k,false) end
		if spring then Effects.spring(k) end
		b.vy = JUMP + (if Gear.boot.rank==3 then 1.3 else 0) + Mods.bonus.jump
		k.jumped = true
	end
	-- A short hop when A is let go early.
	if not held.south and b.vy > 6 and k.jumped then b.vy = 6 end
	if b.grounded then k.jumped = false end
	if hanging or k.flying then
		b.vy = max(-MAX_FALL, b.vy - GRAVITY * dt)
	elseif ladder and abs(inp.move_y) > 0.3 and not pressed.south then
		b.vy = inp.move_y * CLIMB
	elseif ladder and abs(inp.move_y) <= 0.3 and b.vy <= 0 and not b.grounded then
		b.vy = 0
	elseif swim then
		b.vy = max(-3.5, b.vy - GRAVITY * 0.35 * dt)
		if held.south then b.vy = max(b.vy, 4.5) end
	else
		b.vy = max(-MAX_FALL, b.vy - GRAVITY * dt)
	end
	if k.hasHook then Travel.move(k,dt,mx,inp.move_y) end
	local freeAir = not (hanging or k.flying or swim or ladder)
	if freeAir and k.mode=="play" and sel.id==Spells.BOW and k.draw>0 and held.right_trigger and Effects.glide(k) then
		b.vy = max(b.vy,-2)
	end
	local start_x = b.x
	local fall = if b.grounded or swim or ladder then 0 else -b.vy
	local walking = mx ~= 0 and b.grounded and not swim and k.roll <= 0
	Body.move(b, dt, { drop = inp.move_y < -0.6 and not ladder })
	if b.grounded then k.flying = false end
	if b.y < 2 then
		b.x, b.y = spawn_at.x, spawn_at.y
		k.step_distance, k.stride = 0, 0
	elseif b.grounded and fall > 5 then
		Handwork.land(k,fall)
		Effects.land(k,fall)
		k.step_distance, k.stride = 0, 0
	elseif walking and b.grounded then
		local dx = abs(b.x - start_x)
		if Effects.pin(k,"clock") then k.mana=min(Spells.MANA,k.mana+dx*5) end
		if k.roll<=0 and b.grounded then Gear.train(Gear.boot,dx,k) end
		k.step_distance = (k.step_distance or 0) + dx
		k.stride = (k.stride or 0) + dx * math.pi / STEP_DISTANCE
		if k.step_distance >= STEP_DISTANCE then
			k.step_distance -= STEP_DISTANCE
			Handwork.step(k,World.get(floor(b.x),floor(b.y-.05)))
		end
	end

	-- Hurting cells (magma, fire).
	if bit32.band(Body.flags(b), Body.HURT) ~= 0 then M.hurt(k, 12, -k.face) end

	if k.mode == "build" then
		local m, x0, y0, ok, why = build_spot(k, inp)
		local w, h = Build.size(m)
		if hooks.can_build and not hooks.can_build(m.id) then ok, why = false, "limit" end
		local afford = Stores.has(k, m.cost)
		k.ghost = { x0 = x0, y0 = y0, w = w, h = h, ok = ok and afford, why = if not afford then "materials" else why, m = m }
		if pressed.left_trigger then
			if ok and afford and Stores.pay(k, m.cost) then
				Build.stamp(m, x0, y0)
				k.built += 1
				if hooks.built then hooks.built(k,m.id,x0,y0) end
				toast(k, `Built: {m.name}`)
				Handwork.fit(k,x0,y0,w,h)
				game.log(`{k.name} built a {m.name}`)
			else
				toast(k, if why=="limit" then "Ward limit reached" elseif not afford then "Not enough materials" else "Doesn't fit here")
			end
		end
		return
	end

	-- Wands: aim with the right stick (else where you face, tilted by the
	-- left stick), RT casts. Mana comes back by itself.
	local regen = Spells.REGEN + 2*Gear.lantern.rank + Mods.bonus.mana
	if Effects.pin(k,"clock") then regen *= .5 end
	k.mana = min(Spells.MANA, k.mana + regen * dt)
	k.cast_cd = max(0, k.cast_cd - dt)
	if sel.kind == "wand" then
		local ax, ay = inp.aim_x or 0, inp.aim_y or 0
		local m = math.sqrt(ax * ax + ay * ay)
		if m > 0.35 then
			k.aim = { ax / m, ay / m }
			k.face = if ax > 0.1 then 1 elseif ax < -0.1 then -1 else k.face
		else
			local ty = if inp.move_y > 0.5 then 0.7 elseif inp.move_y < -0.5 then -0.7 else 0
			local l = math.sqrt(1 + ty * ty)
			k.aim = { k.face / l, ty / l }
		end
		k.cursor = nil
		local w = Spells.WANDS[sel.id]
		if w.ammo then
			-- A bow: hold RT to draw, let go to loose. Needs arrows.
			if held.right_trigger and (k.inv[w.ammo] or 0) > 0 and k.cast_cd <= 0 then
				k.draw = min(1, k.draw + dt / 0.6)
			elseif k.draw > 0 then
				if k.draw > 0.12 then
					local cx, cy = chest(k)
					Spells.loose(k, cx + k.aim[1] * 0.6, cy + k.aim[2] * 0.6, k.aim[1], k.aim[2], k.draw)
					if not Effects.release(k,freeAir) then k.inv[w.ammo] -= 1 end
					k.cast_cd = w.delay
				end
				k.draw = 0
			end
			return
		end
		if held.right_trigger and k.cast_cd <= 0 then
			local cx, cy = chest(k)
			local need = if w.delay > 0 then w.mana else w.mana * dt
			if k.mana >= need then
				local spent = Spells.cast(k, sel.id, cx + k.aim[1] * 0.5, cy + k.aim[2] * 0.5, k.aim[1], k.aim[2], dt)
				k.mana -= spent
				Effects.cast(k,keepers,spent)
				Gear.train(Gear.lantern,spent,k)
				k.cast_cd = w.delay
				k.swing = max(k.swing, 0.12)
			end
		end
		return
	end

	-- The cursor: right stick, else smart.
	local want = if sel.kind == "item" and held.left_trigger then "place" else "dig"
	local tx, ty = aim_cursor(k, inp)
	if tx and not in_reach(k, tx, ty) then tx, ty = nil, nil end
	if not tx then tx, ty = smart(k, inp, if sel.kind == "item" and not held.right_trigger then "place" else "dig") end
	if tx then k.cursor = { x = tx, y = ty } end

	if held.right_trigger then
		if sel.kind == "blade" then
			swing(k)
		elseif tx and minable(World.get(tx, ty)) then
			dig(k, tx, ty, dt)
		else
			swing(k)
		end
	else
		k.mine.p = max(0, k.mine.p - dt * 2)
	end
	if held.left_trigger and sel.kind == "item" then
		if sel.id == R.items.POULTICE then
			if pressed.left_trigger and k.hp < HP then
				k.inv[sel.id] -= 1
				k.hp = min(HP, k.hp + 45)
				toast(k, "Healed")
			end
		elseif sel.id == R.items.IDOL then
			if pressed.left_trigger then toast(k, "Take it to a Beacon and press Y") end
		elseif not NOT_PLACEABLE[sel.id] and tx then
			place(k, sel.id, tx, ty)
		end
	end
	_ = want
end

-- Pose the body, the tool and the cursor (in tick, after moving).
local campfire: vector?

-- Where the party may dance to the music (nil: nowhere now).
function M.dance_at(at: vector?) campfire = at end

-- A small hop on every beat, turning from side to side, for a Keeper who
-- stands by the fire with nothing to do. Returns the height and the turn.
local function dance(k: any): (number, number)
	local g = music.groove()
	local b = k.body
	local idle = campfire and k.alive and b.grounded and k.mode == "play" and abs(b.vx) < 0.5
		and k.roll <= 0 and not k.stroke and k.swing <= 0 and k.cast_cd <= 0 and k.draw <= 0 and not k.hook and not k.rest
		and (k.hurt_t or 0) <= 0 and abs(b.x - campfire.x) < 7 and abs(b.y - campfire.y) < 4
	local want = if idle then 1 else 0
	k.dancing = (k.dancing or 0) + (want - (k.dancing or 0)) * (1 - math.exp(-(if idle then 3 else 14) * game.dt()))
	local much = g.amount * k.dancing
	if much < 0.01 then return 0, 0 end
	-- Friends side by side turn towards and away from each other.
	local wave = math.sin(math.pi * (g.beats + (k.place or 0)))
	return 0.09 * much * abs(wave), 0.38 * much * wave
end

function M.show(k: any, alpha: number?)
	local b = k.body
	if k.human and k.alive then
		local sel0 = selected(k)
		if k.stroke and not k.digging and sel0 and sel0.kind ~= "pick" and sel0.kind ~= "item" then
			k.stroke = nil
		end
		local pose, t = "walk", 0.0
		local moving = abs(b.vx) > 0.5
		local climbing = Body.on_ladder(b) and not b.grounded
		if k.roll > 0 then
			pose, t = "roll", 1 - k.roll / 0.26
		elseif k.stroke then
			pose, t = "strike", k.stroke.drive
		elseif k.swing > 0 then
			pose, t = "strike", 1 - k.swing / 0.32
		elseif climbing then
			pose, t = "raise", 0.5
		elseif k.hurt_t and k.hurt_t > 0 then
			pose, t = "hit", 1 - k.hurt_t / 0.35
		elseif not moving and k.mode == "make" then
			pose = "idle"
		end
		-- With a ranged weapon the arms follow the aim.
		local gripping = k.hook and not k.working
		local ranged = not gripping and sel0 and sel0.kind == "wand" and k.roll <= 0 and k.mode == "play"
		if ranged and pose ~= "hit" then pose, t = "aim", 0.5 + 0.5 * k.aim[2] end
		local hop, turn = dance(k)
		humans.set(k.human, { pos = v(b.x, b.y + hop, 0), yaw = k.face * 1.25 + turn, pose = pose, t = t })
		local hand,grip
		if k.wslot then
			local carry = sel0.kind=="item" and not gripping and not k.stroke and k.roll<=0 and k.mode=="play"
			hand,grip = Mantle.show(k,ranged,climbing,carry)
			Parcel.show(k.wslot,if carry then sel0.id else nil,hand,k.face)
			if k.hasHook then TravelCards.show(k,grip) end
		end
		if hand and k.wslot then
			local kind, opts = nil, nil
			local ax, ay = k.face, 0.0
			if gripping or k.mode=="talk" then
				kind = nil
			elseif k.stroke then
				local s = k.stroke
				kind, ax, ay = "pick", s.face * math.cos(s.angle), math.sin(s.angle)
				-- Shift the grip to the end of the handle on the downstroke.
				hand += v(ax,ay,0)*(.11*s.drive)
				if k.contact then Cards.hit(k.wslot, hand, s.target, k.contact, k.contact >= 1) end
			elseif sel0 and sel0.kind == "pick" then
				kind, ax, ay = "pick", k.face * 0.3, 1
				if k.swing > 0 then opts = { swing = -k.face * 2.2 * (1 - k.swing / 0.32) } end
			elseif sel0 and sel0.kind == "blade" then
				kind, ax, ay = "blade", k.face * 0.5, 0.86
				if k.swing > 0 then opts = { swing = -k.face * 2.6 * (1 - k.swing / 0.32) } end
			elseif ranged then
				local w = Spells.WANDS[sel0.id]
				kind = w.model or "staff"
				ax, ay = k.aim[1], k.aim[2]
				opts = { gem = Spells.GEM[sel0.id], stage = sel0.id >= 121 and sel0.id <= 128, draw = k.draw, arrow = (w.ammo and (k.inv[w.ammo] or 0) > 0 and k.cast_cd <= 0) }
			end
			-- Slide the staff behind the near mitten. Its butt must not
			-- cover the rivet when the sleeve lines up with the shaft.
			local depth = hand.z + (if kind=="staff" then -0.02 else 0.06)
			local tip = Weapons.show(k.wslot, kind, hand.x, hand.y, depth, ax, ay, opts)
			if k.fire_tissue and tip then
				PaperFX.fire(k.wslot, tip, v(ax, ay, 0), chest(k))
			end
			if k.tide_sheet and tip then
				PaperFX.tide(tip, v(ax, ay, 0), chest(k))
			end
		end
	elseif k.wslot then
		Parcel.show(k.wslot,nil)
		Weapons.show(k.wslot, nil, 0, 0, 0, 1, 0)
	end
	k.fire_tissue = false
	k.tide_sheet = false
	if not k.alive and k.human and k.wslot then Mantle.show(k,false,false) end
	-- The aim of a wand: a small gold paper diamond ahead of the wand.
	local sel = selected(k)
	if k.alive and sel and sel.kind == "wand" and k.mode == "play" and (not k.hook or k.working) then
		world.set(k.reticle, { pos = v(b.x + k.aim[1] * 1.8, b.y + 1.1 + k.aim[2] * 1.8, 0.4), visible = true })
	else
		world.set(k.reticle, { visible = false })
	end
	-- Cursor frame: a tile, or the module ghost.
	local fr = k.frame
	local function show_rect(x0: number, y0: number, w: number, h: number, color: string)
		local z = 0.62
		world.set(fr[1], { pos = v(x0 + w / 2, y0, z), size = v(w + 0.08, 0.08, 0.025), visible = true, color = color })
		world.set(fr[2], { pos = v(x0 + w / 2, y0 + h, z), size = v(w + 0.08, 0.08, 0.025), visible = true, color = color })
		world.set(fr[3], { pos = v(x0, y0 + h / 2, z), size = v(0.08, h, 0.025), visible = true, color = color })
		world.set(fr[4], { pos = v(x0 + w, y0 + h / 2, z), size = v(0.08, h, 0.025), visible = true, color = color })
	end
	if k.ghost then
		local g = k.ghost
		show_rect(g.x0, g.y0, g.w, g.h, if g.ok then FITS else BLOCKED)
	elseif k.showingGhost then
		for _, f in fr do world.set(f, { visible = false }) end
	end
	k.showingGhost = k.ghost ~= nil
	if k.wslot then
		local s = k.stroke
		if k.cursor and k.alive and not k.ghost and (not k.hook or k.working) and (not s or (k.digging and k.mine.p>0)) then
			local scale = if s then 1-.08*s.wind+.13*s.drive else 1
			Cards.aim(k.wslot,k.cursor.x,k.cursor.y,scale)
		else
			Cards.aim(k.wslot,nil,nil,nil)
		end
	end
end

-- Follow camera, a little ahead of where you run.
function M.camera(k: any, dt: number)
	local b = k.body
	local want = v(b.x + b.vx * 0.22, b.y + 1.6, 0)
	local c = k.cam
	local f = min(1, dt * 5)
	k.cam = c + (want - c) * f
	camera.set(k.id, { pos = v(k.cam.x, k.cam.y + 1.5 * M.zoom, 23 * M.zoom), target = v(k.cam.x, k.cam.y, 0), fov = 50 })
end

return M
