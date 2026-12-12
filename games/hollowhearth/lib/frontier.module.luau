-- These clearings live in the regular cell world. Generating terrain or seeing
-- a set on the horizon is not a discovery. A Keeper has to get there on foot.
local T = require("content/tiles")
local World = require("lib/world")
local Keepers = require("lib/keepers")
local Outfits = require("lib/outfits")
local Spells = require("lib/spells")
local Ground = require("lib/stage-ground")
local Guardians = require("lib/guardians")
local Scenery = require("lib/scenery")
local Bell = require("lib/call-bell")
local Mods = require("lib/mod-content")
local v = vector.create
local abs, clamp = math.abs, math.clamp
local M = {}
local fight: any = nil
local challenge: any = nil
local victories = {}
local hurt: any
local discovered, cleared = 0, 0
local RING = "UP   Ring the bell"

function M.init(clock: number, damage: any)
	fight, hurt = nil, damage
	challenge = nil
	table.clear(victories)
	discovered, cleared = 0, 0
	Guardians.init(clock)
	Scenery.init(clock)
	Bell.init(clock)
	local n = v(0,0,1)
	for _,s in World.places do
		local u = v(s.id,0,0)
		local sky, err = world.mesh({{
			positions = {v(-25,-13,0),v(25,-13,0),v(25,16,0),v(-25,16,0)},
			normals = {n,n,n,n}, uvs = {u,u,u,u}, indices = {1,2,3,1,3,4},
			surface = 100+clock, roughness = 1,
		}}, {tag="backcloth", solid=false, visible=false, pos=v(s.x,s.y,-9.6)})
		assert(sky,err)
		s.sky = sky
	end
end

function M.equip(k: any, id: number)
	k.inv[id] = math.max(1,k.inv[id] or 0)
	for i,item in Keepers.hotbar(k) do
		if item.id == id then k.slot = i break end
	end
end

local function near(k: any): any
	for _,s in World.places do
		if s.generated and abs(k.body.x-s.x)<16 and abs(k.body.y-s.y)<11 then return s end
	end
	return nil
end

M.near = near

local function party(s: any): {any}
	local out = {}
	for _,k in Keepers.list() do
		if k.alive and near(k)==s then table.insert(out,k) end
	end
	return out
end

