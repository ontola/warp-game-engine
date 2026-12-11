-- Hand-cut profiles are built once. Each hinged limb has its own origin;
-- painted details, brass fasteners and the exposed cardboard travel with it.
local Cut = require("lib/cut-paper")
local P = {}
local v = vector.create
local sin, cos, pi = math.sin, math.cos, math.pi
local INK, STOCK, IVORY, GOLD = "#251e29", "#ad7749", "#ece0b4", "#e8ac56"
local paperSurface = 97
local casts, active = {}, nil

local function loop(x, y, rx, ry, n, angle)
	local p = {}
	for i = 0, n - 1 do
		local a = 2*pi*i/n + (angle or 0)
		local wobble = 1 + .025*sin(i*2.7 + x*3)
		table.insert(p, x + rx*cos(a)*wobble)
		table.insert(p, y + ry*sin(a)*wobble)
	end
	return p
end

local function teeth(x, y, r, n)
	local p = {}
	for i = 0, 4*n-1 do
		local a = 2*pi*i/(4*n)
		local d = if i%4 == 1 or i%4 == 2 then r else .82*r
		table.insert(p, x+cos(a)*d)
		table.insert(p, y+sin(a)*d)
	end
	return p
end

local function limb(c, x,y,z, motion, swing, pinSize)
	local b = { x=x, y=y, z=z, motion=motion, swing=swing or 0, layers={}, byColor={}, pinSize=pinSize }
	table.insert(c, b)
	return b
end

local function stamp(b, color, points, z, back, steel)
	local indices = Cut.triangles(points)
	if back then
		Cut.face(b,"#49343a",points,indices,.063,-.105,z-.058,paperSurface,steel)
		Cut.face(b,STOCK,points,indices,.031,-.059,z-.029,paperSurface,steel)
	end
	Cut.face(b,color,points,indices,0,0,z,paperSurface,steel)
end

local function oval(b, color, x,y,rx,ry,z,back)
	stamp(b,color,loop(x,y,rx,ry,14),z,back)
end
-- A split pin has a dark washer, a lipped brass head and a recessed turn slot.
local function pin(b,x,y,r,z)
	r *= 1.53
	local function disk(color,dx,dy,size,dz)
		stamp(b,color,loop(x+dx*r,y+dy*r,r*size,r*size,12),z+dz,false,true)
	end
	disk("#38292c",.10,-.18,1.16,0)
	disk("#bd854b",0,0,1.09,.009)
	disk("#584338",0,-.015,.90,.017)
	disk("#ddb15d",-.035,.045,.73,.027)
	stamp(b,"#fff0bb",{x-r*.61,y+r*.25,x-r*.41,y+r*.58,x-r*.06,y+r*.63,x-r*.18,y+r*.49,x-r*.40,y+r*.44},z+.035,false,true)
	stamp(b,"#3e2d31",{x-r*.49,y-r*.29,x+r*.38,y+r*.35,x+r*.48,y+r*.19,x-r*.38,y-r*.42},z+.038,false,true)
	stamp(b,"#ad784d",{x-r*.39,y-r*.41,x+r*.47,y+r*.21,x+r*.49,y+r*.11,x-r*.33,y-r*.48},z+.042,false,true)
end

local function eye(b,x,y,r,look,style)
	local d = if (look or -1) > 0 then -1 else 1
	local function profile(tint, points, depth)
		for i=1,#points,2 do points[i]=x+points[i]*r*d points[i+1]=y+points[i+1]*r end
		stamp(b,tint,points,depth)
	end
	-- Painted sockets catch a different light in each theatre.
	if style=="lamp" then
		stamp(b,INK,loop(x,y,r*1.14,r*1.08,10),.103)
		stamp(b,"#875038",loop(x,y,r*.92,r*.86,12),.113)
		stamp(b,"#f2b251",loop(x-.09*r,y+.04*r,r*.67,r*.66,11),.123)
		profile("#fff0ad",{-.61,.16,-.26,.42,.33,.23,.22,-.10,-.11,-.38,-.50,-.22},.135)
		profile("#47343a",{-1.27,1.10,-.62,1.18,.87,.61,1.09,.22,.52,.19,-.74,.61,-1.34,.54},.146)
		return
	end
	local cold = style=="tide" or style=="moon"
	local fire = style=="ember"
	local shade = if cold then "#476065" elseif fire then "#814137" else "#a26043"
	local iris = if style=="moon" then "#e3d6a5" elseif style=="tide" then "#9de1d6" elseif fire then "#f38e48" else "#f3bc61"
	profile(INK,{-1.36,.71,-.91,1.03,-.35,.90,.47,.46,1.11,.41,1.25,-.25,.84,-.88,.17,-1.02,-.64,-.75,-1.13,-.30},.103)
	profile(shade,{-1.14,.42,-.50,.50,.92,-.01,.71,-.44,-.06,-.53,-.76,-.22},.116)
	if style=="moon" then
		profile(iris,{-1.01,.45,-.68,.37,.91,-.08,.59,-.57,.14,-.69,-.39,-.52,-.72,-.18},.127)
		profile(INK,{-.28,.24,-.05,.14,-.02,-.30,-.20,-.61,-.36,-.21},.14)
	else
		profile(iris,{-.94,.29,-.51,.25,.79,-.08,.40,-.39,-.06,-.39,-.72,-.15},.127)
		profile(INK,{-.35,.20,-.06,.09,-.10,-.25,-.23,-.33,-.37,-.13},.14)
	end
	profile("#ffebba",{-.70,.19,-.46,.13,-.57,.02,-.76,.08},.144)
	profile(if cold then "#36434b" else "#564242",{-1.50,.89,-.77,1.14,.09,.69,1.19,.47,1.01,.18,.12,.43,-.66,.68},.146)
