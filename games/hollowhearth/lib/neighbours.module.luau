-- Brass-pinned cardboard neighbours. The art is drawn in centimetres around
-- each hinge. Keep the rear wings behind the coats and the eyes on top.
local Cut = require("lib/cut-paper")
local M = {}
local v = vector.create
local sin,cos = math.sin,math.cos
local ink,edge,cream,white,gold = "#352433","#b67a50","#ffebbc","#fff9e2","#feb843"
local brown,red,navy,violet = "#693c39","#df4637","#27426b","#573976"
local actors = {}

local function cut(b,tint,p,rim,metal)
	local idx=Cut.triangles(p)
	for i,n in p do p[i]=n*.01 end
	if rim then
		Cut.face(b,ink,p,idx,.012,-.031,b.z,b.surface,false)
		Cut.face(b,edge,p,idx,.006,-.017,b.z+.001,b.surface,false)
		b.z+=.002
	end
	Cut.face(b,tint,p,idx,0,0,b.z,b.surface,metal)
	b.z+=.0012
end

local function oval(b,tint,x,y,w,h,rim,metal)
	local p={}
	for i=0,11 do
		local a=i*math.pi/6
		table.insert(p,x+w*cos(a))
		table.insert(p,y+h*sin(a))
	end
	cut(b,tint,p,rim,metal)
end

local function stroke(b,tint,x,y,tx,ty,w)
	local dx,dy=tx-x,ty-y
	local s=w*.5/math.sqrt(dx*dx+dy*dy)
	local nx,ny=-dy*s,dx*s
	cut(b,tint,{x+nx,y+ny,tx+nx,ty+ny,tx-nx,ty-ny,x-nx,y-ny})
end

local function pin(b,x,y)
	oval(b,ink,x,y,7,7)
	oval(b,gold,x,y,5.6,5.7,false,true)
	stroke(b,brown,x-3,y-2,x+3,y+2,1.8)
	stroke(b,cream,x-4,y+1,x-1,y+4,1.8)
end

local function glint(b,x,y,r,tint)
	cut(b,tint,{x-r,y,x-.27*r,y+.26*r,x,y+r*1.35,x+.22*r,y+.28*r,
		x+r,y,x+.22*r,y-.25*r,x,y-r*1.15,x-.27*r,y-.25*r})
end

local function eyes(b,i)
	local iris = if i==4 then "#26b4a9" elseif i==5 then "#ec9534" elseif i==6 then "#b95575" else nil
	for _,s in {-1,1} do
		local x=s*(if i==3 then 19 elseif i==5 then 26 else 15)
		local w=if s==-1 then 11 else 9
		if i==1 then
			oval(b,ink,x,0,w+2,13)
			oval(b,cream,x,0,w,11)
			oval(b,ink,x+3,0,w*.58,8)
		else
			oval(b,if i==2 or iris then white else "#bd845d",x,0,w+1,14)
			oval(b,ink,x,0,w,12.5)
			oval(b,iris or (if i==2 then "#90472f" else "#9672c1"),x,-6,w*.7,4)
		end
		oval(b,white,x+1,4,3.8,4)
		oval(b,white,x+5,-2,1.45,1.5)
	end
end

-- Bram. A low dome, one dusty pink nose and an apron full of odds and ends.
local function moleHead(b)
	oval(b,brown,-43,25,15,16,true)
	oval(b,"#d68276",-45,26,10,10)
	cut(b,"#814b3b",{-47,24,-33,45,19,51,39,39,49,21,59,12,41,-10,20,-21,-17,-19,-41,-7,-37,-4,-48,3,-43,6},true)
	cut(b,brown,{-47,24,-26,34,-32,7,-24,-8,2,-18,-17,-19,-41,-7,-37,-4,-48,3,-43,6})
	cut(b,"#eab782",{-10,1,7,10,29,10,47,19,60,8,45,-8,23,-15,4,-12},true)
	cut(b,ink,{10,-2,19,-6,32,-4,40,1,36,-6,24,-10,15,-9})
	oval(b,"#ad4e52",56,14,13,10,true)
	oval(b,"#f99284",54,17,9,5)
	oval(b,white,58,18,3,2)
	for _,y in {0,6} do stroke(b,cream,-3,y,-29,y*2-4,1.7) end
	oval(b,"#c96a55",-21,12,6,3)
	cut(b,"#eda02a",{-47,40,-43,61,-29,77,-5,83,23,80,40,64,46,46},true)
	cut(b,"#ffcf33",{-35,51,-28,69,-6,80,21,78,38,63,41,51})
	cut(b,"#ffd954",{-21,49,-18,76,-11,85,2,85,-6,73,-9,50},true)
	stroke(b,cream,-17,63,-12,78,3)
	cut(b,ink,{-47,46,-7,42,45,49,45,58,-16,53,-44,57})
	cut(b,gold,{-54,48,-10,43,52,49,58,45,41,38,-8,35,-55,40},true)
	oval(b,ink,23,54,20,19,true)
	oval(b,"#d48632",24,55,16,15,false,true)
	oval(b,"#ffdc62",25,55,13,13)
	oval(b,white,27,57,9,10)
