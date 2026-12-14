-- Hollowhearth: a couch co-op sandbox survival game. Dig, gather, build a
-- base of modules round your Hearth, live through the night and wake the
-- Rootmother. A shared camera splits when the party spreads out.
--
-- The world:    lib/world (tiles, chunks, generation), lib/mesher (drawing)
-- The people:   lib/keepers (moving, digging, building, making), lib/hud
-- The monsters: lib/mobs, numbers in content/monsters
-- Content:      content/tiles, biomes, modules, recipes

local T = require("content/tiles")
local World = require("lib/world")
local Mesher = require("lib/mesher")
local Build = require("lib/build")
local Keepers = require("lib/keepers")
local Bees = require("lib/bee-friends")
local Outfits = require("lib/outfits")
local Handwork = require("lib/handwork")
local Mobs = require("lib/mobs")
local Frontier = require("lib/frontier")
local Couch = require("lib/couch")
local Hearth = require("lib/hearth")
local Errands = require("lib/errands")
local Hud = require("lib/hud")
local Spells = require("lib/spells")
local Weapons = require("lib/weapons")
local Backdrop = require("lib/backdrop")
local PaperCavern = require("lib/paper-cavern")
local Mods = require("lib/mod-content")
local Art = require("lib/item-art")
local Recipes = require("content/recipes")

-- A restart clears the world before init, so only store the snapshot
-- inside the engine hook. Apply it in init or at the next tick boundary.
local packs,dirty={},false
local function mod_content(snapshot)
	packs,dirty=snapshot,true
end

local function installMods(reset)
	dirty=false
	World.mods(Mods.install(packs,reset))
	Art.refresh()
end

local function placeMods(x0,y0)
	Frontier.mods(Mods.catalog)
	Errands.mods(Mods.catalog,x0,y0)
end

local v = vector.create

local OPTIONS = {
	{ id = "day", label = "Day length", values = { "short", "normal", "long" }, default = "normal" },
	{ id = "monsters", label = "Monsters", values = { "gentle", "normal", "fierce" }, default = "normal" },
	{ id = "start", label = "Start in the", values = { "morning", "evening" }, default = "morning" },
}
local function opt(id: string): string
	local c = game.option(id)
	if c then return c end
	for _, o in OPTIONS do
		if o.id == id then return o.default end
	end
	return ""
end

-- Seconds of day and of night for each day length.
local DAY = { short = { 300, 150 }, normal = { 480, 240 }, long = { 840, 360 } }
local DUSK, DAWN = 19.5, 5.5 -- night runs from dusk to dawn
local EV_DAY, EV_NIGHT = 13.0, 5.0