end

local function fangs(b, x,y, width, count, depth, isLower)
	for i=0,count-1 do
		local at=x+width*i/count
		local step=width/count
		local tip=(if isLower then 1 else -1)*depth*(if i%3==0 then 1.13 elseif i%3==1 then .70 else .89)
		stamp(b,if i%3==0 then IVORY else "#cdaa84",{at,y,at+step*.78,y+.025,at+step*.43,y+tip},.153)
	end
end

local function strap(b,x,y,length,tilt)
	local function vert(dx,dy)
		return {x+dx*cos(tilt)-dy*sin(tilt),y+dx*sin(tilt)+dy*cos(tilt)}
	end
	local pts={}
	for _,q in {{-.07,-.09},{length,-.065},{length+.05,.05},{-.04,.09}} do
		local r=vert(q[1],q[2])
		table.insert(pts,r[1]); table.insert(pts,r[2])
	end
	stamp(b,"#82563c",pts,.106,true)
end

local function orchard(c)
	local root = limb(c,.08,1.9,.68,"rock",.08)
	stamp(root,"#8e5637",{-1.45,-1.81,-.65,-1.43,-.40,-.48,-.52,.40,-1.43,1.22,-1.19,1.53,-.30,.98,.15,1.76,.63,1.42,.40,.73,1.33,1.22,1.43,.87,.61,.18,.63,-.79,.96,-1.45,1.43,-1.79,.50,-1.70,.03,-1.50,-.45,-1.80},0,true)
	stamp(root,"#c88a50",{-.48,-1.60,-.16,-.71,-.21,.50,.02,1.0,.07,.29,.02,-.88,-.14,-1.4},.04)
	local crown=limb(c,0,3.55,.77,"head",.07,.15)
	stamp(crown,"#406844",{-2.15,.18,-1.99,.88,-1.58,1.03,-1.74,1.48,-1.02,1.87,-.57,1.73,-.13,2.18,.54,2.02,.76,1.72,1.21,1.88,1.83,1.52,1.82,1.12,2.17,.77,2.08,.23,1.72,-.16,1.17,-.14,.68,-.58,.04,-.46,-.39,-.63,-1.0,-.46,-1.50,-.57,-1.66,-.22},0,true)
	for i,d in {{-1.42,.78,.62},{-.78,1.29,.73},{.24,1.43,.76},{1.25,1.08,.65},{.70,.37,.67}} do
		oval(crown,if i%2==0 then "#587341" else "#49653f",d[1],d[2],d[3],d[3]*.71,.025+i*.001)
	end
	for _,p in {{-1.53,.39},{-.76,1.34},{.38,1.57},{1.40,.41},{.67,-.23}} do
		local x,y=p[1],p[2]
		oval(crown,"#b94135",x,y,.23,.26,.061,true)
		oval(crown,"#e67c51",x-.06,y+.06,.065,.09,.078)
		stamp(crown,"#52603b",{x-.025,y+.18,x+.01,y+.31,x+.15,y+.35,x+.10,y+.29},.081)
	end

	-- Thorny grafts and split bark frame a crooked, working timber jaw.
	for _,side in {-1,1} do
		stamp(crown,"#574438",{side*.86,1.20,side*1.14,1.93,side*1.46,2.38,side*1.35,1.90,side*1.97,2.10,side*1.58,1.77,side*1.23,1.50},.038,true)
	end
	eye(crown,-.77,.47,.38,-1) eye(crown,.10,.46,.32,1)
	stamp(crown,INK,{-1.18,.06,-.88,.11,-.67,-.01,-.33,.07,.00,-.06,.53,.07,.73,-.12,.30,-.47,-.15,-.57,-.81,-.49},.114)
	fangs(crown,-1.03,-.028,1.58,6,.24,false)
	local jaw=limb(c,.43,3.35,.93,"jaw",.19,.13)
	stamp(jaw,"#805438",{.16,.13,.19,-.13,-.24,-.36,-.85,-.54,-1.44,-.44,-1.80,-.16,-1.45,-.20,-.94,-.30,-.49,-.13,-.18,.04},0,true)
	fangs(jaw,-1.48,-.225,.87,3,.13,true)
	for side=-1,1,2 do
		local arm=limb(c,side*.71,2.41,.84,"arm",side*.16,.13)
		strap(arm,0,0,.60,if side==-1 then 3.10 else .04)
		stamp(arm,"#945d3d",{-.10,.1,.16,.13,side*1.03,.22,side*1.76,.94,side*1.67,.42,side*1.42,.16,side*2.00,.31,side*1.82,.02,side*1.27,-.13,side*.44,-.16},0,true)
	end
