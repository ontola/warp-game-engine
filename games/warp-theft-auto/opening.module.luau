-- One shared introduction. Finishing leaves the crew in free flight.
-- Harbor dispatch and all the other stories stay available on the board.
local room = require("room")
local lift = require("lift")
local cityMap = require("world")
local ravioli = require("ravioli")
local cinematic = require("cinematic")
local success = require("objective_success")
local v = vector.create
local opening = {}

local function landing(b)
	return v(b.x,b.y or 0,b.z+room.front+.8)
end

function opening.new(city,review)
	local tower = city.towers[1]
	local lobby, suite = city.buildings[tower.rooms[0]], city.floors[tower.rooms[13]]
	local stops = {
		{kind="entry", pos=lobby.door+v(0,0,.8), radius=1.25, text="Enter Meridian Tower on foot.", done="LOBBY REACHED"},
		{kind="lift", pos=landing(lobby), radius=1, text="Take the lift to floor 13.", done="FLOOR 13 REACHED"},
		{kind="boss", pos=room.bossVisit(suite), radius=1.55, text="Meet Don Biscotti on floor 13.", done="DEAL SEALED"},
		{kind="lift", pos=landing(suite), radius=1, text="Take the lift to the roof.", done="ROOF REACHED"},
		{kind="heli", pos=tower.roof.pos, text="Board the rooftop helicopter.", done="ALL ABOARD"},
		{kind="ship", name="Container ship", done="SHIP CLEARED"},
		{kind="club", name="Clubhouse", done="CLUBHOUSE CLEARED"},
	}
	if review then
		stops[1].text="Internal Affairs is on your tail. Report to Meridian Tower."
		stops[3].text="Report to Commissioner Biscotti."
		stops[3].done="HEARING CLOSED"
		return {title="Internal Affairs",step=1,total=3,stops=stops,status="active",review=review}
	end
	-- Reserve this particular building before any other city events run.
	local flight = ravioli.reserve(city)
	return {title="The Cat's Cut", step=1, total=#stops, stops=stops, status="active",
		flight=flight, homes={[9]=tower.roof}, lost={}}
end

local function release(m)
	if m.flight then ravioli.stop(m.flight); m.flight=nil end
end

function opening.stop(job)
	if job and job.intro then
		release(job.intro)
		job.intro,job.success=nil,nil
	end
end

-- Keep the door on the map for a second player still on the street.
function opening.goal(m,fleet,seat)
	if m.status~="active" then return nil end
	local stop = m.pickup or m.stops[m.step]
	if not seat or m.step==1 or stop.kind=="ship" or stop.kind=="club" then return stop end
	local tower = fleet.layout.towers[1]
	local index,level = lift.location(fleet.layout,seat)
	if stop.kind=="heli" and not stop.roof then
		if index==1 and level~=0 then
			local room=fleet.layout.floors[seat.building]
			return {pos=if room then landing(room) else tower.roof.door,kind="return",
				text="Take the lift to G for the helicopter on the street."}
		end
		return stop
	end
	if index~=1 then return m.stops[1] end
	local target = if m.step<=3 then 13 else tower.car.top
	local request = if m.step<=3 then m.stops[2] else m.stops[4]
	-- Once the car is moving, measure the remaining distance to the exit.
	if seat.inLift and tower.car.dest then
		local pos = if m.step<=3 then m.stops[4].pos else tower.roof.door
		return {pos=pos,kind="ride",text=if tower.car.dest~=target then request.text
			elseif target==13 then (if m.review then "The Commissioner is waiting on 13." else "Exit on floor 13 for Don Biscotti.") else "Exit on the roof for the helicopter."}
	end
	if level==target and (m.step==3 or stop.kind=="heli") then return stop end
	local b = fleet.layout.floors[seat.building] or fleet.layout.buildings[seat.building]
	return {pos=if b then landing(b) else tower.roof.door,kind="lift",text=request.text}
end

