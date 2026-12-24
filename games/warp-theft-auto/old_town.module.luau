-- The street addresses stay stable for missions. Each lane door has
-- its own room, including houses which straddle an old city grid line.
local M = require("kit/masonry")
local F = require("kit/footprint")
local B = require("kit/building")
local shells = require("building_shell")
local art = require("old_town_art")
local rooms = require("old_town_rooms")
local square = require("old_town_square")
local plan = require("old_town_plan")
local belfry = require("old_town_belfry")
local pave = require("old_town_paving")
local facade = require("facade")
local town = {}
local v = vector.create
local Y = v(0,1,0)
local plaster = {"#e6b365","#c87d64","#f3d9a5","#acbca4","#da9d73","#e5c797"}

local function point(lot,x,z)
	local c,s = math.cos(lot.yaw),math.sin(lot.yaw)
	return v(lot.x+c*x+s*z,lot.y,lot.z-s*x+c*z)
end

local function outline(lot,width)
	local corners = F.rect(0,0,width,lot.d)
	local rx,rz = 0,0
	for i,p in corners do
		local q = point(lot,p.x,p.z)
		corners[i] = v(q.x,0,q.z)
		rx,rz = math.max(rx,math.abs(q.x-lot.x)),math.max(rz,math.abs(q.z-lot.z))
	end
	return F.finish(F.add(F.new(),corners)),v(rx,0,rz)
end

local function bounds(lot,r,plan,half)
	r.x0,r.x1 = lot.x-half.x,lot.x+half.x
	r.z0,r.z1 = lot.z-half.z,lot.z+half.z
	r.plan = plan
end

local function annex(s,owner,lot,obstacle)
	lot.plan,lot.half = outline(lot,lot.w)
	lot.door = point(lot,-lot.side*lot.w/2,0)
	local rot = v(0,lot.yaw,0)
	local height=lot.top-lot.y
	lot.shell,lot.base = obstacle(s,lot.x,lot.y+height/2,lot.z,lot.w,height,lot.d,lot.color,nil,{rot=rot})
	bounds(lot,lot.base,lot.plan,lot.half)
	owner.top=math.max(owner.top,lot.top)
	lot.shutter = world.spawn("cube",{pos=lot.door+Y*1.27,rot=rot,size=v(.12,2.54,2),
		color="#325954",solid=false,tag="scenery"})
	table.insert(owner.annexes,lot)
end

local function house(s,owner,lot,obstacle)
	if lot.index==1 then
		local h = lot.top-lot.y-lot.h
		shells.body(owner,lot.color,nil,obstacle(s,lot.x,lot.top-h/2,lot.z,lot.w,h,lot.d,lot.color))
	else
		annex(s,owner,lot,obstacle)
	end
	-- Nested contacts follow the tile pitch to its ridge. The shallower
	-- outlying roofs can use two tiers instead of the market's three.
	-- A single flat box would let a landing helicopter sink through the roof.
	if lot.rise then
		local tiers = if lot.quarter then 2 else 3
		local step = lot.rise/tiers
		for i=1,tiers do
			local width = lot.w*(1-(i-.5)/tiers)
			local proxy,r = obstacle(s,lot.x,lot.top+(i-.5)*step,lot.z,width,step,lot.d,lot.color,nil,
				{rot=v(0,lot.yaw,0),visible=false})
			if lot.yaw~=0 then bounds(lot,r,outline(lot,width)) end
			shells.part(owner,proxy,r)
		end
	end
	facade.lot(s,owner,lot)
	for _,mesh in art.house(lot) do
		world.set(mesh,{pos=v(lot.x,0,lot.z),rot=v(0,lot.yaw,0)})
		table.insert(owner.masonry,mesh)
	end
	table.insert(s.oldTown.houses,lot)
end

local function washing(t,a,b)
	local start = point(a,a.w/2,-1.7)+Y*6.28
	local finish = point(b,-b.w/2,-1.7)+Y*6.28
	local function line(u)
		return start+(finish-start)*u-Y*(2.5*u*(1-u))
	end
	t.lines = {}
	M.begin(function(id) table.insert(t.lines,id) end)
	local colors = {"#f4e3bf","#437a87","#be4d3e","#ffedcd","#d9a646","#e2b6b0","#66826b"}
	for i=1,10 do M.beam(line((i-1)/10),line(i/10),.028,"#584536") end
	for i,color in colors do
		local u = .11+i*.096
		local left,right = line(u-.031),line(u+.031)
		local fall = v(.08,-.7-(i%3)*.22,.13)
		local across = right-left
		local normal = vector.normalize(vector.cross(across,-fall))
		local function cloth(at,w,h,dye)
			M.box(at,across*w,-fall*h,normal*.032,dye)
		end
		local mid = (left+right)*.5
		if i%2==0 then
			cloth(mid+fall*.14,1.22,.28,color)
			cloth(mid+fall*.64,.77,.72,color)
		else
			cloth(mid+fall*.42,1,.84,color)
			cloth(mid+fall*.875,1,.07,"#fff4d8")
			cloth(mid+fall*.955,1,.09,color)
		end
	end
	M.finish()