end

local function crab(c)
	local shell=limb(c,.05,1.92,.71,"rock",.08)
	stamp(shell,"#a1443e",{-1.68,.02,-1.90,.53,-1.48,.46,-1.49,.90,-.82,1.30,-.20,1.34,.16,1.49,.48,1.31,1.07,1.13,1.53,.77,1.66,.25,1.93,.36,1.70,-.06,1.30,-.48,.46,-.75,-.53,-.72,-1.36,-.43},0,true)
	stamp(shell,"#dc7953",{-1.36,.62,-.80,1.10,-.18,1.17,.55,.99,1.12,.67,.40,.83,-.55,.85},.045)
	for side=-1,1,2 do
		local leg=limb(c,side*.91,1.60,.63,"leg",side*.18)
		for j=0,2 do
			local x=side*j*.32
			stamp(leg,if j%2==0 then "#9e5447" else "#c87350",{x,.12, x+side*.27,.21,x+side*(.83+j*.08),-.37+j*.13,x+side*(1.12+j*.12),-1.40+j*.21,x+side*(.91+j*.09),-1.23+j*.20,x+side*.55,-.56+j*.14},j*.012,true)
		end
		local claw=limb(c,side*1.24,2.32,.86,"arm",side*.30,.16)
		local p={-.16,-.04,.24,-.25,.78,.04,1.30,.16,1.63,.69,1.66,1.43,1.36,1.26,1.14,.80,.98,.67,1.05,1.18,.88,1.55,.67,1.23,.54,.73,.60,.49,.20,.16}
		for i=1,#p,2 do p[i]*=side end
		stamp(claw,"#b95342",p,0,true)
		for j=0,2 do local x=side*(1.15+j*.15) local y=.77+j*.20
			stamp(claw,"#e6b487",{x,y,x+side*.16,y+.14,x-side*.05,y+.22},.06)
		end
		strap(claw,0,0,.65,if side < 0 then 3.02 else .12)
		stamp(claw,"#ed9970",{side*.68,.48,side*.81,.38,side*1.22,.47,side*1.35,.76,side*1.05,.60},.045)
	end
	for _,ray in {{-1.42,.64,-2.16,1.23},{-1.14,1.00,-1.47,1.67},{1.08,1.04,1.49,1.72},{1.40,.63,2.18,1.13}} do
		stamp(shell,"#b65340",{ray[1]-.17,ray[2]-.16,ray[3],ray[4],ray[1]+.20,ray[2]+.16},.022,true)
	end
	for _,x in {-.57,.40} do
		stamp(shell,"#a6583b",{x-.09,.88,x-.15,1.48,x+.03,1.50,x+.12,.93},.055)
		eye(shell,x-.055,1.48,.36,x,"tide")
	end
	stamp(shell,INK,{-.90,.33,-.57,.46,.42,.42,.86,.27,.68,-.26,.20,-.44,-.40,-.38,-.80,-.17},.09)
	fangs(shell,-.72,.255,1.38,6,.23,false)
	for _,side in {-1,1} do
		local fang=limb(c,side*.73,1.77,.92,"arm",side*.24,.105)
		stamp(fang,"#ba694e",{-.09*side,.06,.12*side,.12,.17*side,-.23,-.05*side,-.49,-.44*side,-.58,-.26*side,-.26},0,true)
	end
end

