local B=require("kit/building")
local M=require("kit/masonry")
local v=vector.create
local X,Y,Z=v(1,0,0),M.up,v(0,0,1)
local stone,cream,iron,brick="#ae9272","#f2ddba","#403838","#ba6048"
local streets={}

local function mass(at,w,h,d,color,kind)
	world.spawn("cube",{pos=at,size=v(w,h,d),color=color,surface=kind,tag="city",solid=true})
end

local function stairs(x,z,base)
	local high=base+2.10
	B.steps(v(x,0,z),v(x,0,z-4.50),base,high,4.48,{color="#cdbaa0",surface=1})
	for _,s in {-1,1} do
		for i=1,7 do
			local height=.30*i+.33
			local p=v(x+s*2.39,base,z-(i-.5)*4.5/7)
			mass(p+Y*height*.5,.34,height,.645,stone,4)
			M.block(p+Y*height,.43,.102,.68,cream)
			if i%2==1 then M.pot(p+Y*(height+.052),.68) end
		end
	end
end

local function gateway()
	local p=v(-2.2,0,10.17)
	for _,s in {-1,1} do
		local post=p+X*(s*2.22)
		mass(post+Y*1.14,.47,2.28,1.15,stone,4)
		M.block(post+Y*2.24,.655,.23,1.34,cream)
		M.block(post+Y*.18,.63,.36,1.30,cream)
		M.pot(post+Z*1.02,1)
	end
	M.arch(p+Y*2.35+Z*.56,X,Z,2.0,1.12)
	M.beam(p+Y*4.33,p+Y*3.48,.04,iron)
	M.turn(p+Y*3.43,.30,.23,0,iron,8)
	M.turn(p+Y*3.03,.15,.4,.21,"#ffd080",8)
	M.turn(p+Y*2.93,.095,.105,.23,iron,8)
end

local function laundry(a,b,phase)
	local last=a
	for i=1,16 do
		local f=i/16
		local pos=a+(b-a)*f-Y*(f*(1-f)*2.2)
		M.beam(last,pos,.019,"#57483c")
		if i>3 and i<15 and i%2==0 then
			local color=({"#fff5d9","#b23c31","#7badae","#f8b451"})[1+(phase+i/2)%4]
			local top=(last+pos)*.5
			local bottom=top-Y*(.46+.42*math.abs(math.cos(i)))-Z*.08
			local r=vector.normalize(pos-last)*.255
			M.face(color,nil,top-r,bottom-r+Z*.11,bottom+r,top+r)
			M.face(color,nil,top+r,bottom+r,bottom-r+Z*.11,top-r)
			M.beam(bottom-r+Z*.11,bottom+r,.028,cream)
		end
		last=pos
	end
end

local function fountain()
	local p=v(1,2.1,.22)
	world.spawn("cube",{pos=p+Y*.31,size=v(2.40,.62,2.40),solid=true,visible=false,tag="city"})
	M.turn(p,1.56,.16,1.56,stone,12)
	M.turn(p+Y*.16,1.22,.44,1.38,"#c49d79",12)
	M.turn(p+Y*.60,1.46,.13,1.46,cream,12)
	M.turn(p+Y*.73,1.30,.009,1.30,"#3f9995",12)
	M.turn(p+Y*.74,.32,.82,.16,stone,10)
	M.turn(p+Y*1.52,.17,.22,.71,cream,12)
	M.turn(p+Y*1.74,.71,.08,.71,stone,12)
	M.turn(p+Y*1.82,.64,.008,.64,"#51acac",12)
	M.turn(p+Y*1.82,.14,.37,.09,cream,8)
	M.turn(p+Y*2.19,.15,.28,0,"#a87148",8)
	for i=0,7 do
		local r=v(math.sin(i*math.pi/4),0,math.cos(i*math.pi/4))
		local prev=p+Y*1.84+r*.65
		for j=1,6 do
			local q=p+Y*(1.84-.031*j*j)+r*(.65+j*.051)
			M.beam(prev,q,.026,"#a8e1db")
			prev=q
		end
	end
