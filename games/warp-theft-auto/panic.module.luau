-- A panic route is sampled at an absolute time. Fitted people can move every
-- tick while the distant crowd asks for the same route a fraction ahead.
local refuge = require("refuge")
local evacuation = require("evacuation")
local footpath = require("footpath")
local stride = require("stride")
local v = vector.create
local panic = {}
local WALK_BACK = 1.65

local function distanceSq(a, b)
	local d = a-b
	return vector.dot(d,d)
end

local function nearestCursor(path, feet)
	local best, cursor = math.huge, 0
	for i, leg in path do
		local f = math.clamp(vector.dot(feet-leg.a,leg.delta)/vector.dot(leg.delta,leg.delta),0,1)
		local d = distanceSq(feet,leg.a+leg.delta*f)
		if d<best then best,cursor=d,i-1+f end
	end
	return cursor%#path
end

-- Advance in metres, including the short, uneven legs around Old Town.
local function along(path,cursor,distance)
	local i=math.floor(cursor)+1
	local d=(cursor%1)*path[i].length+distance
	while d>=path[i].length do
		d-=path[i].length
		i=i%#path+1
	end
	return i-1+d/path[i].length,path[i],d
end

local function point(path,cursor,distance)
	local _,leg,d=along(path,cursor,distance)
	return leg.a+leg.delta*(d/leg.length)
end

-- Where the old lanes meet, some runners cut across the square onto a
-- different circuit. Test both shoulders as well as the centre against
-- stalls, gateposts and facades. Only plan once per alarm.
local CITY={tag="city"}
local function shortcut(pop,id,feet,source,key)
	if #pop.paths[id]==4 or key%5>=2 then return end
	local away=feet-source
	local block=math.floor((id-1)/4)
	local best,dest,corner
	for _,index in pop.crossings do
		if math.floor((index-1)/4)==block or index%2~=key%2 then continue end
		local path=pop.paths[index]
		for i,leg in path do
			local delta=leg.a-feet
			local d2=vector.dot(delta,delta)
			-- Even a late distant sample at minimum pace finishes before quiet.
			if d2>12*12 or d2<2*2 or vector.dot(away,delta)<0 then continue end
			local length=math.sqrt(d2)
			local progress=vector.magnitude(point(path,i-1,5)-source)-vector.magnitude(away)
			if progress<length*.55 then continue end
			local score=progress/(length+5)
			if best and best>=score then continue end
			local side=v(-delta.z,0,delta.x)*(.42/length)
			local start=feet+v(0,.64,0)
			if world.raycast(start,delta,length,CITY) or world.raycast(start+side,delta,length,CITY)
				or world.raycast(start-side,delta,length,CITY) then continue end
			best,dest,corner=score,index,i-1
		end
	end
	return dest,corner
end