function opening.caption(m,seat,goal)
	local title = m.title
	local text,progress
	if m.review then
		return {title="Internal Affairs   /   Unit "..(403+m.review), step=m.step,total=3,status="active",
			objective=if seat.id~=m.review then "Your partner has been called upstairs."
				elseif m.status=="complete" then "Two days off. Full pay."
				elseif seat.inLift and goal.kind=="lift" then "Select floor 13 for the Commissioner."
				else goal.text}
	end
	if m.status=="complete" then
		title,text="The Cat's Cut   /   Complete","Gnocchi has his spot. More case notes await at the station."
	elseif m.scene then
		text = "Don Biscotti is briefing the crew."
	elseif seat.inLift and goal.kind=="boss" then
		text = "Step out and meet Don Biscotti."
	elseif seat.inLift and goal.kind=="lift" then
		text = if m.step<=3 then "Use the panel to select 13." else "Use the panel to select R for the roof."
	elseif seat.inLift and goal.kind=="heli" and goal.roof then
		text = "Walk out to the helicopter."
	elseif goal.kind=="ship" or goal.kind=="club" then
		local wave=m.flight
		title=goal.name
		if wave.total and wave.total>0 then
			progress={count=wave.cleared or 0,total=wave.total,
				label=if goal.kind=="ship" then "Rivals cleared" else "Stages complete"}
		end
		if wave.near then
			text=if goal.kind=="ship" then "Gnocchi Wave active. Stay close to clear the rivals."
				else "Gnocchi Wave active. Stay close to finish the job."
		elseif goal.kind=="ship" then
			text="Fly close to the container ship. Gnocchi Wave starts automatically."
		else
			text="Fly close to the Ravioli clubhouse to start the next Gnocchi Wave."
		end
	else text = goal.text end
	return {title=title,objective=text,status=if m.status=="active" then "active" else "dialogue",
		step=m.step,total=m.total,progress=progress}
end

local function atRoof(layout,pos)
	local roof=layout.towers[1].roof
	return math.abs(pos.y-roof.pos.y)<.65 and math.abs(pos.x-roof.pos.x)<roof.w*.5
		and math.abs(pos.z-roof.pos.z)<roof.d-8.5 and pos.z<roof.pos.z+8.5
end

local function crewDistance(fleet,pos,sameLevel)
	local nearest=math.huge
	for _,p in fleet.players do
		if not p.bot and (not sameLevel or math.abs(p.pos.y-pos.y)<1.2) then
			nearest=math.min(nearest,vector.magnitude(p.pos-pos))
		end
	end
	return nearest
end

local function clearPad(fleet,home,index)
	if crewDistance(fleet,home.pos)<4 then return false end
	for i,car in fleet.vehicles do
		if i~=index and vector.magnitude(car.pos-home.pos)<(if car.kind=="helicopter" then 12 else 5) then return false end
	end
	return true
end

-- Only return an unattended aircraft stranded over water or on an isolated
-- rooftop. A normal landing, a nearby visitor and a blocked pad all win.
local function available(m,fleet,index,dt)
	local car=fleet.vehicles[index]
	if not car or car.owner or car.gunner or car.wrecked then m.lost[index]=nil; return nil end
	local pos=car.pos
	local onRoof=atRoof(fleet.layout,pos)
	-- A visitor inside the building below cannot board. An empty aircraft
	-- over water cannot land, even with someone standing on the nearby quay.
	local stranded=not cityMap.on_land(pos.x,pos.z,0) or
		(car.grounded and not onRoof and pos.y>4 and math.abs(pos.x)<cityMap.BOUND
			and crewDistance(fleet,pos,true)>12)
	if stranded then
		local elapsed=(m.lost[index] or 0)+dt
		m.lost[index]=elapsed
		local home=m.homes[index]
		if elapsed<8 or not clearPad(fleet,home,index) then return nil end
		local hip=world.get(car.body).size.y*.5
		world.place(car.body,home.pos+v(0,hip,0),home.yaw)
		car.pos,car.yaw,car.vel,car.grounded=home.pos,home.yaw,v(0,0,0),true
		car.speed,car.pitch,car.roll,car.yawRate=0,0,0,0
	end
	m.lost[index]=nil
	return if car.grounded then car else nil
end