end

local function districtRow(s,y,name,ix,iz,side,row,groundFloor,obstacle,lotSeed)
	local owner
	for i,site in row do
		local seed = lotSeed(s.seed,ix,iz,270+i+side*7)
		local x,z,index,yaw,w,d,levels = table.unpack(site)
		local lot = {x=x,y=y,z=z,w=w,d=d,h=4.2,index=index,seed=seed,side=side,
			quarter=name,damage=0,yaw=yaw,color=plaster[1+seed%#plaster]}
		if index==1 then
			owner = groundFloor(s,"hotel",x,z,w,d,lot.color,32,seed,"hotel")
			owner.annexes,owner.masonry = {},{}
			lot.id,lot.door = owner.id,owner.door
		else
			-- Vary the individual plots without moving the street junctions.
			lot.w += .32*((seed%71)/70-.5)
			lot.yaw += .054*((seed%53)/52-.5)
			lot.use = if index==3 then "cottage" elseif side<0 then "grocer" else "espresso"
		end
		lot.top = lot.y+lot.h+3.1*levels
		if (i+side+iz)%4~=0 then lot.rise = 1.12+.09*(seed%4) end
		house(s,owner,lot,obstacle)
	end
	facade.finish(owner)
end

function town.build(s,ix,iz,x,y,z,groundFloor,obstacle,lotSeed)
	local name = plan.quarter(ix,iz)
	if name~="market" then
		for i,row in plan.rows[name] do
			districtRow(s,y,name,ix,iz,2*i-3,row,groundFloor,obstacle,lotSeed)
		end
		return
	end
	local t = {x=56,z=112,houses={},rooms={},lanes=plan.lanes,strokes=plan.strokes()}
	s.oldTown = t
	rooms.warm()
	for _,side in {-1,1} do
		local owner
		for index=1,3 do
			local seed = lotSeed(s.seed,0,1,230+index+side*5)
			local u = (seed%997)/997
			local shop = index==2
			local lot = {index=index,side=side,seed=seed,y=y,h=4.2,damage=0,
				color=plaster[1+(index-1+(if side>0 then 3 else 0)+s.seed)%#plaster]}
			if index==1 then
				lot.x,lot.z,lot.yaw = x+side*9,z+11.6,0
				lot.w,lot.d = 11.6+.65*u,11.6
				owner = groundFloor(s,"hotel",lot.x,lot.z,lot.w,lot.d,lot.color,32,seed,"hotel")
				owner.annexes,owner.masonry = {},{}
				owner.market = true
				lot.id,lot.door = owner.id,owner.door
			else
				lot.x = x+side*(if shop then 11.15 else 9.65)+(u-.5)*.8+(if shop then 0 else .8)
				lot.z = z-(if shop then .9 else 12.5)+side*.24
				lot.w,lot.d = (if shop then 9.6 else 11)+.85*u,7.8+.4*(seed%19)/19
				lot.yaw = if shop then .09+.094*u else -.14-.088*u
				lot.use = if not shop then "cottage" elseif side<0 then "grocer" else "espresso"
			end
			-- A shorter west inn and a rooftop garden interrupt the two rows.
			local levels = if index==1 then (if side<0 then 2 else 3)
				elseif shop then 1+seed%2 else (if side<0 then 3 else 1+seed%2)
			lot.top = lot.y+lot.h+3.1*levels
			if index~=3 or side<0 then lot.rise = 1.18+.105*(seed%3) end
			house(s,owner,lot,obstacle)
		end
		facade.finish(owner)
	end
	washing(t,t.houses[2],t.houses[5])
	square.build(s,x,y,z,obstacle)
	belfry.build(s,56,y,112,obstacle,facade)
	pave.build(y)
end

function town.register(t,last)
	for _,lot in t.houses do
		if lot.index==1 then continue end
		last+=1
		lot.id = last
		t.rooms[last] = lot
	end
end

-- Swap a closed shop or house for its walls and furnishings only at the door.
function town.open(stream,lot)
	local ids,panels = {},{}
	local opts = {color=lot.color}
	for _,edge in lot.plan.edges do
		local inset = edge.normal*.1
		local a,b = edge.a-inset,edge.b-inset
		if vector.dot(edge.normal,v(-lot.side*math.cos(lot.yaw),0,lot.side*math.sin(lot.yaw)))>.99 then
			for _,id in B.opening({a=a,b=b},lot.y,lot.h,.2,nil,2,0,2.55,opts) do
				table.insert(ids,id)
			end
		else
			table.insert(ids,B.wall(a,b,lot.y,lot.h,.2,opts))
		end
	end
	rooms.build(lot,ids,panels)
	shells.expose(lot,true)
	lights.room(lot.id,{min=v(lot.x,lot.y,lot.z)-lot.half,max=v(lot.x,lot.y+lot.h,lot.z)+lot.half,
		entities=ids,panels=panels})
	stream.active[lot.id] = ids
	stream.count+=1
end

return town
