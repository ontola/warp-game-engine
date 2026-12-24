-- Contextual jumps. A jump can catch a static lip on its way up or down.
-- Positions are the soles, the invisible walker is centred 85 cm higher.
local util = require("kit/util")
local facade = require("facade")
local deck = require("car_deck")
local v, up = vector.create, util.UP
local hip = up*.85
local parkour = {}
-- Pose for moving from one hold up to the next: the leading hand reaches
-- first, the trailing one leaves late.
local CLIMB_UP = "climb_up"

local function ease(a,b,x)
	local k=math.clamp((x-a)/(b-a),0,1)
	return k*k*(3-2*k)
end

-- Check the whole upright player's footprint against nearby solid boxes.
-- In particular, a ledge with another storey on top isn't a handhold.
local function clear(feet,ignore,tuck)
	for _,id in world.overlap(feet+hip,.98) do
		if id==ignore then continue end
		local c,h,yaw=world.solid_box(id)
		if not c or c.y+h.y<=feet.y+.04+(tuck or 0) or c.y-h.y>=feet.y+1.79 then continue end
		local d=feet-c
		local dx=math.max(0,math.abs(vector.dot(d,util.right(yaw)))-h.x)
		local dz=math.max(0,math.abs(vector.dot(d,util.forward(yaw)))-h.z)
		if dx*dx+dz*dz<.32*.32 then return false end
	end
	return true
end

local function hanging(a)
	return a.edge-a.forward*.36-up*1.80
end

local function landing(a)
	return a.edge+a.forward*.48+up*.012
end

-- A facade hold only needs room for the hanging body: a cornice or roof
-- slab just above may overhang the head. Pulling up also clears the reach.
local function roomToHang(a)
	return clear(hanging(a),a.id) and (a.hold~=nil or clear(hanging(a)+up*.7,a.id))
end

local function roomToClimb(a)
	return clear(hanging(a),a.id) and clear(hanging(a)+up*.7,a.id) and clear(landing(a),a.id)
end

-- Hang from a facade hold (facade.module.luau) at the point nearest `pos`.
local function holdAt(h,pos)
	local f=-h.out
	local yaw=util.yaw_to(f)
	local r=util.right(yaw)
	local width=h.half
	local offset=math.clamp(vector.dot(pos-h.mid,r),.35-width,width-.35)
	return {hold=h,edge=h.mid+r*offset,forward=f,right=r,offset=offset,width=width,
		startOffset=offset,elapsed=0,kind="grab"}
end

-- The nearest hold above the hands on the same wall, within reach.
local function above(city,a)
	local best,score=nil,math.huge
	for _,h in facade.near(city,a.edge,facade.REACH+1) do
		if h==a.hold or vector.dot(h.out,-a.forward)<.95 then continue end
		local dy=h.mid.y-a.edge.y
		if dy<.5 or dy>facade.REACH or dy>=score then continue end
		if math.abs(vector.dot(util.flat(h.mid-a.edge),a.forward))>.35 then continue end
		if math.abs(vector.dot(a.edge-h.mid,a.right))>h.half-.2 then continue end
		local b=holdAt(h,a.edge)
		if roomToHang(b) then best,score=b,dy end
	end
	return best
end

