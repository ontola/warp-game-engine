-- Two layers of hand-cut paper: the back of the dollhouse and its overhanging
-- roof. Only the fascia sits ahead of the existing row of roof bricks.
local Cut = require("lib/cut-paper")
local M = {}

local function paint(b,c,p,z,stock)
	local tri=Cut.triangles(p)
	if stock then
		Cut.face(b,"#654b46",p,tri,.026,-.058,z-.024,b.surface,false)
		Cut.face(b,"#c09365",p,tri,.015,-.030,z-.012,b.surface,false)
	end
	Cut.face(b,c,p,tri,0,0,z,b.surface,false)
end

local function oval(b,c,x,y,rx,ry,z)
	local p={}
	for i=0,15 do local a=i*math.pi/8;table.insert(p,x+rx*math.cos(a));table.insert(p,y+ry*math.sin(a)) end
	paint(b,c,p,z)
end

local function stroke(b,c,x,y,X,Y,width,z)
	local dx,dy=X-x,Y-y
	local s=width*.5/math.sqrt(dx*dx+dy*dy)
	local nx,ny=-dy*s,dx*s
	paint(b,c,{x-nx,y-ny,X-nx,Y-ny,X+nx,Y+ny,x+nx,y+ny},z)
end

local function card(clock,draw)
	local b={layers={},byColor={},surface=88+clock}
	draw(b)
	local id,err=world.mesh(b.layers,{visible=false,solid=false,tag="hearth-cutout"})
	assert(id,err)
	return id
end

local colors={
	hearth={tile={"#b85c50","#bd6653","#a74d48","#c87860"},edge="#733f42", wood="#aa7255",plaster="#d8ae7e",gable="#d8a576"},
	room={tile={"#617f94","#7593a1","#57778c","#789598"},edge="#455666",wood="#94715e",plaster="#d6b590",gable="#d7bb8e"},
	workshop={tile={"#5f8276","#739283","#557b74","#829b80"},edge="#445954",wood="#977157",plaster="#c9aa83",gable="#d4ab7a"},
}

local function dormer(b,x,y,r)
	oval(b,"#754f44",x,y,r*1.14,r*1.14,.126)
	oval(b,"#edcc92",x,y,r,r,.138)
	oval(b,"#5b5e5e",x,y,r*.79,r*.78,.149)
	oval(b,"#ffc970",x,y,r*.66,r*.65,.158)
	stroke(b,"#8d644b",x-r*.72,y,x+r*.71,y,.046,.169)
	stroke(b,"#8d644b",x,y-r*.71,x,y+r*.70,.042,.171)
end

local function garland(b,x,y,side)
	stroke(b,"#68745a",x,y,x+.095*side,y+.42,.035,.109)
	stroke(b,"#68745a",x+.095*side,y+.42,x-.045*side,y+.82,.033,.110)
	for i=0,4 do
		local yy=y+.09+i*.15
		local xx=x+.04*side
		local dx=(if i%2==0 then -1 else 1)*side*.16
		paint(b,if i%2==0 then "#789271" else "#627d67",{xx,yy,xx+dx*.32,yy+.112,xx+dx,yy+.14,xx+dx*.79,yy+.045},.113)
	end
end

