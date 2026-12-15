-- Shared dispatch, individual records. Nearby citizens keep their normal
-- crowd identity when booked, so two officers cannot book the same person.
local pursuit = require("pursuit")
local opening = require("opening")
local success = require("objective_success")
local calls = require("street_calls")
local duty = {warm=calls.warm}
local incidents = {"Purse snatcher","Meter thief","Bike thief","Shoplifter","Pickpocket","Donut thief"}
local excuses = {"Loitering with intent to loiter","Suspiciously clean shoes","Looking at my donut","Walking without a permit"}
local complaints = {"On the crosswalk","Expired meter","Loading zone","Parked on a Tuesday"}

local function notify(seat,msg)
	seat.radio,seat.radioUntil=msg,game.time()+3.6
end

function duty.start(state,mode)
	local job=state.job
	state.city.precinct=true
	job.shift,job.pause,job.success=mode,0,nil
	job.ledger=job.ledger or {busts=0,tickets=0,donuts=0,solved=0,days=1,complaints=0,calls=0}
	job.patrolArrests,job.patrolTickets=0,0
	job.phase="waiting"
	job.issued=game.time()
	if mode=="bank" or mode=="air" then job.chase=pursuit.start(state.fleet,mode=="air") end
	sound.play("dispatch",{db=-7})
end

function duty.stop(state)
	local job=state.job
	calls.stop(state)
	state.city.precinct=false
	if job.chase then pursuit.stop(job.chase,state.fleet) end
	job.chase,job.shift,job.review,job.nextCase,job.pause,job.success=nil,nil,nil,nil,0,nil
	for _,p in state.fleet.players do
		p.holstered,p.donutTime,p.report,p.radio,p.locateHQ=nil,nil,nil,nil,nil
	end
end

local function actionable(c)
	return c and c.active and not (c.dead or c.impact or c.bookedUntil or c.building or c.externalPose)
end

-- Nearest street actor, with a bias for a reported suspect in reach.
local function contact(pop,p)
	local best,score
	for id in pop.pedestrians.active do
		local c=pop.street[id]
		if not actionable(c) then continue end
		local d=vector.magnitude(p.pos-c.pos)
		if d>2.65 then continue end
		local key=d+(if c.offense then 0 else 3)
		if not score or key<score or (key==score and id<best) then best,score=id,key end
	end
	return best
end

local function parked(fleet,p)
	local best,score
	for id,car in fleet.vehicles do
		if car.kind~="car" or car.owner or car.passenger or car.auto or car.storyDriver or car.wrecked or math.abs(car.speed)>.35 then continue end
		local d=vector.magnitude(p.pos-car.pos)
		if d<=4.6 and (not score or d<score or (d==score and id<best)) then best,score=id,d end
	end
	return best
end

