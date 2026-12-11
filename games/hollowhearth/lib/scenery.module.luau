-- Layers of hand-cut, painted stage flats. A whole colour on a flat shares
-- one mesh part. Only pieces hung on strings need their own transform.
local M = {}
local paintSurface = 91
local v = vector.create
local sin, cos, pi = math.sin, math.cos, math.pi
local sets, active = {}, {}
local flat, group
local KRAFT, CORD = "#ba9166", "#d0b383"
local function layer(z, x, y, motion, amplitude, speed)
	flat = { z = z, x = x or 0, y = y or 0, dz = 0, parts = {}, inks = {}, motion = motion, amplitude = amplitude or 0, speed = speed or 1 }
	table.insert(group, flat)
end
local function material(ink)
	local p = flat.inks[ink]
	if not p then
		p = {positions = {}, indices = {}, color = ink, surface = paintSurface, roughness = 1}
		flat.inks[ink] = p
		table.insert(flat.parts, p)
	end
	return p
end
-- Clockwise and anticlockwise outlines are both accepted. Supplied loops
-- are star-shaped; their hub is inside even for a notched gear or a star.
local function fan(ink, xy, x, y, z, ox, oy)
	local p = material(ink)
	local pts, ix = p.positions, p.indices
	local base, count = #pts+1, #xy//2
	pts[base] = v(x+ox,y+oy,z)
	for j=1,count do
		local k=2*j-1
		pts[base+j]=v(xy[k]+ox,xy[k+1]+oy,z)
	end
	for j=1,count do
		local k,n=2*j-1,2*(j%count)+1
		local area=(xy[k]-x)*(xy[n+1]-y)-(xy[k+1]-y)*(xy[n]-x)
		if math.abs(area)>0.000002 then
			local a,b=base+j,base+j%count+1
			local i=#ix
			ix[i+1],ix[i+2],ix[i+3]=base,if area>0 then a else b,if area>0 then b else a
		end
	end
