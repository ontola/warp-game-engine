-- Small walkable areas shared by the people in a furnished room or park.
-- Plan once when a shot is heard; the crowd samples the resulting polyline.
local refuge = {}
local v = vector.create
local RADIUS = .30

function refuge.area(x,z,width,depth)
	return {x0=x-width/2+RADIUS, x1=x+width/2-RADIUS,
		z0=z-depth/2+RADIUS, z1=z+depth/2-RADIUS, obstacles={}}
end

function refuge.block(area,x,z,width,depth)
	local x0,x1 = x-width/2-RADIUS, x+width/2+RADIUS
	local z0,z1 = z-depth/2-RADIUS, z+depth/2+RADIUS
	if x1<=area.x0 or x0>=area.x1 or z1<=area.z0 or z0>=area.z1 then return end
	table.insert(area.obstacles,{x0=x0,x1=x1,z0=z0,z1=z1})
end

local function slab(pos,dir,lo,hi)
	if math.abs(dir)<.00001 then
		if pos<lo or pos>hi then return math.huge,-math.huge end
		return -math.huge,math.huge
	end
	local a,b=(lo-pos)/dir,(hi-pos)/dir
	return math.min(a,b),math.max(a,b)
end

local function clearance(area,pos,dir,budget)
	local _,endX=slab(pos.x,dir.x,area.x0,area.x1)
	local _,endZ=slab(pos.z,dir.z,area.z0,area.z1)
	local reach=math.min(budget,endX-.025,endZ-.025)
	local standUp=0
	for _,b in area.obstacles do
		local x0,x1=slab(pos.x,dir.x,b.x0,b.x1)
		local z0,z1=slab(pos.z,dir.z,b.z0,b.z1)
		local enter,leave=math.max(x0,z0),math.min(x1,z1)
		if leave<0 or enter>leave then continue end
		if enter<0 then
			-- A seated activity starts inside its own chair. Take a short
			-- step off its edge; never run down the length of a sofa.
			local dx=pos.x-math.clamp(pos.x,b.x0+RADIUS,b.x1-RADIUS)
			local dz=pos.z-math.clamp(pos.z,b.z0+RADIUS,b.z1-RADIUS)
			if dx*dir.x+dz*dir.z<-.001 then return 0 end
			standUp=math.max(standUp,leave)
		else
			reach=math.min(reach,enter-.025)
		end
	end
	return if standUp>1 or reach<=standUp then 0 else reach
end

-- Build one shortest-path tree per furnished room, on its first alarm.
-- A corner just outside a body-expanded fixture can be part of a shortest
-- route. The room is convex and the two ends of every edge are inside it.
local function visible(area,a,b,standing)
	local dx,dz=b.x-a.x,b.z-a.z
	for _,r in area.obstacles do
		if math.max(a.x,b.x)<r.x0 or math.min(a.x,b.x)>r.x1
			or math.max(a.z,b.z)<r.z0 or math.min(a.z,b.z)>r.z1 then continue end
		local x0,x1=slab(a.x,dx,r.x0,r.x1)
		local z0,z1=slab(a.z,dz,r.z0,r.z1)
		local first,last=math.max(x0,z0),math.min(x1,z1)
		if last<0 or first>1 or last<first then continue end
		-- A seated root starts inside its own chair. It may only step off
		-- that fixture on the first leg and by its near edge.
		if not standing or first>0 or last>=1 or last*last*(dx*dx+dz*dz)>1.05 then return false end
		local sx=a.x-math.clamp(a.x,r.x0+RADIUS,r.x1-RADIUS)
		local sz=a.z-math.clamp(a.z,r.z0+RADIUS,r.z1-RADIUS)
		if sx*dx+sz*dz<-.001 then return false end
	end
	return true
end

local function free(area,x,z)
	if x<area.x0 or x>area.x1 or z<area.z0 or z>area.z1 then return false end
	for _,b in area.obstacles do
		if x>=b.x0 and x<=b.x1 and z>=b.z0 and z<=b.z1 then return false end
	end
	return true
end