local function find(p,dir,city)
	local best,score=nil,math.huge
	for _,id in world.overlap(p.pos+up*1.28,1.63) do
		local c,h,yaw,tag=world.solid_box(id)
		-- Anything solid with a firm top: buildings, benches, bins, café tables.
		-- Cars are stood on by their real skin (car_deck); a lift cabin moves.
		if not c or tag=="vehicle" or tag=="lift" then continue end
		local top=c.y+h.y
		local rise=top-p.takeoff
		if rise<.42 or rise>2.69 then continue end
		local high=rise>=1.88
		if high and top-p.pos.y<1.38 then continue end
		for i=0,3 do
			local angle=yaw+i*math.pi*.5
			local f,r=util.forward(angle),util.right(angle)
			if vector.dot(f,dir)<.68 then continue end
			local depth,width=if i%2==0 then h.z else h.x,if i%2==0 then h.x else h.z
			local offset=vector.dot(p.pos-c,r)
			local gap=vector.dot(c-p.pos,f)-depth
			-- Aim the hands well inside a long face; on a narrow one (a wheelie
			-- bin, a café table) anywhere across its middle.
			if gap<(if high then -.06 else .20) or gap>(if high then .84 else 1.10) or math.abs(offset)>math.max(width-.35,width*.55) then continue end
			-- At an overhang the walker would hit the underside before
			-- the hands reach the top. Start the outward reach early.
			if high and gap>.48 and top-p.pos.y>2.02 then continue end
			local rank=gap-.15*rise
			if rank>=score then continue end
			local edge=util.with_y(c-f*depth+r*offset,top)
			local a={id=id,center=c,half=h,yaw=yaw,edge=edge,forward=f,right=r,offset=offset,
				width=width,startOffset=offset,from=p.pos,elapsed=0,kind="grab"}
			if high then
				if depth<.38 or not roomToClimb(a) then continue end
			else
				a.kind="vault"
				if depth<=.56 then
					local far=edge+f*(depth*2+.63)
					local floor=world.raycast(far+up*.18,-up,rise+.68)
					if floor and floor.normal.y>=.85 and math.abs(floor.point.y-p.takeoff)<=.46 and clear(floor.point+up*.012,id) then
						a.to=floor.point+up*.012
					elseif depth>=.22 then
						-- No room beyond it (the chairs round a café table):
						-- land on top, in the middle.
						a.to=edge+f*depth+up*.012
					else
						continue
					end
				else
					a.to=landing(a)
				end
				if not clear(a.to,id) or not clear(edge,id) or not clear((p.pos+edge)*.5,id) then continue end
			end
			best,score=a,rank
		end
	end
	-- Facade holds are lips on a wall: catch them, never vault them.
	for _,h in facade.near(city,p.pos,2) do
		local rise=h.mid.y-p.takeoff
		-- A lip on a wall leaves the arms free to reach a little higher
		-- than the top of a box they must also clear.
		if rise<1.2 or rise>3.0 or h.mid.y-p.pos.y<1.38 then continue end
		if vector.dot(-h.out,dir)<.68 then continue end
		local a=holdAt(h,p.pos)
		if math.abs(vector.dot(p.pos-h.mid,a.right))>h.half-.2 then continue end
		local gap=vector.dot(util.flat(a.edge-p.pos),a.forward)
		if gap<-.06 or gap>.84 then continue end
		local rank=gap-.15*rise
		if rank>=score or not roomToHang(a) then continue end
		a.from=p.pos
		best,score=a,rank
	end
	return best
end

local function place(p,a,pos,pose,t,below)
	local d=a.edge-pos
	local yaw=util.yaw_to(a.forward)
	p.yaw,p.walk.yaw,p.pos,p.speed=yaw,yaw,pos,0
	p.walk.vel,p.walk.grounded=util.ZERO,false
	world.place(p.body,pos+hip,yaw)
	-- The distance moved along the lip, in the actor's frame (+X is the
	-- actor's left). Warp Humans moves the hands over each other from it,
	-- so stopping freezes both contacts. support.x is how far the lip
	-- sticks out of the wall (0 for the deep top of a box), support.y how
	-- far below the old lip was while moving up to this one.
	p.climbPose={pos=pos,yaw=yaw+math.pi,pose=pose,t=t,
		grip=v(a.startOffset-a.offset,d.y,vector.dot(d,a.forward)),
		support=v(if a.hold then a.hold.depth else 0,below or 0,0),visible=true}
end

local function release(p,drop)
	local a=p.climb
	p.climb,p.climbPose,p.takeoff=nil,nil,nil
	p.walk.vel=if drop then -a.forward*1.65-up*.65 else util.ZERO
	p.walk.grounded=not drop
	p.inAir=drop
	p.landTime=.36
end