end

local function market()
	local p=v(4.79,2.10,1.25)
	mass(p+Y*.475,1.16,.95,3.15,"#895333",5)
	for _,s in {-1,1} do
		M.block(p+Y*1.14+Z*(1.55*s),.08,2.28,.08,iron)
	end
	for i=-4,4 do
		for _,s in {-1,1} do
			local center=p+v(.58*s,2.33,i*.4)
			local slope=X*1.22-Y*(.36*s)
			local color=if i%2==0 then cream else brick
			M.box(center,slope,Y*.05,Z*.399,color)
			M.block(center+v(.60*s,-.28,0),.052,.22,.399,color)
		end
	end
	for i=-2,2 do
		for j=-1,1 do
			M.turn(p+v(j*.32,.95,i*.5),.12,.15,.14,if i%2==0 then "#e38a2c" else "#a64025",8)
		end
	end
end

local function coast()
	world.spawn("cube",{pos=v(0,-8.25,0),size=v(1600,.5,1600),color="#438d9b",surface=7,solid=false})
	-- Sloping, faceted shoreline below the retaining walls. A second,
	-- bluer ridge leaves an open sea horizon to the south.
	local previous,first
	for i=0,80 do
		local a=i*math.pi/40
		local dir=v(math.cos(a),0,math.sin(a))
		local shore=dir*(34+random.range(0,10))-Y*8.01
		local hill=dir*random.range(91,128)+Y*(math.max(0,-dir.z+.34)*random.range(12,21)-7)
		local row={dir*16-Y*.31,dir*(22+math.sin(5*a)*2)-Y*random.range(.86,3.8),shore,
			dir*68-Y*8.3,hill,dir*153-Y*8.3}
		if i==0 then first=row elseif i==80 then row=first end
		if previous then
			for j=1,5 do
				local c=({"#8d994d","#b29972","#538d90","#668886","#77918d"})[j]
				M.face(c,nil,previous[j],row[j],row[j+1])
				M.face(c,nil,previous[j],row[j+1],previous[j+1])
			end
		end
		previous=row
	end
end

function streets.build()
	coast()
	-- Stone landings continue under the houses. Their front edges carry
	-- the lower retaining walls, with two offset flights up to the summit.
	for _,tier in {{8.70,24,0},{-6,8.70,0},{-26,-6,0},{-10.5,4.2,2.10},{-26,-10.5,4.20}} do
		local back,front,y=tier[1],tier[2],tier[3]
		local center=v(0,0,(front+back)*.5)
		local h=y+8.07
		mass(center+Y*(y-h*.5),35,h,front-back,"#bca98e",1)
	end
	for _,s in {-1,1} do
		for _,tier in {{4.2,24,0},{-10.5,4.2,2.1},{-26,-10.5,4.2}} do
			local z=(tier[1]+tier[2])*.5
			mass(v(s*17.31,tier[3]+.36,z),.38,.72,tier[2]-tier[1],stone,4)
			M.block(v(s*17.31,tier[3]+.75,z),.46,.10,tier[2]-tier[1],cream)
		end
	end
	mass(v(0,.39,23.8),35,.78,.4,stone,4)
	mass(v(0,4.59,-25.8),35,.78,.4,stone,4)
	stairs(-2.2,8.7,0)
	stairs(2.9,-6,2.1)
	gateway()
	fountain()
	market()
	laundry(v(-5.36,3.31,17.4),v(1.33,3.46,18.3),2)
	laundry(v(-6.87,5.51,2.7),v(6.75,5.41,2.81),1)
	for _,p in {v(-6.58,0,6.32),v(2.08,0,6.2),v(-5.04,2.1,-7.11),v(6.37,2.1,-7.11),
		v(-11.8,4.2,-11.72),v(13.9,4.2,-11.77),v(11.9,0,16.3),v(-14.6,0,17.6)} do
		mass(p+Y*.36,1.27,.72,1.27,stone,4)
		M.cypress(p+Y*.7,random.range(4.65,7.37))
	end
	M.flush()
end

return streets