local function arrest(state,p)
	local job,pop=state.job,state.population
	local id=contact(pop,p)
	if not id then notify(p,"Get closer to someone on the sidewalk."); return end
	local c=pop.street[id]
	c.bookedUntil,c.takeAway=pop.elapsed+65,pop.elapsed+2.6
	c.panic,c.nextPos,c.pose=nil,c.pos,"idle"
	c.yaw=math.atan2(p.pos.x-c.pos.x,p.pos.z-c.pos.z)
	pop.selectionIn=0
	local book=job.ledger
	book.busts+=1
	if c.offense then
		job.patrolArrests+=1
		book.solved+=1
		notify(p,if job.call and job.call.suspect==c then c.offense.." suspect in custody." else c.offense.." in custody. Dispatch is stunned.")
		success.mark(job,"SUSPECT IN CUSTODY")
	else
		book.complaints+=1
		notify(p,excuses[1+(id+book.busts)%#excuses]..". Complaint filed.")
		success.mark(job,"QUESTIONABLE ARREST")
	end
	sound.play("dispatch",{db=-9})
end

local function ticket(state,p)
	local job=state.job
	local id=parked(state.fleet,p)
	if not id then notify(p,"Stand beside a parked car."); return end
	local car=state.fleet.vehicles[id]
	if car.ticket then notify(p,"One ticket per car, Glaze."); return end
	car.ticket=true
	job.ledger.tickets+=1
	job.patrolTickets+=1
	job.cash+=85
	notify(p,if id==1 then "You just ticketed your own cruiser." else complaints[1+id%#complaints]..". That'll be $85.")
	success.mark(job,"PARKING FINE   $85")
	sound.play("dispatch",{db=-9})
end

function duty.input(state,input,dt)
	local job=state.job
	if not job.shift then return end
	for _,pl in players.list() do
		local p=state.fleet.players[pl.id]
		if not p or pl.bot then continue end
		local control=input[pl.id] or {}
		local keys=control.pressed or {}
		local held=control.held or {}
		p.holstered=not (held.aim or held.fire or keys.fire)
		p.donutTime=math.max(0,(p.donutTime or 0)-dt)
		if job.review or p.mode~="walk" or p.traversing or p.impact or p.respawnIn or p.inLift or p.inAir or p.climb or p.weaponWheelOpen
			or state.storyBoard.owner==pl.id or (job.intro and job.intro.scene) then p.donutTime=0; continue end
		if p.donutTime>0 or keys.north or not p.holstered then continue end
		if keys.left then
			p.donutTime=2
			job.ledger.donuts+=1
			p.health=math.min(100,(p.health or 100)+15)
			notify(p,if job.ledger.donuts%2==1 then "That's lunch. The next one is evidence." else "Evidence destroyed.")
		elseif not p.building and keys.east then arrest(state,p)
		elseif not p.building and keys.down then ticket(state,p) end
	end
end

local function reports(state)
	local job,pop=state.job,state.population
	-- Keep the offender list sparse. It works with the resident LOD pool,
	-- including after a suspect crosses a block or streams out of a view.
	if not job.reports then
		job.reports={}
		for i=1,pop.streetCount,29 do
			local c=pop.street[i]
			if not c.path then continue end
			c.offense=incidents[1+(i+pop.seed)%#incidents]
			table.insert(job.reports,c)
		end
	end
	for _,p in state.fleet.players do
		if p.bot then continue end
		local nearest,distance
		for _,c in job.reports do
			if not actionable(c) then continue end
			local d=vector.magnitude(p.pos-c.pos)
			if not distance or d<distance then nearest,distance=c,d end
		end
		if job.call and job.call.suspect and actionable(job.call.suspect) then
			local c=job.call.suspect
			if not distance or vector.magnitude(p.pos-c.pos)<distance then nearest=c end
		end
		p.report=nearest
		local walking=p.mode=="walk" and not p.building
		p.arrestable=walking and contact(pop,p)
		p.ticketable=walking and parked(state.fleet,p)
	end
end

local function closeCase(state,nextCase,label)
	local job=state.job
	if job.chase then pursuit.stop(job.chase,state.fleet); job.chase=nil end
	job.nextCase,job.pause=nextCase,5
	job.completed+=1
	success.mark(job,label)
	sound.play("dispatch",{db=-6})
end

-- The score already attributes each fatality to its owner. A hearing uses
-- that seat's unreviewed total, never the number of hits or the crew score.
local function review(state)
	local job=state.job
	local first
	for _,pl in players.list() do
		local p=state.fleet.players[pl.id]
		local stats=state.combat.players[pl.id]
		if not p or pl.bot or not stats then continue end
		local count=stats.defeats or 0
		if count<(p.reviewed or 0) then p.reviewed=0 end
		p.pending=count-(p.reviewed or 0)
		if p.pending>0 and not first then first=pl.id end
	end
	if job.review then
		local p=state.fleet.players[job.review]
		if not p or p.bot or job.intro.status=="complete" then
			if p and not p.bot then
				p.reviewed=(p.reviewed or 0)+p.pending
				p.pending=0
				job.ledger.days+=2
				job.leaveUntil=game.time()+6
			end
			opening.stop(job)
			if p and not p.bot then success.mark(job,"TWO DAYS PAID LEAVE") end
			job.review=nil
			job.pause,job.nextCase=6,"beat"
		else
			job.intro.count=p.pending
		end
		return true
	elseif first then
		calls.stop(state)
		if job.chase then pursuit.stop(job.chase,state.fleet); job.chase=nil end
		state.storyBoard.owner=nil
		job.pause,job.nextCase,job.review=0,nil,first
		job.intro=opening.new(state.city,first)
		job.intro.count=state.fleet.players[first].pending
		notify(state.fleet.players[first],"Internal Affairs. Report to the Commissioner on 13.")
		sound.play("dispatch",{db=-4})
		return true
	end
	return false
end

function duty.tick(state,dt)
	local job=state.job
	if not job.shift then return end
	if review(state) then return end
	if job.pause>0 then
		job.pause=math.max(0,job.pause-dt)
		if job.pause==0 then
			local nextCase=job.nextCase
			job.nextCase=nil
			duty.start(state,nextCase)
		end
		return
	end
	calls.tick(state,dt)
	reports(state)
	if job.chase then
		job.phase=pursuit.tick(job.chase,state.fleet,dt)
		if job.phase=="caught" then
			job.ledger.busts+=1
			job.ledger.solved+=1
			closeCase(state,if job.shift=="bank" then "air" else "beat","GETAWAY CREW BOOKED")
		end
	elseif job.shift=="beat" and job.patrolArrests>=2 and job.patrolTickets>=1 then
		closeCase(state,"watch","BEAT COMPLETE")
	end
end

function duty.goal(job,fleet,seat)
	if job.chase then
		if job.shift=="air" and job.phase=="waiting" then
			local heli=fleet.vehicles[8]
			if heli.wrecked or heli.owner then heli=fleet.vehicles[9] end
			return {kind="heli",name="Apache",pos=heli.pos}
		end
		return {kind="pursuit",name="Getaway",pos=job.chase.pos}
	end
	if not seat then
		for _,p in fleet.players do if not p.bot and (not seat or p.id<seat.id) then seat=p end end
	end
	if not seat then return end
	if job.shift=="watch" and not job.call then return end
	if job.call then
		local e=job.call
		return {kind=if e.suspect then "suspect" elseif e.park then "meter" else "traffic",pos=e.pos,name=e.label}
	elseif job.patrolArrests>=2 and job.patrolTickets==0 then
		local best,distance
		for _,car in fleet.vehicles do
			if car.kind=="car" and not (car.owner or car.auto or car.wrecked or car.ticket or car.storyDriver or car.passenger) and math.abs(car.speed)<.35 then
				local d=vector.magnitude(car.pos-seat.pos)
				if not distance or d<distance then best,distance=car,d end
			end
		end
		if best then return {kind="meter",name="Expired",pos=best.pos} end
	elseif seat.report and actionable(seat.report) then
		return {kind="suspect",pos=seat.report.pos,name=seat.report.offense}
	end
end

return duty