end

local function moleCoat(b)
	oval(b,brown,0,1,58,51,true)
	cut(b,"#20646c",{-42,-5,-25,19,-27,44,-14,44,-12,21,25,20,31,42,40,38,37,11,52,-7,48,-39,31,-48,-23,-48,-49,-38},true)
	cut(b,"#359c92",{-35,-7,-21,14,31,13,42,-5,42,-29,-31,-32})
	cut(b,"#185461",{-25,-6,7,-8,18,-16,28,-6,36,-8,33,-29,-11,-34,-23,-27},true)
	for i=0,4 do stroke(b,"#88d2b5",-11+i*9,-28,-6+i*9,-27,1.5) end
	cut(b,red,{0,-6,7,4,23,2,26,-8,16,-14})
	stroke(b,cream,11,2,18,-7,2)
	pin(b,-20,20)
	pin(b,31,20)
end

local function paw(b)
	cut(b,brown,{-10,3,-2,14,19,12,36,7,36,-10,11,-15,-7,-9},true)
	cut(b,"#d77d67",{22,10,38,14,49,9,51,-5,41,-12,24,-9},true)
	for _,y in {-7,0,7} do cut(b,cream,{44,y+4,56,y+2,59,y-2,45,y-1}) end
	pin(b,0,0)
end

local function boots(b,i)
	for _,s in {-1,1} do
		local x=s*24
		if i==2 then
			stroke(b,brown,x,35,x+2,9,9)
			stroke(b,gold,x-1,27,x,9,4)
			cut(b,"#e68833",{x-8,3,x-2,13,x+16,11,x+23,4,x+11,5,x+15,2},true)
		elseif i>=4 then
			local shade=if i==4 then brown elseif i==5 then "#467544" else "#a43c56"
			stroke(b,shade,x-3*s,39,x,15,12)
			cut(b,shade,{x-15,4,x-14,21,x+1,26,x+15,18,x+21,9,x+17,3},true)
			stroke(b,gold,x-11,13,x+6,15,3)
		else
			oval(b,if i==1 then brown else violet,x,15,if i==1 then 22 else 15,12,true)
			stroke(b,if i==1 then "#d38765" else "#d2a3ed",x,19,x+10,17,3)
		end
	end
end

-- Pip. A pointed tail, a blue peaked cap and a real sealed letter.
local function robinHead(b)
	cut(b,"#a83731",{-46,13,-40,34,-19,47,9,47,33,38,43,20,38,-3,25,-20,-9,-24,-42,-9,-36,-6,-49,-2,-39,4},true)
	cut(b,"#ef4e2c",{-23,30,8,36,40,28,40,1,24,-19,-8,-24,-28,-7,-19,-6,-30,4})
	oval(b,"#ff9651",-15,-3,10,6)
	cut(b,"#de7f28",{29,4,65,6,39,-6,30,-5},true)
	cut(b,"#ffcb42",{28,6,39,16,65,6,38,3},true)
	stroke(b,cream,35,10,50,8,2)
	cut(b,navy,{-46,29,-56,46,-47,59,-14,69,21,68,42,58,43,45,34,32,-24,24},true)
	cut(b,"#40aaed",{-49,38,-54,49,-46,58,-13,67,17,66,40,57,43,45,9,37,-17,36})
	cut(b,"#94e4ff",{-45,55,-16,64,13,63,-24,54,-38,46})
	stroke(b,gold,-43,30,35,37,3)
	cut(b,navy,{-4,32,34,35,65,31,62,27,41,22,10,24},true)
	stroke(b,"#75dfff",9,31,58,30,3)
	oval(b,gold,10,48,12,11,true,true)
	cut(b,navy,{3,49,17,54,12,42,10,47})
	pin(b,-33,32)
