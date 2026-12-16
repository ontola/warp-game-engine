-- Each row is surveyed as a series of front and rear boundary points.
-- Both neighbours use the very same (often oblique) party wall.
local F=require("kit/footprint")
local B=require("kit/building")
local M=require("kit/masonry")
local v=vector.create
local up=M.up
local homes={}
local plaster={"#d99361","#f1c57e","#e8b3a0","#b85d45","#edcea2","#d68a5b","#e6af62"}
local paint={"#286761","#546f49","#41657a","#395c56"}
local clay={"#bc5637","#cf7150","#b5553b","#cb6644"}
local travertine="#f1dfba"
local timber="#694231"

local function window(p,t,n,w,h,coat)
	local function block(x,y,z,width,height,depth,color)
		M.box(p+t*x+up*y+n*z,t*width,up*height,n*depth,color)
	end
	block(0,-.045,.076,w+.44,.115,.38,travertine)
	block(0,h+.075,.082,w+.3,.15,.19,travertine)
	block(0,h*.5,.014,.055,h,.06,timber)
	block(0,h*.61,.014,w,.052,.065,timber)
	for _,s in {-1,1} do
		local x=(w*.725+.08)*s
		block(s*(w+.067)*.5,h*.5,.086,.084,h,.146,travertine)
		block(x,h*.5,.154,w*.42,h,.076,coat)
		for i=1,7 do
			block(x,h*(i-.17)/8,.206,w*.37,.037,.052,coat)
		end
		block(x,h*.5,.217,w*.43,.065,.044,timber)
	end
end

local function flowers(p,t,n)
	M.box(p+n*.26-up*.046,t*1.12,up*.215,n*.29,"#ba5636")
	for i=1,13 do
		local q=p+n*(.28+.07*math.sin(4*i))+t*((i-7)*.077)
		M.foliage(q,.148,i,if i%3==0 then "#f0acbe" else "#ce2954")
	end
end

local function door(p,t,n,w,h,coat,id)
	local center=p+n*.17
	for _,s in {-1,1} do
		M.box(center+t*(w*.5+.105)*s+up*(h*.5),t*.205,up*h,n*.235,travertine,4)
	end
	M.box(center+up*(h+.12),t*(w+.59),up*.25,n*.30,travertine)
	-- The door leaf is parked open against the reveal on the inside.
	M.box(p-t*(w*.5-.024)-n*.78+up*(h*.5),t*.075,up*h,n*w,coat,5)
	for i=1,3 do
		M.box(p-t*(w*.5-.071)-n*.78+up*(.17+.98*(i-1)),t*.052,up*.105,n*(w-.12),timber)
	end
	if id%3==0 then
		-- A small coursed arch over the lintel.
		M.arch(center+n*.16+up*(h+.19),t,n,.49,.21)
	end
	local x=p+t*(w*.5+.43)+up*2.08
	M.beam(x,x+n*.46,.058,"#342e2b")
	M.block(x+n*.38-up*.205,.205,.285,.205,"#ffcf76")
	M.turn(x+n*.38-up*.066,.20,.14,0,"#413a35",6)
	for i=1,19 do
		local q=p-t*(w*.5+.39+.13*math.cos(i*.86))+n*.27+up*(.08+i*.146)
		M.foliage(q,.17,i,if i%4==0 then "#e55794" else nil)
	end
end