-- The clock is a pure function of game time, the day length and the
-- start, because surface.wgsl computes the same to light the tiles (it
-- gets them as the chunks' surface kind). Keep the two in step.
local function surface_kind(): number
	local dl = ({ short = 0, normal = 1, long = 2 })[opt("day")] or 1
	local st = if opt("start") == "evening" then 1 else 0
	return 1 + dl * 2 + st
end

local function clock(t: number): number
	local len = DAY[opt("day")] or DAY.normal
	local day_s, night_s = len[1], len[2]
	local start = if opt("start") == "evening" then 20.0 else 8.0
	local t0 = (start - DAWN) / (DUSK - DAWN) * day_s
	if start >= DUSK then t0 = day_s + (start - DUSK) / (24 - DUSK + DAWN) * night_s end
	local w = (t + t0) % (day_s + night_s)
	if w < day_s then return DAWN + w / day_s * (DUSK - DAWN) end
	return (DUSK + (w - day_s) / night_s * (24 - DUSK + DAWN)) % 24
end

local function smoothstep(a: number, b: number, x: number): number
	local t = math.clamp((x - a) / (b - a), 0, 1)
	return t * t * (3 - 2 * t)
end

local function daylight(h: number): number
	return smoothstep(DAWN, DAWN + 1.5, h) * (1 - smoothstep(DUSK - 1.5, DUSK, h))
end

local G: any = {
	phase = "loading", hour = 8.0, night = false, hearths = {}, load = 0, load_t = 0.0,
}

local function hearth_spawn(): vector
	local h = G.hearths[1]
	return v(h.x0 + 1.5, h.y0 + 1, 0)
end

local function add_person(p: any)
	if p.bot then return end
	local k = Keepers.add(p)
	k.cam = v(k.body.x, k.body.y + 2, 0)
end

local function summon(k: any): boolean
	local b = k.body
	-- The beacon tile nearest the keeper.
	for r = 0, 6 do
		for dx = -r, r do
			for dy = -r, r do
				if World.get(b.x + dx, b.y + 1 + dy) == T.BEACON then
					local bx = math.floor(b.x + dx)
					local sx = bx + (if World.hash(bx, G.tick or 0, 71) < 0.5 then -7 else 7)
					local people = 0
					for _, kk in Keepers.list() do if kk.alive then people += 1 end end
					if Mobs.summon(sx + 0.5, World.top(sx) + 1, people) then
						game.log("The Rootmother wakes")
						for _, kk in Keepers.list() do Keepers.toast(kk, "The Rootmother wakes!") end
						sound.play("groan", { at = v(sx, World.top(sx), 0), pitch = 0.45 })
						return true
					end
					Keepers.toast(k, "She is already awake")
					return false
				end
			end
		end
	end
	return false
end

local function hurt(k: any, dmg: number, dir: number)
	local scale = ({ gentle = 0.6, normal = 1.0, fierce = 1.45 })[opt("monsters")] or 1
	Keepers.hurt(k, dmg * scale, dir)
end

local function quad_mesh(tag: string, quads: number, radius: number, surface: number, visible: boolean): number
	local indices = table.create(quads * 6)
	for q = 0, quads - 1 do
		local b = q * 4
		table.insert(indices, b + 1) table.insert(indices, b + 2) table.insert(indices, b + 3)
		table.insert(indices, b + 1) table.insert(indices, b + 3) table.insert(indices, b + 4)
	end
	local id, err = world.mesh({ { data = buffer.create(quads * 4 * 32), indices = indices, surface = surface, roughness = 1.0 } },
		{ reshape = radius, solid = false, visible = visible, pos = v(0, -200, 0), tag = tag })
	if not id then error(`{tag} mesh: {err}`) end
	return id
end

local function init()
	installMods(true)
	G.phase = "loading"
	G.hide_hud = false
	G.load = 0
	G.load_t = 0
	G.tick = 0
	G.hour = clock(0)
	G.boss_was = false
	local seed = random.int(1, 999983)
	G.seed = seed
	World.new(seed)
	World.setup()
	World.reset_lights()
	Mesher.init(surface_kind())
	-- The ground around the Hearth exists before anything is built on it.
	World.stream({ v(World.W // 2, World.surface(World.W // 2), 0) }, 200)
	Mobs.warm(surface_kind())
	Mobs.reset(hurt)
	Weapons.init()
	Backdrop.init(surface_kind(), seed)
	Spells.warm(surface_kind())
	Spells.reset(hurt, Keepers.list)
	G.grains = quad_mesh("grains", 2600, 60, 6 + surface_kind(), true)
	G.grains_shown = 0
	G.water_sheets = quad_mesh("water-sheets", 2600, 24, 76 + surface_kind(), false)
	Keepers.warm(surface_kind())
	Bees.init(surface_kind())
	Keepers.forget()
	Frontier.init(surface_kind(),hurt)
	local x0, y0 = Build.found_hearth(World.W // 2)
	Couch.reset(x0,y0)
	Hearth.init(x0,y0,surface_kind())
	Errands.init(x0,y0,surface_kind())
	placeMods(x0,y0)
	G.hearths = { { x0 = x0, y0 = y0, x = x0 + 3, y = y0 } }
	Keepers.set_spawn(hearth_spawn())
	for _, p in players.list() do add_person(p) end
	sky.set_time(G.hour, "clear")
	light.set({ exposure = EV_NIGHT + (EV_DAY - EV_NIGHT) * daylight(G.hour) })
	post.set({ bloom = 0, vignette = 0.18, saturation = 1.04, contrast = 1.02 })
	state.seed = seed
	state.water_style = "paper"
end

local function observers(): { vector }
	local list = {}
	for _, k in Keepers.list() do
		table.insert(list, k.cam)
	end
	if #list == 0 then
		local s = hearth_spawn()
		table.insert(list, v(s.x, s.y + 2, 0))
	end
	return list
end

local function water_style(plastic: boolean): string
	if T.plastic ~= plastic then
		T.water(plastic)
		cells.sheets(G.water_sheets, T.WATER, observers())
		state.water_style = if plastic then "plastic" else "paper"
	end
	return `water {state.water_style}`
end

-- Real lamps (they light the people; tiles carry their own torch light).
local function lamps()
	local list = {}
	Errands.lights(list)
	local ks = Keepers.list()
	local each = math.max(4, 32 // math.max(1, #ks))
	local seen = {}
	for _, k in ks do
		local near = {}
		World.lights_near(k.body.x, k.body.y + 1, 12, near)
		table.sort(near, function(a, b) return a.d < b.d end)
		local n = 0
		for _, l in near do
			local key = l.x * 4096 + l.y
			if seen[key] then continue end
			if n >= each or #list >= 32 then break end
			seen[key] = true
			n += 1
			local t = l.t
			local color, intensity, range = "#ffb060", 45, 6
			if t == T.HEARTH then color, intensity, range = "#ff9040", 70, 8 end
			if t == T.CRYSTAL then color, intensity, range = "#8fd8ff", 30, 5 end
			if t == T.GLOWCAP then color, intensity, range = "#59f2d9", 18, 4 end
			if t == T.MAGMA then color, intensity, range = "#ff5a1f", 40, 5 end
			if t == T.BEACON then color, intensity, range = "#77ccff", 60, 6 end
			table.insert(list, { pos = v(l.x + 0.5, l.y + 0.6, 0.6), color = color, intensity = intensity, range = range })
		end
	end
	lights.set(list)
end

local function tick(dt: number, input: any)
	if dirty then
		-- An open book must never confirm a recipe that moved into
		-- the selected slot when a different mod was removed.
		local selected={}
		for _,k in Keepers.list() do
			local r=Recipes.recipes[k.menu]
			if r then selected[k]=r.gives.charm end
		end
		installMods(false)
		placeMods(G.hearths[1].x0,G.hearths[1].y0)
		for k,key in selected do
			k.menu,k.made=1,nil
			local found=false
			for i,r in Recipes.recipes do
				if r.gives.charm==key then k.menu,found=i,true break end
			end
			if not found and k.mode=="make" and not k.gearPage then k.mode="play" end
		end
	end
	G.tick += 1
	if G.phase == "loading" then
		G.load_t += dt
		local views = observers()
		World.stream(views, 12)
		cells.step()
		local left = Mesher.update(views, 12)
		G.load = 1 - left / math.max(1, #views * 25)
		if left == 0 or G.load_t > 6 then
			cells.sheets(G.water_sheets, T.WATER, views)
			G.phase = "play"
		end
		for _, k in Keepers.list() do Keepers.camera(k, 1) end
		state.phase = G.phase
		return
	end

	for _, seat in input do
		if seat.pressed.select then
			water_style(not T.plastic)
			break
		end
	end
	-- The clock: day and night at their own pace.
	G.hour = clock(game.time())
	G.night = G.hour >= DUSK or G.hour < DAWN
	sky.set_time(G.hour, "clear")
	light.set({ exposure = EV_NIGHT + (EV_DAY - EV_NIGHT) * daylight(G.hour) })

	Hearth.begin(G.hour,G.night,dt)
	Handwork.begin(dt, #Keepers.list())
	local hooks = { summon = summon, built = Hearth.built, can_build = Hearth.can_build }
	for _, k in Keepers.list() do
		Handwork.tick(k,dt)
		local seat = input[k.id]
		if seat then
			local chatting = k.mode=="talk"
			k.usedUp = Hearth.interact(k,seat,dt)
			Keepers.tick(k,seat,dt,hooks)
			if chatting then Errands.respond(k,seat) end
		end
		Handwork.release(k,dt)
		Keepers.show(k)
	end
	Bees.tick(dt,Keepers.list())
	Spells.tick(dt)
	Frontier.tick(dt,input,state)
	Errands.tick(state)
	Couch.tick(dt)
	state.views = #Couch.groups
	Mobs.spawn(dt, Keepers.list(), G.night, G.hearths)
	Mobs.tick(dt, Keepers.list(), G.night)
	Hearth.tick(dt,state)
	local boss = Mobs.boss()
	if boss and boss.dead and not boss.rewarded then
		boss.rewarded = true
		for _, k in Keepers.list() do
			k.inv[T.IRONBLOOM] = (k.inv[T.IRONBLOOM] or 0) + 12
			Keepers.toast(k, "The Rootmother falls. Ironbloom for everyone!")
		end
		game.log("The Rootmother fell")
	end
	local views = observers()
	World.stream(views, 4)
	cells.step()
	Mesher.update(views, 6)
	if G.tick % 5 == 0 then cells.sheets(G.water_sheets, T.WATER, views) end
	-- Grains in flight, drawn round the middle of the players.
	local cs0 = cells.stats()
	if G.grains and (cs0.grains > 0 or G.grains_shown > 0) then
		local sx, sy = 0, 0
		for _, o in views do sx += o.x sy += o.y end
		G.grains_shown = cells.grains(G.grains, sx / #views, sy / #views, true, views)
	end
	if G.tick % 6 == 0 then lamps() end

	-- What scripts and the live tools read.
	state.phase = G.phase
	state.hour = math.floor(G.hour * 10) / 10
	state.night = G.night
	state.mobs = #Mobs.list()
	state.boss = if boss and not boss.dead then math.floor(boss.hp) else nil
	state.chunks = World.generated
	state.meshed = Mesher.built
	local cs = cells.stats()
	state.dropped_quads = cs.dropped
	state.cells = { active = cs.active, step_ms = math.floor(cs.step_ms * 100) / 100, quads = cs.quads, grains = cs.grains, landed = cs.landed }
	state.bolts = Spells.count()
	local ks = {}
	for _, k in Keepers.list() do
		table.insert(ks, { id = k.id, x = math.floor(k.body.x * 10) / 10, y = math.floor(k.body.y * 10) / 10, hp = k.hp,
			alive = k.alive, mode = k.mode, view = k.panel, recall = k.recall, mined = k.mined, taps = k.taps, placed = k.placed, built = k.built, pick = k.pick,
			talking = if k.talking then k.talking.story.face else nil, journal = k.guide and k.journal==true,
			recipe = if k.mode=="make" and not k.gearPage then k.menu else nil,
			look = if k.mode=="make" and k.gearPage then k.look else nil,
			hat = if k.hat>0 then Outfits.list[k.hat].id else "none",
			pin = if k.pin>0 then Outfits.list[k.pin].id else "none",
			combo = k.combo, weave = math.floor(k.weave*100), bursts = k.bursts, pinUses = k.pinUses,
			beeHits = k.beeHits, beeBursts = k.beeBursts or 0, beeHealing = k.beeHealing or 0,
			mana = math.floor(k.mana), arrows = k.inv[Spells.ARROW] or 0,
			hasHook = k.hasHook, hooked = k.hook ~= nil and k.hook.attached, line = if k.hook then math.floor(k.hook.length*100)/100 else 0,
			wings = k.wings, flying = k.flying, charge = math.floor(k.charge*100), grounded = k.body.grounded,
			ironbloom = k.inv[T.IRONBLOOM] or 0, held = (Keepers.hotbar(k)[k.slot] or {}).id,
			wood = k.inv[T.LOG] or 0, stone = k.inv[T.STONE] or 0, dirt = k.inv[T.DIRT] or 0 })
	end
	state.keepers = ks
end

local function draw()
	if G.hide_hud then return end
	if G.phase == "loading" then
		Hud.loading(G.load)
		return
	end
	local boss = Mobs.boss()
	for _, group in Couch.groups do
		local k = group.leader
		-- The nearest interaction takes priority over a generic travel hint.
		for _,member in group.members do
			if member.atBell or member.helping or (member.recall or 0)>0 then
				k=member
				break
			end
		end
		local ctx = Frontier.view(k,{clock={hour=G.hour}, night=G.night, boss=boss})
		Hearth.view(k,ctx)
		if #group.members>1 then Hud.shared(group,ctx,k) else Hud.view(k,ctx) end
	end
end

local function player_joined(p: any)
	add_person(p)
end

local function player_left(p: any)
	Keepers.remove(p.id)
end

local function players_changed()
	for _, k in Keepers.list() do
		local p = players.get(k.id)
		if p then
			k.name = p.name
			k.color = p.color
		end
	end
end

local function enter_paper_cavern(wand: number): string
	local keepers = Keepers.list()
	if #keepers == 0 then return "nobody" end
	local spawn = PaperCavern.build()
	Keepers.zoom = 0.5
	for i, keeper in keepers do
		local x = spawn.x - (i - 1) * 0.9
		keeper.body.x, keeper.body.y, keeper.body.vx, keeper.body.vy = x, spawn.y, 0, 0
		keeper.cam = v(x, spawn.y + 1.6, 0)
		keeper.mana, keeper.cast_cd, keeper.face = Spells.MANA, 0, 1
		Frontier.equip(keeper, wand)
	end
	return "paper cavern ready"
end

-- Debug and test commands (console `lua command("...")`).
local function command(line: string): string?
	if line == "hud off" or line == "hud on" then
		G.hide_hud = line == "hud off"
		return line
	end
	if line == "water plastic" then return water_style(true) end
	if line == "water paper" then return water_style(false) end
	local words = string.split(line, " ")
	local k = Keepers.list()[1]
	if not k then return "nobody" end
	if words[1] == "stage" or words[1] == "visit" then
		return Frontier.visit(tonumber(words[2]) or 1, words[1]=="stage")
	elseif line == "paper cavern" then
		return enter_paper_cavern(Spells.BURROW)
	elseif words[1] == "give" then
		local id = tonumber(words[2]) or T.LOG
		k.inv[id] = (k.inv[id] or 0) + (tonumber(words[3]) or 20)
		return "given"
	elseif words[1] == "tp" then
		k.body.x, k.body.y = tonumber(words[2]) or k.body.x, tonumber(words[3]) or k.body.y
		return "moved"
	elseif words[1] == "cave" then
		-- Teleport to the nearest cave floor at least `depth` tiles down.
		local depth = tonumber(words[2]) or 40
		local function there(x: number, y: number)
			World.stream({ vector.create(x, y, 0) }, 200)
		end
		for dx = 0, 400 do
			for _, x in { math.floor(k.body.x) + dx, math.floor(k.body.x) - dx } do
				local s = World.surface(x)
				for y = s - depth, s - depth - 120, -1 do
					if y % 8 == 0 then there(x, y) end
					if T.solid(World.get(x, y - 1)) and World.get(x, y) == T.AIR and World.get(x, y + 1) == T.AIR and World.get(x + 1, y) == T.AIR then
						k.body.x, k.body.y, k.body.vx, k.body.vy = x + 0.5, y, 0, 0
						k.cam = vector.create(k.body.x, k.body.y + 2, 0)
						return `cave at {x} {y}`
					end
				end
			end
		end
		return "no cave"
	elseif words[1] == "clear" then
		-- clear RADIUS DX DY: hollow out a round chamber.
		cells.circle(k.body.x + (tonumber(words[3]) or 0), k.body.y + 1 + (tonumber(words[4]) or 2), tonumber(words[2]) or 3, T.AIR, { hard = 199 })
		return "cleared"
	elseif words[1] == "pour" then
		-- pour MATERIAL RADIUS DX DY: a blob of cells into the air near you.
		local id = tonumber(words[2]) or T.WATER
		local n = cells.circle(k.body.x + (tonumber(words[4]) or 0), k.body.y + 1 + (tonumber(words[5]) or 2), tonumber(words[3]) or 1, id, { only = T.AIR })
		return `poured {n[T.AIR] or 0}`
	elseif words[1] == "zoom" then
		Keepers.zoom = math.clamp(tonumber(words[2]) or 1, 0.15, 2)
		return "zoom"
	elseif words[1] == "slot" then
		k.slot = tonumber(words[2]) or 1
		return "slot"
	elseif words[1] == "wand" then
		-- wand ID: hold that wand (gives it when missing).
		local id = tonumber(words[2]) or Spells.SPARK
		Frontier.equip(k, id)
		return "holding"
	elseif words[1] == "torch" then
		World.set(k.body.x + (tonumber(words[2]) or 1), k.body.y + 1, T.TORCH)
		return "torch"
	elseif words[1] == "summon" then
		local sx = math.floor(k.body.x + 8)
		Mobs.summon(sx + 0.5, World.top(sx) + 1, #Keepers.list())
		return "summoned"
	end
	return nil
end

return {
	mod_content = mod_content,
	init = init,
	tick = tick,
	draw = draw,
	player_joined = player_joined,
	player_left = player_left,
	players_changed = players_changed,
	command = command,
	editor_pages = {
		{ id = 1000, label = "Hollowhearth", buttons = {
			{ id = 1001, label = "Enter paper cavern", help = "Start at the sealed sandstone bank with a Burrowing wand." },
			{ id = 1002, label = "Paper cavern with Fire wand", help = "Refill the reservoir and equip everyone with a Fire wand." },
			{ id = 1003, label = "Paper cavern with Bomb wand", help = "Refill the reservoir and equip everyone with a Bomb wand." },
			{ id = 1004, label = "Paper cavern with Tide wand", help = "Cast cardboard waves beside the sealed reservoir." },
			{ id = 1005, label = "Switch water material (Tab)", help = "Switch between cut paper and crinkled plastic. On a controller, press Back." },
		} },
	},
	editor_action = function(id)
		if id == 1001 then enter_paper_cavern(Spells.BURROW)
		elseif id == 1002 then enter_paper_cavern(Spells.FIRE)
		elseif id == 1003 then enter_paper_cavern(Spells.BOMB)
		elseif id == 1004 then enter_paper_cavern(Spells.TIDE)
		elseif id == 1005 then water_style(not T.plastic)
		end
	end,
	options = OPTIONS,
	controls = {
		{ "move", "Run, climb, swing, reel up or down" },
		{ "A", "Jump off, press again and hold to fly" },
		{ "RT", "Dig, strike" },
		{ "LT", "Place item or hold to hook with a tool" },
		{ "LB", "Previous item" },
		{ "RB", "Next item" },
		{ "X", "Build modules" },
		{ "Y", "Make, then LB or RB for gear" },
		{ "B", "Roll" },
		{ "Up", "Talk, help up, share or ring bell" },
		{ "Down", "Repair the Hearth" },
		{ "Left", "Hold to return at dusk or night" },
		{ "Right", "Hold guide, LB or RB for quests" },
		{ "Back", "Switch water material" },
	},
}
