-- One fitted patrol officer keeps the same face and uniform from the
-- driver's seat to the arrest. Yaw here is the human's +Z facing angle.
local boarding=require("boarding")
local models=require("vehicles")
local officer=require("officer")
local util=require("kit/util")
local v=vector.create
local constable={}
local SEAT_DROP=v(0,.12,0) -- clearance for the peaked cap under the roof

local function uncap(cop)
	if cop.cap then world.remove(cop.cap.parts[1]); cop.cap=nil end
end

local function pose(cop,frame)
	humans.set(cop.actor,frame)
	local head=frame.visible and humans.head(cop.actor)
	cop.feet,cop.head=frame.pos,head
	cop.pose=if frame.pose=="board" and frame.t>.5 then "sit" else frame.pose
	if head then cop.cap=officer.fitCap(cop.cap,head,frame.yaw,0)
	else uncap(cop) end
end

function constable.seated(cop,car)
	local feet,yaw=models.seat(car,-1)
	pose(cop,{pos=feet-SEAT_DROP,yaw=yaw,pose="sit",visible=not car.wrecked})
end

function constable.spawn(car)
	local feet,yaw=models.seat(car,-1)
	local actor=humans.spawn("constable",{pos=feet-SEAT_DROP,yaw=yaw})
	if not actor then return end
	local cop={actor=actor}
	constable.seated(cop,car)
	return cop
end

local function departure(car,pos)
	return boarding.transition(car,-1,nil,car.yaw+math.pi,pos)
end

function constable.duration(car,pos)
	return boarding.duration(departure(car,pos))
end

function constable.exit(cop,car,pos,yaw,t)
	local a=cop.exitStep or departure(car,pos)
	cop.exitStep=a
	local duration,before=boarding.duration(a),a.elapsed
	a.elapsed=math.clamp(t,0,1)*duration
	local frame=boarding.pose(a,car,a.elapsed-before)
	frame.pos-=SEAT_DROP*frame.t
	-- Turn toward the suspect as the last foot clears the door.
	local face=math.clamp(1-(duration-a.elapsed)/.26,0,1)
	frame.yaw+=util.angle_diff(yaw,frame.yaw)*face*face*(3-2*face)
	pose(cop,boarding.reach(a,car,frame))
	if t>=1 then boarding.close(a,car); cop.exitStep=nil end
end

-- Start lifting the same hand while contact is still breakable.
constable.prepare=.28
function constable.foot(cop,pos,yaw,speed,arresting)
	-- Warp Humans advances the run cycle by actual distance travelled.
	if arresting then
		local now=game.time()
		cop.reach=cop.reach or now
		local t=math.clamp((now-cop.reach)/.32,0,1)
		pose(cop,{pos=pos,yaw=yaw,pose="pat",visible=true,pitch=0,
			t=constable.prepare*t,grip=v(0,.05,.44)})
	else
		cop.reach=nil
		pose(cop,{pos=pos,yaw=yaw,pose=if speed>.1 then "walk" else "idle",motion=true,grounded=true,visible=true})
	end
end

function constable.remove(cop,car)
	if cop.exitStep then boarding.close(cop.exitStep,car); cop.exitStep=nil end
	uncap(cop)
	-- A fallen officer's rig now belongs to the city's ragdoll pool.
	if not cop.dead then humans.remove(cop.actor) end
end

-- The rig uses +Z forward and +X toward the actor's left. Track the
-- actual shoulder each tick so an arrest fits any player's build.
function constable.pat(cop,pos,yaw,forward,left,shoulder,eyes,blend)
	local origin=humans.joint(cop.actor,"shoulder_r")+(pos-cop.feet)
	local contact=shoulder+v(0,.075,0)
	local delta=contact-origin
	local grip=v(vector.dot(delta,left),delta.y+.015,vector.dot(delta,forward)-.079)
	local pitch=math.clamp(math.atan2(eyes.y-cop.head.y,.49),-.21,.10)
	pose(cop,{pos=pos,yaw=yaw,pose="pat",grip=grip,pitch=pitch,t=blend,visible=true})
	return cop.head,contact
end

return constable
