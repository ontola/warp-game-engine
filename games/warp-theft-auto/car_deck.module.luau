-- Standing on cars. A walker who vaults or jumps onto a car stands on its
-- real bonnet, roof and boot (the baked coachwork sections), not on its
-- bounding box, and rides along when the car moves. The soles hold by
-- friction: a car that speeds up, brakes or turns harder than they can
-- follow makes the rider slide, and a steep windscreen or the roof's edge
-- carries them off. Off a fast car, they tumble.
--
-- Positions are the soles in world space, as in parkour.module.luau. The
-- car frame is the chassis frame of detachment.worldPoint (0.33 m above
-- car.pos, sections along z).
local util = require("kit/util")
local detachment = require("detachment")
local coachwork = require("coachwork_data")
local v, up = vector.create, util.UP
local hip = up*.85
local deck = {}

local GRAVITY = 9.81
-- Shoe on painted steel or glass, standing with bent knees.
local GRIP = .62
-- How quickly the legs close the gap to the speed they want, 1/s.
local STANCE = 9
-- Off the roof's edge the body drops this steeply (doors, glass, bumpers):
-- far steeper than the soles can hold.
local FALLOFF = 2.2
-- The walker's radius plus a margin, clear of the car's own box.
local CLEAR = .45
-- Leaving faster than this over the ground ends in a tumble.
local TUMBLE = 4.5
local WALK, RUN = 1.5, 2.6
-- Still air against a standing body: half of air density times drag area
-- (about 0.6 m²) over 75 kg. At 60 km/h the wind alone pulls 1.3 m/s².
local DRAG = .0048

local function rotate(point,angles)
	local cz,sz=math.cos(angles.z),math.sin(angles.z)
	local cx,sx=math.cos(angles.x),math.sin(angles.x)
	local cy,sy=math.cos(angles.y),math.sin(angles.y)
	local x,y=cz*point.x-sz*point.y,sz*point.x+cz*point.y
	local z=sx*y+cx*point.z
	return v(cy*x+sy*z,cx*y-sx*point.z,-sy*x+cy*z)
end

