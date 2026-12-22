-- The people behind the getaway: a robber who runs from the bank to the
-- wagon, and a crew that climbs out with their hands up when it is over.
-- They use the city's fitted cast, so a shot or a crash treats them like
-- anyone else. Only films stage this; straight play keeps the driver alone.
local crowd=require("kit/crowd")
local util=require("kit/util")
local heist={}
local v=vector.create
local KEY="loot"
local RUN=5.4
local LAUNCH=2.6
-- The bank takes the southern shop front on Exchange, beside the lane in
-- which the wagon normally waits.
local DOOR=v(13.2,.12,-18)

local function bag(pos)
	local root=world.spawn("cube",{pos=pos,size=v(.27,.30,.54),color="#3d4a35",roughness=.95,solid=false,tag="loot"})
	world.spawn("cube",{pos=v(0,.17,0),size=v(.05,.06,.30),color="#23291f",solid=false,tag="loot"},root)
	world.spawn("cube",{pos=v(.14,.02,0),size=v(.012,.13,.20),color="#d9c98b",solid=false,tag="loot"},root)
	return root
end

local function dropBag(chase)
	if chase.bag then world.remove(chase.bag); chase.bag=nil end
end

function heist.open(chase,fleet)
	local car=chase.target and fleet.vehicles[chase.target]
	if not car or chase.airOnly then return false end
	-- A blocked start lane can put the wagon anywhere on the ring. Without
	-- a clear run from the door the driver simply waits alone.
	local gap=util.flat(car.pos-DOOR)
	if math.abs(gap.z)>9 or gap.x>-6 or gap.x<-16 then return false end
	local p=fleet.drivers:person(KEY,{name="Bank robber",pos=DOOR,yaw=-math.pi/2,look=2},crowd.new("ravioli"))
	if not p then return false end
	p.trafficCar=car.index
	chase.partner,chase.stage,chase.stageTime=p,"wait",0
	chase.bag=bag(DOOR+v(0,.7,0))
	return true
end

local function board(chase,fleet,car)
	local p=chase.partner
	if not p.rideId and not fleet.drivers:ride(KEY,car,"passenger") then return end
	dropBag(chase)
	chase.stage,chase.stageTime="launch",0
	car.escape.running=true
end

-- Runs before the pursuit so the wagon answers in the same tick.
function heist.tick(chase,fleet,dt)
	local p=chase.partner
	local car=chase.target and fleet.vehicles[chase.target]
	if not p or not car then return end
	chase.stageTime+=dt
	if (p.dead or p.impact) and (chase.stage=="wait" or chase.stage=="run") then
		dropBag(chase); chase.stage=nil
		return
	end
	local d=car.escape
	if chase.stage=="wait" then
		if chase.stageTime>.35 then
			local side=util.right(car.yaw)*1.5
			fleet.drivers:walk(KEY,{v(7.0,.12,DOOR.z+(car.pos.z-DOOR.z)*.45),car.pos+side},RUN)
			chase.stage="run"
		end
	elseif chase.stage=="run" then
		-- Street clutter can hold a runner up. The driver won't wait forever.
		if p.arrived or chase.stageTime>4.2 then board(chase,fleet,car) end
	elseif chase.stage=="launch" then
		-- Pull away from the kerb, then lie low until a unit rolls out.
		if chase.stageTime>LAUNCH then
			chase.stage="away"
			if not chase.officer and chase.progress==0 and not chase.deployed then d.running=false end
		end
	elseif chase.stage=="stop" then
		if math.abs(car.speed)<.6 then
			chase.stage,chase.stageTime="out",0
			for _,key in {tostring(car.index),KEY} do
				local who=fleet.drivers.people[key]
				if who and who.rideId and not who.dead then fleet.drivers:dismount(key,true) end
			end
		end
	elseif chase.stage=="out" and chase.stageTime>.62 then
		for _,key in {tostring(car.index),KEY} do
			local who=fleet.drivers.people[key]
			if who and not who.dead and not who.impact and not who.rideId and not who.exitStep and who.pose~="raise" and fleet.drivers:pose(key,"raise") then
				-- Face past the bonnet, towards the officers and the lens.
				who.yaw=math.atan2(util.forward(car.yaw).x,util.forward(car.yaw).z)
				humans.set(who.actor,{pos=who.pos,yaw=who.yaw,pose="raise"})
			end
		end
	end
	if chase.bag then
		local hand=humans.joint(p.actor,"hand_r")
		if hand then world.place(chase.bag,hand-v(0,.22,0),p.yaw) end
	end
end

function heist.surrender(chase,fleet)
	local car=chase.target and fleet.vehicles[chase.target]
	if not car then return end
	-- The air case has a driver and no partner; both give up the same way.
	chase.partner=chase.partner or chase.suspect
	if chase.partner then chase.stage,chase.stageTime="stop",0 end
end

function heist.stop(chase,fleet)
	dropBag(chase)
	if fleet.drivers and fleet.drivers.people[KEY] then fleet.drivers:remove(KEY) end
	chase.partner,chase.stage=nil,nil
end

return heist