local function sidewalkFlight(pop,pathId,feet,source,id)
	local path=pop.paths[pathId]
	local start=nearestCursor(path,feet)
	local reverse=pathId+(if (pathId-1)%4<2 then 2 else -2)
	local other=pop.paths[reverse]
	local back=(-start)%#path
	-- Where both directions are safe, two people can pick different exits.
	-- Use a fixed preference per alarm, never a new random turn every tick.
	local key=pop.seed+id*173+math.floor(pop.elapsed)*53
	local preference=((key*31)%127/126-.5)*3.6
	local ahead=vector.magnitude(point(path,start,4)-source)
	local behind=vector.magnitude(point(other,back,4)-source)
	if behind>ahead+preference then pathId,path,start=reverse,other,back end
	local dest,corner=shortcut(pop,pathId,feet,source,key)
	local link=0
	if dest then
		pathId,path,start=dest,pop.paths[dest],corner
		link=vector.magnitude(path[start+1].a-feet)
	end
	local last=path[#path]
	local length=last.start+last.length
	local _,first,d=along(path,start,0)
	local best,limit=distanceSq(point(path,start,0),source),0
	for _,leg in path do
		local gap=distanceSq(leg.a,source)
		local forward=(leg.start-first.start-d)%length
		if gap>best or (gap==best and forward<limit) then best,limit=gap,forward end
	end
	-- Brake at different places before the far corner. Keep room to run
	-- even for someone who was already only a few metres from safety.
	limit-=math.min(limit*.45,1.1+8*((key*47)%103)/102)
	return {path=pathId,cursor=start,from=feet,link=link,limit=link+limit,
		ramp=.16+.32*(key%67)/66,
		side=((key*29)%109/108-.5)*.81,curve=(key%89)/89*math.pi*2}
end

-- Integrate a short individual acceleration ramp. Ease out over the last
-- metre at a refuge, so the stop no longer looks like hitting a barrier.
local function runDistance(p,time)
	local elapsed=math.min(time,p.quiet)-p.started
	local distance=p.speed*(if elapsed<p.ramp then .5*elapsed^2/p.ramp else elapsed-.5*p.ramp)
	local speed=p.speed*math.min(1,elapsed/p.ramp)
	local ease=math.min(1,(p.limit-p.link)*.5)
	if ease==0 or distance<=p.limit-ease then return math.min(distance,p.limit),speed end
	local remaining=math.max(0,p.limit+ease-distance)
	return p.limit-remaining^2/(4*ease),speed*remaining/(2*ease)
end

local function walkingDistance(p,time)
	local outward = math.clamp(p.offset + p.direction*p.speed*(math.min(time,p.quiet)-p.started),0,p.limit)
	return math.max(0,outward - math.max(0,time-p.quiet)*WALK_BACK)
end

local function shelterFlight(pop,c,feet,source,id)
	local route = refuge.plan(pop,c,feet,source,id)
	local legs, length, prev = {},0,feet
	for _,point in route do
		local d = vector.magnitude(point-prev)
		if d>.01 then
			table.insert(legs,{a=prev,delta=point-prev,start=length,length=d,yaw=math.atan2(point.x-prev.x,point.z-prev.z)})
			length+=d
			prev=point
		end
	end
	return {home=feet,homeYaw=c.yaw,homeTime=pop.elapsed+c.phase,legs=legs,limit=length,refuge=prev}
end

local reactions=require("reactions")

function panic.hear(pop,c,id,feet,source,delay)
	local now,p = pop.elapsed,c.panic
	if not p or now>=p.quiet then reactions.hear(pop,feet,c) end
	local variation = (id*37+pop.seed)%101/100
	local quiet = now+5+variation*3
	if p and p.exit then
		p.quiet=math.max(p.quiet,quiet)
		-- Turn back along this same clear leg on a renewed alarm.
		if p.dir<0 then p.dir=1 end
		return
	end
	local pace=stride.forResident(pop,c,id).speed
	if c.building and not p and evacuation.start(pop,c,id,feet,quiet,pace) then return end
	if p and now<p.quiet then
		local nearbySource = distanceSq(source,p.source)<6*6
		local stronger = distanceSq(feet,source)+2*2<distanceSq(feet,p.source)
		local crossing=p.link and p.link>0 and (now<=p.started or runDistance(p,now)<p.link)
		if nearbySource or crossing or (now-p.started<.65 and not stronger) then
			p.quiet=quiet
			return
		end
	end
	local start=now
	if c.path then
		local offset=c.dodge
		-- Distant people finish the interpolation already submitted to the GPU.
		-- Their next snapshot starts fleeing from that same endpoint.
		if delay and (not p or now<p.started) then
			start,feet=now+delay,c.nextPos or feet
			offset=c.nextDodge
		end
		p=sidewalkFlight(pop,(p and p.path) or c.path,feet-(offset or vector.zero),source,id)
	else
		if not p then p=shelterFlight(pop,c,feet,source,id) end
		p.offset=if p.started then walkingDistance(p,now) else 0
		p.direction=if p.offset>.05 and distanceSq(p.home,source)>distanceSq(p.refuge,source) then -1 else 1
	end
	p.speed,p.started,p.source,p.quiet=pace,start,source,quiet
	c.panic=p
end

-- Return the normal routine's clock when it resumes. A future LOD sample
-- may cross that instant before the fitted actor does; only commit on 'now'.
function panic.sample(pop,c,time,preview)
	local p=c.panic
	local normalTime
	if time<p.started then return time+c.phase end
	if p.cursor then
		local distance,speed=runDistance(p,time)
		if time<=p.quiet then c.pace=speed end
		local path=pop.paths[p.path]
		if distance<p.link then
			local delta=path[p.cursor+1].a-p.from
			c.pos,c.yaw=p.from+delta*(distance/p.link),math.atan2(delta.x,delta.z)
			c.pose="walk"
			return nil
		end
		local cursor,leg,d=along(path,p.cursor,distance-p.link)
		normalTime=footpath.clock(path,c,cursor)+time-p.quiet
		local fade=math.max(0,time-p.quiet)
		if fade<.55 then
			-- Ease back to the marked lane at corners and when calming down.
			if fade>0 then
				local fraction
				leg,fraction=footpath.sample(path,c,normalTime)
				d=fraction*leg.length
			end
			local room=math.min(1,d/2,(leg.length-d)/2,distance/2)
			local side=(p.side+.17*math.sin(p.curve+distance*.48))*room*(1-fade/.55)
			local dir=leg.delta/leg.length
			c.pos,c.yaw=leg.a+dir*d+v(-dir.z,0,dir.x)*side,leg.yaw
			c.pose=if (fade>0 and d<leg.length) or (fade==0 and distance<p.limit) then "walk" else "idle"
			return nil
		end
	else
		local distance=walkingDistance(p,time)
		if time<p.quiet or distance>0 then
			local returning=time>p.quiet or p.direction<0
			c.pace=if returning then WALK_BACK else p.speed
			local moving=if returning then distance>0 else distance<p.limit
			c.pos,c.yaw=p.home,p.homeYaw
			for i,leg in p.legs do
				if distance<leg.start+leg.length or i==#p.legs then
					c.pos=leg.a+leg.delta*math.clamp((distance-leg.start)/leg.length,0,1)
					c.yaw=leg.yaw+(if returning then math.pi else 0)
					break
				end
			end
			c.pose=if moving then "walk" else "idle"
			return nil
		end
		local resumed=p.quiet+walkingDistance(p,p.quiet)/WALK_BACK
		c.pos,c.yaw=p.home,p.homeYaw
		normalTime=p.homeTime+time-resumed
	end
	if not preview then
		c.phase,c.panic=normalTime-time,nil
		if p.path then c.path=p.path end
	end
	return normalTime,p.path
end

return panic