local function roof(b,kind,w)
	local c=colors[kind]
	local grand=kind=="hearth"
	local peak=if grand then 5.96 elseif kind=="room" then 5.38 else 5.20
	local apex=if grand then 1.65 else 1.38
	local foot=if grand then 3.42 else 2.88
	local ridge=w-1.74
	-- A slightly wonky stack, with the mortar and flue cut as separate strata.
	local chimney=w-1.92
	paint(b,"#875954",{chimney-.31,4.59,chimney+.32,4.59,chimney+.37,peak+.22,chimney-.26,peak+.25},.013,true)
	paint(b,"#b97968",{chimney-.19,4.81,chimney+.29,4.85,chimney+.31,peak+.15,chimney-.21,peak+.16},.022)
	for j=0,2 do local yy=peak-.45+j*.24
		stroke(b,"#e1aa84",chimney-.22,yy,chimney+.29,yy+.023,.031,.033)
		local xx=chimney+(if j%2==0 then .04 else -.08)
		stroke(b,"#df9f7e",xx,yy+.025,xx+.01,yy+.17,.030,.034)
	end
	paint(b,"#78514b",{chimney-.37,peak+.17,chimney+.43,peak+.16,chimney+.44,peak+.36,chimney-.39,peak+.37},.042,true)
	paint(b,"#ce9277",{chimney-.36,peak+.30,chimney+.42,peak+.29,chimney+.40,peak+.40,chimney-.34,peak+.40},.053)
	-- The ridge recedes to the right, exposing a plane of scalloped red tiles.
	paint(b,c.edge,{-.26,3.54,apex-.07,peak+.06,ridge,peak-.07,w+.25,3.66,w+.31,3.47,foot,3.38,.05,3.36},.060,true)
	paint(b,c.gable,{-.01,3.54,apex,peak-.11,foot-.01,3.54},.067)
	for i=0,4 do
		local x=.48+i*.46
		local y=if x<apex then 3.54+(peak-3.66)*x/apex else 3.54+(peak-3.66)*(foot-x)/(foot-apex)
		if y>3.64 then stroke(b,"#bc8d66",x,3.58,x+.02,y-.10,.026,.076) end
	end
	local n=if grand then 7 else 6
	for row=0,3 do
		local top=row/4
		local bottom=(row+1)/4
		local startT=apex+(foot-apex)*top
		local startB=apex+(foot-apex)*bottom
		local endT=ridge+(w+.20-ridge)*top
		local endB=ridge+(w+.20-ridge)*bottom
		local yT=peak+(3.67-peak)*top
		local yB=peak+(3.67-peak)*bottom
		local cuts={0}
		for j=1,n do local f=(j-(if row%2==0 then 0 else .44))/n; if f<.985 then table.insert(cuts,f) end end
		table.insert(cuts,1)
		for j=1,#cuts-1 do
			local l,r=cuts[j],cuts[j+1]
			local x1,x2=startT+(endT-startT)*l,startT+(endT-startT)*r
			local x3,x4=startB+(endB-startB)*r,startB+(endB-startB)*l
			local edgeY=yB-.053*(.4+((j*3+row)%4)/4)
			local dz=.083+(3-row)*.005
			paint(b,c.tile[(j*3+row*2)%4+1],{x1+.013,yT-.094*l,x2-.012,yT-.097*r,x3-.012,yB-.090*r+.041,x4+(x3-x4)*.68,edgeY-.092*r,x4+.022,yB-.090*l+.014},dz)
			if (j+row)%3==0 then stroke(b,"#d6a17d",x4+(x3-x4)*.23,yB-.067*l+.083,x4+(x3-x4)*.63,yB-.068*r+.058,.025,dz+.002) end
		end
	end
	paint(b,c.edge,{-.33,3.52,-.30,3.72,apex-.075,peak+.12,apex+.05,peak+.14,foot+.17,3.58,foot-.02,3.46,apex,peak-.12},.111,true)
	stroke(b,"#deb48c",-.20,3.61,apex,peak+.014,.060,.122)
	stroke(b,"#e1b58b",apex,peak+.007,foot+.012,3.60,.060,.122)
	if kind=="workshop" then
		-- An anvil hangs from a forged hook above the joiner's bench.
		local sy=4.31
		stroke(b,"#72574b",apex-.32,sy+.40,apex+.34,sy+.40,.072,.126)
		stroke(b,"#876b51",apex-.23,sy+.4,apex-.23,sy+.20,.037,.131)
		stroke(b,"#876b51",apex+.24,sy+.4,apex+.24,sy+.20,.037,.131)
		paint(b,"#64807b",{apex-.47,sy+.20,apex+.45,sy+.22,apex+.48,sy-.18,apex+.28,sy-.28,apex-.35,sy-.26,apex-.48,sy-.14},.14,true)
		paint(b,"#f1cc86",{apex-.33,sy+.09,apex+.27,sy+.10,apex+.26,sy+.01,apex+.14,sy-.05,apex+.122,sy-.12,apex+.22,sy-.17,apex-.17,sy-.17,apex-.08,sy-.11,apex-.09,sy-.01,apex-.24,sy+.018},.156)
	else
		local cy=4.24+(peak-5.2)*.28
		dormer(b,apex,cy,if grand then .36 else .27)
		if grand then
			for i=0,2 do local xx=apex-.22+i*.22; local yy=cy+.56+(if i==1 then .12 else 0)
				paint(b,"#ab714f",{xx-.068,yy,xx,yy+.095,xx+.065,yy,xx,yy-.082},.132)
			end
		end
	end
	-- The actual brick top course lives behind this sawn fascia.
	paint(b,"#634c47",{-.15,3.52,w+.21,3.55,w+.13,3.10,w-.06,3.03,.13,3.05,-.13,3.17},.114,true)
	paint(b,c.wood,{-.14,3.49,w+.14,3.53,w+.10,3.36,.00,3.31},.132)
	stroke(b,"#d3a379",.16,3.43,w-.09,3.47,.035,.138)
	for j=0,math.floor(w)-1 do
		local x=j+.46
		paint(b,"#8b6654",{x-.13,3.32,x+.13,3.32,x+.09,3.09,x,3.02,x-.08,3.13},.139)
	end
	if grand then
		local lastX,lastY=.32,3.30
		for i=1,10 do
			local f=i/10
			local x=.32+(w-.64)*f
			local y=3.30-.26*math.sin(math.pi*f)
			stroke(b,"#e4c69c",lastX,lastY,x,y,.031,.148)
			lastX,lastY=x,y
		end
	end