end

local function robinCoat(b)
	cut(b,brown,{-34,-20,-90,-6,-79,-21,-88,-26,-43,-35,-16,-33},true)
	stroke(b,"#f49d55",-76,-14,-44,-24,3)
	oval(b,"#b33a29",0,-1,50,49,true)
	cut(b,"#fb542c",{-18,39,28,37,47,12,45,-13,17,-32,-20,-10})
	cut(b,cream,{-29,-21,-5,-13,1,-17,11,-14,24,-18,45,-12,37,-31,10,-46,-22,-43})
	stroke(b,"#643330",31,41,-39,-18,13)
	stroke(b,"#df9555",31,41,-39,-18,7)
	cut(b,"#84423a",{-57,-6,-17,2,-10,-34,-25,-43,-55,-37},true)
	cut(b,"#c96a33",{-59,-5,-15,5,-11,-10,-28,-25,-52,-20},true)
	pin(b,-30,-20)
end

local function featherArm(b)
	cut(b,brown,{-10,5,0,15,25,13,59,2,46,-3,51,-10,37,-9,38,-15,16,-14,0,-10},true)
	cut(b,"#a6553f",{1,10,19,11,46,4,25,-1,9,1})
	stroke(b,"#f39159",16,-5,39,-7,2)
	pin(b,0,0)
end

local function letter(b)
	cut(b,white,{-26,16,26,17,27,-16,-26,-17},true)
	cut(b,"#edcb90",{-26,14,-1,-8,26,15,0,-15})
	cut(b,"#fff4d8",{-26,16,26,17,0,-6})
	for _,x in {-23,19} do stroke(b,"#4883b5",x,-14,x+3,-9,3) end
	oval(b,red,0,-5,6,6)
	glint(b,1,-4,3,cream)
end

-- Lumi. Two separately hinged tailed wings carry the luna eye spots.
local function wing(b)
	cut(b,"#38948a",{-4,-5,3,22,26,56,66,84,108,91,117,84,113,61,97,30,83,20,87,9,78,-9,59,-16,49,-28,58,-51,49,-75,29,-79,38,-59,28,-20,6,-13},true)
	cut(b,"#95e0ad",{6,10,30,49,66,78,107,86,111,72,97,42,69,16,21,4})
	cut(b,"#53ba9c",{19,-7,69,11,78,5,68,-7,50,-13,41,-30,49,-55,32,-17})
	cut(b,"#dff4af",{5,13,29,50,62,78,103,84,60,67})
	stroke(b,"#419a82",8,5,94,45,4)
	stroke(b,"#419a82",34,17,65,70,3)
	oval(b,"#44958d",76,52,19,17)
	oval(b,cream,76,52,16,14)
	oval(b,violet,76,52,11,11)
	oval(b,"#dd8dbe",79,50,7,6)
	glint(b,72,55,6,white)
	for j=0,3 do oval(b,cream,53+14*j,13+7*j,3,3) end
	oval(b,gold,56,-1,6,6)
end

local function mothHead(b)
	for _,s in {-1,1} do
		stroke(b,ink,s*15,31,s*36,73,4)
		cut(b,"#dbaf6d",{s*29,60,s*28,73,s*40,88,s*46,86,s*45,73,s*39,68,s*42,67,s*31,57},true)
		stroke(b,cream,s*31,61,s*42,82,2)
	end
	cut(b,cream,{-43,-2,-46,18,-37,32,-45,42,-21,40,-16,51,0,45,16,50,23,41,40,42,34,32,46,23,42,0,46,-6,30,-10,14,-19,-11,-21,-37,-11,-47,-13},true)
	cut(b,"#e6b278",{-45,11,-25,-8,-9,-12,12,-14,38,-5,24,-14,0,-20,-29,-15,-45,-11,-36,-7})
	oval(b,"#ec9982",-28,1,8,5)
	oval(b,"#ec9982",31,1,7,5)
	cut(b,ink,{-5,3,2,0,10,4,8,-2,2,-5,-3,-2})
	glint(b,2,34,8,"#df974e")
end

