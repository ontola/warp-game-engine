-- Each neighbour has a shared story. Only the conversation itself is local.
-- The reward travels with the party, even if the courier leaves the game.
local Stories = require("content/errands")
local Gear = require("lib/heirlooms")
local T = require("content/tiles")
local Keepers = require("lib/keepers")
local Stores = require("lib/stores")
local Body = require("lib/body")
local World = require("lib/world")
local Travel = require("lib/travel")
local Puppets = require("lib/neighbours")
local Lights = require("lib/light-friends")
local FX = require("lib/paper-fx")
local Mods = require("lib/mod-content")
local Visitors = require("lib/mod-errands")
local v = vector.create
local abs,min,floor = math.abs,math.min,math.floor

local M = { people={} }
local stone = {[T.STONE]=Stories[1][1].target}
local roosts = {{-4.25,4},{.5,5.9},{8.25,3.8}}
local house, visited, caught, checkAt

function M.init(x0,y0,clock)
	table.clear(M.people)
	Gear.reset()
	Puppets.init(clock)
	Lights.init(clock)
	house,visited,caught,checkAt=false,false,{},0
	for i,story in Stories do
		local s = if story.site then World.places[story.site] else nil
		local x = if i==1 then x0-2.45 elseif i==2 then s.x+2.55 else s.x+3.75
		local y = if s then s.y else y0+1
		M.people[i]={i=i,story=story,site=s,gear=Gear[story.item],x=x,y=y,homeX=x,homeY=y,
			face=1,active=false,visible=false}
	end
end

function M.built(k,id)
	if (id=="room" or id=="workshop") and Stores.near(k) then house=true end
end

local function lightsCaught()
	local total=0
	for _ in caught do total+=1 end
	return total
end

local function progress(n,k)
	if n.i==1 then
		if n.gear.rank==0 then
			-- The job is turned in at home. Show what will be available
			-- there even when reading the journal out in the field.
			return min(stone[T.STONE],(k.inv[T.STONE] or 0)+(Stores.stock[T.STONE] or 0))
		end
		return if house then 1 else 0
	elseif n.i==2 then
		local dest=M.people[n.story[n.gear.rank+1].to]
		return if M.nearby(dest,k) then 1 else 0
	elseif n.gear.rank==0 then
		return lightsCaught()
	end
	return if visited then 1 else 0
end

local function close(k)
	k.talking,k.receipt,k.offer=nil,nil,nil
	if k.mode=="talk" then k.mode="play" end
end

function M.mods(catalog,x0,y0)
	local previous={}
	for _,k in Keepers.list() do
		if k.talking and k.talking.mod then close(k) end
	end
	for i=#M.people,#Stories+1,-1 do
		local n=table.remove(M.people)
		previous[n.story.key]=n
		Puppets.hide(n.i)
	end
	for _,story in catalog.npcs do
		table.insert(M.people,Visitors.new(story,x0,y0,previous[story.key]))
	end
	checkAt=0
end

function M.nearby(n,k)
	return n.visible and abs(k.body.x-n.x)<2.45 and abs(k.body.y-n.y)<1.65
end

-- A letter takes precedence at the destination. The recipient returns to
-- their own story on the next page, with the original quest still intact.
local function current(n)
	local pip=M.people[2]
	if pip.active and pip.story[pip.gear.rank+1].to==n.i then return pip end
	return n
end

local function page(n)
	if n.mod then return Visitors.page(n) end
	return n.gear.rank*2+(if n.active then 1 else 0)+n.i*10
end

function M.open(k)
	for _,n in M.people do
		if not M.nearby(n,k) then continue end
		Travel.reset(k)
		k.talking,k.mode,k.offer,k.receipt=n,"talk",page(current(n)),nil
		k.face=if n.x>k.body.x then 1 else -1
		k.draw,k.roll,k.swing,k.recall,k.toast_t=0,0,0,0,0
		sound.play("hello",{at=v(n.x,n.y+1,0),pitch=n.story.pitch})
		return true
	end
	return false
end

local function announce(message)
	for _,k in Keepers.list() do Keepers.toast(k,message) end
end

local function award(k,item)
	local at=v(k.body.x,k.body.y+1.84,.8)
	FX.scatter(at,"gold",8,3.8,.12,v(0,1,0))
	players.rumble(k.id,.3,.13)
	sound.play("heirloom",{at=at,pitch=.93+.065*item.rank})
	announce(item.label.."   "..string.rep("I",item.rank).."   /   "..item.effects[item.rank])
end

