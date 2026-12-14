-- Visitors use the same puppetry, conversation and party controls as the
-- three residents. Their job chains and progress are keyed by registered id.
local Mods = require("lib/mod-content")
local World = require("lib/world")
local Frontier = require("lib/frontier")
local Keepers = require("lib/keepers")
local Stores = require("lib/stores")
local M = {}
local steps = {fox=10.5, frog=-8.5, rabbit=15.5}

local function sameGoal(a,b)
	return a and b and a.key==b.key and a.kind==b.kind and a.site==b.site and
		a.biome==b.biome and a.boss==b.boss and a.material==b.material
end

function M.new(story,x0,y0,old)
	local s=World.places[story.site]
	local x=if s then s.x-2.5 else x0+steps[story.face]
	local y=if s then s.y else y0+1
	story.place=if s then s.name else "Hearth"
	story.pitch=({fox=1.18,frog=.87,rabbit=1.32})[story.face]
	local n={mod=true,i=story.actor,story=story,site=s,x=x,y=y,homeX=x,homeY=y,
		face=1,visible=false,done=if old then old.done else {},active=false}
	for _,q in story.quests do
		if q.kind=="visit" then q.goal="Visit "..World.places[q.site].name end
		if not n.quest and not n.done[q.key] then n.quest=q end
	end
	if old and old.active and sameGoal(old.quest,n.quest) then
		n.active,n.visited,n.start=true,old.visited,old.start
	end
	return n
end

local function progress(n,k)
	local q=n.quest
	if q.kind=="bring" then
		local have=k.inv[q.material] or 0
		if n.story.site==0 and (Stores.near(k) or math.abs(n.x-k.body.x)>=2.45) then
			have+=Stores.stock[q.material] or 0
		end
		return math.min(q.target,have)
	elseif q.kind=="mine" then
		return if n.active then math.min(q.target,Mods.cuts-n.start) else 0
	elseif q.kind=="defeat" then
		return if Frontier.defeated(q.boss) then 1 else 0
	end
	return if n.visited then 1 else 0
end

function M.page(n)
	if not n.quest then return n.story.key.."/done" end
	return n.quest.key.."/"..tostring(n.active).."/"..Mods.items[n.quest.reward].rank
end

function M.marker(n,k)
	if not n.quest then return nil end
	if not n.active then return "!" end
	return if progress(n,k)>=n.quest.target then "?" else "..."
end

local function directions(x,place,k)
	local dx=x-k.body.x
	if math.abs(dx)<3 then return place end
	return place.."   "..math.ceil(math.abs(dx)).." m "..(if dx<0 then "west" else "east")
end