local function train(c)
	local engine=limb(c,.0,1.44,.68,"bounce",.08)
	stamp(engine,"#a54336",{-2.23,-.27,-2.16,.14,-1.88,.27,-1.99,.59,1.94,.69,2.23,.38,2.08,-.32},0,true)
	stamp(engine,"#34666b",{-1.65,.43,-1.74,1.28,-1.39,1.76,.34,1.74,.61,1.34,.60,.43},.04,true)
	for _,x in {-1.29,-.77,-.27} do stamp(engine,"#dbad5d",{x,.47,x+.13,.46,x+.13,1.67,x,1.69},.07) end
	stamp(engine,"#c55740",{.53,.46,.49,2.34,1.94,2.36,1.91,.46},.043,true)
	stamp(engine,"#344b58",{.70,1.36,.69,2.15,1.70,2.13,1.71,1.40},.067)
	stamp(engine,GOLD,{1.14,1.36,1.15,2.17,1.25,2.19,1.27,1.36},.072)
	stamp(engine,"#734451",{.28,2.33,.40,2.61,2.10,2.65,2.24,2.37},.075,true)
	local chimney=limb(c,-1.23,2.99,.82,"head",.12)
	stamp(chimney,"#4b5651",{-.24,-.08,.27,-.08,.18,.44,.47,.69,.46,.98,-.38,1.02,-.46,.75,-.16,.46},0,true)
	stamp(chimney,GOLD,{-.40,.78,.41,.76,.43,.90,-.40,.93},.03)
	eye(engine,-1.53,1.19,.46,-1,"lamp")
	stamp(engine,INK,{-1.99,.65,-1.35,.75,-.65,.58,-.77,.17,-1.49,-.04,-2.12,.12},.112)
	fangs(engine,-1.96,.575,1.20,5,.25,false)
	for i=0,2 do
		local x=.76+i*.33
		stamp(engine,"#a74032",{x,1.53,x+.14,1.86,x+.11,1.69,x+.24,1.83,x+.19,1.49},.085)
	end
	local plume=limb(c,-1.21,3.94,.72,"plume",.18)
	stamp(plume,"#56424a",{-.14,-.02,-.41,.33,-.23,.54,-.54,.72,-.34,1.10,.08,.91,.15,1.22,.69,1.31,.53,1.09,1.11,1.15,1.40,.92,1.14,.65,.79,.63,.77,.46,.37,.45,.17,.22,.11,.00},0,true)
	for _,x in {-1.37,-.31,1.04} do
		local wheel=limb(c,x,1.06,.87,"wheel",1,.12)
		oval(wheel,"#624546",0,0,.57,.57,0,true)
		oval(wheel,"#c7864b",0,0,.49,.49,.02)
		for k=0,5 do
			local a=k*pi/3
			stamp(wheel,"#734938",{.14*cos(a),.14*sin(a),.42*cos(a+.13),.42*sin(a+.13),.42*cos(a+.74),.42*sin(a+.74)},.04)
		end
	end
	local guard=limb(c,-1.42,.85,.96,"jaw",.19,.14)
	stamp(guard,"#784b3e",{-.15,.36,-1.10,-.54,-1.01,-.62,.33,-.43,.50,.12},0,true)
	for i=0,2 do stamp(guard,GOLD,{-1.0+i*.29,-.49,-.85+i*.29,-.47,-.12+i*.19,.16,-.23+i*.18,.12},.02) end
end