function M.respond(k,seat)
	local speaker=k.talking
	if not speaker or not M.nearby(speaker,k) or seat.pressed.east then close(k) return end
	local n=current(speaker)
	-- A second seat confirming the old card must not accept the next job,
	-- pay twice or use the same press on a different neighbour's errand.
	if k.receipt or k.offer~=page(n) then
		if not k.receipt or seat.pressed.south then k.receipt,k.offer=nil,page(n) end
		return
	end
	if not seat.pressed.south then return end
	if n.mod then Visitors.respond(k,announce) return end
	local item=n.gear
	local quest=n.story[item.rank+1]
	if not quest then return end
	if not n.active then
		n.active=true
		k.offer=page(n)
		sound.play("postmark",{at=v(n.x,n.y,0)})
		announce(quest.title.."   /   "..quest.goal)
		return
	end
	if (quest.to or n.i)~=speaker.i or progress(n,k)<(quest.target or 1) then return end
	if n.i==1 and item.rank==0 and not Stores.pay(k,stone) then return end
	item.rank+=1
	n.active=false
	k.receipt={story=n.story,quest=quest,rank=item.rank}
	award(k,item)
end

local function direction(k,n)
	local dx=n.x-k.body.x
	local place=n.story.place
	if abs(dx)<3 then return place end
	return place.."   "..math.ceil(abs(dx)).." m "..(if dx<0 then "west" else "east")
end

local function card(k,n,speaker)
	local item,story=n.gear,n.story
	local quest=story[item.rank+1]
	local actor=(speaker or n).story
	local rank=min(3,item.rank+1)
	local c={name=actor.name,face=actor.face,item=story.item,label=item.label,owned=item.rank,
		rank=rank,effect=item.effects[rank],note=direction(k,n),done=false,ready=false}
	if not quest then
		c.done=item.rank==3
		c.stamp=if c.done then "Mastered" else "Training"
		c.title=item.label
		c.quote=if c.done then "Look at that shine. You've earned it!" else "Keep using it. There's one more trick."
		c.goal=if c.done then "Fully upgraded" else item.goal
		c.target,c.count=item.target,floor(item.xp)
		c.note=if c.done then "Equipped by everyone" else "Everyone contributes"
		return c
	end
	c.title,c.target,c.goal=quest.title,quest.target or 1,quest.goal
	c.count=progress(n,k)
	c.ready=n.active and c.count>=c.target
	c.stamp=if not n.active then "Rumour" elseif c.ready then "Ready" else "Active"
	if not n.active then
		c.action,c.quote="Accept",quest.offer
		if not speaker then c.goal,c.target="Talk to "..story.name,1 end
	elseif quest.to then
		c.note=direction(k,M.people[quest.to])
		c.quote=if speaker==n then quest.tip else quest.arrival
		if speaker==M.people[quest.to] then c.action="Deliver" end
	elseif c.ready then
		c.action="Hand in"
		c.quote=if n.i==1 and rank==1 then "Three stone will hold this stove together." else "You did it! I've got something for you."
	else
		c.quote=quest.tip
		if n.i==3 and item.rank==1 then c.note="Down the Mooncap well" end
	end
	if c.ready and not speaker and not quest.to then c.goal="Return to "..story.name end
	return c
end

function M.dialogue(k)
	local speaker,r=k.talking,k.receipt
	if speaker.mod then return Visitors.dialogue(k) end
	if not r then return card(k,current(speaker),speaker) end
	local item=Gear[r.story.item]
	return {name=speaker.story.name,face=speaker.story.face,quote=r.quest.thanks,
		title=r.quest.title,goal="Equipped by everyone",action="Next",label=item.label,
		item=r.story.item,rank=r.rank,owned=r.rank,effect=item.effects[r.rank],
		done=true,count=1,target=1,ready=false}
end

function M.journal(k)
	if k.bookPage and k.bookPage>=2 then return Visitors.journal(M.people,k) end
	local rows={}
	for i=1,#Stories do rows[i]=card(k,M.people[i]) end
	return rows
end

function M.marker(n,k)
	if n.mod then return Visitors.marker(n,k) end
	local job=current(n)
	if job~=n then return "mail" end
	local q=n.story[n.gear.rank+1]
	if not q then return nil end
	if not n.active then return "!" end
	if not q.to and progress(n,k)>=(q.target or 1) then return "?" end
	return "..."
end

