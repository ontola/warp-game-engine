-- One fire, one supply of building materials and one night for the party.
-- A depleted Hearth costs the dawn reward, never the party's buildings.
local T = require("content/tiles")
local Keepers = require("lib/keepers")
local Errands = require("lib/errands")
local Stores = require("lib/stores")
local Raids = require("lib/raids")
local Wards = require("lib/wards")
local Props = require("lib/hearth-props")
local FX = require("lib/paper-fx")
local Body = require("lib/body")
local v = vector.create
local M = {}
local home, hp, day, defended, night, dusk, loss, damaged
local delivered, repairs, rescues
local PATCH = {[T.LOG]=2}
local CHANNEL = 2

local function announce(message)
	for _,k in Keepers.list() do Keepers.toast(k,message) end
end

function M.init(x0,y0,clock)
	home = v(x0+3.5,y0+1,0)
	hp,day,defended,night,dusk,loss,damaged = 100,1,0,false,false,false,0
	delivered,repairs,rescues = 0,0,0
	Stores.reset(x0,y0)
	Raids.reset(x0,y0)
	Wards.init(clock)
	Props.init(x0,y0,clock)
end

function M.can_build(id)
	return id~="ward" or Wards.count()<Wards.LIMIT
end

function M.built(k,id,x,y)
	Errands.built(k,id)
	if id=="ward" then Wards.built(x,y) else Props.built(id,x,y) end
	if not Stores.near(k) then return end
	local label = if id=="ward" then "Ward post" elseif id=="workshop" then "Workshop" elseif id=="room" then "Room" else nil
	if label then
		for _,other in Keepers.list() do
			if other~=k then Keepers.toast(other,k.name .. " built a " .. label) end
		end
	end
end

local function hit(amount)
	if hp<=0 then return end
	hp = math.max(0,hp-amount)
	damaged = 1.2
	FX.scatter(home+v(0,1,.65),"ember",8,3,.13)
	sound.play("crack",{at=home,pitch=.72})
	if hp==0 then
		loss = true
		announce("Fire out!  Rekindle it with 2 wood")
		sound.play("down",{})
	end
end

local function clockwork(hour,nowNight)
	if nowNight~=night then
		night,dusk = nowNight,false
		if night then
			sound.play("homecoming",{pitch=.74})
			announce("Nightfall!  Defend the Hearth")
		else
			day+=1
			if not loss then
				defended+=1
				Stores.stock[T.IRONBLOOM]=(Stores.stock[T.IRONBLOOM] or 0)+4
				announce("Dawn!  +4 Ironbloom in the store")
			else
				announce("Dawn   The fire burns again")
			end
			sound.play("homecoming",{pitch=1.38})
			hp,loss = math.max(hp,50),false
		end
	end
	if not night and not dusk and hour>=17.5 then
		dusk = true
		sound.play("homecoming",{})
		announce("Supper bell!  Return before dark")
	end
end

local function fallen(k)
	for _,other in Keepers.list() do
		if other.alive then continue end
		local dx,dy = k.body.x-other.body.x,k.body.y-other.body.y
		if dx*dx+dy*dy<2.6^2 then return other end
	end
	return nil
end

local function help_up(k,other)
	other.alive,other.hp,other.down_t,other.invuln = true,50,0,2
	other.mode,other.roll,other.hurt_t = "play",0,0
	other.body.vx,other.body.vy = 0,0
	other.recall = 0
	if other.human then humans.set(other.human,{pos=v(other.body.x,other.body.y,0),pose="walk"}) end
	rescues+=1
	Keepers.toast(other,"Helped up by " .. k.name)
	Keepers.toast(k,"Back on your feet!")
	FX.scatter(v(other.body.x,other.body.y+1,.65),"gold",9,2.4,.15)
	sound.play("pickup",{at=v(other.body.x,other.body.y,0)})
end

local function recall(k,dt)
	local b = k.body
	k.recall=math.min(1,k.recall+dt/CHANNEL)
	if k.recall<1 then return end
	-- Try the player's spot, then the open floor above the roof if someone
	-- has been filling the house with sand or digging out the foundation.
	local x = home.x+(k.wslot-2.5)*1.1
	local y = home.y
	for i=0,12 do
		if not Body.hits(x-.35,y+i,x+.35,y+i+1.8,false)
			and Body.hits(x-.35,y+i-.15,x+.35,y+i,false) then
			FX.scatter(v(b.x,b.y+1,.62),"gold",9,3,.14)
			b.x,b.y,b.vx,b.vy=x,y+i,0,0
			k.roll,k.jumped,k.recall,k.invuln=0,false,0,1
			k.cam=v(x,y+i+1.7,0)
			k.stageZoom,k.step_distance=0,0
			Keepers.toast(k,"Home again")
			FX.scatter(k.cam,"gold",10,3,.16)
			sound.play("pickup",{at=k.cam,pitch=.9})
			return
		end
	end
	k.recall=0
	Keepers.toast(k,"The landing is blocked")
end

local function in_yard(k)
	local dx,dy=k.body.x-home.x,k.body.y-home.y
	return dx*dx+dy*dy<=9.5^2
