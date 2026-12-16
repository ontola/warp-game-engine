-- Keep the scheduled route as the walking target. Sidesteps belong to the
-- resident, so passing someone never resets a route or an animation clock.
local stride=require("stride")
local spacing={}
local v=vector.create
local UP=v(0,.66,0)
local CITY={tag="city"}
local CELL=4

local function walker(c)
	return c and c.active and (c.path or c.panic) and not (c.dead or c.impact or c.shotUntil
		or c.bookedUntil or c.externalPose or (c.streetScene and not c.panic))
end

local function insert(rows,pop,id,c,dt,preview)
	local body=stride.forResident(pop,c,id)
	local pos=if preview then c.nextPos else c.pos
	local yaw=if preview then c.nextYaw else c.yaw
	local speed=if preview then c.nextPace elseif c.pose=="walk" then c.pace else 0
	local offset=(c.dodge or vector.zero)*math.exp(-2.8*dt)
	table.insert(rows,{c=c,base=pos,pos=pos+offset,r=body.radius,dt=dt,
		vel=v(math.sin(yaw),0,math.cos(yaw))*speed})
end

-- Steer before contact. Choose the shorter side of the projected encounter.
-- Exact head-on pairs consistently pass on the right, even across a cell edge.
local function predict(a,b,delta)
	local vel=a.vel-b.vel
	local closing=-vector.dot(delta,vel)
	if closing<=0 then return end
	local vv=vector.dot(vel,vel)
	if closing>.55*vv then return end
	local side=v(-vel.z,0,vel.x)/math.sqrt(vv)
	local gap=vector.dot(delta,side)
	local room=a.r+b.r+.13-math.abs(gap)
	if room<=0 then return end
	local shift=side*(if gap<0 then -1 else 1)*math.min(room*.5,1.35*math.min(a.dt,b.dt))
	a.pos+=shift
	b.pos-=shift
end

-- Project sidesteps onto the available pavement *during* separation. If a
-- wall blocks one shoulder the other pedestrian takes the remaining step.
local function constrain(a,point)
	local offset=point-a.base
	local length=vector.magnitude(offset)
	if length>.06 then
		local dir=offset/length
		local hit=world.raycast(a.base+UP,dir,length+a.r,CITY)
		if hit then return a.base+dir*math.max(0,hit.distance-a.r) end
	end
	return point
end

local function solve(rows,preview)
	local grid,pairsNear={},{}
	for _,a in rows do
		local cell=math.floor(a.pos.x/CELL)*65536+math.floor(a.pos.z/CELL)
		for x=-1,1 do
			for z=-1,1 do
				local bucket=grid[cell+x*65536+z]
				if not bucket then continue end
				for _,b in bucket do
					local delta=a.pos-b.pos
					local d2=vector.dot(delta,delta)
					if d2>CELL*CELL then continue end
					predict(a,b,delta)
					if d2<2.1*2.1 then
						table.insert(pairsNear,a)
						table.insert(pairsNear,b)
					end
				end
			end
		end
		if not grid[cell] then grid[cell]={} end
		table.insert(grid[cell],a)
	end
	-- A second neighbour can push a waiting walker back against the first.
	-- Project the small contact set again, including people who have stopped.
	for _,a in rows do a.pos=constrain(a,a.pos) end
	for _=1,8 do
		local changed=false
		for i=1,#pairsNear,2 do
			local a,b=pairsNear[i],pairsNear[i+1]
			local delta=a.pos-b.pos
			local distance=vector.magnitude(delta)
			local overlap=a.r+b.r+.025-distance
			if overlap<=.001 then continue end
			local normal=if distance>.0001 then delta/distance else v(1,0,0)
			local first=constrain(a,a.pos+normal*(overlap*.5))
			local second=constrain(b,b.pos-normal*(overlap-vector.dot(first-a.pos,normal)))
			local remainder=a.r+b.r+.025-vector.dot(first-second,normal)
			a.pos=if remainder>.001 then constrain(a,first+normal*remainder) else first
			b.pos=second
			changed=true
		end
		if not changed then break end
	end
	for _,a in rows do
		local c=a.c
		local offset=a.pos-a.base
		local dodge=if vector.magnitude(offset)>.001 then offset else nil
		if preview then c.nextPos,c.nextDodge=a.pos,dodge
		else
			c.dodge=dodge
			c.pos=a.pos
		end
	end
end

-- Distant walkers retain the renderer's two samples every 0.4 seconds.
-- Only the bounded set of detailed characters needs per-tick steering.
function spacing.refresh(pop,dt)
	local now,future={},{}
	local elapsed=if pop.lastSpacing then pop.elapsed-pop.lastSpacing else dt
	pop.lastSpacing=pop.elapsed
	for id,c in pop.street do
		if walker(c) then
			insert(now,pop,id,c,if pop.pedestrians.active[id] then dt else elapsed,false)
		else c.dodge,c.nextDodge=nil,nil end
	end
	solve(now,false)
	for id,c in pop.street do
		if walker(c) then insert(future,pop,id,c,pop.selectionIn,true) end
	end
	solve(future,true)
end

function spacing.tick(pop,dt)
	local ids,rows={},{}
	for id in pop.pedestrians.active do
		if walker(pop.street[id]) then table.insert(ids,id) end
	end
	table.sort(ids)
	for _,id in ids do insert(rows,pop,id,pop.street[id],dt,false) end
	solve(rows,false)
end

return spacing