local function routes(area,goal)
	local nodes = {{point=goal,cost=0}}
	for _,b in area.obstacles do
		for _,x in {b.x0-.003,b.x1+.003} do
			for _,z in {b.z0-.003,b.z1+.003} do
				if free(area,x,z) then table.insert(nodes,{point=v(x,goal.y,z),cost=math.huge}) end
			end
		end
	end
	local open=table.clone(nodes)
	while #open>0 do
		local best,cost=nil,math.huge
		for i,node in open do
			if node.cost<cost then best,cost=i,node.cost end
		end
		if not best then break end
		local current=table.remove(open,best)
		for _,node in open do
			local distance=cost+vector.magnitude(current.point-node.point)
			if distance<node.cost and visible(area,current.point,node.point,false) then
				node.cost,node.next=distance,current
			end
		end
	end
	return nodes
end

function refuge.exit(area,from,goal)
	if visible(area,from,goal,true) then return {goal} end
	area.routes = area.routes or routes(area,goal)
	local best,cost,first=nil,math.huge,nil
	local function connect(point)
		local step=vector.magnitude(point-from)
		if step>0 and (not free(area,point.x,point.z) or not visible(area,from,point,true)) then return end
		for _,node in area.routes do
			local distance=step+node.cost+vector.magnitude(node.point-point)
			if distance<cost and visible(area,point,node.point,step==0) then
				best,cost,first=node,distance,if step>0 then point else nil
			end
		end
	end
	connect(from)
	-- First step sideways out of the seat if a table prevents getting
	-- up directly towards any visible corner.
	if not best then
		for _,b in area.obstacles do
			if from.x<b.x0 or from.x>b.x1 or from.z<b.z0 or from.z>b.z1 then continue end
			for _,x in {b.x0-.003,b.x1+.003} do connect(v(x,from.y,from.z)) end
			for _,z in {b.z0-.003,b.z1+.003} do connect(v(from.x,from.y,z)) end
		end
	end
	if not best then return nil end
	local path=if first then {first} else {}
	while best do
		table.insert(path,best.point)
		best=best.next
	end
	return path
end

local turns={0,1,-1,2,-2,3,-3,4,-4,5,-5,6}

-- Old live sessions predate the shared floor plan. Read nearby colliders once
-- on their first alarm and keep those residents inside their immediate area.
local function recoverArea(c,from)
	local area=refuge.area(from.x,from.z,17,17)
	local function collect(tag,all)
		for _,id in world.overlap(from+v(0,.85,0),13,{tag=tag,all=all}) do
			local e=world.get(id)
			if not all and not e.solid then continue end
			local p,size=e.world_pos,e.size
			if p.y-size.y/2>=from.y+1.85 or p.y+size.y/2<=from.y+.12 then continue end
			local s,co=math.abs(math.sin(e.rot.y)),math.abs(math.cos(e.rot.y))
			refuge.block(area,p.x,p.z,size.x*co+size.z*s,size.x*s+size.z*co)
		end
	end
	collect("city",false)
	if not c.building then collect("scenery",true) end
	c.refuge=area
	return area
end

function refuge.plan(pop,c,from,source,id)
	local area=c.refuge or recoverArea(c,from)
	local points, pos, previous = {}, from, nil
	local budget=13+(id%5)
	local spread=((id*37+(pop.seed or 0))%17-8)*math.pi/180
	for _=1,3 do
		local away=pos-source
		local heading=math.atan2(away.x,away.z)+spread
		local best, bestDir, bestReach, bestScore=nil,nil,0,-math.huge
		-- Include the exact aisle directions: some chairs sit close enough
		-- to their desk that the first step must be straight sideways.
		for i=1,#turns+4 do
			local angle=if i<=#turns then heading+turns[i]*math.pi/6 else (i-#turns)*math.pi/2
			local dir=v(math.sin(angle),0,math.cos(angle))
			if previous and vector.dot(previous,dir)<-.12 then continue end
			local reach=clearance(area,pos,dir,budget)
			if reach<.45 then continue end
			local point=pos+dir*reach
			local score=vector.magnitude(point-source)+reach*.15
			if score>bestScore then best,bestDir,bestReach,bestScore=point,dir,reach,score end
			-- A clear run directly away needs no detour search.
			if i==1 and reach>=budget then break end
		end
		if not best or (previous and bestScore<vector.magnitude(pos-source)) then break end
		table.insert(points,best)
		pos,previous,budget=best,bestDir,budget-bestReach
		if budget<.45 then break end
	end
	return points
end

return refuge
