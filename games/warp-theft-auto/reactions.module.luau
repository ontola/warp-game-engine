-- One clock and one shuffled voice bag for the entire local round.
-- A resident starts moving immediately, then gets a beat to react aloud.
local reactions={}
local v=vector.create

local function nextDraw(s,limit)
	s.random=s.random*48271%2147483647
	return 1+(s.random%limit)
end

local function voice(s)
	if #s.bag==0 then
		for i=1,12 do
			local name="panic_cry."..i
			if sound.recorded(name) then table.insert(s.bag,name) end
		end
		if #s.bag==0 then return end
		for i=#s.bag,2,-1 do
			local j=nextDraw(s,i)
			s.bag[i],s.bag[j]=s.bag[j],s.bag[i]
		end
		if s.bag[#s.bag]==s.last then
			s.bag[1],s.bag[#s.bag]=s.bag[#s.bag],s.bag[1]
		end
	end
	s.last=table.remove(s.bag)
	return s.last
end

function reactions.hear(pop,feet,person)
	local now=pop.elapsed
	local s=pop.reactions
	if not s then
		s={groups={},queue={},bag={},random=1+(pop.seed or 0)%2147483646,next=0}
		pop.reactions=s
	end
	if #s.queue>=5 or (person and now<(person.voiceUntil or 0)) then return end
	local group
	for i=#s.groups,1,-1 do
		local item=s.groups[i]
		if now>=item.untilTime then table.remove(s.groups,i)
		elseif vector.magnitude(feet-item.pos)<34 then group=item end
	end
	if not group then
		if #s.groups>=4 then return end
		group={untilTime=now+1.85,pos=feet,count=0}
		table.insert(s.groups,group)
	end
	if group.count>=2 then return end
	local delay=.20+.002*nextDraw(s,115)+.48*group.count
	if group.count==1 and vector.magnitude(feet-group.pos)<1 then return end
	group.count+=1
	if person then person.voiceUntil=now+5 end
	table.insert(s.queue,{at=now+delay,expires=now+delay+.43,person=person,pos=feet})
end

function reactions.tick(pop,ears)
	local s=pop.reactions
	if not s or #s.queue==0 then return end
	local now,best=pop.elapsed,nil
	for i=#s.queue,1,-1 do
		local item=s.queue[i]
		local p=item.person
		if now>item.expires or (p and (p.dead or p.impact or p.shotUntil or p.active==false)) then
			table.remove(s.queue,i)
		elseif now>=item.at then
			-- A distant group must never consume the local speaker's turn.
			local feet=if p then p.pos else item.pos
			local nearby=false
			for _,ear in ears do
				if vector.magnitude(feet-ear)<=68 then nearby=true; break end
			end
			if not nearby then table.remove(s.queue,i)
			elseif not best or item.at<best.at then best=item end
		end
	end
	if not best or now<s.next then return end
	table.remove(s.queue,table.find(s.queue,best))
	local feet=if best.person then best.person.pos else best.pos
	local name=voice(s)
	if name then
		sound.play(name,{at=feet+v(0,1.55,0),db=-5})
		s.next=now+.26+.002*nextDraw(s,61)
	end
end

return reactions
