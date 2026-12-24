-- A four-way loggia below a brick campanile. The centre of the piazza
-- already supplies the paving. Only the four piers reach street level.
local M = require("kit/masonry")
local v = vector.create
local X, Y, Z = v(1,0,0), M.up, v(0,0,1)
local brick, fired = "#b95f42", "#a94e37"
local stone, light, shade = "#ddb98b", "#f7e3ba", "#ab835d"
local bronze, brass, ink = "#877043", "#e7ae4c", "#223e42"
local tile, sun, clay = "#c25432", "#ef8451", "#a63e27"
local belfry = {}

-- Fill the wall above a semicircle on both sides, including the curved
-- soffit. The projecting stone ring runs past the spring onto each pier.
local function arcade(c,t,n,r,depth,height,count)
	local back = n*depth
	local function edge(i)
		local a = math.pi*i/count
		local dir = t*math.cos(a)+Y*math.sin(a)
		return c+dir*r, c+t*(r*math.cos(a))+Y*height, dir
	end
	local a,top,u = edge(0)
	for i=1,count do
		local b,cap,w = edge(i)
		M.face(brick,32,a,top,cap,b)
		M.face(fired,32,a-back,b-back,cap-back,top-back)
		M.face(shade,nil,a,b,b-back,a-back)
		local key = 2*i==count+1
		local width = if key then .32 else .212
		local offset = n*(if key then .06 else .036)
		M.face(if key or i%3==0 then light else stone,nil,
			a+offset,a+offset+u*width,b+offset+w*width,b+offset)
		a,top,u = b,cap,w
	end
end

local function dial(c,t,n)
	local function radial(angle) return t*math.cos(angle)+Y*math.sin(angle) end
	local a = t
	for i=1,20 do
		local b = radial(i*math.pi/10)
		M.face(light,nil,c,c+a*1.41,c+b*1.41)
		M.face(brass,nil,c+a*1.41,c+a*1.55,c+b*1.55,c+b*1.41)
		M.face(ink,nil,c+a*1.55,c+a*1.67,c+b*1.67,c+b*1.55)
		a = b
	end
	local function stroke(angle,start,finish,width,offset)
		local u = radial(angle)
		local w = radial(angle+math.pi*.5)*width
		local p = c+n*offset
		M.face(ink,nil,p+u*start-w,p+u*finish-w,p+u*finish+w,p+u*start+w)
	end
	for i=1,12 do
		local quarter = i%3==0
		stroke(i*math.pi/6,if quarter then 1.02 else 1.12,1.31,if quarter then .085 else .046,.02)
	end
	stroke(2.56,-.11,.82,.078,.04)
	stroke(.66,-.16,1.06,.051,.05)
	local pin = c+n*.07
	M.face(brass,nil,pin-Y*.14,pin+t*.14,pin+Y*.14,pin-t*.14)
end

local function bell(p)
	-- A narrow neck, flared bronze skirt and visible clapper. The sky is
	-- visible right through the chamber behind the hanging bell.
	M.block(p+Y*15.46,.21,2.24,.21,ink)
	M.turn(p+Y*12.32,.115,.49,.09,ink,6)
	M.turn(p+Y*12.77,1.04,.13,1.02,brass,9)
	M.turn(p+Y*12.90,1.02,.37,.69,bronze,9)
	M.turn(p+Y*13.27,.69,.97,.50,bronze,9)
	M.turn(p+Y*14.24,.53,.27,.15,brass,9)
end

local function roof(p,n,t)
	local eave = p+Y*16.86+n*3.31
	local peak = p+Y*19.02
	-- Pairs of facets catch the light along the rolls of the tiled roof.
	local a = eave-t*3.31
	M.beam(a,peak,.166,sun)
	for i=1,14 do
		local b = eave+t*(6.62*i/14-3.31)
		local crest = (a+b)*.5+Y*.074
		M.face(if i%4==0 then sun else tile,nil,a,crest,peak)
		M.face(clay,nil,crest,b,peak)
		a = b
	end
end

