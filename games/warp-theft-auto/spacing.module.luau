-- Keep the scheduled route as the walking target. Sidesteps belong to the
-- resident, so passing someone never resets a route or an animation clock.
local stride=require("stride")
local spacing={}
local v=vector.create
local CITY={tag="city"}

function spacing.walker(c)
	return c and c.active and (c.path or c.panic) and not (c.dead or c.impact or c.shotUntil
		or c.bookedUntil or c.externalPose or (c.streetScene and not c.panic))
end

local walker=spacing.walker

-- Rows are kept per resident and refilled in place: a refresh spaces
-- hundreds of walkers, and fresh tables for each would feed the collector.
-- Outside the resident, so saved state never holds them.
local rowsNow=setmetatable({},{__mode="k"})
local rowsNext=setmetatable({},{__mode="k"})
local lists={now={},future={},tick={},ahead={}}
local function put(rows,cache,pop,id,c,pos,yaw,speed,dodge,dt)
	local body=stride.forResident(pop,c,id)
	local offset=(dodge or vector.zero)*math.exp(-2.8*dt)
	local row=cache[c]
	if not row then row={c=c}; cache[c]=row end
	row.base,row.pos,row.radius,row.dt=pos,pos+offset,body.radius,dt
	row.vel=v(math.sin(yaw),0,math.cos(yaw))*speed
	table.insert(rows,row)
end

local function insert(rows,pop,id,c,dt,preview)
	if preview then put(rows,rowsNext,pop,id,c,c.nextPos,c.nextYaw,c.nextPace,c.dodge,dt)
	else put(rows,rowsNow,pop,id,c,c.pos,c.yaw,if c.pose=="walk" then c.pace else 0,c.dodge,dt) end
end

-- World.separate steers each pair before contact to the shorter side of the
-- projected encounter (exact head-on pairs pass on the right), then pushes
-- the small contact set apart. A sidestep is projected onto the pavement:
-- if a wall blocks one shoulder the other pedestrian takes the remaining step.
local function solve(rows,preview)
	local spaced=world.separate(rows,CITY)
	for i,a in rows do
		local c=a.c
		local pos=spaced[i]
		local offset=pos-a.base
		local dodge=if vector.magnitude(offset)>.001 then offset else nil
		if preview then c.nextPos,c.nextDodge=pos,dodge
		else
			c.dodge=dodge
			c.pos=pos
		end
	end
end

-- Distant walkers retain the renderer's two samples every 0.4 seconds.
-- Only the bounded set of detailed characters needs per-tick steering.
-- `ahead` holds the residents whose next sample was spaced on earlier ticks;
-- a distant one whose current sample is the previous endpoint is left alone.
function spacing.refresh(pop,dt,ahead)
	local now,future=table.clear(lists.now) or lists.now,table.clear(lists.future) or lists.future
	local elapsed=if pop.lastSpacing then pop.elapsed-pop.lastSpacing else dt
	pop.lastSpacing=pop.elapsed
	for id,c in pop.street do
		local plan=ahead and ahead[c]
		if plan and plan.carried then continue end
		if walker(c) then
			insert(now,pop,id,c,if pop.pedestrians.active[id] then dt else elapsed,false)
		else c.dodge,c.nextDodge=nil,nil end
	end
	solve(now,false)
	for id,c in pop.street do
		if walker(c) and not (ahead and ahead[c]) then insert(future,pop,id,c,pop.selectionIn,true) end
	end
	solve(future,true)
end

-- The next samples of a refresh that is still a few ticks away: `plans` maps
-- residents to their unspaced {pos, yaw, pace}. Solving is a tick of its own.
function spacing.collect(pop,plans,seconds)
	local rows=table.clear(lists.ahead) or lists.ahead
	for id,c in pop.street do
		local plan=plans[c]
		if plan then put(rows,rowsNext,pop,id,c,plan.pos,plan.yaw,plan.pace,c.nextDodge,seconds) end
	end
end

function spacing.solveAhead(plans)
	local rows=lists.ahead
	local spaced=world.separate(rows,CITY)
	for i,row in rows do
		local plan=plans[row.c]
		local offset=spaced[i]-row.base
		plan.pos,plan.dodge=spaced[i],if vector.magnitude(offset)>.001 then offset else nil
	end
end

function spacing.tick(pop,dt)
	local ids,rows={},table.clear(lists.tick) or lists.tick
	for id in pop.pedestrians.active do
		if walker(pop.street[id]) then table.insert(ids,id) end
	end
	table.sort(ids)
	for _,id in ids do insert(rows,pop,id,pop.street[id],dt,false) end
	solve(rows,false)
end

return spacing