local function owl(c)
	local body=limb(c,.05,2.1,.69,"rock",.06)
	oval(body,"#60465f",0,.44,1.22,1.57,0,true)
	oval(body,"#c79a7e",-.01,.31,.76,1.10,.035)
	for row=0,2 do for col=0,2 do
		local x,y=(col-1)*.34, .78-row*.43
		stamp(body,"#956e74",{x-.13,y,x,y-.16,x+.13,y,x+.05,y+.015,x,y-.04},.055)
	end end
	for side=-1,1,2 do
		local foot=limb(c,side*.57,1.03,.82,"leg",side*.17,.083)
		stamp(foot,"#c9954e",{-.15,.09,.16,.08,.24,-.27,.56,-.56,.54,-.71,.19,-.40,.16,-.70,.03,-.78,-.03,-.39,-.35,-.66,-.42,-.57,-.14,-.24},0,true)
		local wing=limb(c,side*1.03,3.10,.78,"wing",side*.43,.14)
		local p={-.12,.17,.22,.33,.79,.07,1.22,-.28,2.02,-.18,1.38,-.56,1.90,-.73,1.17,-.84,1.56,-1.18,.92,-1.05,1.14,-1.54,.42,-1.18,.05,-.62}
		for i=1,#p,2 do p[i]*=side end
		stamp(wing,"#534459",p,0,true)
		for j=0,2 do
			local x=side*(.21+j*.28)
			stamp(wing,if j%2==0 then "#947497" else "#b392a5",{x,-.01-j*.08,x+side*.64,-.42-j*.17,x+side*.26,-.37-j*.15},.03)
		end
	end
	local head=limb(c,-.04,3.58,.89,"head",.14,.11)
	stamp(head,"#68435f",{-1.16,.33,-1.27,1.11,-.61,.91,-.17,1.03,.39,.99,1.08,1.28,1.03,.67,1.22,.39,1.08,-.24,.57,-.59,-.13,-.78,-.71,-.58,-1.07,-.24},0,true)
	for side=-1,1,2 do
		stamp(head,"#d4b28b",{side*.04,.56,side*.52,.87,side*1.13,.77,side*.98,.18,side*.71,-.23,side*.27,-.55,side*.10,-.27},.035)
		stamp(head,"#453749",{side*.65,.82,side*1.43,1.62,side*1.26,.91,side*1.52,1.02,side*1.10,.48},.06,true)
		eye(head,side*.48,.26,.41,side,"moon")
	end
	stamp(head,INK,{-.23,.00,.02,-.53,.29,-.06,.02,.17},.145)
	stamp(head,"#e8a34d",{-.16,.015,-.05,-.21,.07,-.60,.18,-.39,.24,.02,.01,.13},.151)
	local chin=limb(c,.28,3.28,.97,"jaw",.18,.098)
	stamp(chin,"#b77947",{.13,.10,.03,-.14,-.31,-.34,-.48,-.43,-.41,-.14,-.16,.07},0,true)
end

local function worm(c)
	local coords={{1.91,1.02,.52},{1.37,1.20,.67},{.71,1.38,.79},{.07,1.83,.80},{-.23,2.50,.78},{-.55,3.08,.76}}
	for i,seg in coords do
		local b=limb(c,seg[1],seg[2],.63+i*.018,"segment",i)
		oval(b,if i%2==0 then "#a75262" else "#894858",0,0,seg[3],seg[3]*.91,0,true)
		stamp(b,"#eb9584",{-.36,.03,-.21,.34,.09,.49,.30,.40,.01,.30,-.24,.02},.035)
		local bristle=if i<4 then .38 else .54
		stamp(b,"#815156",{.22,.30,.40,.73,.47,.92+bristle*.30,.56,.58,.81,.65,.68,.38},.046,true)
		strap(b,-.12,-.20,.46,.28)
		pin(b,.17,-.13,.12,.12)
	end
	local h=limb(c,-.93,3.63,.88,"head",.20,.12)
	oval(h,"#a55462",0,.13,.94,.82,0,true)
	oval(h,"#653943",-.62,-.09,.68,.60,.035,true)
	oval(h,INK,-.70,-.13,.57,.45,.066)
	-- The cellar grub has a radial rasp instead of a human grin.
	for i=0,8 do
		local a=i*2*pi/9
		local function ring(a,r) return -.70+cos(a)*r,-.13+sin(a)*r*.78 end
		local ax,ay=ring(a,.55) local bx,by=ring(a+.39,.55) local cx,cy=ring(a+.22,if i%3==0 then .20 else .33)
		stamp(h,IVORY,{ax,ay,bx,by,cx,cy},.10)
	end
	eye(h,-.46,.60,.29,-1) eye(h,.16,.63,.28,1)
	local jaw=limb(c,-.82,3.42,.97,"jaw",.22,.115)
	stamp(jaw,"#944859",{.13,.15,.17,-.13,-.18,-.44,-.74,-.70,-1.17,-.64,-1.33,-.39,-1.09,-.40,-.73,-.48,-.31,-.24},0,true)
end