local function advance(p,dt,dir,jump,city)
	local a=p.climb
	if a.car then deck.vault(p,a,dt); return end
	if a.hold then
		if not facade.live(a.hold,city) or (a.next and not facade.live(a.next.hold,city)) then release(p,true); return end
	else
		local c,h,yaw=world.solid_box(a.id)
		if c~=a.center or h~=a.half or yaw~=a.yaw then release(p,true); return end
	end
	a.elapsed+=dt
	if a.kind=="vault" then
		local t=math.min(1,a.elapsed/.78)
		-- Raise the knees before moving through a waist-high face.
		local delay=.22*ease(.8,1.45,a.edge.y-a.from.y)
		local u=ease(delay,1,t)
		local pos=a.from+(a.to-a.from)*u
		local apex=math.max(a.edge.y-.37,a.from.y+.17,a.to.y)
		local y=if t<.46 then a.from.y+(apex-a.from.y)*ease(0,.46-delay*.55,t)
			else apex+(a.to.y-apex)*ease(.46+delay*.66,1,t)
		pos=util.with_y(pos,y)
		if not clear(pos,a.id) then release(p,true); return end
		place(p,a,pos,"vault",t)
		if t>=1 then
			local floor=world.raycast(pos+up*.10,-up,.18)
			release(p,not floor or floor.normal.y<.85)
		end
	elseif a.kind=="grab" then
		local t=math.min(1,a.elapsed/.23)
		place(p,a,a.from+(hanging(a)-a.from)*ease(0,1,t),"grab",t)
		if t>=1 then a.kind,a.elapsed="hang",0 end
	elseif a.kind=="hang" then
		if vector.dot(dir,a.forward)<-.56 then release(p,true); return end
		local step=math.clamp(a.offset+vector.dot(dir,a.right)*dt*1.05,.35-a.width,a.width-.35)
		if math.abs(step-a.offset)>.0001 then
			local old=a.edge
			a.edge+=a.right*(step-a.offset)
			if (if a.hold then roomToHang(a) else roomToClimb(a)) then a.offset=step else a.edge=old end
		end
		place(p,a,hanging(a),"climb",0)
		if jump then
			if roomToClimb(a) then a.kind,a.elapsed="pull",0
			else
				-- On a wall, jump moves the hands to the next hold above.
				local b=above(city,a)
				if b then a.kind,a.elapsed,a.next="up",0,b end
			end
		end
	elseif a.kind=="up" then
		local b=a.next
		local t=math.min(1,a.elapsed/.62)
		local from,to=hanging(a),hanging(b)
		-- Push off the feet, then let the body settle under the new hands.
		local rise=ease(.05,.7,t)
		local pos=from+(to-from)*rise+up*.12*math.sin(math.pi*ease(0,.9,t))
		-- Both ends were checked. On the way the head may pass under a roof
		-- slab's edge, so the move itself is not tested against solids.
		place(p,b,pos,CLIMB_UP,t,b.edge.y-a.edge.y)
		if t>=1 then
			b.kind,b.elapsed="hang",0
			p.climb=b
		end
	else
		local t=math.min(1,a.elapsed/1.03)
		local rise=1.15*ease(0,.72,t)+.662*ease(.55,1,t)
		local reach=.19*ease(.08,.58,t)+.65*ease(.48,1,t)
		local pos=hanging(a)+up*rise+a.forward*reach
		-- Knees tuck above the face supporting an overhanging lip.
		-- Keep testing the torso and head, including any new roof blocker.
		-- A facade hold has no box to ignore: everything below its lip
		-- (the parapet slab, the wall) gives way to the knees.
		local tuck=if a.hold then math.max(0,a.edge.y-pos.y) else math.clamp(a.edge.y-pos.y,0,.70)
		if not clear(pos,a.id,tuck) then
			if not clear(hanging(a),a.id) then release(p,true); return end
			a.kind,a.elapsed="hang",0
			place(p,a,hanging(a),"climb",0)
			return
		end
		place(p,a,pos,"climb",t)
		if t>=1 then release(p,false) end
	end
end

function parkour.walk(p,inp,dt,city,vehicles)
	local active=not p.bot and not p.inLift and not p.boardPose
	local jump=active and inp.pressed and inp.pressed.south
	local dir=util.right(p.view)*(inp.move_x or 0)+util.forward(p.view)*(inp.move_y or 0)
	if p.climb then
		advance(p,dt,dir,jump,city)
		return
	end
	if p.deck then
		deck.ride(p,inp,dir,dt,jump)
		return
	end
	p.landTime=math.max(0,(p.landTime or 0)-dt)
	if jump and p.walk.grounded then
		p.takeoff=p.pos.y
		p.walk.vel=util.with_y(p.walk.vel,7.36)
		p.walk.grounded=false
		p.inAir=true
	end
	if p.takeoff then
		local approach=if vector.magnitude(dir)>.15 then vector.normalize(dir)
			elseif vector.magnitude(util.flat(p.walk.vel))>.5 then vector.normalize(util.flat(p.walk.vel))
			else util.forward(p.yaw)
		p.climb=deck.find(p,approach,vehicles) or find(p,approach,city)
		if p.climb then advance(p,dt,dir,false,city); return end
	end
	p.walk:update(inp,dt,p.view)
	p.pos=world.get(p.body).pos-hip
	p.yaw,p.speed=p.walk.yaw,vector.magnitude(util.flat(p.walk.vel))
	if p.walk.grounded and p.inAir then
		p.takeoff,p.inAir,p.landTime=nil,nil,.38
	end
	-- Landed on, or stepped up onto, a car: stand on its skin from now on.
	if deck.land(p,vehicles,dt) then world.place(p.body,p.pos+hip,p.yaw) end
end

function parkour.cancel(p)
	p.climb,p.climbPose,p.takeoff,p.inAir,p.landTime=nil,nil,nil,nil,nil
	p.deck,p.deckEffort,p.deckSlip=nil,nil,nil
end

return parkour
