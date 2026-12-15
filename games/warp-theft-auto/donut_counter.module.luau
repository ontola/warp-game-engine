-- Static fittings for Port Donuts. Build the two signs once, then stream
-- the counter display with the shop's colliders and room lighting.
local counter={}
local v=vector.create
local cherry,cream,lemon,mint="#a3224a","#fff0d6","#ffca62","#56c4b8"
local dough,pink,coffee,glaze="#c77634","#ff639e","#542e30","#ffdf9a"

-- A glazed ring facing the window. Roll both rims back towards the rack.
local function donut(face,p,r,icing)
	local function point(a,u,d)
		return p+v(math.cos(a)*u,math.sin(a)*u,d)*r
	end
	for i=1,16 do
		local a,b=(i-1)*math.pi/8,i*math.pi/8
		local function band(color,inner,front,outer,back)
			face(color,point(a,inner,front),point(a,outer,back),point(b,outer,back),point(b,inner,front))
		end
		band(dough,.30,-.24,.32,.11)
		band(icing,.32,.11,.52,.30)
		band(icing,.52,.30,.80,.28)
		band(icing,.80,.28,1,.04)
		band(dough,1,.04,.96,-.24)
	end
end

local function fascia(batch,pos)
	local parts,plate,box,word,_,face=batch()
	box(cherry,v(0,0,0),5.65,1.02,.16)
	for _,s in {-1,1} do
		plate(lemon,0,s*.457,.086,5.55,.034)
		donut(face,v(s*2.35,0,.155),.30,pink)
	end
	word("PORT DONUTS",cream,0,0,.09,.09)
	return assert(world.mesh(parts,{pos=pos,tag="donut-sign",solid=false}))
end

function counter.build(batch,seat,door)
	fascia(batch,v(seat.x,door.y+3.31,door.z+.15))
	local parts,plate,box,word,_,face=batch()
	-- The glazed case, a service opening and a striped valance.
	box(cherry,v(0,2.38,-3.90),6.1,1.10,.15)
	word("PORT DONUTS",cream,-.23,2.38,-3.812,.087)
	for i=-10,10 do
		box(if i%2==0 then cream else cherry,v(i*.30,3.04,-3.30),.30,.26,1.31)
	end
	for _,s in {-1,1} do
		plate(lemon,0,2.38+s*.47,-3.81,5.98,.036)
		donut(face,v(s*2.59,2.38,-3.71),.35,pink)
		box(cherry,v(0,.51+s*.35,-1.88),5.72,.10,.03)
		box(cream,v(s*1.72,1.37,-2.62),2.22,.55,.09)
		for row=0,1 do
			box(coffee,v(s*1.72,1.115+row*.251,-2.36),2.24,.034,.59)
			for i=1,8 do
				local color=({pink,coffee,glaze,mint})[1+(i+row*2)%4]
				donut(face,v(s*1.72+(i-4.5)*.27,1.247+row*.251,-2.16),.115,color)
			end
		end
		box(lemon,v(s*1.72,1.648,-2.39),2.25,.04,.57)
	end
	-- Coffee with a paper sleeve, lid and two napkins on the near table.
	local cup=v(.39,.788,.73)
	for i=1,16 do
		local a,b=(i-1)*math.pi/8,i*math.pi/8
		local function point(u,r,y)
			return cup+v(math.cos(u)*r,y,math.sin(u)*r)
		end
		local function band(color,r1,y1,r2,y2)
			face(color,point(a,r1,y1),point(a,r2,y2),point(b,r2,y2),point(b,r1,y1))
		end
		band(cream,.042,0,.046,.035)
		band(cherry,.046,.035,.053,.104)
		band(cream,.053,.104,.056,.14)
		band(coffee,.059,.14,.059,.153)
		band(coffee,.059,.153,.002,.153)
	end
	box(mint,v(-.34,.790,.71),.245,.006,.178)
	box(cream,v(-.312,.797,.702),.222,.008,.176)
	return assert(world.mesh(parts,{pos=seat,tag="donut-counter",solid=false,visible=false}))
end

return counter
