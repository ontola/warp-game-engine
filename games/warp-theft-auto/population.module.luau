local crowd = require("kit/crowd")
local impacts = require("impacts")
local panic = require("panic")
local footpath = require("footpath")
local spacing = require("spacing")
local reactions = require("reactions")
local evacuation = require("evacuation")
local seated = require("seated")
local cars = require("vehicles")
local drivers = require("traffic_drivers")
local roomStream = require("interiors")
local population = {}

-- A phase on a shared sidewalk loop determines a pedestrian's position even
-- after a long absence. Two parallel lanes let companions walk abreast.
local ZERO=vector.create(0,0,0)
local v = vector.create
local function sampleNoise(seed, index, salt)
	local n = (seed + index*7385609 + salt*834927) % 2147483647
	return (((n*48271)%2147483647)*16807)%2147483647 / 2147483647
end

local function sidewalk(loop, lane, direction)
	local center, points = (loop[1]+loop[3])*.5, {}
	for i = 1, #loop do
		local p = loop[1 + ((i-1)*direction)%#loop]
		table.insert(points, p + v(math.sign(p.x-center.x)*lane, 0, math.sign(p.z-center.z)*lane))
	end
	local legs = {}
	for i, a in points do
		local delta = points[i%#points+1] - a
		table.insert(legs, {a=a, delta=delta, yaw=math.atan2(delta.x, delta.z)})
	end
	footpath.prepare(legs)
	return legs
end

local function addBlock(pop, loop, block, seed)
	local center = (loop[1]+loop[3])*.5
	local firstPath = #pop.paths+1
	for _, direction in {-1,1} do
		for _, lane in {-.38,.40} do
			table.insert(pop.paths, sidewalk(loop,lane,direction))
			if #loop>4 then table.insert(pop.crossings,#pop.paths) end
		end
	end
	local count = if math.abs(center.x)<57 and math.abs(center.z)<60 then 21
		elseif center.x>110 then 12 else 16
	local shift = sampleNoise(seed,block,27)
	for pair = 1, count do
		local key = block*32 + pair
		local speed = .90 + sampleNoise(seed,key,3)*.95
		local walkTime = vector.magnitude(loop[2]-loop[1])/speed
		local segment = walkTime + .45 + 1.7*sampleNoise(seed,key,17)
		local phase = #loop*segment*(shift + (pair-1+.4*sampleNoise(seed,key,9))/count)
		local direction = if pair%2==0 then 0 else 2
		local friends = pair%6==1
		for person=1,if friends then 2 else 1 do
			local lane = if friends then person-1 else direction/2
			table.insert(pop.residents, {
				role=if friends then "companions" else "commuter", path=firstPath+direction+lane,
				phase=phase, walkSpeed=speed, walkTime=walkTime, segment=segment, pos=center, yaw=0,
				night=sampleNoise(seed,key,15)<.54,
			})
		end
	end
end

local function social(pop, parks, seed)
	for i, center in parks do
		for group=1,3 do
			local x = center.x + (if group==1 then -6.2 elseif group==2 then 7.1 else -4.6)
			local z = center.z + (if group==1 then 8.5 elseif group==2 then -6.9 else -8.1)
			for side=-1,1,2 do
				table.insert(pop.residents, {
					role="neighbour", refuge=center.refuge, pos=v(x+.7*side,center.y,z), yaw=-side*math.pi/2,
					action=if side>0 then "wave" else "idle", phase=sampleNoise(seed,i*4+group,side)*11,
					night=group~=2,
				})
			end
		end
	end
end

function population.new(city, seed)
	seated.warm()
	local pop = {seed=seed, residents={}, paths={}, crossings={}, rooms={}, avatars={}, pedestrians=crowd.new("resident",72,seed), elapsed=0, selectionIn=0}
	for block, loop in city.walkLoops do addBlock(pop,loop,block,seed) end
	social(pop,city.parks,seed)
	-- The dense exterior roster shares the same resident objects as the fitted actors.
	pop.street = table.clone(pop.residents)
	pop.streetCount = #pop.street
	return pop
end

-- Leave the dense street and ground-floor IDs (including window previews)
-- unchanged. Upper rooms use sparse IDs, with a 16-bit room number below
-- the activity number. The crowd chooses a stable appearance from that ID.
local ROOM_STRIDE = 65536
local function workerId(pop, buildings, id, i)
	if buildings[id] then return pop.streetCount + (i-1)*#buildings + id end
	return i*ROOM_STRIDE + id
end

-- Visitors to the same floor share workers. The city clock continues their
-- routines when a room is revisited.
local function localResidents(pop, interiors, city)
	local changed = false
	pop.absentWorkers = pop.absentWorkers or {}
	for id, ids in pop.rooms do
		if not interiors.active[id] then
			for _, index in ids do
				local worker=pop.residents[index]
				if worker.shotUntil or worker.panic then
					worker.refuge=nil -- release the floor plan, keep only the current route
					pop.absentWorkers[index]=worker
				end
				pop.residents[index] = nil
			end
			pop.rooms[id] = nil
			changed = true
		end
	end
	for id, anchors in interiors.activities do
		if pop.rooms[id] then continue end
		local ids = {}
		local b = city.buildings[id] or city.floors[id]
		if anchors[1] then evacuation.prepare(anchors[1].refuge,city,b) end
		for i, anchor in anchors do
			local index = workerId(pop,city.buildings,id,i)
			local phase = sampleNoise(b.seed,i,3)
			anchor.seat=seated.assign(anchor,anchors,interiors.active[id],i,b.seed,phase)
			local c = {building=id, anchor=i, role=anchor.role, profile=anchor.profile, action=anchor.pose, pos=anchor.pos,
				yaw=anchor.yaw, refuge=anchor.refuge, phase=phase*17, night=b.kind=="hotel" or i%4~=0}
			local absent=pop.absentWorkers[index]
			if type(absent)=="table" then
				c=absent
				c.anchor=i
				c.refuge=anchor.refuge
			elseif absent and absent>pop.elapsed then
				-- Older live sessions stored just the worker's suppression time.
				c.shotUntil=absent
			end
			pop.absentWorkers[index]=nil
			if anchor.to and not c.delta then
				c.a, c.delta = anchor.pos, anchor.to-anchor.pos
				c.walkTime = vector.magnitude(c.delta)/(.8+.48*phase)
				c.segment = c.walkTime + 1.5 + phase*3
				c.phase = phase*c.segment*2
				c.heading = math.atan2(c.delta.x,c.delta.z)
			end
			pop.residents[index] = c
			table.insert(ids,index)
		end
		pop.rooms[id] = ids
		changed = true
	end
	return changed
end

-- The fitted and distant streets share the combat spatial index. The small
-- streamed indoor roster also includes workers currently without a fitted rig.
local function visitNeighbours(pop,source,radius,visit)
	local extent=v(radius,radius,radius)
	impacts.visitResidents(pop,source-extent,source+extent,visit)
	for _,ids in pop.rooms do
		for _,id in ids do
			if not pop.pedestrians.active[id] then
				local c=pop.residents[id]
				visit(id,c,c.pos)
			end
		end
	end
end

local function takeFlight(pop,c,id,feet,source,actor)
	panic.hear(pop,c,id,feet,source,if c.path and not actor then math.max(0,pop.selectionIn) else nil)
end

function population.evacuate(pop,c,id,source)
	takeFlight(pop,c,id,c.pos,source,pop.pedestrians.active[id])
end

function population.alarm(pop, source, building)
	local radius=54
	visitNeighbours(pop,source,radius,function(id,c,feet,actor)
		if c.active==false or c.impact or c.dead or c.shotUntil then return end
		local here=c.panic and c.panic.where or c.building
		local reach=if here==building then radius else 18
		local delta=feet-source
		if vector.dot(delta,delta)<=reach*reach then takeFlight(pop,c,id,feet,source,actor) end
	end)
end

population.gunshot=population.alarm
local WITNESS_RANGE=35
local PERIPHERAL=math.cos(math.rad(80))
local CITY={tag="city"}
local function seesImpact(fleet,feet,yaw,eyeHeight,point,ownCar)
	local eye=feet+v(0,eyeHeight,0)
	local delta=point-eye
	local d2=vector.dot(delta,delta)
	if d2>WITNESS_RANGE^2 then return false end
	-- Humans face local +Z. Use horizontal peripheral vision at eye height.
	local facing=delta.x*math.sin(yaw)+delta.z*math.cos(yaw)
	if facing<PERIPHERAL*math.sqrt(delta.x^2+delta.z^2) then return false end
	local distance=math.sqrt(d2)
	if distance<=.2 then return true end
	local ray=delta/distance
	local limit=distance-.2
	return not world.raycast(eye,ray,limit,CITY) and not cars.raycast(fleet,eye,ray,limit,ownCar)
end

-- Use the same on-screen and distant residents as the street reactions.
-- People fleeing the sound alone don't necessarily see what happened.
function population.witnessed(pop,fleet,victim,point)
	local seen=false
	visitNeighbours(pop,point,WITNESS_RANGE,function(_,c,feet)
		if seen or c==victim or c.active==false or c.dead or c.shotUntil or c.impact or c.bookedUntil then return end
		seen=seesImpact(fleet,feet,c.yaw,if c.pose=="sit" then 1.10 else 1.54,point)
	end)
	if seen then return true end
	for _,p in fleet.drivers.people do
		local car=fleet.vehicles[p.trafficCar]
		if p==victim or p.dead or p.impact or not car or car.owner then continue end
		if seesImpact(fleet,p.pos,p.yaw,if p.rideId then 1.10 else 1.54,point,if p.rideId then car else nil) then return true end
	end
	return false
end

function population.witnessRunOver(pop,fleet,hit)
	local victim=hit.person
	if hit.corpse or victim.dead then return end
	-- Bumper and wheels can strike the same falling person on successive ticks.
	-- New observers may still see the later contact, each reacts once per fall.
	local fall=victim.impact
	local seen=if fall and fall.roadWitnesses then fall.roadWitnesses else {}
	if fall then fall.roadWitnesses=seen end
	local point=hit.pos+v(0,if hit.kind=="bumper" then .65 else .25,0)
	visitNeighbours(pop,point,WITNESS_RANGE,function(id,c,feet,actor)
		if seen[id] or c==victim or c.active==false or c.dead or c.shotUntil or c.impact then return end
		if not seesImpact(fleet,feet,c.yaw,if c.pose=="sit" then 1.10 else 1.54,point) then return end
		seen[id]=true
		takeFlight(pop,c,id,feet,hit.pos,actor)
	end)
	for key,p in fleet.drivers.people do
		local car=fleet.vehicles[p.trafficCar]
		if p==victim or p.dead or p.impact or not car or seen[-p.trafficCar] then continue end
		if p.rideId and (p.rideId==hit.vehicle or car.owner) then continue end
		if seesImpact(fleet,p.pos,p.yaw,if p.rideId then 1.10 else 1.54,point,if p.rideId then car else nil)
			and drivers.frightenWitness(fleet,key,p,hit.pos) then
			seen[-p.trafficCar]=true
			if not p.rideId then reactions.hear(pop,p.pos,p) end
		end
	end
	return next(seen)~=nil
end

local function sample(pop, c, ahead)
	c.pace=c.walkSpeed
	if c.impact or (c.panic and c.panic.exit) then return end
	if c.bookedUntil and pop.elapsed<c.bookedUntil and not c.dead then
		c.pose="idle"
		return
	end
	-- Street scenes temporarily direct the same resident, including their
	-- distant representation. Normal reactions always take priority.
	if c.streetScene and not (c.dead or c.panic) then return end
	local time=pop.elapsed+(ahead or 0)
	local t, route=time+c.phase,nil
	if c.panic then
		t,route=panic.sample(pop,c,time,ahead~=nil)
		if not t then return end
	end
	if c.path then
		local path = pop.paths[route or c.path]
		local leg,fraction = footpath.sample(path,c,t)
		c.pos, c.yaw = leg.a+leg.delta*fraction, leg.yaw
		c.pose = if fraction<1 then "walk" else "idle"
	elseif c.delta then
		local returning = math.floor(t/c.segment)%2==1
		local fraction = math.min(1,(t%c.segment)/c.walkTime)
		c.pos = c.a+c.delta*(if returning then 1-fraction else fraction)
		c.yaw = c.heading+(if returning then math.pi else 0)
		c.pose = if fraction<1 then "walk" else "idle"
	elseif c.action=="reach" or c.action=="wave" then
		c.pose = if t%7.5 < (if c.action=="reach" then 2.8 else 1.1) then c.action else "idle"
	else
		c.pose = c.action or "idle"
	end
end

local officer = require("officer")
-- A rejoining seat recovers its own officer regardless of who spawned first.
local function spawnAvatar(seat)
	seat.look=seat.id-1
	local pool,look=officer.profile(seat.look)
	return humans.spawn(pool,{pos=seat.pos,yaw=seat.yaw+math.pi,look=look})
end

local function updateAvatars(pop, seats)
	local ids, people, observers = {}, {}, {}
	for id, model in pop.avatars do
		if not seats[id] then
			officer.leave(pop,id)
			humans.remove(model)
			pop.avatars[id] = nil
		end
	end
	for id in seats do table.insert(ids,id) end
	table.sort(ids)
	for _, id in ids do
		local seat = seats[id]
		local model = pop.avatars[id]
		if not model then
			model = spawnAvatar(seat)
			pop.avatars[id] = model
		end
		if model and seat.cuffed and not seat.impact then
			humans.set(model,{pos=seat.pos,yaw=seat.yaw+math.pi,visible=true,pose="hold",pitch=0,t=0,
				grip=vector.create(-.08,-.32,.37),support=vector.create(.16,0,0)})
		elseif model and seat.traversing and not seat.impact then
			humans.set(model,seat.climbPose or seat.boardPose or {
				pos=seat.pos,yaw=seat.yaw+math.pi,pose="walk",motion=true,grounded=not seat.inAir,visible=true})
		elseif model and not seat.impact and seat.seatedPos and seat.cushion then
			local driver=seat.mode=="drive"
			humans.set(model,{pos=seat.seatedPos,yaw=seat.seatedYaw,pose="sit",visible=true,pitch=0,t=0,
				grip=if driver then vector.create(.04,-.15,.45) else vector.create(.1,-.38,.26),
				support=vector.create(if driver then .32 else .2,0,0)})
			humans.seated(model,"ride",0,0,0,seat.cushion)
		elseif model and not seat.impact then
			-- Combat places the held prop and both wrists together for a walking player.
			local armed=seat.mode=="walk" and not seat.bot and not seat.holstered
			local push=not armed and not seat.seatedPos and seat.mode=="walk" and seat.doorPush
			-- On a car (car_deck): the harder the soles work, the lower the stance.
			local balance=not armed and not push and not seat.seatedPos and seat.deck and seat.deckEffort
			humans.set(model,{pos=seat.seatedPos or seat.pos,yaw=seat.seatedYaw or (if armed then nil else seat.yaw+math.pi),
				pose=if seat.seatedPos then "sit" elseif push then "push" elseif balance then "balance" elseif not armed then "walk" else nil,visible=seat.mode=="walk" or seat.seatedPos~=nil})
			if balance then humans.set(model,{t=math.clamp(.25+balance*.75,0,1),motion=true,grounded=true}) end
			if push then
				-- A palm on the door leaf (doors.module), in the actor's frame.
				local yaw=seat.yaw+math.pi
				local d=push.point-seat.pos
				humans.set(model,{grip=vector.create(d.x*math.cos(yaw)-d.z*math.sin(yaw),d.y,d.x*math.sin(yaw)+d.z*math.cos(yaw)),t=push.t})
			end
		end
		-- Riding a car (car_deck): the car carries the feet, the legs only
		-- step for the rider's own walk over it.
		if model then humans.set(model,{floor=if seat.deck and seat.deck.spot then seat.deck.spot else ZERO}) end
		officer.update(pop,seat,model)
		if not seat.bot then
			table.insert(people,seat)
			table.insert(observers,seat.pos)
		end
	end
	if #people==0 and ids[1] then
		table.insert(people,seats[ids[1]])
		table.insert(observers,seats[ids[1]].pos)
	end
	return people, observers
end

-- A resident starts or finishes a shift outside the view of every nearby
-- player. A higher flying observer sees farther across the sidewalks below.
local function deathObserved(c,observers)
	for _,eye in observers do
		if vector.magnitude(eye-c.pos)<=65 or (c.deathPos and vector.magnitude(eye-c.deathPos)<=65) then return true end
	end
	return false
end

local function onShift(pop, id, c, hour, observers)
	if c.corpse then return false end
	if c.bookedUntil and not c.dead then
		if pop.elapsed<c.bookedUntil then return pop.elapsed<c.takeAway end
		c.bookedUntil,c.takeAway=nil,nil
	end
	if c.shotUntil and not c.impact then
		if pop.elapsed < c.shotUntil then return false end
		if deathObserved(c,observers) then return false end
		c.shotUntil,c.dead,c.gibbed,c.externalPose,c.deathHome,c.deathPos,c.blastWounds=nil,nil,nil,nil,nil,nil,nil
	end
	if c.night or c.impact or (c.panic and c.panic.exit) then return true end
	if not c.startsAt then
		c.startsAt = 5.25 + 2.5*sampleNoise(pop.seed,id,111)
		c.endsAt = 18.0 + 3.0*sampleNoise(pop.seed,id,193)
	end
	local scheduled = hour >= c.startsAt and hour < c.endsAt
	if c.active == nil or c.active == scheduled then return scheduled end
	for _, observer in observers do
		local dx, dz = observer.x-c.pos.x, observer.z-c.pos.z
		local radius = math.min(230, 86 + math.max(0,observer.y-c.pos.y))
		if dx*dx+dz*dz < radius*radius then return c.active end
	end
	return scheduled
end

-- The window shader shows the reception pair and seated guest in offices
-- and hotels, or the loading pair and supervisor in warehouses. All three
-- are scheduled around the clock. Keep their windows in sync when they leave
-- their normal positions, even after the furnished room streams out.
local function markAbsent(masks, pop, buildings, index)
	if index >= ROOM_STRIDE then return end -- only street-level windows have previews
	local offset = index - pop.streetCount - 1
	local id = offset % #buildings + 1
	local anchor = math.floor(offset / #buildings) + 1
	local bit = anchor - (if buildings[id].kind=="warehouse" then 5 else 1)
	if bit>=0 and bit<3 then masks[id]=bit32.bor(masks[id] or 0,2^bit) end
end

-- A refresh samples and spaces hundreds of residents. The half that looks
-- ahead only depends on their routes, so it runs on the two ticks before: one
-- samples, one spaces. A refresh forced by an event finds no plan for its
-- moment and does everything at once. Outside `pop`: saves never hold it.
local INTERVAL=.40
local planning=setmetatable({},{__mode="k"})
local pathsEnd=setmetatable({},{__mode="k"})

local function planAhead(pop,dt)
	local plan=planning[pop]
	if pop.selectionIn>2.5*dt then return end
	local due=pop.elapsed+pop.selectionIn
	if plan and math.abs(plan.due-due)<.5*dt then
		if not plan.spaced then
			spacing.solveAhead(plan.of)
			plan.spaced=true
		end
		return
	end
	local of={}
	local ahead=pop.selectionIn+INTERVAL
	for _,c in pop.street do
		local panicked=c.panic
		if not c.path or not c.nextPos or not spacing.walker(c) or (panicked and panicked.exit) then continue end
		local pos,yaw,pose,pace=c.pos,c.yaw,c.pose,c.pace
		sample(pop,c,ahead)
		of[c]={pos=c.pos,yaw=c.yaw,pace=if c.pose=="walk" then c.pace else 0,pose=c.pose,
			panic=panicked,quiet=panicked and panicked.quiet,path=c.path}
		c.pos,c.yaw,c.pose,c.pace=pos,yaw,pose,pace
	end
	spacing.collect(pop,of,INTERVAL)
	planning[pop]={due=due,of=of}
end

-- The plans that still hold at the refresh they were made for, or nil.
local function plansDue(pop,dt)
	local plan=planning[pop]
	planning[pop]=nil
	if not plan or not plan.spaced or math.abs(plan.due-pop.elapsed)>.75*dt then return nil end
	for c,p in plan.of do
		if c.panic~=p.panic or (p.panic and p.panic.quiet~=p.quiet) or c.path~=p.path
			or not spacing.walker(c) then plan.of[c]=nil end
	end
	return plan.of
end

function population.tick(pop, city, seats, dt, hour, interiors)
	pop.elapsed += dt
	pop.selectionIn -= dt
	local people, observers = updateAvatars(pop,seats)
	local changed = localResidents(pop,interiors,city)
	evacuation.tick(pop,city,interiors,seats,dt)
	if changed or pop.selectionIn<=0 then
		local plans=if changed then nil else plansDue(pop,dt)
		planning[pop]=nil
		-- Something may have postponed this refresh past the last paths.
		local arrived=pathsEnd[pop] and math.abs(pathsEnd[pop]-pop.elapsed)<.75*dt
		pathsEnd[pop]=pop.elapsed+INTERVAL
		local windowAbsences = {}
		for id,worker in pop.absentWorkers do
			local expired
			if type(worker)=="number" then expired=worker<=pop.elapsed
			elseif worker.shotUntil then
				expired=not worker.corpse and worker.shotUntil<=pop.elapsed and not deathObserved(worker,observers)
			else
				-- The room may stream back in while its occupants are still fleeing.
				sample(pop,worker)
				expired=not worker.panic
			end
			if expired then pop.absentWorkers[id]=nil
			else markAbsent(windowAbsences,pop,city.buildings,id) end
		end
		pop.selectionIn = INTERVAL
		pop.streetRevision = (pop.streetRevision or 0)+1
		for id, c in pop.residents do
			local plan=plans and plans[c]
			-- A calm distant walker stands where its last path ended.
			local carried=plan and arrived and not plan.panic and c.endPose and not pop.pedestrians.active[id]
			if carried then
				plan.carried=true
				c.pos,c.yaw,c.dodge=c.nextPos,c.nextYaw,c.nextDodge
				c.pose,c.pace=c.endPose,c.walkSpeed
			end
			if plan then
				c.nextPos,c.nextYaw,c.nextPace,c.nextDodge=plan.pos,plan.yaw,plan.pace,plan.dodge
				c.endPose=plan.pose
			elseif id <= pop.streetCount then
				sample(pop,c,pop.selectionIn)
				c.nextPos, c.nextYaw = c.pos, c.yaw
				c.nextPace=if c.pose=="walk" then c.pace else 0
				c.endPose=c.pose
			end
			if not carried then sample(pop,c) end
			c.active = onShift(pop,id,c,hour,observers)
			if c.building and (not c.active or c.panic or c.impact) then
				markAbsent(windowAbsences,pop,city.buildings,id)
			end
		end
		roomStream.update_occupants(interiors,city.buildings,windowAbsences)
		-- Each view claims its own nearest people in turn. Prefer the visitor's
		-- room and the one visible through nearby glass or a doorway. Spare slots still
		-- draw the street outside its windows.
		local function rank(c, view, distance2)
			local seat = people[view]
			if c.profile then return nil end
			if c.impact and (not c.building or c.building==seat.building or c.building==seat.nearRoom) then return -10000+distance2 end
			if c.building then
				local p=c.panic
				local here=p and p.where or c.building
				if p and p.ride and math.abs(p.leg-p.ride)<=2 and seat.inLift==p.tower then return -1600+distance2 end
				if here~=0 and here~=seat.building and here~=seat.nearRoom then return nil end
				-- Keep the passengers visible when their original room unloads.
				-- A second couch on the street competes for the same fitted slots.
				if p and p.exit and here~=0 then return -900+distance2*.24 end
				return distance2*.24
			end
			if seat.building then return distance2+530 end
			return distance2
		end
		-- Reserved profiles are full Warp Humans. Keep them out of the
		-- street slot allocator, then share the ordinary pose/update path.
		local active=pop.pedestrians.active
		local profiles=pop.profiles or {}
		pop.profiles=profiles
		pop.pedestrians.guests=profiles
		for id,actor in profiles do
			active[id]=nil
			local c=pop.residents[id]
			if not c or not c.active or not c.profile then
				if not (c and c.corpse) then humans.remove(actor) end
				profiles[id]=nil
			end
		end
		spacing.refresh(pop,dt,plans)
		pop.pedestrians:select(pop.residents,observers,rank)
		humans.distant("resident",pop.street,pop.pedestrians.active,pop.selectionIn)
		for id,c in pop.residents do
			if c.profile and c.active and not c.dead then
				local actor=profiles[id] or humans.spawn(c.profile,{pos=c.pos,yaw=c.yaw})
				if actor then profiles[id],active[id]=actor,actor end
			end
		end
	else
		for id in pop.pedestrians.active do sample(pop,pop.residents[id]) end
		spacing.tick(pop,dt)
		planAhead(pop,dt)
	end
	pop.pedestrians:update(pop.residents)
	reactions.tick(pop,observers)
	seated.tick(pop,interiors,dt)
end

return population