end

local function window(b,x,y,r)
	-- Arched panes in wooden casements, with separate shutters and a sill.
	local w,h=.80*r,1.14*r
	paint(b,"#725647",{x-w*.58,y,x+w*.58,y,x+w*.59,y+h*.68,x+w*.42,y+h*.96,x+w*.16,y+h*1.08,x-w*.16,y+h*1.08,x-w*.45,y+h*.98,x-w*.58,y+h*.70},.060,true)
	paint(b,"#d7b783",{x-w*.47,y+.08,x+w*.46,y+.08,x+w*.46,y+h*.69,x+w*.31,y+h*.93,x,y+h*1.00,x-w*.31,y+h*.92,x-w*.46,y+h*.67},.077)
	paint(b,"#e6a959",{x-w*.37,y+.15,x+w*.37,y+.15,x+w*.37,y+h*.68,x+w*.24,y+h*.85,x,y+h*.90,x-w*.27,y+h*.84,x-w*.37,y+h*.65},.087)
	stroke(b,"#876449",x,y+.12,x,y+h*.90,.049,.097)
	stroke(b,"#876449",x-w*.37,y+h*.51,x+w*.37,y+h*.51,.054,.098)
	for side=-1,1,2 do
		local sx=x+side*w*.58
		paint(b,"#517872",{sx,y+.14,sx+side*.20,y+.22,sx+side*.18,y+h*.79,sx,y+h*.76},.095,true)
		stroke(b,"#8ea28b",sx+side*.06,y+.30,sx+side*.07,y+h*.66,.027,.107)
	end
	paint(b,"#a47855",{x-w*.65,y+.09,x+w*.69,y+.09,x+w*.62,y-.015,x-w*.62,y-.045},.113)
end