local function whale(c)
	local tail=limb(c,1.20,2.59,.66,"tail",.36,.14)
	stamp(tail,"#3e7590",{-.20,-.41,.63,-.56,1.01,-.25,1.19,.33,1.42,.51,1.81,.60,2.08,.97,1.43,1.02,.91,.74,.57,1.05,.07,1.27,.13,.90,.49,.45,.54,.10,.24,-.05,-.15,.10},0,true)
	stamp(tail,"#73afb1",{.83,.33,1.06,.65,1.73,.91,1.14,.55},.035)
	local body=limb(c,-.05,2.47,.73,"head",.07)
	stamp(body,"#3e7486",{-2.15,.02,-2.05,.66,-1.67,1.04,-.98,1.25,-.28,1.29,.44,1.08,.98,.69,1.55,.56,1.72,.38,1.67,-.10,1.14,-.40,.63,-.78,-.08,-1.04,-.87,-1.07,-1.53,-.80,-2.06,-.39},0,true)
	stamp(body,"#dfceb1",{-2.10,-.04,-1.67,-.20,-.99,-.43,-.29,-.55,.44,-.54,1.24,-.25,.55,-.77,-.12,-.97,-.80,-.98,-1.51,-.73,-1.98,-.38},.036)
	for i=0,3 do local x=-1.52+i*.40
		stamp(body,"#b59c92",{x,-.35-i*.055,x+.065,-.39-i*.054,x+.25,-.72-i*.047,x+.16,-.69-i*.047},.049)
	end
	eye(body,-1.35,.52,.37,-1,"tide")
	stamp(body,INK,{-2.19,.17,-1.77,.12,-1.16,.04,-.45,-.03,.28,.04,.69,.16,.57,-.25,-.11,-.52,-.89,-.64,-1.69,-.47,-2.14,-.22},.079)
	fangs(body,-2.10,.034,2.57,10,.34,false)
	local jaw=limb(c,.54,2.34,.88,"jaw",.22,.16)
	stamp(jaw,"#999c93",{.17,.15,.28,-.12,-.22,-.46,-1.10,-.81,-1.91,-.77,-2.49,-.45,-2.74,-.03,-2.31,-.20,-1.82,-.32,-1.11,-.39,-.50,-.22},0,true)
	for j=0,4 do local x=-2.43+j*.40; local y=-.16-.14*sin(j*.7)
		stamp(jaw,IVORY,{x,y,x+.17,y+.20,x+.25,y-.06},.08)
	end
	strap(jaw,0,0,.81,-2.89)
	for j=0,2 do local x=-.36+j*.46
		stamp(body,"#aec1af",{x,.58,x+.16,.91,x+.10,.70,x-.022,.48},.088)
	end
	local fin=limb(c,-.17,2.46,.91,"wing",.22,.12)
	stamp(fin,"#437e9b",{-.15,.05,.05,.19,.40,.03,1.08,-.51,1.38,-.88,1.05,-.93,.48,-.77,.12,-.52},0,true)
	local spout=limb(c,-.47,3.62,.65,"plume",.11)
	stamp(spout,"#8ac8c7",{-.12,-.1,-.03,.53,-.26,.85,-.63,1.07,-.83,.82,-.79,1.20,-.48,1.45,-.19,1.40,.05,1.00,.24,1.39,.60,1.58,.86,1.42,.97,1.01,.65,1.18,.40,.98,.16,.53,.13,-.11},0,true)
end

local function dragon(c)
	local flank=limb(c,1.16,1.77,.68,"rock",.07)
	stamp(flank,"#3b654a",{-1.10,-.62,-.99,.34,-.58,1.02,-.11,1.31,.43,1.11,.86,1.24,.92,.89,1.39,.98,1.49,.62,1.85,.61,1.59,.29,1.51,-.30,1.26,-.88,.47,-1.22,-.42,-1.17},0,true)
	for i=0,2 do oval(flank,"#c69b58",-.64+i*.31,-.34,.28,.67,.034+i*.002) end
	for i=0,2 do local x=.15+i*.43
		stamp(flank,"#b8814a",{x,.89-i*.14,x+.16,1.41-i*.15,x+.48,1.66-i*.18,x+.40,1.07-i*.11,x+.58,1.03-i*.11},.04,true)
	end
	local wing=limb(c,1.48,2.48,.76,"wing",.42,.16)
	stamp(wing,"#597d66",{-.14,-.02,.13,.32,.80,1.47,1.38,1.89,1.14,1.18,1.55,1.37,1.40,.80,1.76,.86,1.39,.22,.95,.18,.51,-.12},0,true)
	stamp(wing,"#bd835c",{.31,.21,.89,1.13,1.25,1.51,.91,.73,1.21,.73,.85,.39},.034)
	local neck=limb(c,.30,2.16,.83,"rock",.12)
	stamp(neck,"#669461",{-.68,1.05,-.43,1.57,.14,1.75,.31,1.41,.65,1.35,.49,1.08,.84,.96,.62,.65,.90,.50,.66,.28,.92,.10,.54,-.44,-.08,-.58,-.54,.02},0,true)
	local jaw=limb(c,-.87,3.03,.89,"jaw",.19,.12)
	stamp(jaw,"#71955b",{.35,.17,.27,-.32,-.46,-.57,-1.31,-.48,-1.71,-.16,-1.42,-.19,-.61,-.12,-.12,.09},0,true)
	for i=0,3 do local x=-1.32+i*.32
		stamp(jaw,IVORY,{x,-.20,x+.15,.012,x+.24,-.18},.04)
	end
	local head=limb(c,-.85,3.46,.95,"head",.17,.14)
	stamp(head,"#5d8251",{-1.77,.11,-1.63,.48,-1.28,.53,-1.11,.71,-.54,.68,-.25,1.00,.12,1.12,.43,.98,.78,1.15,.68,.78,1.02,.71,.81,.45,.95,.27,.54,-.16,.05,-.33,-.44,-.22,-.87,-.09,-1.48,-.16},0,true)
	stamp(head,"#d09e62",{.19,.85,.52,1.56,.66,1.62,.57,.93},.038)
	stamp(head,"#e5bf7c",{.49,.82,.96,1.30,1.10,1.26,.83,.68},.042)
	eye(head,-.53,.47,.41,-1,"ember")
	stamp(head,"#4c6542",{-.91,.73,-.72,.93,-.14,1.12,-.29,.89,.34,1.00,-.06,.76,-.54,.62},.16,true)
	stamp(head,"#b88d59",{-.03,1.02,.16,1.55,.47,1.91,.39,1.43,.64,1.60,.46,1.17},.065,true)
	oval(head,INK,-1.46,.32,.075,.05,.08)
	for i=0,3 do local x=-1.53+i*.31
		stamp(head,IVORY,{x,-.055,x+.14,if i%2==0 then -.58 else -.37,x+.25,-.03},.07)
	end
