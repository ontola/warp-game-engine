-- The camera work for Collateral Damage's cases, stories and street calls.
-- Every shot follows live actors, so the getaway wagon, the Apache and
-- the officers are where the simulation has them. Nothing is staged.
local director=require("director")
local heist=require("heist")
local models=require("vehicles")
local util=require("kit/util")
local v=vector.create
local up=v(0,1,0)
local ease=director.ease
local shots={}

local function head(state,id,p)
	local actor=state.population.avatars[id]
	local h=actor and humans.head(actor)
	return h or p.pos+v(0,1.62,0)
end

local function hour(state) return director.clock(state.clock and state.clock.hour) end

local function carFrame(car)
	local f=util.forward(car.yaw)
	return car.pos,f,util.right(car.yaw)
end

-- A shot on the officer who takes the case: a slow push-in on Frank's
-- face, turned three quarters, before the view hands back to play.
-- Seconds of clear view from the lens to a face, given how the people on
-- the pavement walk. A passer-by who fills the lens ruins a close-up.
local function openView(state,eye,face,len)
	local ray=util.flat(face-eye)
	local reach=vector.magnitude(ray)
	if reach<.1 then return 0 end
	local dir=ray/reach
	for step=0,6 do
		local t=len*step/6
		for _,c in state.population.street do
			if not c.pos or math.abs(c.pos.y-face.y)>2.5 then continue end
			local pos=c.pos
			if c.pose=="walk" and c.delta and c.walkTime then
				pos+=c.delta*((if c.yaw==c.heading then 1 else -1)*t/c.walkTime)
			end
			local gap=util.flat(pos-eye)
			local along=vector.dot(gap,dir)
			if along>-.4 and along<reach-.3 and vector.magnitude(gap-dir*along)<.6 then return t end
		end
	end
	return len+1
end

local function officerShot(state,len,side)
	local sides={}
	return {len=len,key=1,frame=function(u,_,p)
		local face=head(state,p.id,p)
		local f,r=util.forward(p.walk and p.walk.yaw or p.yaw),util.right(p.walk and p.walk.yaw or p.yaw)
		local k=ease(u)
		-- Choose the lens side once per viewer, on the first frame.
		local lean=sides[p.id]
		if not lean then
			local best=-1
			for _,x in {side or .55,-(side or .55),1.15,-1.15} do
				local open=openView(state,face+f*1.4+r*x,face,len)
				if open>best then best,lean=open,x end
			end
			sides[p.id]=lean
		end
		local eye=face+f*(1.55-.35*k)+r*lean-up*(.06-.04*k)
		eye=director.clear(face,eye,.25)
		return {eye=eye,target=face-up*.05,fov=30-3*k,f_stop=1.8,film=36}
	end}
end

-- A low tracking shot on a car: the lens rides along at bumper height.
local function trackCar(car,len,offset,look,fov,stop)
	return {len=len,frame=function(u)
		local pos,f,r=carFrame(car)
		local k=ease(u)
		local o=util.lerp(offset[1],offset[2],k)
		local eye=pos+f*o.z+r*o.x+up*o.y
		local target=pos+f*look.z+r*look.x+up*look.y
		eye=director.clear(pos+up*1,eye)
		return {eye=eye,target=target,fov=util.lerp(fov[1],fov[2],k),f_stop=stop or 2.2,film=36}
	end}
end

local function viewerCount(state)
	local n=0
	for _,pl in players.list() do if not pl.bot then n+=1 end end
	return n
end

-- Case 01. The robber bursts out of the bank and makes the car, the
-- wagon tears away past the lens, then the radio finds Frank.
function shots.bank(state,job)
	local chase=job.chase
	local car=chase and chase.target and state.fleet.vehicles[chase.target]
	if not car or state.cutscenes==false then return 0 end
	local robbed=heist.open(chase,state.fleet)
	local start,forward,right=carFrame(car)
	local film={}
	if robbed then
		local thief=chase.partner
		-- Across the street, over the roof of the wagon, with the bank sign above the run.
		table.insert(film,{len=1.9,frame=function(u)
			local k=ease(u)
			local eye=start-right*(4.6-.4*k)+forward*(6.2-1.6*k)+up*(2.75-.35*k)
			local target=util.lerp(v(13,2.6,-18.4),thief.pos+up*1.1,.4+.5*k)
			return {eye=eye,target=target,fov=43-5*k,f_stop=5.6,film=36}
		end})
		-- Run with him to the door. The driver waits in focus behind.
		table.insert(film,{len=1.35,drift=.009,frame=function(u)
			local eye=start+forward*(5.2-.8*u)+right*(3.1+.2*u)+up*.95
			return {eye=eye,target=start+right*1.0+up*1.0,fov=42-4*u,f_stop=2.8,film=36}
		end})
	else
		table.insert(film,{len=3.0,frame=function(u)
			local pos,f,r=carFrame(car)
			local k=ease(u)
			local eye=director.clear(pos+up,pos+f*(15-3*k)-r*(5.5-1.2*k)+up*(.45+1.9*k))
			return {eye=eye,target=pos+up*(.9+.3*k)-f*(1.5*k),fov=33-4*k,f_stop=2,film=36}
		end})
	end
	if robbed then
		-- Headlight height on the lane ahead: it launches at us and the cut lands
		-- as it whips by.
		table.insert(film,{len=1.75,drift=.006,frame=function(u)
			local eye=start+forward*12.5-right*2.9+up*.95
			return {eye=eye,target=car.pos+up*.85,fov=30+14*ease(u),f_stop=2.8,film=36}
		end})
	end
	table.insert(film,officerShot(state,2.9,.55))
	local radio=if robbed then 5.0 else 3.0
	return director.play(state,{name="bank",sound="bank_alarm",db=-9,
		card={kicker="CASE 01   /   DOWNTOWN",title="BANK RUN",line="Exchange Avenue   "..hour(state),at=.5,len=2.6},
		lines={{at=radio+.15,len=2.4,who="DISPATCH",text="Glaze, put the donut down. The bank's been hit!"}},
		shots=film})
