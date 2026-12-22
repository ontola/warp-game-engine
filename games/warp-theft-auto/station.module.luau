-- The exterior and interior each cost one generated entity. All lettering,
-- notes and pins share the same two immutable batches on every visit.
local room=require("room")
local counter=require("donut_counter")
local shells=require("building_shell")
local station={}
local v=vector.create
local ink,navy,gold,white="#142238","#194467","#ffc351","#fff5d7"
local cork,wood,shadow="#bb7e49","#613f2c","#814f32"
local red,blue,yellow,mint,pink="#c7253a","#85cee5","#ffdf65","#9ee8ba","#ff9f91"
local glyphs={
	[" "]={},
	A={2,5,7,5,5}, B={6,5,6,5,6}, C={7,4,4,4,7}, D={6,5,5,5,6}, E={7,4,6,4,7},
	H={5,5,7,5,5}, I={7,2,2,2,7}, K={5,5,6,5,5}, L={4,4,4,4,7}, M={5,7,7,5,5},
	N={5,7,7,7,5}, O={7,5,5,5,7}, P={7,5,7,4,4}, R={6,5,6,5,5},
	S={7,4,7,1,7}, T={7,2,2,2,2}, U={5,5,5,5,7},
}
local function batch()
	local parts,byColor={},{}
	local function face(color,a,b,c,d)
		local part=byColor[color]
		if not part then
			part={color=color,positions={},normals={},indices={},roughness=.82}
			byColor[color]=part
			table.insert(parts,part)
		end
		local n=vector.normalize(vector.cross(b-a,c-a))
		local k=#part.positions
		for i,p in {a,b,c,d} do
			part.positions[k+i],part.normals[k+i]=p,n
		end
		for _,i in {1,2,3,1,3,4} do table.insert(part.indices,k+i) end
	end
	-- +Z faces the entrance. Coordinates are relative to the sign centre.
	local function plate(color,x,y,z,w,h,angle)
		local co,si=math.cos(angle or 0),math.sin(angle or 0)
		local p,u,t=v(x,y,z),v(co,si,0)*(.5*w),v(-si,co,0)*(.5*h)
		face(color,p-u-t,p+u-t,p+u+t,p-u+t)
	end
	local function box(color,p,w,h,d)
		local x,y,z=v(.5*w,0,0),v(0,.5*h,0),v(0,0,.5*d)
		for _,s in {-1,1} do
			local function side(c,u,t) face(color,c-u-t,c+u-t,c+u+t,c-u+t) end
			side(p+z*s,x*s,y)
			side(p+x*s,y*s,z)
			side(p+y*s,z*s,x)
		end
	end
	local function word(text,color,x,y,z,scale)
		local left=x-(#text*4-1)*scale/2
		for i,letter in string.split(text,"") do
			for r,bits in glyphs[letter] do
				local col=0
				while col<3 do
					if not bit32.btest(bits,4/2^col) then col+=1; continue end
					local start=col
					repeat col+=1 until col==3 or not bit32.btest(bits,4/2^col)
					plate(color,left+(4*i-4+(start+col)*.5)*scale,y+(3-r)*scale,z,(col-start)*scale,scale)
				end
			end
		end
	end
	local function badge(x,y,z,size)
		local function shield(color,s,depth)
			local center=v(x,y,z+depth)
			face(color,center+v(-.48,-.10,0)*s,center+v(.48,-.10,0)*s,
				center+v(.48,.43,0)*s,center+v(-.48,.43,0)*s)
			face(color,center+v(-.06,-.53,0)*s,center+v(.06,-.53,0)*s,
				center+v(.48,-.10,0)*s,center+v(-.48,-.10,0)*s)
		end
		shield(gold,size,0)
		shield(navy,size*.81,.005)
		for i=0,2 do plate(gold,x,y,z+.01,size*.49,size*.12,i*math.pi/3) end
	end
	return parts,plate,box,word,badge,face
end

local function entrance(door)
	local parts,plate,box,word,badge=batch()
	-- Fit over the tower's existing nameplate, just above the brass canopy.
	box(ink,v(0,0,0),8.35,1.34,.08)
	plate(navy,0,0,.045,8.19,1.19)
	word("POLICE",white,0,0,.054,.20)
	for _,s in {-1,1} do
		plate(gold,0,s*.60,.05,8.19,.033)
		badge(s*3.23,0,.055,1.01)
	end
	box(navy,v(0,-.82,1.39),8.78,.24,.055)
	word("MERIDIAN",white,0,-.82,1.43,.035)
	for _,s in {-1,1} do plate(gold,2.4*s,-.82,1.43,3.54,.038) end
	return assert(world.mesh(parts,{pos=door+v(0,3.46,.36),tag="station-sign",solid=false}))
end

-- The bank behind Bank Run fills the southern shop front on Exchange.
local function bank(city)
	local b
	for _,other in city.buildings do if other.x==28 and other.z==-28 then b=other; break end end
	if not b then return end
	local parts,plate,box,word=batch()
	box(ink,v(0,0,0),5.6,1.30,.10)
	plate(navy,0,0,.055,5.44,1.14)
	word("BANK",white,0,0,.064,.17)
	for _,s in {-1,1} do
		plate(gold,0,s*.58,.06,5.44,.035)
		for i=-1,1 do plate(gold,s*(2.05+i*.17),0,.064,.075,.72) end
		plate(gold,s*2.05,.42,.064,.58,.09)
		plate(gold,s*2.05,-.42,.064,.58,.09)
	end
	local id=world.mesh(parts,{pos=v(b.x-b.w/2-.40,.12+3.61,-18),rot=v(0,-math.pi/2,0),tag="bank-sign",solid=false})
	if id and b.structure then shells.trim(b,id) end
end

local function dispatch(pos,desk)
	local parts,plate,box,word,badge=batch()
	box(wood,v(0,0,.045),5.97,2.84,.09)
	plate(cork,0,0,.096,5.78,2.65)
	plate(ink,0,1.055,.10,5.78,.54)
	word("DISPATCH",white,0,1.055,.117,.077)
	for _,s in {-1,1} do
		plate(gold,s*1.88,1.055,.114,1.03,.026)
		badge(s*2.62,1.055,.115,.39)
	end
	box(wood,v(0,-1.36,.135),6,.105,.15)
	-- A centre photograph and two witness photos frame a row of case files.
	-- The coloured notes have a slight tilt and cast an offset paper edge.
	local function paper(x,y,w,h,angle,color,photo)
		local co,si=math.cos(angle),math.sin(angle)
		local function mark(tint,u,t,z,width,height,twist)
			plate(tint,x+co*u-si*t,y+si*u+co*t,z,width,height,angle+(twist or 0))
		end
		mark(shadow,.023,-.032,.103,w,h)
		mark(color,0,0,.113,w,h)
		if photo then
			mark(navy,0,.025,.121,w*.82,h*.77)
			mark(blue,0,.025,.124,w*.79,h*.74)
			mark(ink,0,h*.12,.127,w*.27,h*.29,.09)
			mark(ink,0,-h*.15,.127,w*.59,h*.20)
			mark(red,0,-h*.41,.12,w*.55,.028)
		else
			mark(navy,-w*.10,h*.24,.12,w*.55,.035)
			for i=1,3 do
				local length=w*(if i==3 then .47 else .73)
				mark(wood,-w*.36+length*.5,h*(.19-.145*i),.12,length,.015)
			end
		end
		mark(shadow,.012,h*.43-.009,.135,.071,.071,.4)
		mark(red,0,h*.43,.14,.071,.071,.4)
		mark(white,-.009,h*.43+.008,.143,.019,.019)
	end
	paper(-2.39,.27,.68,.77,.09,white,true)
	paper(-1.61,.39,.57,.53,-.075,yellow)
	paper(-.81,.21,.69,.79,.055,white)
	paper(.11,.18,.84,.93,-.065,white,true)
	paper(1,.32,.6,.62,.096,pink)
	paper(1.81,.19,.68,.86,-.02,white)
	paper(2.51,.39,.51,.51,.14,mint)
	paper(-2.42,-.75,.54,.56,-.11,mint)
	paper(-1.64,-.55,.76,.98,.05,white)
	paper(-.82,-.79,.58,.67,-.11,pink)
	paper(-.06,-.78,.64,.59,.05,blue)
	paper(.88,-.66,.78,.85,-.046,white)
	paper(1.72,-.8,.59,.57,.09,yellow)
	paper(2.47,-.5,.62,.79,-.08,white,true)
	-- Red thread between the three photographs, pinned above the papers.
	local function thread(x,y,u,t)
		plate(red,(x+u)*.5,(y+t)*.5,.138,math.sqrt((x-u)^2+(y-t)^2),.016,math.atan2(t-y,u-x))
	end
	thread(-2.42,.60,-1.66,-.13)
	thread(-1.66,-.13,.14,.58)
	thread(.14,.58,.90,-.29)
	thread(.90,-.29,2.50,-.16)
	-- Direction plaque, paperwork, file binders and brass nameplate.
	local d=desk-pos
	local dir=math.sign(pos.x-desk.x)
	box(navy,d,2.81,.56,.035)
	word("DISPATCH",white,d.x,d.y,d.z+.023,.062)
	plate(gold,d.x+dir*1.15,d.y,d.z+.026,.29,.054)
	for _,s in {-1,1} do
		plate(gold,d.x+dir*1.23,d.y+s*.054,d.z+.026,.16,.053,-s*dir*.76)
	end
	for i,color in {ink,mint,red,navy} do
		local x=1.48+i*.09
		box(color,d+v(x,.75,-.49),.087,.40,.29)
		box(white,d+v(x,.80,-.34),.052,.085,.014)
	end
	for i=1,3 do
		box(white,d+v(-1.65,.53+i*.055,-.48),.43,.053,.31)
		box(if i==2 then blue else gold,d+v(-1.65,.556+i*.055,-.48),.45,.009,.32)
	end
	box(gold,d+v(-.82,.608,-.12),.55,.11,.08)
	return assert(world.mesh(parts,{pos=pos,tag="station-board",solid=false,visible=false}))
end

function station.build(city)
	local b=city.buildings[city.towers[1].rooms[0]]
	local pos,desk,seat=room.stationLayout(b)
	b.stationBoard=dispatch(pos,desk)
	bank(city)
	b.donutCounter=counter.build(batch,seat,b.door)
	city.donutShop={room=b.id,seat=seat}
	city.station={room=b.id,door=b.door,pos=pos,board=b.stationBoard,sign=entrance(b.door)}
end

function station.spawn(city,id)
	local index=(id-1)%4
	local x=(if index%2==0 then -1 else 1)*(if index<2 then .54 else 1.62)
	return city.station.pos+v(x,-2,2.60),0
end

function station.near(city,seat)
	local s=city.station
	if not s or seat.building~=s.room or seat.mode~="walk" or seat.inLift then return false end
	if seat.impact or seat.respawnIn or seat.climb or seat.inAir or seat.traversing or seat.weaponWheelOpen then return false end
	local d=seat.pos-s.pos
	return math.abs(d.x)<3.15 and d.z>0 and d.z<3.60
end

return station