-- Stone ledges a climber can hold, from the piers to the eaves. The solid
-- tower is 6.14 m wide; the brick stages draw narrower (2.89 and 2.67 m
-- from the centre), so each ledge spans from the brick to the solid face.
local function ledges(s,p,facade)
	local SOLID = 3.07
	for _,n in {X,Z,-X,-Z} do
		local t = v(n.z,0,-n.x)
		local function ledge(u0,u1,top,back,out,kind)
			local len,depth = u1-u0,SOLID+out-back
			local c = p+t*((u0+u1)*.5)+n*(back+depth*.5)+Y*(top-.06)
			local sx,sz = if n.x~=0 then depth else len, if n.x~=0 then len else depth
			M.block(c,sx,.12,sz,light)
			local edge = p+n*(SOLID+out)+Y*top
			facade.register(s,edge+t*u0,edge+t*u1,n,depth,kind)
		end
		-- On the outer faces of the two piers of this side: the lintel band
		-- and a course below the loggia cornice.
		for _,side in {-1,1} do
			local u0,u1 = if side<0 then -3.14 else 1.94,if side<0 then -1.94 else 3.14
			for _,top in {2.84,4.04} do
				local c = p+t*((u0+u1)*.5)+n*3.135+Y*(top-.06)
				M.block(c+n*.04,if n.x~=0 then .1 else 1.2,.12,if n.x~=0 then 1.2 else .1,light)
				local edge = p+n*3.215+Y*top
				facade.register(s,edge+t*u0,edge+t*u1,n,.08,"band")
			end
		end
		facade.register(s,p+n*3.26+Y*5.30-t*3.1,p+n*3.26+Y*5.30+t*3.1,n,.19,"cornice")
		ledge(-2.75,2.75,7.15,2.89,.13,"band")
		-- Beside the clock dial (radius 1.67) and the upper arches the
		-- ledges keep to the corners.
		for _,side in {-1,1} do
			local u0,u1 = if side<0 then -3.0 else 1.85,if side<0 then -1.85 else 3.0
			ledge(u0,u1,9.0,2.89,.13,"band")
			ledge(u0,u1,10.6,2.89,.13,"band")
			ledge(u0,u1,13.65,2.67,.13,"band")
			ledge(u0,u1,15.25,2.67,.13,"band")
		end
		ledge(-2.75,2.75,12.03,2.89,.13,"band")
		facade.register(s,p+n*3.16+Y*16.86-t*2.9,p+n*3.16+Y*16.86+t*2.9,n,.09,"parapet")
	end
end

function belfry.build(s,x,y,z,obstacle,facade)
	local p = v(x,y,z)
	if facade then ledges(s,p,facade) end
	local function solid(at,width,lo,hi)
		obstacle(s,at.x,y+(lo+hi)*.5,at.z,width,hi-lo,width,brick,nil,{visible=false})
	end
	for _,dx in {-1,1} do
		for _,dz in {-1,1} do
			local corner = v(dx,0,dz)
			local pier = p+corner*2.54
			solid(pier,1.19,0,5.04)
			M.block(pier+Y*2.55,1.08,5.10,1.08,brick,32)
			M.block(pier+Y*.20,1.28,.40,1.28,stone,29)
			M.block(pier+Y*2.74,1.27,.20,1.27,light)
			M.block(p+corner*2.79+Y*8.52,.38,6.42,.38,fired,32)
			local post = p+corner*2.18
			M.block(post+Y*14.31,.98,4.68,.98,brick,32)
			M.block(post+Y*14.43,1.15,.20,1.15,light)
		end
	end
	-- The solids leave the full cross passage open. Three successively
	-- smaller contacts approximate the sloped landing surface above.
	solid(p,6.14,5.04,16.86)
	solid(p,4.58,16.86,17.53)
	solid(p,2.56,17.53,18.19)
	solid(p,1.02,18.19,19.02)
	M.block(p+Y*5.17,6.52,.26,6.52,light)
	M.block(p+Y*8.52,5.78,6.44,5.78,brick,32)
	M.block(p+Y*6.28,6.03,.15,6.03,stone)
	M.block(p+Y*11.88,6.24,.30,6.24,light)
	M.block(p+Y*16.72,6.32,.28,6.32,stone)
	for _,n in {X,Z,-X,-Z} do
		local t = v(n.z,0,-n.x)
		arcade(p+n*3.08+Y*2.84,t,n,2,1.08,2.26,11)
		dial(p+n*2.94+Y*9.06,t,n)
		arcade(p+n*2.67+Y*14.53,t,n,1.69,.98,2.12,9)
		roof(p,n,t)
	end
	bell(p)
	M.flush()
end

return belfry