local function inside(b,kind,w)
	local c=colors[kind]
	paint(b,c.plaster,{.18,.98,w-.18,.98,w-.20,3.20,.18,3.19},0)
	paint(b,"#be9772",{.20,.99,w-.18,.99,w-.20,1.24,.19,1.21},.010)
	for _,x in {.45,w-.47} do
		stroke(b,c.wood,x,1.0,x+.035,3.30,.16,.03)
		stroke(b,c.wood,x,2.52,x+(if x<1 then .60 else -.60),3.12,.115,.031)
	end
	if kind=="workshop" then
		window(b,1.34,1.56,.86)
		stroke(b,"#976e4d",3.9,2.64,5.08,2.65,.105,.055)
		for i=0,2 do
			local x=4.05+i*.36
			stroke(b,"#635b52",x,2.62,x-.04,2.13+i*.08,.05,.068)
			if i==1 then stroke(b,"#bca077",x-.17,2.15,x+.10,2.1,.084,.071) end
		end
		-- The bench is set into its own physical tiles. A handsaw and
		-- mallet stand out against the pale plaster at ordinary play scale.
		paint(b,"#aba894",{4.03,2.52,4.18,2.47,4.14,2.00,4.08,1.93,4.07,2.04,4.02,2.00,4.02,2.12,3.98,2.09},.073)
		paint(b,"#92664f",{4.00,2.56,4.05,2.68,4.19,2.65,4.23,2.56,4.15,2.49},.079)
		stroke(b,"#b78d65",4.76,2.60,4.71,2.15,.064,.073)
		stroke(b,"#7f7770",4.56,2.17,4.87,2.11,.14,.077)
		stroke(b,"#835c42",1.94,1.52,4.0,1.51,.19,.175)
		stroke(b,"#966d54",2.13,1.46,2.12,1.01,.12,.166)
		stroke(b,"#966d54",3.77,1.45,3.78,1.01,.13,.166)
		paint(b,"#687a73",{2.37,1.64,2.69,1.60,2.81,1.54,3.02,1.55,3.03,1.65,2.96,1.74,2.60,1.74},.18)
	elseif kind=="room" then
		window(b,1.49,1.41,.99) window(b,4.43,1.42,.97)
		for _,xx in {1.49,4.43} do
			for _,side in {-1,1} do
				paint(b,"#b77374",{xx+side*.36,2.35,xx+side*.21,2.50,xx+side*.12,2.51,xx+side*.21,2.22,xx+side*.26,2.11,xx+side*.38,1.71},.103)
				stroke(b,"#e3b68c",xx+side*.23,2.13,xx+side*.32,2.13,.027,.107)
			end
		end
		stroke(b,"#9f7456",2.5,2.50,3.41,2.50,.085,.077)
		for i=0,2 do
			local x=2.58+i*.20
			paint(b,({"#a85d55","#758c78","#a48562"})[i+1],{x,2.53,x+.14,2.53,x+.13,2.76+i*.07,x+.01,2.77+i*.07},.079)
		end
	else
		window(b,1.49,1.49,.97) window(b,w-1.49,1.49,.97)
		garland(b,.68,1.91,1) garland(b,w-.68,1.95,-1)
		-- The kettle on the mantle is one low silhouette below the bunting.
		oval(b,"#6e7468",3.04,2.55,.14,.10,.197)
		paint(b,"#798077",{2.88,2.59,2.78,2.65,2.79,2.69,2.88,2.65,2.96,2.62},.198)
		stroke(b,"#797a6b",3.01,2.61,3.01,2.72,.030,.198)
		stroke(b,"#797a6b",3.01,2.72,3.13,2.70,.030,.198)
		stroke(b,"#797a6b",3.13,2.70,3.16,2.60,.030,.198)
		-- An iron-black hearth arch sits in front of the three editable
		-- hearth tiles. The masonry and mantle give the fire a real recess.
		local x=w*.5
		paint(b,"#945d4a",{x-.95,1.01,x+.95,1.01,x+.86,1.65,x+.65,2.04,x+.34,2.25,x-.36,2.26,x-.68,2.09,x-.89,1.77},.148,true)
		paint(b,"#47363b",{x-.64,1.02,x+.64,1.02,x+.62,1.60,x+.43,1.86,x+.16,2.00,x-.17,1.99,x-.45,1.86,x-.61,1.62},.157)
		stroke(b,"#885d48",x-.50,1.07,x+.39,1.22,.13,.172)
		stroke(b,"#b07b50",x-.43,1.22,x+.49,1.07,.115,.176)
		for i=0,6 do
			local a=math.pi*(.05+.9*i/6)
			local X,Y=x+.72*math.cos(a),1.49+.59*math.sin(a)
			stroke(b,"#e1b18b",X,Y,X+.14*math.cos(a),Y+.16*math.sin(a),.044,.162)
		end
		paint(b,"#73534a",{x-1.08,2.24,x+1.05,2.26,x+.98,2.38,x-1.03,2.38},.169,true)
		stroke(b,"#c58d62",x-.97,2.35,x+.96,2.35,.043,.177)
	end
