-- One incident borrows real residents from a sidewalk. Their identity,
-- hit reactions, arrest eligibility and close/distant slot remain unchanged.
local scene = {}
local footpath = require("footpath")
local v = vector.create
local up = v(0,1,0)
local ink,metal,cream = "#182634","#577187","#ffeabb"
local red,green,pink = "#ea514a","#5ff2be","#ff408d"

function scene.warm()
	for _,color in {ink,metal,cream,red,green,pink} do world.warm("cube",{color=color}) end
end

local function available(c)
	return c and c.active and c.path and not (c.dead or c.impact or c.panic or c.externalPose
		or c.bookedUntil or c.building or c.shotUntil)
end

-- Prefer a straight stretch of pavement in the officer's field of view.
-- Pick the same resident on all peers, regardless of slot allocation order.
local function cast(pop,seat,kind)
	local id,best,partner
	local angle=seat.view or seat.yaw
	local ahead=v(-math.sin(angle),0,-math.cos(angle))
	local solo=kind=="movie" or kind=="graffiti"
	local blocks={}
	if not solo then
		for i,c in pop.street do
			if not available(c) or c.offense then continue end
			local block=math.floor((c.path-1)/4)
			blocks[block]=blocks[block] or {}
			table.insert(blocks[block],i)
		end
	end
	for i,c in pop.street do
		if not available(c) then continue end
		local d=c.pos-seat.pos
		local flat=v(d.x,0,d.z)
		local dist=vector.magnitude(flat)
		if dist>76 then continue end
		local _,fraction=footpath.sample(pop.paths[c.path],c,pop.elapsed+c.phase)
		local cost=math.abs(dist-17)-.28*vector.dot(flat,ahead)
			+(if fraction<.1 or fraction>.90 then 12 else 0)
			+(if pop.pedestrians.active[i] then 0 else 6)
		if best and cost>=best then continue end
		if solo then id,best=i,cost; continue end
		-- Keep both people on the same side of the block. The second
		-- person can join without walking through a building or a stall.
		local facing=v(math.sin(c.yaw),0,math.cos(c.yaw))
		for _,j in blocks[math.floor((c.path-1)/4)] or {} do
			if i==j then continue end
			local offset=pop.street[j].pos-c.pos
			local along=vector.dot(offset,facing)
			if along<-.1 or along>10 or vector.magnitude(offset-facing*along)>1.1 then continue end
			local rank=cost+math.abs(along-1.5)
			if not best or rank<best then id,best,partner=i,rank,j end
		end
	end
	return id,partner
end