-- The inverse of rotate (vehicles.module's localPoint).
local function unrotate(d,r)
	local cy,sy=math.cos(r.y),math.sin(r.y)
	local x,z=cy*d.x-sy*d.z,sy*d.x+cy*d.z
	local cx,sx=math.cos(r.x),math.sin(r.x)
	local y=cx*d.y+sx*z
	local cz,sz=math.cos(r.z),math.sin(r.z)
	return v(cz*x+sz*y,-sz*x+cz*y,-sx*d.y+cx*z)
end

local function angles(car) return car.rotation or v(0,car.yaw,0) end
local function toWorld(car,p) return detachment.worldPoint(car,p) end
local function toLocal(car,p) return unrotate(p-(car.pos+up*.33),angles(car)) end
local function direction(car,d) return rotate(d,angles(car)) end

local function shape(car)
	if car.kind=="helicopter" or not car.body or not world.exists(car.body) then return nil end
	return coachwork[car.bodyStyle]
end

-- Top, full width and roof width of the body at chassis z, and how far z
-- lies beyond the bumpers.
local function section(s,z)
	local rows=s.sections
	if z<=rows[1].z then return rows[1].top,rows[1].width,rows[1].roofWidth,rows[1].z-z end
	for i=2,#rows do
		local a,b=rows[i-1],rows[i]
		if z<=b.z then
			local k=(z-a.z)/(b.z-a.z)
			return a.top+(b.top-a.top)*k,a.width+(b.width-a.width)*k,a.roofWidth+(b.roofWidth-a.roofWidth)*k,0
		end
	end
	local last=rows[#rows]
	return last.top,last.width,last.roofWidth,z-last.z
end

-- Height of the walkable skin in the chassis frame, and whether the soles
-- are still over the car at all.
local function surface(s,x,z)
	local top,width,roof,beyond=section(s,z)
	local side=math.max(0,math.abs(x)-roof*.5)
	local y=top-FALLOFF*(side+beyond)
	local over=math.abs(x)<width*.5+CLEAR and beyond<CLEAR
	return y,over,top
end

local function gradient(s,x,z)
	local e=.04
	return (surface(s,x+e,z)-surface(s,x-e,z))/(2*e),(surface(s,x,z+e)-surface(s,x,z-e))/(2*e)
end

local function carVelocity(car,dt)
	if car.prevPos then return util.clamp_length((car.pos-car.prevPos)/dt,60) end
	return util.forward(car.yaw)*(car.speed or 0)
end

-- The car whose body is the solid under these soles.
local function under(feet,vehicles)
	local hit=world.raycast(feet+up*.3,-up,.6)
	if not hit then return nil end
	for _,car in vehicles do
		if car.body==hit.id then return car end
	end
	return nil
end

function deck.enter(p,car,dt)
	local s=shape(car)
	if not s then return false end
	local l=toLocal(car,p.pos)
	local y,over=surface(s,l.x,l.z)
	if not over then return false end
	p.deck={car=car,x=l.x,z=l.z,vel=util.flat(p.walk.vel),fresh=true,yaw=car.yaw}
	p.pos=toWorld(car,v(l.x,y,l.z))
	p.takeoff,p.inAir=nil,nil
	return true
end

-- After an ordinary walking step: did the walker land on (or walk onto) a car?
function deck.land(p,vehicles,dt)
	if not vehicles or p.deck or not p.walk.grounded then return false end
	local car=under(p.pos,vehicles)
	return car~=nil and deck.enter(p,car,dt)
end

local function leave(p,vel,jump)
	local d=p.deck
	p.deck=nil
	p.deckLeft={car=d.car,time=game.time()}
	p.deckEffort=0
	p.walk.vel=vel+(if jump then up*7.36 else util.ZERO)
	p.walk.grounded=false
	p.inAir=true
	p.takeoff=if jump then p.pos.y else nil
	-- Thrown off a moving car: the body keeps the car's speed over the road.
	if not jump and vector.magnitude(util.flat(vel))>TUMBLE then p.tumble=vel end
end

-- One tick on a car. dir is the stick in world space (length up to 1).
function deck.ride(p,inp,dir,dt,jump)
	local d=p.deck
	local car=d.car
	local s=shape(car)
	if not s then leave(p,p.walk.vel,false); return end
	-- The landing that brought them up here settles as it does on the ground.
	p.landTime=math.max(0,(p.landTime or 0)-dt)
	-- Where the car has carried the spot under the soles since last tick.
	local carried=toWorld(car,v(d.x,(surface(s,d.x,d.z)),d.z))
	local spot=if d.fresh then carVelocity(car,dt) else util.clamp_length((carried-p.pos)/dt,60)
	local spotFlat=util.flat(spot)
	local accel=if d.fresh or not d.spot then util.ZERO else (spotFlat-d.spot)/dt
	d.spot,d.fresh=spotFlat,false
	-- Turn with the car while standing still.
	local turn=car.yaw-d.yaw
	d.yaw=car.yaw
	if jump then
		p.pos=carried
		leave(p,d.vel+util.with_y(util.ZERO,math.max(0,spot.y)),true)
		return
	end
	local held=inp.held or {}
	local stick=util.clamp_length(dir,1)
	local want=spotFlat+stick*(if held.right_shoulder then RUN else WALK)
	-- Downhill pull of gravity along a sloped panel, and the wind, in world space.
	local gx,gz=gradient(s,d.x,d.z)
	local steep=gx*gx+gz*gz
	local downhill=util.flat(direction(car,v(-gx,0,-gz)))*(GRAVITY/(1+steep))
		-d.vel*(vector.magnitude(d.vel)*DRAG)
	local hold=GRIP*GRAVITY/math.sqrt(1+steep)
	-- The legs follow the car's own acceleration and close the gap; the
	-- soles can only push as hard as friction allows.
	local need=(want-d.vel)*STANCE+accel-downhill
	local push=vector.magnitude(need)
	local friction=util.clamp_length(need,hold)
	d.vel+=(friction+downhill)*dt
	p.deckEffort=util.damp(p.deckEffort or 0,math.clamp(push/hold,0,1.5),10,dt)
	p.deckSlip=push>hold
	-- The soles move at their own velocity; the car moves under them.
	local feet=util.flat(p.pos)+d.vel*dt
	local l=toLocal(car,util.with_y(feet,carried.y))
	local y,over,top=surface(s,l.x,l.z)
	d.x,d.z=l.x,l.z
	p.pos=toWorld(car,v(l.x,y,l.z))
	local relative=d.vel-spotFlat
	if vector.magnitude(stick)>.15 then
		p.yaw=util.yaw_to(stick)
	else
		p.yaw+=turn
	end
	p.walk.yaw,p.walk.vel,p.walk.grounded=p.yaw,d.vel,true
	p.speed=vector.magnitude(relative)
	world.place(p.body,p.pos+hip,p.yaw)
	-- Past the edge, or slid well down a door or bumper: fall free.
	if not over or y<top-.9 then leave(p,d.vel+util.with_y(util.ZERO,spot.y),false) end
end

-- A vault onto a car's bonnet, roof or boot, approaching along dir. The
-- move is kept in the car's frame so a rolling car carries it.
function deck.find(p,dir,vehicles)
	if not vehicles then return nil end
	local best,score=nil,math.huge
	for _,car in vehicles do
		local s=shape(car)
		if not s or util.flat_distance(car.pos,p.pos)>4.2 then continue end
		local l=toLocal(car,p.pos)
		local dl=unrotate(dir,angles(car))
		dl=util.flat(dl)
		if vector.magnitude(dl)<.1 then continue end
		dl=vector.normalize(dl)
		-- March toward the car until the soles would be over its skin.
		local rows=s.sections
		local edge,gap
		for i=0,24 do
			local q=l+dl*(i*.05)
			local _,width=section(s,q.z)
			if math.abs(q.x)<=width*.5 and q.z>=rows[1].z and q.z<=rows[#rows].z then edge,gap=q,i*.05; break end
		end
		if not edge or gap<.12 or gap>1.15 then continue end
		local to=edge+dl*.42
		local _,_,roof=section(s,to.z)
		to=v(math.clamp(to.x,-roof*.5+.18,roof*.5-.18),0,to.z)
		local ty,over=surface(s,to.x,to.z)
		local gx,gz=gradient(s,to.x,to.z)
		if not over or gx*gx+gz*gz>.45 then continue end
		local ey=section(s,edge.z)
		local rise=toWorld(car,v(edge.x,ey,edge.z)).y-p.takeoff
		if rise<.42 or rise>1.75 then continue end
		-- Prefer the lower step: a bonnet or boot before the roof.
		local rank=gap+.6*rise
		if rank>=score then continue end
		best,score={car=car,kind="vault",fromL=l,edgeL=v(edge.x,ey,edge.z),toL=v(to.x,ty+.012,to.z),
			dirL=dl,elapsed=0,from=p.pos},rank
	end
	return best
end

local function ease(a,b,x)
	local k=math.clamp((x-a)/(b-a),0,1)
	return k*k*(3-2*k)
end

-- Advance a car vault. Returns true when the rider stands on the car.
function deck.vault(p,a,dt)
	local car=a.car
	if not shape(car) then p.climb,p.climbPose=nil,nil; return false end
	a.elapsed+=dt
	local t=math.min(1,a.elapsed/1.05)
	local from,edge,to=a.fromL,a.edgeL,a.toL
	-- Step up to the edge, put both hands and a knee on it, then rise
	-- onto it: the feet only leave the ground once the knee is up.
	local close=edge-a.dirL*.32
	close=v(close.x,from.y,close.z)
	local flat=from+(close-from)*ease(0,.22,t)
	flat+=(to-close)*ease(.42,.97,t)
	local high=math.clamp(((edge.y-from.y)-.9)/.5,0,1)
	local y=from.y+(to.y-from.y)*ease(.24-.14*high,.82,t)
	local feet=toWorld(car,v(flat.x,y,flat.z))
	local hands=toWorld(car,edge)
	local forward=util.flat(direction(car,a.dirL))
	local yaw=util.yaw_to(forward)
	p.yaw,p.walk.yaw,p.pos,p.speed=yaw,yaw,feet,0
	p.walk.vel,p.walk.grounded=util.ZERO,false
	world.place(p.body,feet+hip,yaw)
	local d=hands-feet
	local ground=toWorld(car,from).y-feet.y
	p.climbPose={pos=feet,yaw=yaw+math.pi,pose="mount",t=t,grip=v(0,d.y,vector.dot(d,forward)),
		support=v(0,ground,0),visible=true}
	if t<1 then return false end
	p.climb,p.climbPose,p.inAir,p.takeoff=nil,nil,nil,nil
	p.landTime=.3
	p.deck={car=car,x=to.x,z=to.z,vel=util.flat(carVelocity(car,dt)),fresh=true,yaw=car.yaw}
	return true
end

-- Whether a car's contact sweep should leave this walker alone: the car
-- they stand on, and for a moment the one they just left.
function deck.riding(p,car)
	if p.deck and p.deck.car==car then return true end
	local left=p.deckLeft
	return left~=nil and left.car==car and game.time()-left.time<.6
end

return deck