end

local function flag(b,color)
	paint(b,color,{-.006,-.020,.38,-.055,.27,-.32,.19,-.46,.082,-.30},.018,true)
	stroke(b,"#e9c796",.021,-.063,.35,-.091,.033,.031)
end

local function flame(b)
	paint(b,"#c55744",{-.46,.02,-.51,.22,-.39,.40,-.40,.62,-.20,.50,-.13,.77,.03,1.00,.024,.72,.19,.54,.30,.71,.36,.44,.49,.28,.46,.07,.29,-.012,-.11,-.028},.022,true)
	paint(b,"#f0a74c",{-.32,.06,-.34,.27,-.18,.42,-.14,.64,-.036,.49,.09,.75,.13,.48,.29,.34,.32,.13,.18,.036},.035)
	paint(b,"#f9d984",{-.17,.04,-.18,.20,-.057,.37,.025,.52,.049,.30,.15,.23,.17,.066},.047)
end

local function fuel(b,stone)
	if stone then
		for i,d in {{-.27,.14,.27,.15},{.21,.17,.30,.19},{.01,.36,.20,.14}} do
			local x,y,rx,ry=table.unpack(d)
			paint(b,({"#868a81","#6d7f7e","#9c9b8b"})[i],{x-rx,y-ry*.68,x-rx*.82,y+ry*.35,x-rx*.25,y+ry,x+rx*.48,y+ry*.80,x+rx,y+ry*.08,x+rx*.72,y-ry*.85},.025*i,true)
		end
	else
		for i,d in {{-.23,.16},{.18,.14},{.0,.37}} do
			local x,y=d[1],d[2]
			paint(b,"#956445",{x-.22,y-.10,x+.27,y-.15,x+.35,y+.02,x+.25,y+.11,x-.14,y+.14},.027*i,true)
			oval(b,"#d7aa73",x-.16,y+.012,.125,.119,.027*i+.010)
			oval(b,"#9c7355",x-.16,y+.012,.059,.054,.027*i+.013)
		end
	end
end

function M.new(kind:string,clock:number)
	local w=if kind=="hearth" then 7 else 6
	local r={
		roof=card(clock,function(b) roof(b,kind,w) end),
		back=card(clock,function(b) inside(b,kind,w) end),
	}
	if kind=="hearth" then
		r.fire=card(clock,flame)
		r.logs=card(clock,function(b) fuel(b,false) end)
		r.stone=card(clock,function(b) fuel(b,true) end)
		r.lamps=card(clock,function(b)
			for _,x in {1.49,w-1.49} do
				for _,d in {{-.16,2.20},{.10,1.88}} do
					stroke(b,"#ffe5a1",x+d[1],d[2],x+d[1]+.067,d[2]+.090,.035,.017)
				end
				oval(b,"#ffdf95",x,1.62,.043,.055,.018)
			end
		end)
		r.flags={}
		for i,color in {"#be6558","#598e88","#dbaf59","#82749a","#c46d56"} do
			r.flags[i]=card(clock,function(b) flag(b,color) end)
		end
	end
	return r
end