-- Put the resident back on their own loop at the closest point. Merely
-- unpausing their old clock can teleport them to the far side of a block.
local function release(pop,c)
	if not c or not c.streetScene then return end
	c.streetScene=nil
	if c.impact or c.panic or c.dead then return end
	local best=math.huge
	for i,leg in pop.paths[c.path] do
		local d=leg.delta
		local f=math.clamp(vector.dot(c.pos-leg.a,d)/vector.dot(d,d),0,1)
		local dist=vector.magnitude(leg.a+d*f-c.pos)
		if dist<best then
			best=dist
			local path=pop.paths[c.path]
			c.phase=footpath.clock(path,c,(i-1+f)%#path)-pop.elapsed
		end
	end
end

local function fixtures(e)
	if world.capacity()-world.count()<16 then return end
	-- +z along the resident's gaze, +x to their left.
	local function box(color,x,y,z,w,h,d,tilt)
		local pos=e.origin+e.side*x+up*y+e.forward*z
		local id=world.spawn("cube",{pos=pos,rot=v(0,e.yaw,tilt or 0),size=v(w,h,d),
			color=color,tag="street-scene",solid=false})
		table.insert(e.props,id)
		return id
	end
	if e.kind=="movie" then
		-- A laptop on a pavement cafe table. A filmstrip fills in mint.
		box(metal,0,.49,.58,.09,.98,.09)
		box(ink,0,.04,.58,.42,.08,.42)
		box(cream,0,.99,.58,.84,.05,.54)
		box(metal,0,1.04,.55,.49,.04,.28)
		box(ink,0,1.065,.59,.43,.015,.14)
		box(ink,0,1.22,.69,.50,.32,.035)
		box(metal,0,1.22,.668,.45,.27,.01)
		for i=-1,1 do box(ink,.142*i,1.24,.66,.119,.125,.01) end
		e.bar=box(green,-.2,1.12,.66,.01,.025,.01)
	elseif e.kind=="graffiti" then
		-- A pavement advertising board. The tag is revealed stroke by stroke.
		box(metal,0,.84,.74,1.42,1.68,.09)
		for _,x in {-.57,.57} do box(ink,x,.055,.74,.15,.11,.44) end
		box(ink,0,.94,.68,1.30,1.38,.05)
		e.strokes={}
		for i=1,5 do
			local id=box(if i==5 then green else pink,(i-3)*.214,1.02,.64-i*.006,
				.135,.66,.012,if i%2==1 then .38 else -.38)
			world.set(id,{visible=false})
			table.insert(e.strokes,id)
		end
		e.carried=box(green,0,1,0,.073,.19,.073)
	elseif e.kind=="shop" then
		-- Small striped sidewalk market stall with a till between the pair.
		box(metal,0,.47,.77,1.52,.94,.51)
		box(cream,0,.97,.77,1.64,.07,.63)
		for _,x in {-.72,.72} do box(ink,x,1.61,.77,.05,1.27,.05) end
		for i=-2,2 do box(if i%2==0 then red else cream,.36*i,2.25,.77,.36,.15,1.2) end
		box(ink,.36,1.11,.75,.32,.22,.26)
		box(green,.36,1.16,.616,.22,.052,.014)
		e.carried=box(green,0,1,0,.17,.055,.09)
	elseif e.kind=="snatch" then
		e.carried=box(red,0,1,0,.28,.21,.115)
		e.buckle=box(cream,0,1,0,.29,.035,.12)
	elseif e.kind=="deal" then
		e.carried=box(cream,0,1,0,.115,.092,.04)
	end
end

function scene.start(state,kind,seat)
	local pop=state.population
	local id,partner=cast(pop,seat,kind)
	if not id then return nil end
	local c,other=pop.street[id],pop.street[partner]
	local yaw=c.yaw
	local direction=v(math.sin(yaw),0,math.cos(yaw))
	local origin=c.pos
	local e={kind=kind,suspect=c,partner=other,age=0,props={},origin=origin,
		forward=direction,side=v(direction.z,0,-direction.x),yaw=yaw,actorId=id,partnerId=partner}
	c.streetScene,c.pose=true,"idle"
	if other then
		other.streetScene,other.pose=true,"idle"
		e.startPos=other.pos
		e.meeting=origin+direction*(if kind=="shop" then 1.48 else 1.08)
		e.approach=math.max(.15,vector.magnitude(e.meeting-other.pos)/2.25)
	end
	fixtures(e)
	pop.selectionIn=0
	return e
end

local function animate(e,pop,dt)
	local a,b=e.suspect,e.partner
	local t=e.age
	if b and not available(b) then
		release(pop,b)
		e.partner,b=nil,nil
	end
	if b and t<e.approach then
		local d=e.meeting-e.startPos
		b.pos,b.yaw,b.pose=e.startPos+d*(t/e.approach),math.atan2(d.x,d.z),"walk"
		return
	end
	t-=e.approach or 0
	if b then
		b.pos,b.yaw=e.meeting,e.yaw+math.pi
		b.pose=if t%3<1.6 then "wave" else "idle"
	end
	if e.kind=="shop" or e.kind=="snatch" then
		if t<1.55 then
			a.pose="reach"
		else
			-- Run away from the stall on the same block, then slow down.
			if a.streetScene then
				a.path+=if (a.path-1)%4<2 then 2 else -2
				release(pop,a)
			end
			if t<10 then a.phase+=dt*1.35 end
		end
	elseif e.kind=="fight" and b then
		local lean=math.sin(t*4.3)
		a.pos=e.origin+e.forward*(lean*.18)
		b.pos=e.meeting+e.forward*(lean*.15)
		a.pose=if lean>0 then "reach" else "wave"
		b.pose=if lean<0 then "reach" else "wave"
	elseif e.kind=="deal" then
		a.pose=if t%4<2.8 then "reach" else "idle"
		if b then b.pose=if t%4>.95 then "reach" else "idle" end
	elseif e.kind=="graffiti" then
		a.pose=if t%3<1.5 then "wave" else "reach"
		for i,id in e.strokes or {} do
			if t>=i*.64 and t-dt<i*.64 then world.set(id,{visible=true}) end
		end
	else
		a.pose=if t%3<2.35 then "reach" else "idle"
		if e.bar then
			local w=.41*math.min(.99,.06+t/90)
			world.set(e.bar,{size=v(w,.025,.01),pos=e.origin+e.forward*.66+up*1.12+e.side*((w-.41)*.5)})
		end
	end
end

function scene.tick(e,state,dt)
	if not available(e.suspect) then return false end
	e.age+=dt
	local pop=state.population
	animate(e,pop,dt)
	if e.carried then
		local t=e.age-(e.approach or 0)
		local handoff=e.partner and ((e.kind=="deal" and t>0 and t%4>2)
			or ((e.kind=="shop" or e.kind=="snatch") and t<.7))
		local actor=pop.pedestrians.active[if handoff then e.partnerId else e.actorId]
		local hand=actor and humans.joint(actor,"hand_r")
		local pos=if hand then hand+up*(if e.buckle then -.13 else .015) else e.origin
		world.set(e.carried,{visible=hand~=nil,pos=pos,rot=v(0,e.suspect.yaw,0)})
		if e.buckle then world.set(e.buckle,{visible=hand~=nil,pos=pos+up*.055,rot=v(0,e.suspect.yaw,0)}) end
	end
	return true
end

function scene.stop(e,state)
	for _,id in e.props do world.remove(id) end
	e.props={}
	release(state.population,e.suspect)
	release(state.population,e.partner)
	state.population.selectionIn=0
end

return scene