end
local function poly(ink, xy, lip, centerX, centerY)
	local x,y=0,0
	for i=1,#xy,2 do x+=xy[i] y+=xy[i+1] end
	x,y=centerX or x/(#xy/2),centerY or y/(#xy/2)
	flat.dz += 0.0015
	if lip then fan(KRAFT,xy,x,y,flat.dz,0.038,-0.052) end
	fan(ink,xy,x,y,flat.dz+0.0007,0,0)
end
local function rect(ink,x,y,w,h,lip)
	poly(ink,{x,y,x+w,y,x+w,y+h,x,y+h},lip)
end
local function line(ink,x,y,X,Y,w)
	local dx,dy=X-x,Y-y
	local n=w*0.5/math.max(0.001,math.sqrt(dx*dx+dy*dy))
	poly(ink,{x+dy*n,y-dx*n,X+dy*n,Y-dx*n,X-dy*n,Y+dx*n,x-dy*n,y+dx*n})
end
local function disc(ink,x,y,rx,ry,lip,n)
	local xy={}
	n=n or 14
	for i=1,n do
		local a=2*pi*i/n
		local r=1+0.026*sin(3*a+x)+0.014*cos(5*a-y)
		table.insert(xy,x+rx*cos(a)*r) table.insert(xy,y+ry*sin(a)*r)
	end
	poly(ink,xy,lip,x,y)
end
local function star(ink,x,y,r,n,lip,turn)
	local xy={}
	for i=0,2*n-1 do
		local a=(turn or 0)+pi*i/n+pi/2
		local l=if i%2==0 then r else r*0.43
		table.insert(xy,x+l*cos(a)) table.insert(xy,y+l*sin(a))
	end
	poly(ink,xy,lip,x,y)
end
local function leaf(ink,x,y,dx,dy,w)
	poly(ink,{x,y,x+dx*0.31-dy*w,y+dy*0.31+dx*w,x+dx,y+dy,x+dx*0.56+dy*w,y+dy*0.56-dx*w})
end
local function skyline(ink,pts,base)
	for i=1,#pts-2,2 do
		local x,y,X,Y=math.max(-16,pts[i]),pts[i+1],math.min(16,pts[i+2]),pts[i+3]
		-- Shared height avoids visible seams where neighbouring pieces meet.
		local p=material(ink)
		local j,k=#p.positions,#p.indices
		p.positions[j+1],p.positions[j+2]=v(x,base,flat.dz),v(X,base,flat.dz)
		p.positions[j+3],p.positions[j+4]=v(X,Y,flat.dz),v(x,y,flat.dz)
		p.indices[k+1],p.indices[k+2],p.indices[k+3]=j+1,j+2,j+3
		p.indices[k+4],p.indices[k+5],p.indices[k+6]=j+1,j+3,j+4
	end
	flat.dz+=0.008
end
local function hill(ink,y,amp,phase)
	local pts={}
	for x=-16,16 do table.insert(pts,x) table.insert(pts,y+amp*(sin(x*.38+phase)+.35*cos(x*.76-phase))) end
	skyline(ink,pts,-7)
end
local function cloud(x,y,w,ink)
	disc(ink,x,y,w,.29*w,true)
	disc(ink,x-.39*w,y+.17*w,.46*w,.39*w)
	disc(ink,x+.15*w,y+.25*w,.53*w,.42*w)
end
local function hanging(x,y)
	line(CORD,x+.07,math.min(11.8,14-flat.y),x,y,.026)
end
local function flower(x,y,r,petals,core)
	line("#718442",x,y,x-.10,y-.4,.055)
	for j=0,4 do local a=j*2*pi/5 disc(petals,x+.60*r*cos(a),y+.60*r*sin(a),r*.47,r*.47,false,8) end
	disc(core,x,y,r*.36,r*.36,false,8)
end
local function stone(x,y,w,h,a,b)
	poly(a,{x-w*.5,y,x-w*.38,y+h*.63,x-w*.10,y+h,x+w*.25,y+h*.87,x+w*.5,y},true)
	poly(b,{x-w*.5,y,x-w*.38,y+h*.63,x-w*.10,y+h,x+w*.05,y+h*.35})
end
local function orchard()
	layer(-5.9)
	hill("#a6aa60",2.5,1.3,1.3) hill("#879947",1.3,1.1,.2)
	for _,x in {-13,-10,-6,6,9,13} do
		local y=1+.6*sin(x)
		line("#7d633d",x,y,x-.2,y+2.25,.25)
		disc("#6f8844",x,y+2.2,1.45,1.0,true)
		disc("#899d4c",x-.35,y+2.75,.95,.7)
	end
	layer(-5.4,0,6.6,"bob",.10,.88)
	hanging(0,.7)
	star("#efaa3d",0,0,2.0,12,true,.12) disc("#ffcd62",0,0,1.38,1.38,true,22)
	for _,x in {-.43,.43} do disc("#7a4c31",x,.10,.079,.12) disc("#e98955",x*1.35,-.18,.19,.12) end
	line("#955133",-.32,-.28,0,-.43,.07) line("#955133",0,-.43,.32,-.27,.07)
	layer(-4.2)
	for _,p in {{-7,7.2,1.65},{5.4,7.5,1.5},{11,8.4,1.05}} do hanging(p[1],p[2]) cloud(p[1],p[2],p[3],"#f6d8b8") end
	hill("#94a344",.5,.9,1.8)
	for i=-5,5 do
		local x=i*1.55 local y=.6+.24*sin(x)
		line("#866341",x,y-.45,x-.06,y+.82,.16)
		line("#b0884b",x,y+.2,x+1.54,y+.30,.12)
	end
	layer(-2.2)
	for _,side in {-1,1} do
		local x=side*10.4
		line("#65462e",x,-2,x-side*.55,5.9,.75)
		for j=1,3 do
			local bx=x-side*(.25+j*.82) local by=4.8+.55*(j%2)
			line("#815b37",x-side*.29,2.2+j*.45,bx,by,.28)
			disc("#547942",bx,by+.52,1.32,1.12,true) disc("#8b9b45",bx-.25,by+.88,.98,.71)
			for k=1,3 do
				local ax=bx+(k-2)*.75 local ay=by+.36+.46*sin(j+k)
				disc("#ca4b3b",ax,ay,.22,.21,true,11) line("#805331",ax,ay+.17,ax+.06,ay+.32,.046)
				leaf("#44694a",ax+.03,ay+.25,.22,.11,.25)
			end
		end
	end
	for i=1,8 do flower(-9.5+2.5*i,-.52+.22*sin(i),.18+.035*(i%3),"#f3e7c2","#e4a241") end
end
local function coast()
	layer(-5.8)
	for i=-2,2 do cloud(i*5+.5,6.9+.35*sin(i),2.1,"#687795") end
	for i=1,23 do local x=i*1.39-16 local y=4.4+2.6*sin(i*1.91) line("#9fadbb",x,y,x-.17,y-.45,.045) end
	poly("#f1c74e",{-3,7,-4.05,5.3,-3.4,5.43,-4.0,3.8,-2.05,5.92,-2.78,5.8,-1.85,7},true,-3.14,5.7)
	layer(-4)
	for _,row in {{1.8,"#466b87"},{.9,"#32617d"},{.15,"#377b91"}} do
		hill(row[2],row[1],.46,.8+row[1])
		for j=-3,3 do
			local x=j*4+.3*row[1] local y=row[1]
			poly(row[2],{x-1.6,y-.25,x-.6,y+.37,x+.04,y+.96,x+.59,y+1.08,x+.94,y+.80,x+.39,y+.63,x+.10,y+.05,x+1.3,y-.25},false,x-.1,y+.27)
			line("#a6c7cb",x+.05,y+.96,x+.55,y+1.04,.07)
		end
	end
	layer(-3.2)
	poly("#686775",{6.6,-2,7.0,1.2,8.1,2.0,10.4,2.25,12.9,1.4,15,-2},true)
	poly("#f0d7b4",{8.1,1.8,9.95,1.8,9.51,6.1,8.59,6.1},true)
	for i=0,1 do local y=2.22+1.63*i local w=.86-.14*i poly("#b95240",{9.03-w,y,9.03+w,y,9.03+w-.06,y+.63,9.03-w+.06,y+.63}) end
	rect("#53464a",8.44,6.01,1.18,.91,true) rect("#ffd974",8.56,6.15,.88,.57)
	line("#684850",9.0,6.03,9.0,6.87,.08) poly("#bd593b",{8.24,6.88,9.02,7.63,9.82,6.88},true)
	layer(-3.5,8.92,6.42,"sweep",.045,.65)
	poly("#e5ba60",{-0.05,-.13,-9.6,-.75,-9.16,.19,-7.2,.23,0,.13})
	layer(-2.35)
	for _,x in {-12,-10.4,-8.6,10.7,12.5} do stone(x,-1.6,2.3,2.5+sin(x),"#525763","#6b7780") end
	for _,p in {{-6.1,5.7},{-4.9,5.0},{1.6,6.45}} do
		local x,y=p[1],p[2] hanging(x,y+.12)
		poly("#efe5c5",{x-.7,y+.22,x-.25,y+.11,x,y-.10,x+.26,y+.24,x+.78,y+.18,x+.21,y+.06,x,y-.23},false,x,y-.04)
	end
end
local function desert()
	layer(-5.85)
	disc("#ffc867",-5.8,4.35,2.38,2.27,true,24)
	for _,p in {{-10,7,1.3},{2.5,6.8,1.15},{9.6,7.65,1.8}} do cloud(p[1],p[2],p[3],"#efb89c") end
	skyline("#b86658",{-18,3,-14,2,-11,2.5,-10.65,5.6,-8.6,5.9,-8,3,-5,2,-3.3,2.5,-2.8,4.1,-.8,4.2,-.4,2.4,3.8,2,6.2,4.7,7.2,4.8,7.4,3.15,10,3.0,10.6,5.4,13.3,5.6,14.4,2.8,18,3.6},-7)
	layer(-4.3)
	for _,p in {{-12,5.85,3.4},{-7.5,2.6,1.6},{8.9,4.6,2.6},{13,5.6,3}} do
		local x,h,w=p[1],p[2],p[3]
		poly("#a94e37",{x-w,-3,x-w*.73,h*.57,x-w*.53,h*.61,x-w*.4,h,x+w*.42,h-.11,x+w*.57,h*.65,x+w*.84,h*.58,x+w,-3},true)
		poly("#c46a42",{x-w*.40,h,x-w*.53,h*.61,x-w*.21,.65,x+w*.07,h*.41,x+w*.14,h*.98})
		line("#d37f4c",x-w*.72,h*.54,x-w*.21,h*.50,.13)
	end
	-- An empty railroad trestle, ready for the runaway locomotive.
	layer(-3.55)
	for i=-5,5 do
		local x=i*2.35 local y=2.3+.045*x
		line("#724c3d",x-.78,-2,x,y,.21)
		line("#8c6847",x+.5,-2,x+.23,y,.20)
		line("#a67e52",x,-.4,x+2.35,y+.10,.14)
		line("#82543d",x+2.35,-.4,x,y,.14)
		for j=0,3 do rect("#ac855c",x+.52*j,y+.06,.34,.16,true) end
	end
	line("#604744",-13,1.80,13,2.97,.31) line("#bc9970",-13,2.03,13,3.20,.10)
	layer(-2.1)
	for _,p in {{-10.0,3.5},{-8.5,1.35},{8.4,2.4},{10,4.1}} do
		local x,h=p[1],p[2] local y=-1.05
		disc("#5e8369",x,y+h*.45,.45,h*.55,true,13)
		for _,k in {-1,1} do
			local ax=x+k*.56
			line("#6f9375",x,y+h*.38,ax,y+h*.46,.26)
			disc("#69876a",ax,y+h*.54,.19,h*.18,true,10)
		end
		line("#9eac77",x-.12,y+.28,x-.09,y+h*.81,.066)
		for j=1,5 do line("#e1c47d",x+.17*sin(j),y+j*h/6,x+.11*sin(j)-.12,y+j*h/6+.08,.024) end
		flower(x+.02,y+h*.98,.22,"#e78a97","#fbc676")
	end
end
local function crescent(x,y,r)
	local pale="#eed08c"
	-- A crescent made from nested cut curves; the open side shows the sky.
	for i=0,13 do
		local a,b=-pi/2+pi*i/14,-pi/2+pi*(i+1)/14
		poly(pale,{x-r*cos(a),y+r*sin(a),x-r*cos(b),y+r*sin(b),x-r*.37*cos(b),y+r*sin(b),x-r*.37*cos(a),y+r*sin(a)})
	end
end
local function mushroom(x,y,w,h,body,cap,spots)
	local neck=y+h*.64
	poly(body,{x-.20*w,y,x-.10*w,neck,x+.14*w,neck,x+.29*w,y},true)
	local a={}
	for i=0,12 do local t=i*pi/12 table.insert(a,x+cos(t)*w) table.insert(a,neck+sin(t)*h*.38+.04*w*sin(t*4)) end
	poly("#d6b7a3",{x-w,neck,x-.64*w,neck-.12*w,x+.2*w,neck-.16*w,x+w,neck,x+.16*w,neck+.17*w},true)
	for i=-3,3 do line("#907784",x+i*w*.25,neck-.025*w,x+i*w*.08,neck-.115*w,.037*w) end
	poly(cap,a,true)
	if spots then
		for i=1,6 do local xx=(i-3.5)*.255 disc(spots,x+w*xx,neck+h*(.12+.10*sin(i*.7)),w*(.075+.02*(i%2)),w*.049,false,9) end
	end
end
local function forest()
	layer(-5.7)
	for i=-5,5 do
		local x=i*3.1
		line("#454763",x,-3,x+sin(i)*1.3,8.2,.38)
		line("#555978",x+.3,4.4,x-2.6,7.4,.22)
		mushroom(x,.55+sin(i)*.45,.82,1.6,"#827a9b","#766187",nil)
	end
	layer(-5.3,-4.8,6.45,"sway",.032,.83)
	hanging(-.05,1.23) crescent(.55,0,1.4)
	layer(-4.48)
	for _,p in {{-8.7,6.2,.32},{-1.6,6.0,.38},{.1,7.1,.29},{2.3,5.72,.34},{6.8,7.1,.31}} do
		hanging(p[1],p[2]+p[3]) star("#f7cd70",p[1],p[2],p[3],5,true)
	end
	hill("#474f70",.3,.8,.25)
	layer(-2.6)
	mushroom(-8.4,-1.7,2.27,5.1,"#a99cb4","#ad657e","#e8bdac")
	mushroom(6.7,-1.55,2.06,5.9,"#d4b8b8","#ac5663","#f3d9b2")
	mushroom(9.25,-1.35,1.05,2.8,"#b19aa7","#884e6d","#dcb49f")
	for _,side in {-1,1} do
		local x=side*10.4
		line("#44364e",x,-2,x+side*.20,9,1.02) line("#584057",x,4.1,x-side*3,7.6,.59)
		for i=1,5 do leaf("#557e73",x-side*.47*i,-.98,side*.4*sin(i),.65+.37*(i%3),.28) end
	end
	layer(-1.85,8.75,3.7,"sway",.09,1.12)
	hanging(0,.61) rect("#8c684c",-.28,-.45,.56,.81,true) rect("#efc777",-.195,-.32,.39,.56)
	line("#78604e",0,-.32,0,.24,.055) poly("#ac8e68",{-.39,.33,0,.62,.39,.33},true)
end
local function cellar()
	layer(-5.8)
	hill("#825a46",4.92,.52,1.08)
	for i=-3,3 do
		local x=i*4.9
		poly("#937157",{x-1.4,3.65,x-.8,4.1,x+.32,4.23,x+.74,3.93,x+.26,3.54,x-.77,3.43})
		line("#a17b55",x-.27,2.85,x+.72,3.04,.13)
		stone(x-1,-1.0,1.45,.96,"#926e5a","#aa8668")
	end
	layer(-4.3)
	skyline("#ad764c",{-16,6.68,-12,6.45,-8,6.67,-4,6.41,0,6.75,4,6.42,8,6.77,12,6.47,16,6.67},5.7)
	for i=-4,4 do
		local x=i*3.28+.3 local y=6.55 local h=2.1+.77*(i%3)
		for j=-1,1 do leaf("#769447",x,y,j*.72,1.1+.45*(1-math.abs(j)),.24) end
		poly("#c96933",{x-.61,y-.1,x-.6,y-.64,x-.30,y-h*.69,x+.07,y-h,x+.51,y-.94,x+.66,y-.19,x+.41,y+.01},true)
		poly("#ed9744",{x-.55,y-.18,x-.47,y-.68,x+.13,y-.83,x+.41,y-.43,x+.48,y-.13})
		for j=1,3 do local yy=y-h*j/5 line("#99552f",x-.38+j*.065,yy,x-.01+j*.037,yy-.07,.065) end
		line("#d0a274",x+.12,y-h*.86,x+.27,y-h-.31,.027)
		line("#b79266",x-.56,y-.73,x-.82,y-1.14,.026)
	end
	layer(-2.5)
	for _,x in {-10.8,-8.5,8.7,10.6} do
		stone(x,-1.65,2.1,1.55+.45*sin(x),"#9c7d67","#bd9980")
	end
	for _,p in {{-8.9,-.35},{7.8,-.52}} do
		local x,y=p[1],p[2]
		for j=0,2 do rect("#a56d42",x-.72,y+j*.22,1.46,.17,true) end
		line("#70543a",x-.62,y-.06,x+.57,y+.55,.13)
		for j=0,2 do disc("#dc9552",x-.45+j*.43,y+.6,.25,.19,true,10) leaf("#879652",x-.43+j*.43,y+.67,.21,.53,.27) end
	end
	-- An orchard ladder, left behind by the person tending the roots.
	line("#bc9361",-5.3,-1.65,-4.66,1.06,.15) line("#bc9361",-4.48,-1.65,-3.84,1.06,.15)
	for i=0,4 do line("#d4ad74",-5.26+.12*i,-1.48+.51*i,-4.47+.12*i,-1.43+.51*i,.11) end
end
local function coral(x,y,h,ink)
	line(ink,x,y,x-.06*h,y+h,.12*h)
	for j=1,3 do
		local side=if j%2==0 then -1 else 1
		local a,b=x-.04*h,y+h*.18*j local X,Y=a+side*h*(.3+.08*(j%2)),b+.28*h
		line(ink,a,b,X,Y,.105*h) line(ink,X,Y,X+side*.06*h,Y+.28*h,.083*h)
		line(ink,X-side*.14*h,Y-.04*h,X+side*.15*h,Y+.12*h,.073*h)
	end
end
local function grotto()
	layer(-5.85)
	for _,p in {{-7.9,2.4},{-3,1.3},{2.5,2.9},{8,1.6}} do
		local x,w=p[1],p[2]
		poly("#549094",{x,10.3,x+w*.44,10.3,x+w+1.15,-3,x+w-.38,-3})
	end
	hill("#376a76",.6,.67,.95)
	layer(-4.55)
	for i=-8,8 do
		local x=i*1.9 local length=.75+.84*(1+sin(i*2.35))
		poly("#356674",{x-1,8.85,x+1.05,8.85,x+.48,8.0,x-.19,8.39-length},true)
		poly("#5c9696",{x-.9,8.71,x-.18,8.39-length,x+.03,8.42})
	end
	layer(-3.55)
	-- A beached merchant ship: broken mast, dangling rigging, and one
	-- ragged sail. The whale has its own mesh in front of this wreck.
	poly("#8f5847",{1.8,1.95,9.95,1.18,9.03,-.57,4.0,-.96,2.64,.17},true)
	line("#d38c57",1.94,1.82,9.94,1.10,.24) line("#b8784e",3.17,.54,9.2,-.08,.14)
	for i=0,3 do
		local x=3.63+i*1.40 local y=1.12-.13*i
		disc("#d2a55c",x,y,.30,.30,true,14) disc("#37555b",x,y,.18,.18,false,13)
	end
	line("#785d46",6.1,1.4,7.23,6.12,.20) line("#bc9064",4.64,4.94,8.66,5.75,.13)
	line("#c9ab7a",3.13,1.79,7.16,5.93,.032) line("#c9ab7a",7.16,5.93,9.13,1.29,.032)
	for i=0,5 do
		local x=4.78+i*.57 local y=4.96+.12*i
		poly("#d3bd96",{x,y,x+.59,y+.12,x+.44,y-1.10-.34*(i%2),x+.21,y-.82,x+.02,y-1.22},true)
	end
	rect("#a86d51",8.44,1.35,1.22,.81,true) rect("#475968",8.66,1.61,.39,.31)
	layer(-2.2)
	for _,side in {-1,1} do
		stone(side*10,-1.7,3.8,2.1,"#486876","#6d9293")
		coral(side*8.15,-1.5,2.22,"#ba645b") coral(side*9.6,-.13,1.40,"#db8068")
		for i=1,5 do leaf("#558878",side*(10-.6*i),-1.4,.4*sin(i),.6+.25*(i%3),.19) end
	end
	layer(-3.0,-6,3,"float",.22,.57)
	for i=1,9 do local x=.52*sin(i*.88)+.25*cos(2*i) local y=-1.52+i*.48 local r=.09+.055*(i%3)
		disc("#7fbfc0",x,y,r,r,false,13) disc("#579797",x+.02,y-.02,r*.67,r*.66)
		disc("#c8dcca",x-.23*r,y+.36*r,.23*r,.14*r,false,7)
	end
end
local function forge()
	layer(-5.9)
	skyline("#8b4140",{-17,2,-14,2.9,-12,4.9,-10,3.2,-8,3.8,-7,4.9,-6.2,5,-4,2.6,-2,2.4,1,3.25,4,5.95,4.9,5.73,7.5,2.7,10,3.75,11.3,4.73,13,3.55,17,3.2},-5)
	for _,q in {{-6.8,4.74},{4.4,5.77},{11.4,4.55}} do
		local x,y=q[1],q[2] line("#d66b40",x,y,x-.51,y-1.19,.14) line("#cc6542",x-.51,y-1.19,x-.37,y-1.59,.10)
	end
	layer(-4.6)
	for i=-7,7 do
		local x=2.2*i local h=1.3+1.7*(1+sin(i*2.6))
		poly("#643d44",{x-1.29,-3,x-.48,h-.66,x-.24,h,x+.39,h+.18,x+.97,-3},true)
		poly("#854d47",{x-.44,h-.66,x-.24,h,x+.29,h+.17,x+.12,.44})
	end
	for i=-6,6 do
		local x=i*2.44
		poly("#683c45",{x-1.28,8.8,x+.95,8.8,x+.55,7.67,x-.19,6.28+.60*sin(i)},true)
	end
	layer(-3.45)
	poly("#733e34",{-10.5,-1.8,-10.28,2.42,-9.6,3.43,-8.6,3.84,-7.54,3.34,-6.83,2.29,-6.54,-1.8},true)
	poly("#ce7546",{-10,0,-9.94,2.08,-9.39,2.86,-8.6,3.09,-7.92,2.70,-7.52,2.01,-7.48,0},true)
	disc("#633840",-8.75,1.37,1.02,1.35)
	for j=-1,1 do
		local x=-8.75+j*.49
		poly("#ee8c44",{x-.24,.13,x-.4,.75,x+.13,1.59+.27*cos(j*1.9),x+.07,1.0,x+.29,1.19,x+.27,.14})
		line("#7a4b41",x-.2,.09,x-.2,1.75,.09)
	end
	line("#644040",-8.21,3.68,-7.9,5.83,.56)
	for i=1,3 do disc("#865351",-7.89+.37*i,5.78+i*.44,.34+i*.09,.26+i*.08,false,11) end
	layer(-2.2)
	for i=1,4 do
		local x=6.9+i*.65 local h=.8+.36*(i%3)
		stone(x,-1.45,.95,h,"#633f4f","#966153")
		poly("#b06b4d",{x-.20,-.94,x+.12,-.33,x+.26,-.98})
	end
	for _,x in {6.1,8.0} do
		for j=0,6 do disc("#a27d65",x,7.66-j*.36,.105,.23,false,10) disc("#744c4a",x,7.66-j*.36,.047,.115,false,9) end
	end
	line("#856b61",5.65,5.15,8.53,5.15,.16)
	for j=0,2 do local x=6.08+j*.72 line("#9f8271",x,5.11,x+.19,3.94,.085) poly("#ac8b75",{x+.11,4.07,x+.47,4.11,x+.64,3.84,x+.06,3.75},true) end
	layer(-3,-.25,4,"float",.15,.92)
	for i=1,13 do local x=sin(i*2.6)*5.8 local y=cos(i*1.46)*3.1 leaf("#e6a459",x,y,.12+.07*sin(i),.12+.05*(i%4),.28) end
end
local function gear(ink,x,y,r,n)
	local xy={}
	for i=0,n-1 do
		for j=0,3 do
			local a=(i+(j+.1)/4)*2*pi/n
			local R=if j==1 or j==2 then r else .82*r
			table.insert(xy,x+cos(a)*R) table.insert(xy,y+sin(a)*R)
		end
	end
	poly(ink,xy,true,x,y)
	disc("#765148",x,y,r*.58,r*.58,false,n*2)
	for j=0,5 do local a=j*pi/3 line(ink,x,y,x+r*.66*cos(a),y+r*.66*sin(a),r*.13) end
	disc("#c48d54",x,y,r*.22,r*.22,true) disc("#72504a",x,y,r*.095,r*.095)
end
local function clockwork()
	layer(-5.85)
	for i=-7,7 do
		local x=i*2.15 local h=3.75+.70*sin(i*1.91)
		rect("#51425e",x-1.0,-2,2.05,h+2)
		poly("#5e4d67",{x-1.17,h,x+.13,h+1.01+.6*(i%2),x+1.1,h},true)
		for j=1,2 do rect("#d29462",x-.69+j*.45,h-.73,.24,.41) end
	end
	layer(-4.6)
	for _,x in {-10.45,-4.6,2.55,9.6} do
		line("#645365",x-.33,-2,x+.21,7.4,.37) line("#75616a",x+.14,4.24,x+4.0,7.7,.29)
	end
	layer(-3.5,-6.9,3.05,"turn",.14,1)
	gear("#c99153",0,0,2.65,15)
	layer(-3.45,-3.0,1.63,"turn",-.21,1)
	gear("#d69d58",0,0,1.55,11)
	layer(-3.25,8.2,1.7,"turn",-.105,1)
	gear("#c6864e",0,0,2.40,13)
	layer(-2.9)
	for _,x in {-11.7,10.5} do
		line("#796257",x,-2,x,7.9,.45)
		for i=0,6 do disc("#b4936a",x,6.8-i*1.36,.06,.06,false,7) end
	end
	line("#886b57",-12,6.56,12,6.56,.40)
	line("#b08862",-12,6.81,12,6.81,.10)
	for j=0,6 do rect("#957459",5.75+j*.6,5.93,.32,.49,true) end
	layer(-2.65,3.3,6.58,"sway",.10,1.2)
	line("#c5a06c",0,0,0,-3.6,.13) disc("#cd9557",0,-3.97,.55,.69,true,19)
	disc("#dfac64",-.09,-3.89,.34,.45)
	layer(-2.30,-.45,6.4,"bob",.13,.77)
	line(CORD,-.6,0,-.6,-2.14,.033) line(CORD,.58,0,.58,-2.14,.033)
	for j=0,2 do rect("#a88259",-.77,-2.84+j*.24,1.52,.185,true) end
	line("#86674c",-.61,-2.80,.61,-2.21,.08)
end
local builders = {orchard,coast,desert,forest,cellar,grotto,forge,clockwork}
function M.init(clock: number?)
	paintSurface = 88 + (clock or 3)
	sets,active={}, {}
	for i,build in builders do
		group = {}
		build()
		local layers = {}
		for _,partset in group do
			for _,p in partset.parts do p.normals=table.create(#p.positions,v(0,0,1)) end
			local id,err=world.mesh(partset.parts,{visible=false, solid=false, tag="stage-scenery"})
			assert(id,err)
			table.insert(layers,{id=id,x=partset.x,y=partset.y,z=partset.z,motion=partset.motion,amplitude=partset.amplitude,speed=partset.speed})
		end
		sets[i]=layers
	end
	group,flat=nil,nil
end
function M.hide(stage)
	if stage then
		local id=if type(stage)=="number" then stage else stage.id
		if active[id] then
			for _,p in sets[id] do world.set(p.id,{visible=false}) end
			active[id]=nil
		end
	else
		for id in active do
			for _,p in sets[id] do world.set(p.id,{visible=false}) end
		end
		table.clear(active)
	end
end
function M.show(stage)
	local old=active[stage.id]
	if old and old.x==stage.x and old.y==stage.y then return end
	active[stage.id]={x=stage.x,y=stage.y}
	for _,p in sets[stage.id] do world.set(p.id,{pos=v(stage.x+p.x,stage.y+p.y,p.z),rot=v(0,0,0),visible=true}) end
end
function M.tick(t)
	for id,stage in active do
		for _,p in sets[id] do
			local motion=p.motion
			if motion then
				local f=t*p.speed
				if motion=="turn" or motion=="sway" or motion=="sweep" then
					local angle=if motion=="turn" then f*p.amplitude else sin(f)*p.amplitude
					world.set(p.id,{rot=v(0,0,angle)})
				else
					local drift=if motion=="float" then .45*cos(f*.83)*p.amplitude else 0
					world.set(p.id,{pos=v(stage.x+p.x+drift,stage.y+p.y+p.amplitude*sin(f),p.z)})
				end
			end
		end
	end
end
return M