local function roof(h)
	local y=up*(h.base+h.height)
	local a,b,c,d=h.a+y,h.b+y,h.c+y,h.d+y
	local rise=up*(.82+math.min(h.width,h.depth)*.078)
	local l=(a+b)*.395+(c+d)*.105+rise
	local r=(a+b)*.105+(c+d)*.395+rise
	local color=clay[1+h.id%#clay]
	M.face(color,3,a,d,r,l)
	M.face(color,3,c,b,l,r)
	M.face(color,3,b,a,l)
	M.face(color,3,d,c,r)
	for _,pair in {{a,l},{b,l},{d,r},{c,r},{l,r}} do
		M.beam(pair[1],pair[2],.155,"#d98258")
	end
	-- The underside of the roof is visible from upstairs.
	M.face(timber,5,a,b,c,d)
	local flue=(a*2+b*4+c+d)/8
	M.block(flue+up*.86,.64,1.94,.53,h.color,2)
	M.block(flue+up*1.83,.76,.13,.65,travertine)
	M.block(flue+up*2.0,.48,.27,.39,"#613f36")
	M.block(flue+up*2.16,.83,.14,.67,color)
end

local function facade(e,h,front)
	local n=e.normal
	local t=v(n.z,0,-n.x)
	local center=(e.a+e.b)*.5
	local look={color=h.color,surface=2}
	local function row(base,height,upper)
		local bays=if front then 3 elseif e.length>7 then 2 else 1
		for i=1,bays do
			local a=e.a+(e.b-e.a)*((i-1)/bays)
			local b=e.a+(e.b-e.a)*(i/bays)
			local p=(a+b)*.5+up*base
			local entrance=front and i==2 and not upper
			local w=if entrance then 1.56 else 1.03
			local bottom=if entrance then 0 else .92
			local top=if entrance then 2.36 else 2.29
			B.opening({a=a,b=b,normal=n,length=e.length/bays},base,height,.24,nil,w,bottom,top,look)
			if entrance then
				door(p,t,n,w,top,h.paint,h.id)
			else
				window(p+up*bottom,t,n,w,top-bottom,h.paint)
				if front and (i+h.id)%2==0 then flowers(p+up*bottom,t,n) end
			end
			if not entrance and not upper then
				M.box(p+up*.184+n*.11,t*(e.length/bays),up*.367,n*.116,"#b09a80",4)
			end
		end
	end
	if h.gallery then
		row(h.base,3.05,false)
		row(h.base+3.05,h.height-3.05,true)
		M.box(center+n*.13+up*(h.base+2.94),t*e.length,up*.135,n*.23,travertine)
	else row(h.base,h.height,false) end
	for i,color in {timber,"#a44832"} do
		M.box(center+n*(.11+i*.057)+up*(h.base+h.height-.22+i*.117),t*(e.length+.24),up*.129,n*(.22+i*.13),color)
	end
end

local function terrace(town,base,markers)
	local plan=F.new()
	local building=B.new()
	table.insert(town.rows,building)
	for i=1,#markers-1 do
		local m,k=markers[i],markers[i+1]
		local a,b=v(m[1],0,m[2]),v(m[3],0,m[4])
		local d,c=v(k[1],0,k[2]),v(k[3],0,k[4])
		local id=#town.homes+1
		local t=vector.normalize(d-a)
		local n=v(-t.z,0,t.x)
		local depth=math.min(vector.dot(a-b,n),vector.dot(d-c,n))
		local gallery=m[5]=="gallery"
		local h={id=id,base=base,kind=m[5],gallery=gallery,a=a,b=b,c=c,d=d,
			door=(a+d)*.5+up*base,t=t,n=n,width=vector.magnitude(d-a),depth=depth,
			height=if gallery then 6.14 else random.range(3.55,4.81),
			color=plaster[1+(id*3)%#plaster],paint=paint[random.int(1,#paint)]}
		town.homes[id]=h
		F.add(plan,{a,b,c,d},id)
		if gallery then town.gallery=id; h.building=building end
	end
	F.finish(plan)
	B.level(building,plan,base,6.14)
	for _,e in plan.edges do
		local h=town.homes[e.zone]
		if e.other then
			local k=town.homes[e.other]
			local lower,taller=if h.height<k.height then h else k,if h.height<k.height then k else h
			B.wall(e.a,e.b,base,lower.height,.24,{color="#efcc99",surface=2})
			B.wall(e.a,e.b,base+lower.height,taller.height-lower.height,.24,{color=taller.color,surface=2})
			town.partyWalls+=1
		else
			local front=vector.dot(e.normal,h.n)>.999
			facade(e,h,front)
			if front then roof(h) end
		end
	end
end

function homes.build(town)
	town.rows={}
	-- The bend of each lane changes with the seed. Front and back lines
	-- diverge to make tapered rooms and wedge-shaped plots.
	local turn=random.range(-.42,.42)
	terrace(town,0,{
		{-5.75,22,-13,22,"home"},{-5.20+turn,15.8,-13.6,16.3,"shop"},{-5.4,9.3,-13.3,9.4},
	})
	terrace(town,0,{
		{1.7,9.3,10.4,9.4,"shop"},{.74+turn,15.4,9.2,15.1,"home"},{2.5,22,10.4,22},
	})
	terrace(town,2.1,{
		{-6.6,4.1,-15.6,4.0,"shop"},{-7.5+turn,-2.45,-15.1,-2.8,"home"},{-5.8,-9.6,-16.2,-9.5},
	})
	terrace(town,2.1,{
		{7,-9.5,15.7,-9.8,"home"},{7.8+turn,-2.8,15.3,-2,"shop"},{6.35,4,16,4.1},
	})
	terrace(town,4.2,{
		{-13,-13.4,-14.5,-21.6,"home"},{-2.4,-14,-1.7,-23.7,"gallery"},
		{8.2,-14,7.6,-23.7,"home"},{15.5,-13.2,16.1,-21.8},
	})
	M.flush()
end

return homes