local function start(s: any, extra: any?)
	fight,challenge = s,extra
	Guardians.start(s,#party(s),hurt,extra)
	local x=if extra then s.x+Bell.encoreX else s.x-7.55
	sound.play("pickup",{at=v(x,s.y+2,0), pitch=if extra then 1.15 else 0.65})
end

local function stop()
	Guardians.stop()
	fight,challenge = nil,nil
end

-- Each stage's second bell presents one visitor at a time in catalogue
-- order. Keep the results separate from the eight field guide stamps.
function M.defeated(key: string): boolean
	return victories[key]==true
end

local function next_challenge(s)
	if not s.challenges then return nil end
	for _,definition in s.challenges do
		if not victories[definition.key] then return definition end
	end
	return nil
end

function M.mods(catalog)
	for _,s in World.places do s.challenges=nil end
	local results,active={},nil
	for _,d in catalog.bosses do
		local s=World.places[d.site]
		s.challenges=s.challenges or {}
		table.insert(s.challenges,d)
		results[d.key]=M.defeated(d.key)
		if challenge and challenge.key==d.key and s==fight then active=d end
	end
	victories=results
	-- A removed or relocated visitor must take its props and hit boxes
	-- with it. An edit in place leaves the ongoing animation undisturbed.
	if challenge then
		if active then challenge=active else stop() end
	end
	for _,k in Keepers.list() do
		if k.bookPage and k.bookPage>=Mods.pages then k.bookPage=1 end
	end
end

local function explore(k: any, seat: any)
	local s = near(k)
	k.guide = k.mode == "play" and seat.held and seat.held.right
	if k.guide and seat.pressed and (seat.pressed.left_shoulder or seat.pressed.right_shoulder) then
		k.bookPage = ((k.bookPage or 0) + (if seat.pressed.right_shoulder then 1 else -1)) % Mods.pages
		k.journal = k.bookPage>0
	end
	k.atBell = false
	k.prompt = nil
	if not k.alive or k.mode~="play" then return end
	if not s then
		if game.time()<11 then k.prompt="Hold RIGHT for the field guide" end
		return
	end
	if not s.found then
		s.found = true
		discovered += 1
		Keepers.toast(k,"Discovered  " .. s.name)
		sound.play("pickup",{at=v(k.body.x,k.body.y,0)})
	end
	if abs(k.body.x-(s.x-7.55))<2.4 and abs(k.body.y-s.y)<1.9 then
		local id = Spells.stage_wand(s.id)
		if (k.inv[id] or 0)==0 then
			-- A bell pickup must not interrupt a blade combo or a full draw.
			local hat,tool = Outfits.list[k.hat],Keepers.selected(k)
			if hat and ((hat.family=="lion" and tool.kind=="blade") or (hat.family=="swift" and tool.id==Spells.BOW)) then
				k.inv[id] = 1
			else
				M.equip(k,id)
			end
			Keepers.toast(k,Spells.stage_name(s.id) .. "  /  " .. Spells.stage_hint(s.id))
			sound.play("pickup",{at=v(k.body.x,k.body.y,0),pitch=1.28})
		end
		if s.cleared then
			k.prompt = "Guardian defeated"
		elseif not fight then
			k.prompt = RING
			k.atBell = true
			if not k.usedUp and seat.pressed and seat.pressed.up then start(s) end
		elseif fight~=s then
			k.prompt = "A bell is ringing in " .. fight.name
		end
	elseif s.challenges and abs(k.body.x-(s.x+Bell.encoreX))<2.4 and abs(k.body.y-s.y)<1.9 then
		local extra=next_challenge(s)
		if not extra then
			k.prompt="Encore complete"
		elseif not fight then
			k.prompt="UP   Challenge "..extra.name
			k.atBell=true
			if not k.usedUp and not k.guide and seat.pressed and seat.pressed.up then start(s,extra) end
		elseif fight~=s then
			k.prompt="A bell is ringing in " .. fight.name
		end
	elseif fight~=s then
		k.prompt = Ground.hints[s.id]
	end
end

local function battle(dt: number)
	local members = party(fight)
	local boss = Guardians.current()
	if #members==0 and not boss.dead then stop() return end
	Guardians.tick(dt,members)
	if not boss.dead then return end
	if challenge then
		if not M.defeated(challenge.key) then
			victories[challenge.key]=true
			if not challenge.reward or not Mods.grant(challenge.reward) then
				for _,k in members do Keepers.toast(k,challenge.name.." defeated!") end
			end
		end
	elseif not fight.cleared then
		fight.cleared = true
		cleared += 1
		for _,k in members do
			k.inv[T.IRONBLOOM] = (k.inv[T.IRONBLOOM] or 0)+8
			k.mana = Spells.MANA
			Keepers.toast(k,fight.name .. "   +8 Ironbloom")
		end
	end
	if boss.time>=boss.duration then stop() end
end

function M.tick(dt: number, input: any, report: any)
	local t = game.time()
	local keepers = Keepers.list()
	for _,k in keepers do explore(k,input[k.id] or {}) end
	if fight then battle(dt) end
	for _,s in World.places do
		if not s.generated then continue end
		if not s.shown then
			world.set(s.sky,{visible=true})
			Scenery.show(s)
			s.shown = true
		end
		Bell.tick(s,t,s.cleared==true,fight==s and not challenge)
		Bell.encore(s,t,fight==s and challenge~=nil)
		Ground.tick(s,t,dt,keepers,hurt)
	end
	Scenery.tick(t)
	report.discovered, report.cleared = discovered, cleared
	report.challenges=if next(victories) then table.clone(victories) else nil
	local current = fight or (keepers[1] and near(keepers[1]))
	local extra=current and next_challenge(current)
	local b = Guardians.current()
	report.stage = if current then {
		id=current.id, name=current.name, x=current.x, y=current.y, cleared=current.cleared==true,
		boss=b and b.name, hp=b and b.hp, maxhp=b and b.maxhp, phase=b and b.phase,
		action=b and b.action, wand=Spells.stage_name(current.id),
		challenge=challenge and challenge.key, nextChallenge=extra and extra.key,
		challengeX=current.challenges and (current.x+Bell.encoreX),
	} else nil
end

function M.view(k: any, ctx: any)
	local s = near(k)
	ctx.stage, ctx.prompt = s,k.prompt
	ctx.biome = if s then s.name else World.biome(k.body.x).name
	if s and s==fight then ctx.guardian = Guardians.current() end
	return ctx
end

-- Pan towards the sets while exploring. During a duel, keep both the player
-- and the centre of the attack in view, allowing for the narrower two-up view.
function M.camera(k: any, dt: number)
	local s = near(k)
	local b = k.body
	local blend = if s then clamp(math.min(16-abs(b.x-s.x),11-abs(b.y-s.y))/5,0,1) else 0
	if blend==0 and (k.stageZoom or 0)<0.001 then Keepers.camera(k,dt) return end
	local f = math.min(1,dt*6)
	k.stageZoom = (k.stageZoom or 0)+(blend-(k.stageZoom or 0))*f
	local x,y = b.x+b.vx*0.22,b.y+1.6
	local two = #Keepers.list()==2
	if s then
		local offset = if s==fight then clamp((b.x-s.x)*0.18,-2,2) else (b.x-s.x)*0.70
		x += (s.x+offset-x)*blend
		y += (s.y+2.35+clamp((b.y-s.y)*0.42,-2.0,3.8)-y)*blend
	end
	k.cam += (v(x,y,0)-k.cam)*f
	local z = 23*Keepers.zoom + ((if two then 21 else 12.5)-23*Keepers.zoom)*k.stageZoom
	camera.set(k.id,{pos=v(k.cam.x,k.cam.y+0.07*z,z),target=k.cam,fov=50})
end

-- Reproducible captures and developer console travel.
function M.visit(id: number, wake: boolean): string
	local s = World.places[id]
	if not s then return "unknown stage" end
	stop()
	Spells.clear()
	World.prepare(s)
	for i,k in Keepers.list() do
		k.body.x,k.body.y,k.body.vx,k.body.vy = s.x-6.5-(i-1)*0.85,s.y,0,0
		k.cam,k.stageZoom = v(s.x-1.17,s.y+2.35,0),1
		k.alive,k.mode,k.hp,k.mana,k.cast_cd,k.face = true,"play",100,Spells.MANA,0,1
		if wake then M.equip(k,Spells.stage_wand(id)) end
	end
	if wake then start(s) end
	return s.name
end

return M