local function cape(b)
	cut(b,violet,{-27,32,20,32,31,10,51,-40,25,-37,11,-50,-2,-40,-18,-49,-38,-34,-53,-37,-37,-3},true)
	cut(b,"#ad78cd",{-22,32,14,30,20,-9,36,-33,18,-29,-2,-36,-11,-25,-31,-31,-19,9})
	cut(b,"#ddb0ef",{-13,22,3,18,-9,-21,-20,-26})
	glint(b,9,-14,8,cream)
	glint(b,-26,-24,4,gold)
	cut(b,cream,{-33,35,30,38,39,26,28,25,34,18,16,18,7,8,-3,15,-12,10,-21,20,-31,16,-29,25,-39,27},true)
	pin(b,5,16)
end

local function sleeve(b)
	cut(b,violet,{-8,4,3,13,37,13,42,-12,8,-11,-6,-6},true)
	cut(b,"#b47ed3",{7,9,36,10,35,-4,7,1})
	stroke(b,gold,33,12,34,-11,4)
	oval(b,cream,44,0,10,8,true)
	pin(b,0,0)
end

local function lantern(b)
	oval(b,ink,0,-11,12,12)
	oval(b,gold,0,-11,8,9)
	cut(b,brown,{-20,-20,0,-11,19,-20,15,-46,4,-56,-9,-53,-17,-44},true)
	cut(b,"#ff9b1d",{-16,-23,14,-23,11,-44,0,-49,-13,-43})
	cut(b,"#ffdd45",{-7,-23,8,-23,6,-46,-4,-47})
	stroke(b,gold,-18,-21,17,-21,4)
	stroke(b,gold,-13,-45,12,-46,3)
end

local function flame(b)
	glint(b,0,0,10,white)
	for _,s in {-1,1} do
		stroke(b,gold,s*22,1,s*29,3,3)
		stroke(b,cream,s*18,-13,s*24,-17,2)
	end
end

-- The three guest puppets stay folded in the wings until a mod casts them.
-- One shared sleeve pattern has a brass tack and a contrasting turned cuff.
local lake,teal,ginger = "#389fce","#20b5a5","#f36726"
local leaf,rose = "#94cc56","#dc516a"
local function jacketArm(b,i)
	local sleeve=if i==4 then lake elseif i==5 then gold else rose
	local paw=if i==4 then brown elseif i==5 then leaf else cream
	cut(b,paw,{28,9,38,13,39,9,50,6,53,-3,44,-10,28,-8},true)
	cut(b,sleeve,{-7,7,5,14,34,11,34,-12,-3,-9},true)
	stroke(b,if i==4 then teal else white,28,11,28,-11,6)
	pin(b,0,0)
end

local function brush(b)
	cut(b,ginger,{6,-8,-21,-14,-50,-6,-64,10,-75,48,-54,45,-59,51,-37,43,-22,27,-14,9,7,5},true)
	cut(b,"#b53d26",{3,-6,-23,-10,-48,-4,-62,11,-39,1,-17,2})
	cut(b,cream,{-75,48,-54,45,-59,51,-37,43,-22,27,-40,30,-40,18,-54,25,-63,12})
end

local function foxHead(b)
	for _,s in {-1,1} do
		cut(b,brown,{s*14,40,s*52,79,s*45,17},true)
		cut(b,ginger,{s*14,40,s*50,64,s*45,17})
		cut(b,"#ffb170",{s*21,38,s*44,57,s*39,24})
	end
	cut(b,ginger,{-50,14,-38,30,-20,45,6,49,1,55,26,47,44,28,48,17,56,11,48,9,52,1,21,-14,3,-23,-27,-14,-55,0,-49,7,-60,11},true)
	cut(b,"#ff9b39",{-34,33,-12,44,10,46,24,41,12,40,2,17,-4,32})
	cut(b,white,{-58,11,-29,12,4,0,36,13,56,11,48,9,52,1,21,-14,3,-23,-27,-14,-55,0,-49,7})
	cut(b,cream,{-31,2,6,-7,37,2,12,-16,3,-20,-17,-10})
	cut(b,ink,{-4,5,5,8,15,5,8,-2,7,-6,16,-3,10,-10,5,-11,-4,-6,4,-7,4,-2})
	stroke(b,white,2,5,7,5,2)
	for _,s in {-1,1} do stroke(b,"#fc8370",s*29,10,s*38,12,5) end
end