end

local function clock(c)
	local pend=limb(c,.02,2.76,.65,"pendulum",.34,.12)
	stamp(pend,"#c18a51",{-.052,0,.066,.0,.08,-1.65,-.08,-1.65},0,true)
	stamp(pend,"#b7834e",{-.05,-1.24,.39,-1.37,.75,-1.22,.61,-1.68,.29,-2.02,0,-2.22,-.47,-1.96,-.73,-1.50,-.74,-1.28,-.29,-1.42},.03,true)
	oval(pend,"#d5a45b",0,-1.63,.32,.32,.05)
	pin(pend,0,-1.63,.14,.08)
	local house=limb(c,.02,3.12,.71,"rock",.04)
	stamp(house,"#764348",{-1.29,-.78,-1.47,-.58,-1.37,-.43,-1.32,1.26,-1.47,1.38,-.05,2.43,1.42,1.43,1.26,1.19,1.25,-.44,1.50,-.62,1.31,-.85,.51,-.91,.28,-1.16,-.13,-1.01,-.54,-1.18,-.77,-.89},0,true)
	stamp(house,"#45626a",{-1.65,1.13,-1.68,1.39,-.05,2.67,1.63,1.44,1.59,1.15,-.04,2.24},.04,true)
	oval(house,"#734e43",0,-.08,.75,.73,.048)
	oval(house,"#e5c785",0,-.08,.66,.65,.063)
	for j=0,11 do local a=j*pi/6
		oval(house,INK,.52*cos(a),-.08+.53*sin(a),.045,.055,.073)
	end
	stamp(house,INK,{-.05,-.07,-.38,.28,-.33,.32,.06,-.06,.40,.17,.43,.11,.015,-.15},.082)
	pin(house,0,-.08,.09,.095)
	oval(house,INK,.0,1.40,.60,.63,.06)
	-- Narrow clock-face sockets follow the downward slant of the hands.
	eye(house,-.29,.16,.17,-1) eye(house,.29,.16,.17,1)
	fangs(house,-.70,-.80,1.52,5,.24,false)
	for _,side in {-1,1} do
		stamp(house,"#614750",{side*.77,2.00,side*1.27,2.48,side*1.12,2.08,side*1.55,2.19,side*1.27,1.75},.06,true)
	end
	local bird=limb(c,-.18,4.52,.88,"bird",.19,.08)
	oval(bird,"#b38152",-.26,-.10,.53,.31,0,true)
	oval(bird,"#d7a459",-.49,.14,.31,.34,.025,true)
	stamp(bird,"#cf8955",{-.68,.10,-1.28,.10,-1.17,.28,-.71,.32},.05)
	stamp(bird,"#76513e",{-.70,.065,-1.15,-.04,-1.26,.02,-.76,.18},.04)
	eye(bird,-.55,.28,.18)
	stamp(bird,"#914f47",{-.36,.36,-.16,.77,-.10,.60,.21,.75,.03,.43},.06,true)
	stamp(bird,"#59858b",{-.46,-.02,-.25,.065,.37,-.08,.49,-.24,.05,-.29,-.26,-.22},.05)
	for _,s in {-1,1} do
		local g=limb(c,s*1.42,2.82,.76,"wheel",s,.12)
		stamp(g,"#c9934e",teeth(0,0,.59,8),0,true)
		oval(g,"#886755",0,0,.41,.41,.03)
		oval(g,"#dbaa5f",0,0,.22,.22,.045)
	end
