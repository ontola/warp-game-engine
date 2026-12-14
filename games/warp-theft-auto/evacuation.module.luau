-- Indoor workers keep their home identity while the escape route takes
-- them through another room. No step requests an interior or loads a rig.
local refuge = require("refuge")
local room = require("room")
local sidewalk = require("sidewalk")
local evacuation = {}
local v = vector.create

function evacuation.prepare(area,city,b)
	local upper = (b.level or 0)>0
	local lobby = if upper then city.buildings[city.towers[b.lift].rooms[0]] else b
	area.door,area.lobby = lobby.door,lobby.id
	if upper then
		area.tower,area.level=b.lift,b.level
		area.landing=v(b.x,lobby.y,b.z+room.front+.8)
	end
end

function evacuation.start(pop,c,id,feet,quiet,speed)
	local area=c.refuge
	if not area or not area.door then return false end
	local rise=if area.landing then feet.y-area.landing.y else 0
	local goal=if area.landing then area.landing+v(0,rise,2.45) else area.door-v(0,0,.7)
	local path=refuge.exit(area,feet,goal)
	if not path then return false end
	table.insert(path,1,feet)
	local p={exit=true,started=pop.elapsed,quiet=quiet,speed=speed,home=feet,homeYaw=c.yaw,
		route=path,leg=1,dir=1,where=c.building,lobby=area.lobby,tower=area.tower,level=area.level}
	local i=c.anchor-1
	if area.landing then
		-- Enter through the middle of the opening. Leave the front of
		-- the car free for local players and its controls.
		local col,row=i%4-1.5,math.floor(i/4)
		local queue=area.landing+v(col*.64,0,.10+row*.68)
		local aisle=area.landing+v(col*.13,0,-1.48)
		local place=area.landing+v(col*.75,0,-3.55+row*.69)
		local up=v(0,rise,0)
		p.ride=#path+3
		for _,point in {queue+up,aisle+up,place+up,place,aisle,queue,area.door-v(0,0,.7)} do
			table.insert(path,point)
		end
	end
	-- The generated lobby has a clear central aisle. Fan out after the
	-- shared threshold, remaining on the promenade rather than the road.
	table.insert(path,area.door+v((i%3-1)*.52,0,.65))
	p.outside=#path
	table.insert(path,area.door+v((i%5-2)*1.13,0,3.05+math.floor(i/5)*.8))
	c.panic=p
	pop.evacuating=pop.evacuating or {}
	pop.evacuating[id]=c
	pop.selectionIn=0
	return true
end

-- Returns true while a passenger is waiting or moving vertically.
local function ride(city,interiors,passengers,p,c,now)
	local tower=city.towers[p.tower]
	local car=tower.car
	local forward=p.dir==1
	local origin,destination=if forward then p.level else 0,if forward then 0 else p.level
	local leg=(p.leg-p.ride)*p.dir
	local watched=interiors.active[c.building] or interiors.active[p.lobby] or passengers[p.tower]
	if leg==-2 and not watched then
		-- Nobody can see either end or the cabin. Run an offscreen trip
		-- without dispatching the real lift or keeping a storey active.
		p.arrival=p.arrival or now+1.9+.095*p.level
		if now>=p.arrival then
			p.leg=p.ride+3*p.dir
			c.pos=p.route[if forward then p.leg else p.leg+1]
			p.where,p.arrival=tower.rooms[destination],nil
		end
		return true
	end
	p.arrival=nil
	if leg<0 then
		if car.level~=origin or car.open<.95 then
			if not car.dest then car.calls[origin]=true end
			c.pose,c.yaw="idle",math.pi
			return true
		end
		car.hold=true
	elseif leg==0 then
		p.where=car.level and tower.rooms[car.level] or -1
		c.pos,c.pose,c.yaw=v(c.pos.x,car.y,c.pos.z),"idle",0
		if car.level~=destination or car.open<.95 then
			if not car.dest then car.calls[destination]=true end
			return true
		end
		p.leg+=p.dir
		car.hold=true
		return true
	else
		car.hold=true
	end
	return false
end

local function advance(city,interiors,passengers,p,c,time,dt)
	if p.waiting then
		if city.buildings[c.building] and city.buildings[c.building].damage==4 then
			-- Never walk back through a vanished doorway. Keep a visible
			-- evacuee in the street until the last camera moves away.
			for _,seat in passengers.observers do
				if vector.magnitude(seat.pos-c.pos)<55 then return end
			end
			c.panic=nil
			return
		end
		if time<p.quiet then return end
		p.waiting,p.dir=nil,-1
	end
	if p.ride and math.abs(p.leg-p.ride)<=2 and ride(city,interiors,passengers,p,c,time) then return end
	local target=p.route[if p.dir==1 then p.leg+1 else p.leg]
	local delta=target-c.pos
	local d=vector.magnitude(delta)
	local step=dt*(if p.dir==1 then p.speed elseif p.ride and math.abs(p.leg-p.ride)<=2 then 3.2 else 1.65)
	if d>.001 then c.yaw=math.atan2(delta.x,delta.z) end
	c.pose="walk"
	c.pos=if d<=step then target else c.pos+delta*(step/d)
	if p.leg>=p.outside then
		c.pos=v(c.pos.x,sidewalk.at(c.pos.x,c.pos.z),c.pos.z)
		-- The sidewalk height follows the local curb, not the route chord.
		d=vector.magnitude(v(delta.x,0,delta.z))
	end
	if d>step then return end
	if p.leg==p.outside and p.dir==1 then
		p.waiting,p.quiet,c.pose=true,math.max(p.quiet,time+1.25),"idle"
	elseif p.leg==1 and p.dir==-1 then
		c.phase+=p.started-time
		c.panic,c.pos,c.yaw=nil,p.home,p.homeYaw
	else
		p.leg+=p.dir
		if p.leg>=p.outside then p.where=0
		elseif not p.ride or p.leg>p.ride then p.where=p.lobby
		elseif p.leg<p.ride then p.where=c.building end
	end
end

function evacuation.tick(pop,city,interiors,seats,dt)
	if not pop.evacuating or not next(pop.evacuating) then return end
	local passengers={observers=seats}
	for _,seat in seats do
		if seat.inLift then passengers[seat.inLift]=true end
	end
	for id,c in pop.evacuating do
		local p=c.panic
		if p and p.exit and not c.impact and not c.dead then
			local was=p.where
			advance(city,interiors,passengers,p,c,pop.elapsed,dt)
			if p.where~=was then pop.selectionIn=0 end
		end
		-- Retain a visible evacuee when their home streams out. The
		-- absent-worker entry suppresses the corresponding preview too.
		if not c.panic or not c.panic.exit then
			pop.evacuating[id]=nil
			if not pop.rooms[c.building] then pop.residents[id]=nil end
			pop.selectionIn=0
		elseif not pop.rooms[c.building] then
			local visible=p.where==0 or interiors.active[p.where] or passengers[p.tower]
				or (city.buildings[c.building] and city.buildings[c.building].damage==4)
			local candidate=if visible then c else nil
			if candidate~=pop.residents[id] then pop.selectionIn=0 end
			pop.residents[id]=candidate
		end
	end
end

return evacuation