local function fireflies(kids,t)
	local lumi=M.people[3]
	local s=lumi.site
	for i,p in roosts do
		if caught[i] or not lumi.active or lumi.gear.rank~=0 then Lights.fly(i,nil) continue end
		local x,y=s.x+p[1]+.23*math.sin(1.7*t+i),s.y+p[2]+.16*math.cos(3*t+i)
		for _,k in kids do
			local b=k.body
			if k.alive and (b.x-x)^2+(b.y+1-y)^2<1.17^2 then
				caught[i]=true
				local count=progress(lumi,k)
				sound.play("pickup",{at=v(x,y,0),pitch=.79+count*.18})
				FX.scatter(v(x,y,.8),"gold",6,2.4,.15,v(0,1,0))
				announce(if count==3 then "All three lights! Return to Lumi" else "Little Lights   "..count.." / 3")
				break
			end
		end
		Lights.fly(i,if caught[i] then nil else x,y,t)
	end
end

-- Find the nearest surviving patch of ground after the players mine or
-- build around a neighbour. Always search from the original front step.
local function settle(n)
	for _,dx in {0,-1,1,-2,2,-3,3} do
		local x=n.homeX+dx
		local _,y=cells.ray(x,n.homeY+.25,x,n.homeY-4,Body.SOLID+Body.PLATFORM)
		if y then
			y+=.0625
			if not Body.hits(x-.32,y+.01,x+.32,y+1.9,false) then
				n.x,n.y=x,y
				return
			end
		end
	end
	local y=cells.top(n.homeX)
	if y then n.x,n.y=n.homeX,y end
end

function M.tick(report)
	local t,kids=game.time(),Keepers.list()
	local summary={completed=0}
	local lamps={}
	local status={files=Mods.catalog.files,errors=Mods.catalog.errors,npcs={},items={},bonus=Mods.bonus,
		biomes=World.modBiomes(),cuts=Mods.cuts}
	for _,item in Mods.items do status.items[item.key]=item.rank end
	report.mods=status
	for _,item in Mods.awards do
		announce(item.name.."  "..string.rep("I",item.rank).."   /   "..item.effects[item.rank])
		sound.play("heirloom",{pitch=.93+.065*item.rank})
	end
	table.clear(Mods.awards)
	for _,n in M.people do
		n.visible=not n.site or n.site.generated==true
		if n.visible then
			if t>=checkAt then settle(n) end
			local distance,excited=24,false
			n.poseX=n.x
			for _,k in kids do
				local dx=k.body.x-n.x
				if k.talking==n then
					-- Step aside for the close-up if someone walked right
					-- through us. Keep the talk trigger at the front step.
					excited=true
					n.face=-k.face
					if abs(dx)<1.55 then
						local x=k.body.x+1.55*k.face
						if not Body.hits(x-.3,n.y+.01,x+.3,n.y+1.9,false)
							and Body.hits(x-.3,n.y-.15,x+.3,n.y-.01,false) then n.poseX=x end
					end
					break
				elseif k.alive and abs(dx)<distance and abs(dx)>.15 then
					distance=abs(dx)
					n.face=if dx>0 then 1 else -1
				end
			end
			Puppets.show(n.i,n.poseX,n.y,n.face,t,excited)
		else Puppets.hide(n.i) end
		if n.mod then
			Visitors.tick(n,status,announce)
			continue
		end
		local item=n.gear
		if item.master then award(item.master,item) item.master=nil end
		local result={rank=item.rank,xp=floor(item.xp),active=n.active,x=n.x,y=n.y}
		summary[n.story.item]=result
		summary.completed+=min(2,item.rank)
	end
	if t>=checkAt then checkAt=t+.25 end
	fireflies(kids,t)
	local vault=World.places[8]
	for _,k in kids do
		if k.talking and (not k.alive or k.mode~="talk" or not M.nearby(k.talking,k)) then close(k) end
		if Gear.lantern.rank>0 and k.alive then
			if k.wslot then
				lamps[k.wslot]=true
				Lights.lamp(k.wslot,k.body.x-.43*k.face,k.body.y+.52,k.face,Gear.lantern.rank,t)
			end
			if Gear.lantern.rank==1 and M.people[3].active and not visited and vault.found and
				abs(k.body.x-vault.x)<16 and abs(k.body.y-vault.y)<11 then
				visited=true
				announce("Clockwork Vault lit! Return to Lumi")
				sound.play("postmark",{})
			end
		end
	end
	for slot=1,4 do if not lamps[slot] then Lights.lamp(slot,nil) end end
	summary.lantern.lights=lightsCaught()
	summary.lantern.vault=visited
	summary.mitt.house=house
	report.quests=summary
end

function M.lights(list)
	local rank=Gear.lantern.rank
	if rank==0 then return end
	for _,k in Keepers.list() do
		if k.alive then
			table.insert(list,{pos=v(k.body.x-.43*k.face,k.body.y+.6,.85),color="#ffcf77",
				intensity=22+14*rank,range=3.5+rank})
		end
	end
end
return M