end

local builders = {orchard, crab, train, owl, worm, whale, dragon, clock}
local cords = {
	{{-.63,4.6},{.81,4.78}}, {{-1.6,2.52},{1.4,2.52}}, {{-1.20,3.54},{1.63,3.83}},
	{{-.86,3.92},{.95,3.87}}, {{-.84,3.82},{1.27,1.39}}, {{-1.06,3.26},{1.55,3.0}},
	{{-.68,4.0},{1.78,2.86}}, {{-.88,4.91},{.84,4.92}},
}

function P.init(clock:number?)
	paperSurface = 94 + (clock or 3)
	table.clear(casts)
	active = nil
	for id, build in builders do
		local cast = {}
		build(cast)
		for _,p in cords[id] do
			local b = limb(cast,p[1],p[2],.57,"cord",0)
			stamp(b,"#bca689",{-.024,-.07,.009,-.07,.068,2.15,.011,4.3,.049,8.35,.025,8.35,-.014,4.3,.038,2.15},0)
		end
		for i,b in cast do
			if b.pinSize then pin(b,0,0,b.pinSize,.17) end
			local mesh,err = world.mesh(b.layers,{visible=false, solid=false, tag="guardian-puppet"})
			assert(mesh, `guardian {id} piece {i}: {err}`)
			b.id,b.layers,b.byColor = mesh,nil,nil
		end
		casts[id] = cast
	end
end

function P.hide()
	if not active then return end
	for _,b in casts[active] do world.set(b.id,{visible=false}) end
	active = nil
end

function P.pose(id:number, x:number, y:number, facing:number, action:string, t:number)
	if active ~= id then P.hide() active = id end
	local mirror = if facing > 0 then -1 else 1
	local age = game.time()
	local sway = sin(age*2.35)
	local tell = if action == "tell" then t else 0
	local strike = if action == "strike" then sin(pi*math.clamp(t,0,1)) else 0
	local recoil = if action == "stagger" then sin((1-t)*pi*.65)*(1-t) else 0
	local fall = if action == "dead" then math.clamp(t,0,1) else 0
	local beat = .062*sway
	local reach = .26*tell - .59*strike + .24*recoil
	for _,b in casts[id] do
		local dx,dy,angle = 0,0,0
		local motion,s = b.motion,b.swing
		if motion == "arm" then
			angle = s*(.46*sway+2.85*tell-3.20*strike)
		elseif motion == "head" then
			angle = s*(sway-.95*tell+1.94*strike)
			dx,dy = .16*tell-.23*strike,.08*tell
		elseif motion == "leg" then
			angle=s*sin(age*3+b.x)*(.75+strike)
		elseif motion == "wheel" then
			angle = -s*(age*(if id==8 then .65 else 1.15)+strike)
		elseif motion == "wing" or motion == "tail" then
			angle = s*(.53*sin(age*2.9+b.x)+1.2*tell-1.7*strike)
		elseif motion == "jaw" then
			angle = s*(.52+.42*sway+2.75*tell-2.50*strike)
		elseif motion == "pendulum" then
			angle = s*sin(age*2.8)*(1+.70*tell)
		elseif motion == "bird" then
			dx,dy = -.56*(.23+.23*sway+strike), .1*sway
			angle = s*sway
		elseif motion == "segment" then
			dx,dy = .12*sin(age*2.8+s*.58)-.12*strike, .13*cos(age*2.8+s*.58)
		elseif motion == "plume" then
			angle,dy = s*sway,.13*sin(age*3.1)
		else
			angle = s*(.55*sway+tell-strike)
		end
		local lx = b.x + dx + reach
		local ly = b.y + dy + beat - .13*strike
		if motion == "cord" then
			world.set(b.id,{pos=v(x+mirror*lx,y+ly-.52*fall,b.z),visible=fall<.98})
		else
			local knock = -.25*recoil-.55*fall
			local xx,yy = cos(knock)*lx-sin(knock)*ly, sin(knock)*lx+cos(knock)*ly
			world.set(b.id,{pos=v(x+mirror*xx,y+yy-.62*fall,b.z),rot=v(0,0,mirror*(angle+knock)),size=v(mirror,1,1),visible=true})
		end
	end
end

return P
