-- Occupancy and driving inputs take effect immediately. The visible actor
-- goes around the chassis to the selected seat, then ducks through its door.
local util=require("kit/util")
local models=require("vehicles")
local coachwork=require("coachwork_data")
local detachment=require("detachment")
local v=vector.create
local boarding={}
local DURATION=.98

local function ease(a,b,x)
	local k=math.clamp((x-a)/(b-a),0,1)
	return k*k*(3-2*k)
end

-- Keep temporary hinge motion out of the permanent panel damage state.
local function doorMask(car,mask)
	car.openDoors=if mask~=0 then mask else nil
	local hidden=bit32.bor(car.missingParts or 0,mask)
	-- A nil field list selects the distant shell. Even an undamaged car
	-- needs full topology while a door is open beside the camera.
	local detailed=mask~=0 or (car.dentActive and car.damage.total>0)
	if not world.dent(car.body,if detailed then car.damage.dents or {} else nil,hidden) then
		return false
	end
	car.dentActive=detailed or nil
	car.shellMask=if detailed then nil else hidden
	return true
end

function boarding.close(a,car)
	if not a.claimed then return end
	if a.door and world.exists(a.door) then world.remove(a.door) end
	a.door,a.claimed=nil,nil
	if car and car.body==a.body then
		if car.wrecked then car.openDoors=nil
		else doorMask(car,bit32.band(car.openDoors or 0,bit32.bnot(a.bit))) end
	end
end

local function swing(a,car,opening)
	if opening<=0 or bit32.btest(car.missingParts or 0,a.bit) then
		boarding.close(a,car)
		return
	end
	if not a.door then
		if world.count()>=world.capacity()-16 then return end
		local path=car.model..(if a.side<0 then "#part-door-lf" else "#part-door-rf")
		local center=world.part_center(path)
		if not center then return end
		-- A full pool is rebalanced by models.streamDamage. Wait for the
		-- detailed shell before displaying the hinged panel.
		a.claimed=true
		if not doorMask(car,bit32.bor(car.openDoors or 0,a.bit)) then return end
		local shape=coachwork[car.bodyStyle]
		a.center=center
		a.hinge=v(.845*a.side,center.y,if shape then shape.frontDoor else -.74)
		a.door=world.spawn(path,{pos=center,solid=false,tag="car-door"},car.body)
	end
	local angle=1.12*opening*a.side
	a.angle=angle
	local delta=a.center-a.hinge
	world.place(a.door,a.hinge+util.right(angle)*delta.x-util.forward(angle)*delta.z,angle)
end

-- The outside handle near the panel's trailing edge and the inside pull
-- halfway along it, in vehicle space, swung with the door.
local function handle(a,car,inside)
	local length=2*(a.center.z-a.hinge.z)
	local h=if inside then v(a.hinge.x-.11*a.side,a.center.y+.08,a.hinge.z+.5*length)
		else v(a.hinge.x+.03*a.side,a.center.y+.17,a.hinge.z+.86*length)
	local delta=h-a.hinge
	local angle=a.angle or 0
	local l=a.hinge+util.right(angle)*delta.x+util.UP*delta.y-util.forward(angle)*delta.z
	return detachment.worldPoint(car,l)
end

-- The outside hand pulls the door open from the street and shut from the
-- seat (in reverse for an exit). Call after the frame's final position.
function boarding.reach(a,car,frame)
	local q=a.q or 0
	local open=ease(0,.09,q)*(1-ease(.36,.48,q))
	local shut=ease(.60,.72,q)*(1-ease(.94,1,q))
	if not a.door or open+shut<=0 then
		frame.grip,frame.support=v(0,0,0),v(0,0,0)
		return frame
	end
	local d=handle(a,car,shut>open)-frame.pos
	frame.grip=v(vector.dot(d,util.right(frame.yaw)),d.y,-vector.dot(d,util.forward(frame.yaw)))
	frame.support=v(math.max(open,shut),0,0)
	return frame
end

-- Local X points towards this door and Z towards the rear bumper. Crossing
-- from the other side uses the nearer end, including for the starting car.
local function path(from,side,car)
	local delta=from-car.pos
	local first=v(vector.dot(delta,util.right(car.yaw))*side,delta.y,-vector.dot(delta,util.forward(car.yaw)))
	local points={first}
	if first.x<0 or (first.x<1.12 and math.abs(first.z)>2.45) then
		local endZ=if first.z<0 then -2.78 else 2.78
		if math.abs(first.z)<2.45 then table.insert(points,v(-1.44,.02,endZ)) end
		table.insert(points,v(1.47,.02,endZ))
	end
	local shape=coachwork[car.bodyStyle]
	-- The two-door sport has a much longer panel. Stand clear of its
	-- rear edge until it has swung past the leading shoulder.
	local trailing=if shape then shape.pillar else .20
	table.insert(points,v(1.46,.02,trailing+.19))
	local length=0
	for i=2,#points do length+=vector.magnitude(points[i]-points[i-1]) end
	return points,length
