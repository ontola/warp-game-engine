-- Hat powers are driven by completed actions. Only the original cast
-- pays mana and trains the lantern. Echoes cannot feed the next echo.
local Outfits = require("lib/outfits")
local Mobs = require("lib/mobs")
local FX = require("lib/paper-fx")
local Spells = require("lib/spells")
local Magic = require("lib/stage-magic")
local v = vector.create
local min,max,abs = math.min,math.max,math.abs
local M = {}

local function tier(k,family)
	local hat = Outfits.list[k.hat]
	return if hat and hat.family==family then hat.tier else 0
end

function M.pin(k,id)
	local pin = Outfits.list[k.pin]
	return pin and pin.id==id
end

local function at(k)
	return v(k.body.x,k.body.y+.9,.83)
end

-- Pulses share the caster's space, even with separate couch cameras.
local function share(k,party,field,points,limit)
	local changed = false
	for _,friend in party do
		if not friend.alive or friend[field]>=limit then continue end
		local dx,dy = friend.body.x-k.body.x,friend.body.y-k.body.y
		if dx*dx+dy*dy>36 then continue end
		friend[field] = min(limit,friend[field]+points)
		FX.scatter(at(friend),if field=="hp" then "foliage" else "aqua",6,3,.18,v(0,1,0))
		changed = true
	end
	return changed
end

function M.guard(k)
	if not M.pin(k,"shell") or k.wardrobe.nextGuard>game.time() then return false end
	k.wardrobe.nextGuard = game.time()+8
	k.invuln,k.pinMeter = .7,0
	k.pinUses += 1
	FX.scatter(at(k),"aqua",12,5,.3)
	sound.play("fasten",{at=at(k),pitch=.69})
	players.rumble(k.id,.3,.09)
	return true
end

function M.tick(k,party,dt,hp)
	local b = k.body
	if k.chainTime>0 then
		k.chainTime -= dt
		if k.chainTime<=0 then k.combo=0 end
	end
	if b.grounded then k.sprung=false end
	if k.pin==0 then return end
	local id = Outfits.list[k.pin].id
	if id=="bud" then
		if not b.grounded or abs(b.vx)>.15 or k.mode~="play" or k.roll>0 then
			k.rootTime = 0
		else
			k.rootTime += dt
			if k.rootTime>=1 then
				k.rootTime -= 1
				if share(k,party,"hp",4,hp) then
					k.pinUses += 1
					sound.play("bloom",{at=at(k),db=-4})
				end
			end
		end
		k.pinMeter = k.rootTime
	elseif id=="shell" then k.pinMeter = math.clamp(1-(k.wardrobe.nextGuard-game.time())/8,0,1)
	elseif id=="spring" then k.pinMeter = if k.sprung then 0 else 1
	elseif id=="spool" then k.pinMeter = max(0,1-k.roll_cd/.5)
	elseif id=="comet" then k.pinMeter = math.clamp(-b.vy/30,0,1)
	elseif id=="clock" then k.pinMeter = k.mana/Spells.MANA end
end

function M.spring(k)
	k.sprung,k.pinMeter = true,0
	k.pinUses += 1
	FX.scatter(at(k)-v(0,.8,0),"gold",9,4,.2,v(0,-1,0))
	players.rumble(k.id,.18,.06)
end

local function pulse(k,r,dmg,ink)
	local p = at(k)
	FX.wave(p,r,ink)
	return Mobs.hit_box(p.x-r,p.y-r*.59,p.x+r,p.y+r*.59,dmg,k.face)
end

function M.land(k,fall)
	if fall<12 or not M.pin(k,"comet") then return end
	k.pinUses += 1
	pulse(k,fall*.15,math.floor(fall*2),"ember")
	FX.scatter(at(k),"gold",8,5,.24,v(0,1,0))
	sound.play("roar",{at=at(k),pitch=.78})
	players.rumble(k.id,.46,.12)
end

function M.roll(k)
	if tier(k,"lion")>=2 then k.combo,k.chainTime = 2,1.3 end
	if M.pin(k,"spool") then
		k.roll_cd,k.pinMeter = .5,0
		k.pinUses += 1
		pulse(k,2.1,12,"aqua")
	end
end

function M.swing(k,party,hp)
	local rank = tier(k,"lion")
	if rank==0 then return end
	k.combo += 1
	k.chainTime = 1.3
	if k.combo<3 then
		FX.scatter(at(k),"gold",k.combo+1,2,.14,v(k.face,1,0))
		return
	end
	k.combo,k.chainTime = 0,0
	k.bursts += 1
	local hits = pulse(k,2.2+rank*.95,({16,26,42})[rank],"ember")
	sound.play("roar",{at=at(k),pitch=1.16-.09*rank})
	players.rumble(k.id,.48,.12)
	if hits==0 then return end
	if rank==3 then share(k,party,"hp",8,hp)
	elseif rank==2 then share(k,{k},"hp",5,hp) end
end

local function echo(k,stage,angle)
	local c,s = math.cos(angle),math.sin(angle)
	local x,y = k.aim[1],k.aim[2]
	Magic.cast(stage,k,k.body.x+.57*x,k.body.y+1.1+.57*y,c*x-s*y,s*x+c*y)
end

function M.cast(k,party,spent)
	local rank = tier(k,"prism")
	if rank==0 or spent<=0 then return end
	local charge = k.weave*24+spent
	if charge<24-.00001 then k.weave=charge/24 return end
	k.weave = max(0,(charge-24)/24)
	k.bursts += 1
	if rank==3 then
		echo(k,8,-.13)
		echo(k,8,.13)
		share(k,party,"mana",10,Spells.MANA)
	else
		echo(k,8,0)
		if rank==2 then k.mana=min(Spells.MANA,k.mana+6) end
	end
	if rank>=2 then echo(k,4,0) end
	sound.play("prism",{at=at(k)})
	players.rumble(k.id,.22,.07)
end

function M.glide(k)
	return tier(k,"swift")>0
end

-- Return true if the arrow folds back into the quiver.
function M.release(k,canLift)
	local rank = tier(k,"swift")
	if rank==0 or k.draw<1 then return false end
	k.bursts += 1
	if rank~=2 then echo(k,2,0) end
	if rank>=2 then echo(k,2,-.085) echo(k,2,.085) end
	if rank==3 and canLift and not k.body.grounded then
		k.body.vy = max(10,k.body.vy)
		k.jumped = false
		FX.scatter(at(k),"aqua",9,5,.21,v(0,-1,0))
	end
	sound.play("updraft",{at=at(k)})
	players.rumble(k.id,.24,.08)
	return rank==3
end

return M