end

-- Run before Keepers.tick consumes menu input. The same press must never
-- both confirm a recipe and spend stock on a repair.
function M.interact(k,seat,dt)
	k.helping=nil
	if not k.alive or k.mode~="play" or seat.held.right then k.recall=0 return end
	local atHome = in_yard(k)
	if (not atHome or (k.recall or 0)>0) and (night or dusk) and seat.held.left and not seat.held.right_trigger then
		recall(k,dt)
	else
		k.recall=0
	end
	local down=fallen(k)
	if down then
		k.helping=down.name
		if seat.pressed.up then help_up(k,down) return true end
	end
	if seat.pressed.up and Errands.open(k) then return true end
	if not atHome then return end
	if seat.pressed.up then
		local n=Stores.deposit(k)
		if n>0 then
			delivered+=n
			announce(k.name .. " stocked " .. n .. " materials")
			sound.play("pickup",{at=home})
		else
			Keepers.toast(k,"Bring back wood, stone or ore")
		end
	elseif seat.pressed.down and hp<100 then
		if not Stores.has(k,PATCH) then
			Keepers.toast(k,"Need 2 wood to repair")
			return
		end
		Stores.pay(k,PATCH)
		hp=math.min(100,hp+25)
		repairs+=1
		Keepers.toast(k,"Hearth repaired")
		sound.play("click",{at=home})
		FX.scatter(home+v(0,1,.60),"gold",6,2,.15)
	end
end

function M.begin(hour,nowNight,dt)
	clockwork(hour,nowNight)
	damaged=math.max(0,damaged-dt)
end

function M.tick(dt,report)
	Wards.tick(dt,night)
	Raids.tick(dt,night,day,Keepers.list(),hit,Wards.covers)
	-- A roofed Room gives an injured teammate a reason to retreat.
	-- Healing runs on whole seconds and stops when the player leaves or
	-- takes damage. The frame rate cannot change the amount healed.
	for _,k in Keepers.list() do
		if hp>0 and k.alive and k.hp<100 and k.invuln<=0 and Props.sheltered(k.body.x,k.body.y) then
			k.rest=(k.rest or 0)+dt
			if k.rest>=1 then
				k.rest-=1
				k.hp=math.min(100,k.hp+5)
				FX.scatter(v(k.body.x,k.body.y+1.5,.65),"gold",3,1.3,.09)
			end
		else
			k.rest=nil
		end
	end
	local stock=Stores.stock
	local wood,stone=stock[T.LOG] or 0,stock[T.STONE] or 0
	Props.tick(dt,night,hp,wood,stone)
	local raid=Raids.status()
	-- The Keepers dance by the fire while nothing threatens it.
	Keepers.dance_at(if night or dusk or hp<=0 or raid.count>0 then nil else home)
	report.home={
		x=home.x,y=home.y,hp=hp,day=day,dusk=dusk,defended=defended,extinguished=loss,
		wood=wood,stone=stone,ironbloom=stock[T.IRONBLOOM] or 0,delivered=delivered,
		repairs=repairs,rescues=rescues,wards=Wards.count(),wave=raid.wave,raiders=raid.count,side=raid.side,
	}
end

function M.view(k,ctx)
	local dx,dy=home.x-k.body.x,home.y-k.body.y
	local atHome=in_yard(k)
	local raid=Raids.status()
	ctx.home={
		near=atHome,day=day,hp=hp,flash=damaged>0,dusk=dusk,loss=loss,
		wood=Stores.stock[T.LOG] or 0,stone=Stores.stock[T.STONE] or 0,raid=raid,
		distance=math.floor(math.sqrt(dx*dx+dy*dy)+.5),west=dx<0,above=math.abs(dy)>math.abs(dx) and dy>0,
	}
	if atHome then ctx.biome="Hearth" end
	if k.helping then
		ctx.prompt="UP   Help " .. k.helping .. " up"
	elseif k.rest then
		ctx.prompt="Resting   +5 health per second"
	elseif atHome and k.mode=="play" then
		for _,n in Errands.people do
			if n.mod and Errands.nearby(n,k) then
				ctx.prompt="UP   Talk to "..n.story.name.."   /   RIGHT + LB   Mods"
				return ctx
			end
		end
		if hp<100 then ctx.prompt="DOWN   Repair with 2 wood"
		elseif night then ctx.prompt="Protect the fire until dawn"
		elseif Errands.nearby(Errands.people[1],k) then ctx.prompt="UP   Talk to Bram   /   RIGHT + RB   Journal"
		elseif dusk then ctx.prompt="Build a Ward post before dark"
		elseif (k.inv[T.LOG] or 0)+(k.inv[T.STONE] or 0)>0 then ctx.prompt="UP   Share supplies"
		elseif delivered==0 and game.time()<18 then ctx.prompt="Gather wood and stone   /   X   Build"
		elseif (Stores.stock[T.STONE] or 0)>=8 and (Stores.stock[T.LOG] or 0)>=12 then ctx.prompt="X   Build a room   /   Y   Make"
		else ctx.prompt="UP   Stock   /   X   Build   /   Y   Make" end
	end
	return ctx
end

return M