local function foxCoat(b)
	cut(b,navy,{-25,36,32,28,41,-37,12,-39,3,-30,-7,-43,-43,-38},true)
	cut(b,lake,{-25,34,28,27,37,-31,10,-32,4,-22,-9,-35,-42,-32})
	stroke(b,brown,-31,25,32,-28,9)
	stroke(b,"#d78445",-31,27,32,-26,4)
	cut(b,teal,{-33,34,29,30,39,22,12,5,-14,9,-38,18},true)
	stroke(b,"#9affdb",-31,25,20,19,4)
	-- A compass rose with an enamel face.
	oval(b,gold,9,-3,15,15,true,true)
	oval(b,navy,9,-3,12,12)
	glint(b,9,-3,9,cream)
	cut(b,red,{6,-3,9,9,12,-3})
end

local function frogHead(b)
	cut(b,leaf,{-52,19,-46,32,-46,44,-37,56,-23,59,-11,53,-5,44,11,44,18,55,33,58,45,51,48,32,56,17,53,-1,35,-14,-8,-21,-42,-12,-58,2},true)
	cut(b,"#dde987",{-57,6,-24,14,20,9,54,10,51,-4,26,-16,-7,-20,-43,-12})
	cut(b,ink,{-26,10,-8,3,14,4,35,13,19,1,0,-4,-14,0})
	for _,s in {-1,1} do
		oval(b,"#ef9271",s*40,13,9,5)
		stroke(b,"#4f7934",s*6,20,s*6,16,3)
	end
	-- A lily pad by the left eye, with a folded pink blossom.
	cut(b,"#39825c",{-61,53,-35,68,-7,64,-27,58,-16,54,-38,51},true)
	cut(b,rose,{-46,69,-33,65,-32,78,-25,67,-16,74,-19,62,-34,61})
end

local function slicker(b)
	cut(b,"#eb7b28",{-34,26,26,34,43,9,54,-31,16,-43,-39,-38,-53,-28},true)
	cut(b,gold,{-35,18,24,30,37,6,42,-25,17,-36,-41,-31})
	cut(b,"#fff280",{-34,31,34,35,37,12,15,3,5,13,-4,1,-30,10},true)
	stroke(b,brown,6,8,7,-35,3)
	for _,y in {-6,-20} do oval(b,"#29655d",13,y,4,4) end
end

local function hareHead(b)
	for _,s in {-1,1} do
		local h=if s<0 then 99 else 86
		cut(b,cream,{s*8,33,s*9,h-22,s*19,h,s*31,h-2,s*39,h-17,s*29,25},true)
		cut(b,"#fc9e97",{s*16,33,s*18,h-24,s*24,h-12,s*31,h-24,s*24,34})
	end
	cut(b,cream,{-41,18,-30,37,-5,46,26,42,38,24,48,10,43,-5,19,-17,-26,-16,-45,-6,-49,5},true)
	cut(b,white,{-29,0,0,11,32,-2,20,-14,-11,-16})
	for _,s in {-1,1} do
		oval(b,"#ff9a8f",s*32,7,8,6)
		for _,y in {-6,1} do stroke(b,brown,s*24,y,s*54,y*2,1.8) end
		stroke(b,ink,4,-1,4+s*8,-5,3)
	end
	cut(b,rose,{-3,4,5,7,12,4,4,-2})
end

local function hareCoat(b)
	stroke(b,cream,1,39,2,20,25)
	cut(b,"#a43959",{-17,28,23,29,46,-28,22,-42,-32,-39,-47,-21},true)
	cut(b,rose,{-14,29,20,24,41,-23,17,-35,-26,-34,-42,-21})
	glint(b,10,-14,8,cream)
	glint(b,-16,-21,5,gold)
	cut(b,teal,{-21,31,5,20,28,31,28,4,4,11,-20,1},true)
	pin(b,4,15)
end

local designs={
	{head=moleHead,body=moleCoat,arm=paw,base=.746,neck=1.215,ex=.087,ey=.21,shoulder=.376},
	{head=robinHead,body=robinCoat,arm=featherArm,prop=letter,base=.776,neck=1.23,ex=.052,ey=.108,shoulder=.30},
	{head=mothHead,body=cape,arm=sleeve,prop=lantern,fire=flame,wing=wing,base=.70,neck=1.206,ex=.032,ey=.157,shoulder=.236},
	{head=foxHead,body=foxCoat,arm=jacketArm,tail=brush,base=.61,neck=1.08,ex=.045,ey=.202,shoulder=.284},
	{head=frogHead,body=slicker,arm=jacketArm,base=.60,neck=1.006,ex=.037,ey=.372,shoulder=.33},
	{head=hareHead,body=hareCoat,arm=jacketArm,base=.595,neck=1.02,ex=.038,ey=.169,shoulder=.244},
}