end

-- Case 02. A crane around the waiting Apache, then a long lens on the
-- accomplices at the docks.
function shots.air(state,job)
	local chase=job.chase
	local car=chase and chase.target and state.fleet.vehicles[chase.target]
	local heli=state.fleet.vehicles[8]
	if heli and (heli.wrecked or heli.owner) then heli=state.fleet.vehicles[9] end
	if not car or not heli then return 0 end
	return director.play(state,{name="air",sound="stinger",db=-8,
		lines={{at=5.45,len=1.6,who="DISPATCH",text="Take the Apache to the docks."}},
		card={kicker="CASE 02   /   EASTERN DOCKS",title="AIR SUPPORT",line="The accomplice is moving the cash   "..hour(state),at=.4,len=3.2},
		shots={
			{len=3.0,frame=function(u)
				local k=ease(u)
				local yaw=heli.yaw+2.3-1.0*k
				local centre=heli.pos+up*1.6
				local eye=centre+util.forward(yaw)*(13-3*k)+up*(.6+3.4*k)
				eye=director.clear(centre,eye)
				return {eye=eye,target=centre+up*(.2*k),fov=38,f_stop=2.8,film=36}
			end},
			{len=2.3,frame=function(u)
				local pos,f,r=carFrame(car)
				local k=ease(u)
				local eye=pos-f*28+r*34+up*(24-3*k)
				return {eye=eye,target=pos+up*.8+f*(2*k),fov=13-2.5*k,f_stop=4,film=36}
			end},
			officerShot(state,1.9,-.55),
		}})
end

-- Case 03. A low orbit around the officer on the pavement.
function shots.beat(state,job)
	return director.play(state,{name="beat",sound="stinger",db=-10,
		card={kicker="CASE 03   /   ON FOOT",title="WALKING THE BEAT",line="Two reported suspects and one parking fine   "..hour(state),at=.35,len=3},
		shots={
			{len=2.7,frame=function(u,_,p)
				local face=head(state,p.id,p)
				local k=ease(u)
				local yaw=(p.walk and p.walk.yaw or p.yaw)+.9-1.2*k
				local eye=p.pos+util.forward(yaw)*(3.4-.5*k)+up*(.55+.25*k)
				eye=director.clear(face,eye,.3)
				return {eye=eye,target=face-up*.25,fov=34,f_stop=2,film=36}
			end},
			officerShot(state,1.4,.5),
		}})
end

-- The wagon gives up: low by the front wheel as it brakes, the doors as
-- the crew climbs out, then a slow push on raised hands. A unit parked
-- behind the wagon flashes red and blue in the back of the frame.
function shots.takedown(state,job)
	local chase=job.chase
	local car=chase and chase.target and state.fleet.vehicles[chase.target]
	if not car then return 0 end
	local case=if job.shift=="air" then "CASE 02" else "CASE 01"
	return director.play(state,{name="takedown",sound="stinger",db=-6,
		card={kicker=case.."   /   CLOSED",title=if chase.airOnly then "ACCOMPLICE BOOKED" else "GETAWAY CREW BOOKED",line="Pulled over at "..hour(state),at=3.5,len=2.8},
		lines={{at=1.7,len=1.7,who="LOUDSPEAKER",text="Out of the car! Hands where I can see them!"}},
		shots={
			trackCar(car,1.7,{v(1.9,.42,5.6),v(1.7,.40,4.9)},v(0,.75,0),{30,27},2),
			{len=1.7,drift=.007,frame=function(u)
				local pos,f,r=carFrame(car)
				local k=ease(u)
				local eye=director.clear(pos+up,pos+f*(4.3+.4*k)-r*(4.0-.3*k)+up*1.25)
				return {eye=eye,target=pos-r*.9+up*1.0,fov=38,f_stop=2.8,film=36}
			end},
			{len=3.4,frame=function(u)
				local pos,f,r=carFrame(car)
				local k=ease(u)
				local eye=director.clear(pos+up*1.2,pos+f*(9.2-1.7*k)+r*(.9-.6*k)+up*(.75+.25*k))
				return {eye=eye,target=pos+up*1.12,fov=34,f_stop=2.8,film=36}
			end},
		}})