local function reward(c,q,rank)
	local item=Mods.items[q.reward]
	c.item,c.label,c.owned,c.maxRank=q.reward,item.name,item.rank,#item.effects
	c.rank=math.clamp(rank or item.rank+1,1,#item.effects)
	c.effect=item.effects[c.rank]
end

local function card(n,k,q)
	local d=n.story
	local c={name=d.name,face=d.face,note=directions(n.x,d.place,k),count=0,target=1}
	if not q then
		c.title,c.quote,c.goal,c.done,c.stamp=d.name,d.greeting,d.place,true,"Friend"
		return c
	end
	c.title,c.quote,c.goal=q.title,q.offer,q.goal
	reward(c,q)
	if n.done[q.key] then
		reward(c,q,Mods.items[q.reward].rank)
		c.done,c.goal,c.stamp,c.quote=true,"Completed","Done",q.thanks
		c.note,c.count="Equipped by everyone",1
	elseif not n.active then
		c.stamp,c.action="Rumour","Accept"
	else
		c.count,c.target=progress(n,k),q.target
		c.ready=c.count>=c.target
		c.stamp=if c.ready then "Ready" else "Active"
		if c.ready then c.action,c.goal="Hand in","Return to "..d.name
		elseif q.biome then
			local b=World.modBiomes()[q.biome]
			c.note=if b then directions(b.x,b.name,k) else "Available in a new round"
			c.quote=c.note
		elseif q.site then
			local s=World.places[q.site]
			c.note=directions(s.x,s.name,k)
			c.quote=if q.boss then "Ring the bell on the right in "..s.name.."." else c.note
		end
	end
	return c
end

function M.dialogue(k)
	local n=k.talking
	if not k.receipt then return card(n,k,n.quest) end
	local c=card(n,k,k.receipt.quest)
	reward(c,k.receipt.quest,k.receipt.rank)
	c.goal,c.action="Equipped by everyone","Next"
	return c
end

local function notice(entry,k)
	local c={target=1,count=0}
	if entry.boss then
		local b=entry.boss
		local s=World.places[b.site]
		c.face,c.name,c.title="challenge","Challenge",b.name
		c.done=Frontier.defeated(b.key)
		c.stamp=if c.done then "Cleared" else "Boss"
		c.goal=if c.done then "Challenge complete" else "Ring the right bell in "..s.name
		for _,prior in s.challenges do
			if prior==b or c.done then break end
			if not Frontier.defeated(prior.key) then
				c.stamp,c.goal="Later","Defeat "..prior.name.." first"
				break
			end
		end
		c.note=directions(s.x,s.name,k)
		if b.reward then reward(c,b,if c.done then Mods.items[b.reward].rank else nil) end
	elseif entry.recipe then
		local item=entry.recipe
		c.face,c.name,c.title="recipe","Make",item.name
		c.done=item.rank==#item.ranks
		c.stamp=if c.done then "Equipped" else "Recipe"
		local cost={}
		for id,n in item.cost do table.insert(cost,n.." "..Keepers.item_name(id)) end
		table.sort(cost)
		c.goal=if c.done then "Equipped by everyone" else "Make with "..table.concat(cost," + ")
		c.note=if item.workbench then "Y   Make near a Workshop" else "Y   Open the Make book"
		reward(c,{reward=item.key})
	else
		local b=entry.biome
		local region=World.modBiomes()[b.key]
		c.face,c.picture,c.name,c.title="region",b.top,"Explore",b.name
		c.stamp,c.goal="Biome","Find this stretch of the surface"
		c.note=if region then directions(region.x,region.name,k) else "Available in a new round"
	end
	return c
end

function M.journal(people,k)
	local rows={}
	local start=(k.bookPage-2)*3+1
	for i=start,math.min(start+2,#Mods.notices) do
		local entry=Mods.notices[i]
		if entry.npc then
			for _,n in people do
				if n.story==entry.npc then
					table.insert(rows,card(n,k,n.quest or n.story.quests[#n.story.quests]))
					break
				end
			end
		else table.insert(rows,notice(entry,k)) end
	end
	return rows
end

function M.respond(k,announce)
	local n=k.talking
	local q=n.quest
	if not q then return end
	if not n.active then
		n.active,n.start=true,Mods.cuts
		k.offer=M.page(n)
		sound.play("postmark",{at=vector.create(n.x,n.y,0)})
		announce(q.title.."   /   "..q.goal)
		return
	end
	if progress(n,k)<q.target then return end
	if q.material and not Stores.pay(k,{[q.material]=q.target}) then return end
	n.done[q.key]=true
	n.active,n.visited,n.quest=false,nil,nil
	for _,nextJob in n.story.quests do
		if not n.done[nextJob.key] then n.quest=nextJob break end
	end
	Mods.grant(q.reward)
	k.receipt={quest=q,rank=Mods.items[q.reward].rank}
	players.rumble(k.id,.3,.13)
end

function M.tick(n,report,announce)
	local q=n.quest
	if n.active and not n.visited and (q.kind=="visit" or q.kind=="explore") then
		for _,k in Keepers.list() do
			if not k.alive then continue end
			local here=if q.biome then World.biome(k.body.x).key==q.biome else Frontier.near(k)==World.places[q.site]
			if here then
				n.visited=true
				announce(q.title.."   /   Return to "..n.story.name)
				sound.play("postmark",{})
				break
			end
		end
	end
	report.npcs[n.story.key]={x=n.x,y=n.y,active=n.active,quest=q and q.key,done=n.done}
end

return M