function M.init(clock: number)
	for i,d in designs do
		local ids={}
		local function piece(name,draw)
			local b={byColor={},layers={},surface=94+clock,z=0}
			draw(b,i)
			local id,err=world.mesh(b.layers,{visible=false,solid=false,tag="neighbour"})
			assert(id,err)
			ids[name]=id
		end
		piece("feet",boots)
		piece("body",d.body)
		piece("head",d.head)
		piece("eyes",eyes)
		piece("wave",d.arm)
		piece("hand",d.arm)
		if d.tail then piece("tail",d.tail) end
		if d.prop then piece("prop",d.prop) end
		if d.wing then
			piece("left",d.wing)
			piece("right",d.wing)
			piece("fire",d.fire)
		end
		actors[i]={parts=ids,active=false,hail=0}
	end
end

function M.hide(i:number)
	local a=actors[i]
	if not a.active then return end
	for _,id in a.parts do world.set(id,{visible=false}) end
	a.active,a.hail=false,0
end

function M.show(i:number,x:number,y:number,face:number,t:number,excited:boolean)
	local a,d=actors[i],designs[i]
	local dt=if a.active then math.max(0,t-a.last) else 1/60
	a.active,a.last=true,t
	a.hail=math.clamp(a.hail+(if excited then 6 else -4)*dt,0,1)
	local u=a.hail*a.hail*(3-2*a.hail)
	local p=a.parts
	local function place(id,dx,dy,z,angle,w,h)
		world.set(id,{visible=true,pos=v(x+dx*face,y+dy,z),rot=v(0,0,angle*face),size=v(face*(w or 1),h or 1,1)})
	end
	-- A little stop-motion timing. At rest the nod and breath don't line
	-- up. Talking brings the whole puppet forward to greet the Keeper.
	local f=math.floor(t*20)/20
	local breathe=sin(f*(2.5+.34*i)+i)
	local bounce=.02*breathe+u*.049*math.abs(sin(f*6.4))
	local tilt=.027*sin(f*2+i)-.086*u
	local neck=d.neck+bounce
	local nod=.045*sin(f*2.85+i)+u*(.065+.085*sin(f*8.6))
	local dx=.044-.34*tilt
	local blink=math.min(1,.057+math.abs((t+.79*i)%(3+i*.24)-.11)*12)
	place(p.feet,0,0,.068,0)
	place(p.body,0,d.base+bounce,.095,tilt)
	place(p.head,dx,neck,.174,nod)
	place(p.eyes,dx+d.ex*cos(nod)-d.ey*sin(nod),neck+d.ex*sin(nod)+d.ey*cos(nod),.232,nod,1,blink)

	local y0=d.base+bounce+.16
	-- Keep Pip's wing clear of the satchel flap even at rest.
	local rest=if i==2 then -.54 else -1.38
	local wave=rest+.10*breathe+u*(.74-rest+.36*sin(f*12))
	place(p.wave,-d.shoulder,y0,.143,-wave,-1)
	local carry=if i==1 or i>=4 then -1.32+.22*u elseif i==2 then -.54+.61*u else -.19+.45*u
	carry+=.075*sin(f*3.1)
	place(p.hand,d.shoulder,y0,.142,carry)
	if p.tail then place(p.tail,-.16,.33,.041,-.16+.14*sin(f*3.5)+u*.12*sin(f*11)) end
	if i==2 then
		place(p.prop,d.shoulder+.48*cos(carry),y0+.48*sin(carry),.153,.18+.13*sin(f*4)+.23*u)
	elseif i==3 then
		local flutter=.5+.5*((1-u)*sin(f*3.25)+u*sin(f*6.25))
		local span=.79+.23*flutter
		place(p.left,-.06,y0,.049,-.15*flutter,-span)
		place(p.right,.06,y0,.046,.15*flutter,span)
		local lx,ly=d.shoulder+.48*cos(carry),y0+.48*sin(carry)
		local swing=.17*sin(f*4-.6)+u*.08*sin(f*8)
		place(p.prop,lx,ly,.153,swing)
		local flicker=1+.14*sin(f*10)+.06*sin(f*7)
		place(p.fire,lx+.34*sin(swing),ly-.34*cos(swing),.168,swing,flicker,flicker)
	end
end

return M