local function pickup(m,fleet,dt)
	local roof=available(m,fleet,9,dt)
	local harbor=available(m,fleet,8,dt)
	local craft=roof or harbor
	if roof and harbor and (m.step>5 or not atRoof(fleet.layout,roof.pos)) then
		if crewDistance(fleet,harbor.pos)<crewDistance(fleet,roof.pos) then craft=harbor end
	end
	if not craft then
		-- An empty aircraft can still be descending. Mark its home while
		-- waiting so the mission never silently points to a wave on foot.
		return {kind="heli",pos=m.homes[9].pos,roof=true,text="Stand clear of the pad for a returning helicopter."}
	end
	local onRoof=atRoof(fleet.layout,craft.pos)
	-- Keep the offered alternative valid if the rooftop pad clears while
	-- the crew is already on its way to the harbor.
	if m.step==5 and craft==harbor then m.spareOffered=true end
	local name=if onRoof then "rooftop helicopter" elseif vector.magnitude(craft.pos-m.homes[8].pos)<4 then
		"harbor helicopter" else "marked helicopter"
	return {kind="heli",pos=craft.pos,roof=onRoof,text="Board the "..name.."."}
end

local function flying(fleet)
	for _,p in fleet.players do
		if not p.bot and not p.impact and p.mode=="fly" and (p.vehicle==8 or p.vehicle==9) then return true end
	end
	return false
end

local function updateFlight(m,fleet,round,dt)
	local stop=m.stops[m.step]
	local previous=m.flight.cleared
	ravioli.tick(m.flight,stop.kind,fleet,round,dt)
	if not m.flight.done and m.flight.cleared>previous then
		success.mark(round.job,if stop.kind=="ship" then "RIVAL OUT   "..m.flight.cleared.." / 3"
			else "CLUBHOUSE   "..m.flight.cleared.." / 4")
	end
	stop.pos=m.flight.pos
	m.pickup=if flying(fleet) then nil else pickup(m,fleet,dt)
	return m.flight.done
end

local function reached(m,fleet,round,dt)
	local city = fleet.layout
	local tower,stop = city.towers[1],m.stops[m.step]
	if m.scene then
		if not m.scene.done then return false end
		local cancelled=m.scene.cancelled
		m.scene=nil
		return not cancelled
	end
	if m.step>=6 then return updateFlight(m,fleet,round,dt) end
	if m.step==5 then
		local heli=fleet.vehicles[9]
		if (m.spareOffered or not heli or heli.owner or not atRoof(city,heli.pos)) and flying(fleet) then return true end
		m.pickup=pickup(m,fleet,dt)
		return false
	end
	for id,p in fleet.players do
		if p.bot or p.impact or p.respawnIn then continue end
		if m.review and id~=m.review then continue end
		if m.step==1 then
			if p.building==tower.rooms[0] or p.inLift==1 then return true end
		elseif m.step==2 then
			if p.building==tower.rooms[13] then return true end
		elseif m.step==3 then
			-- Leave the landing clear for anyone following the first visitor.
			if p.building~=tower.rooms[13] or p.inLift or p.weaponWheelOpen then continue end
			local suite=city.floors[p.building]
			if p.pos.z<suite.z+room.front+1.6 then continue end
			m.scene=cinematic.start(id,p.building,stop.pos,m.count)
			return false
		elseif m.step==4 then
			local index,level = lift.location(city,p)
			if index==1 and level==#tower.rooms+1 and (not p.inLift or tower.car.level==level) then return true end
		end
	end
	return false
end

function opening.tick(job,fleet,dt,round)
	local m = job.intro
	if m.homes and not m.homes[8] then
		local harbor=fleet.vehicles[8]
		m.homes[8]={pos=harbor.pos,yaw=harbor.yaw}
	end
	if m.status=="complete" then
		m.elapsed=math.min(5,m.elapsed+dt)
		return
	end
	if not reached(m,fleet,round,dt) then return end
	success.mark(job,m.stops[m.step].done)
	sound.play("dispatch",{db=-5})
	if m.step==m.total then
		release(m)
		m.status,m.elapsed="complete",0
	else
		m.step+=1
		if m.step==5 then m.pickup=pickup(m,fleet,0)
		elseif m.step>=6 then updateFlight(m,fleet,round,0) end
	end
end

return opening