end

local function sample(points,distance)
	for i=2,#points do
		local delta=points[i]-points[i-1]
		local span=vector.magnitude(delta)
		if distance<span then return points[i-1]+delta*(distance/span),delta end
		distance-=span
	end
	return points[#points],v(-1,0,0)
end

local function clear(m,id)
	local a=m.boardings[id]
	boarding.close(a,m.vehicles[a.car])
	m.boardings[id]=nil
	local p=m.players[id]
	if p then p.boardPose,p.boardCamera=nil,nil end
end

-- Player and patrol drivers share the same path around the bumpers, door
-- hinge and pose. Only the player needs camera motion and input handling.
function boarding.transition(car,side,from,heading,destination)
	local points,length=path(destination or from,side,car)
	return {car=car.index,body=car.body,side=side,bit=if side<0 then 4 else 8,
		destination=destination,elapsed=0,points=points,approach=length/5.45,heading=heading}
end

function boarding.duration(a)
	return a.approach+DURATION
end

function boarding.start(m,p,car,destination)
	if m.boardings and m.boardings[p.id] then clear(m,p.id) end
	if car.kind~="car" or p.bot then return end
	local side=if p.mode=="ride" then 1 else -1
	m.boardings=m.boardings or {}
	-- A second player can take the same door while the first is stepping out.
	for id,a in m.boardings do
		if a.body==car.body and a.side==side then clear(m,id) end
	end
	m.boardings[p.id]=boarding.transition(car,side,p.pos,p.yaw+math.pi,destination)
end

function boarding.pose(a,car,dt)
	local clock=if a.destination then boarding.duration(a)-a.elapsed else a.elapsed
	local q=math.clamp((clock-a.approach)/DURATION,0,1)
	a.q=q
	local t=ease(.17,.88,q)
	local seat,yaw=models.seat(car,a.side)
	local outward=util.right(car.yaw)*a.side
	local back=-util.forward(car.yaw)
	local point,direction=sample(a.points,clock*5.45)
	local sill=vector.dot(seat-car.pos,back)+.1
	local z=point.z+(sill-point.z)*ease(.22,.57,q)
	local foot=car.pos+outward*point.x+back*z+util.UP*point.y
	local pose,heading="board",yaw+a.side*math.pi*.5*(1-ease(.05,.62,q))
	if clock<a.approach then
		pose="walk"
		local dir=outward*direction.x+back*direction.z
		heading=util.yaw_to(if a.destination then -dir else dir)+math.pi
	end
	local pos=foot+(seat-foot)*ease(.31,.82,q)
	a.heading=util.turn_towards(a.heading,heading,11*dt)
	-- The hand eases the door out to about a third while it can hold the
	-- handle, then lets it swing open. Closing reverses the two.
	swing(a,car,(.38*ease(.04,.25,q)+.62*ease(.22,.36,q))*(1-ease(.72,.99,q)))
	return {pos=pos,yaw=a.heading,pose=pose,t=t,pitch=a.side,visible=true},point.x,outward,back
end

local function update(a,p,car,dt)
	if not p or not car or car.body~=a.body or car.wrecked or p.impact or p.respawnIn or p.climb then return false end
	if a.destination then
		if p.vehicle or vector.magnitude(p.pos-a.destination)>.45 then return false end
	elseif p.vehicle~=a.car or (p.mode=="ride")~=(a.side==1) then return false end
	-- An immediate drive-away shortens the transition.
	a.elapsed+=dt*(1+math.max(0,math.abs(car.speed)-1)*2)
	local duration=boarding.duration(a)
	if a.elapsed>=duration then return false end
	local pose,x,outward,back=boarding.pose(a,car,dt)
	-- The generic boarding pose ends on a chair. Duck down to the
	-- officers' lower car seat as the inside leg crosses the sill.
	pose.pos-=util.UP*(.16*ease(.08,.72,pose.t))
	p.boardPose=boarding.reach(a,car,pose)
	local weight=ease(0,.27,a.elapsed)*ease(0,.24,duration-a.elapsed)
	local flank=math.clamp(x,-1,1)
	local offset=outward*(2.9*flank)+back*2.45+v(0,1.08+1.6*(1-math.abs(flank)),0)
	p.boardCamera={target=pose.pos+v(0,1.08-.22*pose.t,0),offset=offset,weight=weight}
	return true
end

function boarding.tick(m,dt)
	if not m.boardings then return end
	for id,a in m.boardings do
		if not update(a,m.players[id],m.vehicles[a.car],dt) then clear(m,id) end
	end
end

function boarding.camera(p,target,offset)
	local c=p.boardCamera
	return target+(c.target-target)*c.weight,offset+(c.offset-offset)*c.weight
end

return boarding
