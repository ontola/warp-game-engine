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
	pose(cop,frame)
	if t>=1 then boarding.close(a,car); cop.exitStep=nil end
end

function constable.foot(cop,pos,yaw,speed,arresting)
	-- Warp Humans advances the run cycle by actual distance travelled.
	if arresting then
		local now=game.time()
		cop.reach=cop.reach or now
		local t=math.clamp((now-cop.reach)/.32,0,1)
		local k=t*t*(3-2*t)
		pose(cop,{pos=pos,yaw=yaw,pose="hold",visible=true,pitch=0,t=0,
			grip=v(.035+.04*k,-.47+.10*k,.16+.28*k),support=v(.36-.16*k,.02,0)})
	else
		cop.reach=nil
		pose(cop,{pos=pos,yaw=yaw,pose=if speed>.1 then "walk" else "idle",motion=true,grounded=true,visible=true})
	end
end

function constable.remove(cop,car)
	if cop.exitStep then boarding.close(cop.exitStep,car) end
	uncap(cop)
	humans.remove(cop.actor)
end

return constable