end

-- The wagon stops for good: a wide long-lens push on the wreck.
function shots.wreck(state,job,label)
	local chase=job.chase
	local car=chase and chase.target and state.fleet.vehicles[chase.target]
	local at=(car and car.pos) or chase.pos
	if not at then return 0 end
	local yaw=(car and car.yaw or 0)+2.4
	return director.play(state,{name="wreck",sound="stinger",db=-6,
		card={kicker="CASE CLOSED   /   BY FORCE",title=label or "GETAWAY STOPPED",line="Paperwork pending   "..hour(state),at=.6,len=2.8},
		shots={
			{len=3.6,frame=function(u)
				local k=ease(u)
				local centre=at+up*.8
				local eye=centre+util.forward(yaw+.35*k)*(19-5*k)+up*(2.2-.8*k)
				eye=director.clear(centre,eye)
				return {eye=eye,target=centre,fov=26-4*k,f_stop=2.8,film=36}
			end},
		}})
end

-- Stories: an establishing orbit on the owner at the start, a pull-out
-- crane at the end. Failure gets a slower, lower push.
local function orbit(state,len,from,to,dist,height,fov,stop)
	return {len=len,frame=function(u,_,p)
		local k=ease(u)
		local focus=(if p.mode=="drive" or p.mode=="ride" then p.pos+up*1 else head(state,p.id,p)-up*.2)
		local d=util.lerp(dist[1],dist[2],k)
		local yaw=(p.walk and p.walk.yaw or p.yaw)+util.lerp(from,to,k)
		local eye=focus+util.forward(yaw)*d+up*util.lerp(height[1],height[2],k)
		eye=director.clear(focus,eye,.3)
		return {eye=eye,target=focus,fov=fov,f_stop=stop,film=36}
	end}
end

function shots.storyStart(state,story)
	local seat=state.fleet.players[story.owner]
	local distance=(seat and (seat.mode=="drive" or seat.mode=="ride")) and 7 or 3.6
	return director.play(state,{name="story",sound="stinger",db=-10,
		card={kicker="STORY   /   "..hour(state),title=string.upper(story.title or "Story"),line=story.objective,at=.3,len=3.1},
		shots={orbit(state,3.4,.7,-.5,{distance+.8,distance},{.7,1.5},34,2.2)}})
end

function shots.storyEnd(state,story)
	local done=story.status=="complete"
	local line=if done and story.raceTime then string.format("Time   %d:%05.2f",math.floor(story.raceTime/60),story.raceTime%60)
		elseif done then "Case notes filed   "..hour(state) else story.objective
	return director.play(state,{name="storyEnd",sound="stinger",db=if done then -7 else -11,
		card={kicker=string.upper(story.title or "Story"),title=if done then "STORY COMPLETE" else "STORY FAILED",line=line,at=.5,len=3},
		shots={if done then orbit(state,3.6,-.4,.6,{3.5,9},{1,4.5},36,3.2)
			else orbit(state,3.6,.3,.1,{4.2,2.9},{.4,.3},30,1.8)}})
end

function shots.closed(state,kicker,title,line)
	return director.play(state,{name="closed",sound="stinger",db=-7,
		card={kicker=kicker,title=title,line=line,at=.5,len=3},
		shots={orbit(state,3.6,-.4,.6,{3.5,9},{1,4.5},36,3.2)}})
end

-- Street calls: a few seconds of the security camera that saw it. Only
-- officers who are on foot or stopped get the feed; nobody loses a car
-- at speed to a cutaway.
local cameras=0
function shots.streetCall(state,event)
	local at=event.pos
	if not at then return 0 end
	local viewers={}
	for _,pl in players.list() do
		local p=state.fleet.players[pl.id]
		if pl.bot or not p or p.mode=="fly" or p.building or math.abs(p.speed or 0)>2 then continue end
		table.insert(viewers,pl.id)
	end
	if #viewers==0 then return 0 end
	cameras+=1
	local yaw=(event.kind and #event.kind or 3)*1.3
	local mount=at+util.forward(yaw)*11+up*6.5
	local subject=function() return (event.suspect and event.suspect.pos) or (event.car and event.car.pos) or at end
	mount=director.clear(at+up*1.2,mount,.5)
	local t=state.clock and state.clock.hour or 0
	local stamp=string.format("%s:%02d",director.clock(t),math.floor(((t*3600)%60)))
	return director.play(state,{name="cctv",viewers=viewers,blendRange=0,
		card={style="cctv",camera=string.format("CAM %02d",10+(cameras*7)%80),time=stamp,
			title=string.upper(event.label or "Incident").." REPORTED",line=if viewerCount(state)>1 then "Any unit, respond" else "Unit 404, respond"},
		shots={{len=2.8,frame=function(u)
			local target=subject()+up*.9
			return {eye=mount,target=target,fov=58-6*ease(u),near=.2}
		end}}})
end

return shots