-- Scenery tacked behind the yard. The harvestable coppice is on the
-- playable plane further out, beyond the fence at either end of the plot.
local function garden(b)
	for _,side in {-1,1} do
		for i=0,3 do
			local x=side*(8.4+i*2.9)
			local bottom=-.42
			local top=5.1+math.sin(11*i+side)*1.15
			stroke(b,"#65514c",x,bottom,x-.1*side,top,.43,0)
			for j=-1,1,2 do
				stroke(b,"#65514c",x,top-2.6,x+j*1.1,top-.69,.15,.01)
				local c=if j<0 then "#41645c" else "#52765d"
				oval(b,c,x+j*1.13,top-.36,1.52,1.30,.05*i+.02)
			end
			oval(b,if i%2==0 then "#678853" else "#728859",x-.23,top+.57,1.59,1.43,.05*i+.03)
			for j=0,4 do
				local tx,ty=x+1.25*math.sin(2.44*j+i),top+math.cos(2.44*j+i)
				paint(b,"#8e9e63",{tx-.18,ty,tx,ty+.05,tx+.19,ty+.24,tx-.05,ty+.18},.05*i+.04)
			end
		end
		-- A hand-painted paling with uneven stakes and seed heads.
		for i=0,14 do
			local x=side*(4.4+i*.71)
			local h=.84+.18*math.sin(i*12.3+side)
			local lean=.09*math.sin(i*7.7)
			paint(b,if i%3==0 then "#ac8861" else "#9c7959",
				{x-.14,-.38,x+.14,-.35,x+.15+lean,h,x+lean,h+.13,x-.12+lean,h-.03},.33)
			if i%2==0 then
				local tx=x-.34
				stroke(b,"#727b3c",tx-.12,-.19,tx,h-.21,.06,.42)
				paint(b,"#7e8d49",{tx-.07,.05,tx-.29,.25,tx-.36,.52,tx-.15,.42},.44)
				oval(b,if i%4==0 then "#f5d276" else "#e2d5a5",tx,h-.17,.13,.134,.46)
				oval(b,"#c48539",tx+.025,h-.17,.058,.06,.475)
			end
		end
		stroke(b,"#805b49",side*4.15,.42,side*14.77,.57,.145,.36)
		stroke(b,"#c09963",side*4.15,.49,side*14.77,.64,.035,.37)
	end
end

local function hanging(b,moon)
	-- Cream cotton thread and a bent paper crescent or sun.
	stroke(b,"#bbac89",0,1.09,0,13,.024,0)
	if moon then
		paint(b,"#f8e095",{.32,1.4,-.37,1.25,-.97,.80,-1.15,.11,-1.02,-.6,-.53,-1.06,.08,-1.24,.8,-1.13,1.28,-.73,.54,-.74,.07,-.49,-.28,-.02,-.31,.53,-.12,1.04},.025,true)
		paint(b,"#ffefc1",{-.24,1.12,-.86,.75,-1.03,.12,-.88,-.54,-.80,.08,-.66,.62},.04)
		for j,pt in {{1.32,.93},{-2.51,-.85},{4.24,-1.3},{10.4,.21},{13.6,-1.14},{17.3,.52}} do
			local x,y=pt[1],pt[2]
			stroke(b,"#988e7a",x,y,x,10,.015,0)
			paint(b,"#f3d37d",{x,y+.4,x+.12,y+.09,x+.39,y,x+.11,y-.09,x,y-.41,x-.12,y-.08,x-.33,y,x-.10,y+.1},.02,true)
		end
	else
		for i=1,12 do
			local angle=i*math.pi/6
			local dx,dy=math.sin(angle),math.cos(angle)
			paint(b,"#eab754",{dx-.21*dy,dy+.21*dx,dx*1.45,dy*1.45,dx+.22*dy,dy-.22*dx},.012,true)
		end
		oval(b,"#efb345",0,0,1.02,1.01,.03)
		oval(b,"#fbd575",0,.055,.94,.91,.05)
		for _,s in {-1,1} do
			oval(b,"#775441",s*.30,.11,.056,.102,.069)
			oval(b,"#da8154",s*.5,-.106,.151,.10,.069)
			stroke(b,"#835342",s*.19,-.19,0,-.29,.046,.069)
		end
	end
end

function M.yard(clock)
	local sun=card(clock,function(b) hanging(b,false) end)
	local moon=card(clock,function(b) hanging(b,true) end)
	local smoke={}
	for i=1,3 do
		smoke[i]=card(clock,function(b)
			paint(b,if i==2 then "#adadb2" else "#c1bbb6",
				{-.64,-.08,-.38,-.24,.22,-.23,.57,-.09,.61,.09,.46,.21,.23,.20,.07,.36,-.22,.31,-.34,.14,-.55,.09},.07,true)
		end)
	end
	return {day=sun,night=moon,fence=card(clock,garden),smoke=smoke}
end

return M
