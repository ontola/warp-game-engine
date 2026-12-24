-- A lot has a street frontage (the inexpensive window preview), a use
-- (what gets built on entry) and a massing (the permanent skyline).
-- Only keep the geometry that is needed by collision or streaming.
local F = require("kit/footprint")
local B = require("kit/building")
local shells = require("building_shell")
local architecture = {}
local v = vector.create
local RIM = "#e1d4ae"

-- Location limits the choices. Each block keeps its own random draw so a
-- new building in another district can't reshuffle its neighbours.
function architecture.program(district, kind, ix, iz, side, draw)
	if kind=="warehouse" then
		return if iz==-1 or (iz>0 and draw<.52) then "factory" else "storage"
	elseif kind=="office" then
		if ix==-1 and iz==-1 then return "headquarters" end
		return if ix==1 and iz==-1 or (ix==0 and draw<.5) then "openOffice" else "meetingOffice"
	elseif district=="Lido Gardens" and iz~=-3 and side==(if draw<.5 then -1 else 1) then
		return "apartment"
	end
	return "hotel"
end

-- A U-shaped home has one street room and two private wings. The notch
-- runs all the way to the pavement. The closed proxies fill only the rooms.
function architecture.court(s,b,depth,obstacle)
	local rear = b.z-b.d/2
	local width = b.w*(.33+.025*(b.seed%5)/4)
	local center = (b.w-width)/2
	local plan = F.add(F.new(),F.rect(b.x,b.z,b.w,b.d),"living")
	local wings = {}
	for _,side in {-1,1} do
		local x,z = b.x+side*center,rear-depth/2
		F.add(plan,F.rect(x,z,width,depth),side)
		local id,hit = obstacle(s,x,b.y+b.h/2,z,width,b.h,depth,b.color,b.surface)
		table.insert(wings,{id=id, hit=hit, x=x, z=z})
	end
	b.court = {plan=F.finish(plan),wings=wings,width=width,offset=center,depth=depth}
end

function architecture.inside(b,pos)
	if b.plan then return F.zoneAt(b.plan,pos.x,pos.z)~=nil end
	if b.court then return F.zoneAt(b.court.plan,pos.x,pos.z)~=nil end
	return math.abs(pos.x-b.x)<b.w/2 and math.abs(pos.z-b.z)<b.d/2
end

-- Extend upper storeys over the same two wings, keeping the roof open
-- to the courtyard. One side steps down by a storey for a terrace.
function architecture.wings(s,b,height,tone,surface,obstacle)
	local c = b.court
	for i,wing in c.wings do
		local h = if i==1+b.seed%2 then height else height-3.1
		local base = b.y+b.h
		shells.part(b,obstacle(s,wing.x,base+h/2,wing.z,c.width,h,c.depth,tone,surface))
		shells.part(b,obstacle(s,wing.x,base+h+.2,wing.z,c.width,.4,c.depth,RIM))
	end
end

local function wedge(x,z,w,d,seed)
	local left,right,back,front=x-w/2,x+w/2,z-d/2,z+d/2
	local plan=F.add(F.new(),F.rect(x,z,w,d))
	-- Two oblique cuts leave a short flat nose facing the street.
	local offset=w*(.37+(seed%17)*.014)
	F.cut(plan,{v(left,0,back),v(left+offset,0,front),v(left,0,front)})
	F.cut(plan,{v(right,0,back),v(right,0,front),v(left+offset+w*.17,0,front)})
	return F.finish(plan)
end

local function rounded(x,z,w,d,seed)
	local r=w*(.29+(seed%7)*.021)
	local points={v(x-w/2,0,z-d/2),v(x+w/2,0,z-d/2)}
	for _,side in {1,-1} do
		local cx=x+side*(w/2-r)
		for i=0,4 do
			local a=(i+(if side==1 then 0 else 4))*math.pi/8
			table.insert(points,v(cx+r*math.cos(a),0,z+d/2-r+r*math.sin(a)))
		end
	end
	return F.finish(F.add(F.new(),points))
end

-- Flight checks use the exact perimeter, once per tier. A landing pad
-- can straddle a roof edge even when its centre is outside the polygon.
function architecture.touches(plan,x,z,r)
	if F.zoneAt(plan,x,z) then return true end
	if r==0 then return false end
	for _,e in plan.edges do
		local dx,dz=e.b.x-e.a.x,e.b.z-e.a.z
		local u=math.clamp(((x-e.a.x)*dx+(z-e.a.z)*dz)/(e.length*e.length),0,1)
		if (x-e.a.x-dx*u)^2+(z-e.a.z-dz*u)^2<=r*r then return true end
	end
	return false
end

-- Geometric facades use the same procedural stone, brick and windows as
-- rectangular neighbours. All meshes and roof contacts are made at init.
function architecture.tower(s,b,shape,w,d,height,tone,surface)
	b.shape=shape
	local a=b.structure
	a.w,a.d,a.h,a.tone,a.surface=w,d,height,tone,surface
	local base=a.base.top
	local plan=(if shape=="flatiron" then wedge else rounded)(b.x,b.z,w,d,b.seed)
	local top=base+height+.4
	local hit={x0=b.x-w/2,x1=b.x+w/2,z0=b.z-d/2,z1=b.z+d/2,top=top,plan=plan}
	table.insert(s.blocks[a.block],hit)
	local body=B.slab(plan,top,height+.4,{color=tone,surface=surface,contact_spacing=.30})
	for i,id in body do
		-- The polygon has one visible mesh. Its inscribed contacts extend
		-- through the cap. Shorten only the visible wall to avoid z-fighting.
		local entity=world.get(id)
		if not entity.solid then
			world.set(id,{pos=v(0,base+height,0),size=v(1,height/(height+.4),1)})
		end
		shells.part(b,id,if i==1 then hit else nil,entity.solid)
	end
	for _,id in B.slab(plan,top,.4,{color=RIM,solid=false,tag="scenery"}) do
		shells.part(b,id)
	end
	return plan
end

return architecture
