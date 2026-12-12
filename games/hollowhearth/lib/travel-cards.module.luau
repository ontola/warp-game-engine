-- Travelling props. Keep the rope in front of the coat but under the eyes,
-- and the two kingfisher wings on separate planes behind the scarf.
local Cut = require("lib/cut-paper")
local v = vector.create
local sin, cos, clamp = math.sin, math.cos, math.clamp
local M = {}
local seats = {}
local SPANS = 6

local ink, stock, gold, cream = "#35283d", "#b5734b", "#f0ac49", "#fff1bd"
local near = {dark="#163e57", mid="#137c92", light="#57d2be", tip="#e66345", edge=cream}
local far  = {dark="#2c3b5e", mid="#386593", light="#75aabc", tip="#c85746", edge="#edcd93"}

local function paper(b, tint, p, z, rim, metal)
	local idx = Cut.triangles(p)
	if rim then
		Cut.face(b,ink,p,idx,.012,-.036,z-.008,b.surface,false)
		Cut.face(b,stock,p,idx,.007,-.021,z-.005,b.surface,false)
	end
	Cut.face(b,tint,p,idx,0,0,z,b.surface,metal)
end

local function pin(b,x,y,r,z)
	local function disc(color, radius, depth)
		local p = {}
		for i=0,9 do
			local a = i*math.pi/5
			table.insert(p,x+radius*cos(a))
			table.insert(p,y+radius*sin(a))
		end
		paper(b,color,p,depth,false,true)
	end
	disc("#5f4145",r,z)
	disc(gold,.79*r,z+.002)
	paper(b,cream,{x-r*.61,y+.1*r,x-.43*r,y+.55*r,x+.03*r,y+.69*r,x+.24*r,y+.48*r},z+.004)
	paper(b,"#805133",{x-.5*r,y-.32*r,x+.46*r,y+.16*r,x+.53*r,y+.34*r,x-.45*r,y-.14*r},z+.004)
end

-- The overlap hides the joins when the cord goes slack.
local function cord(b)
	paper(b,ink,{-.02,-.05, 1.02,-.05, 1.02,.04, -.02,.04},0)
	paper(b,"#b86435",{-.014,-.035, 1.014,-.035, 1.014,.028, -.014,.028},.003)
	paper(b,cream,{-.01,-.013, 1.01,-.013, 1.01,.028, -.01,.028},.005)
	for i=0,3 do
		local x=i*.25+.016
		paper(b,"#d18a45",{x,-.027, x+.08,-.027, x+.14,.033, x+.082,.033},.007)
	end
end

local function hook(b)
	-- A paper curl with a gold edge. The loose end of a red ribbon
	-- makes the knot conspicuous even against bright cave walls.
	paper(b,"#d4493a",{-.34,.06, -.46,.02, -.59,.09, -.75,.08, -.68,.005, -.76,-.07, -.58,-.045, -.45,-.11, -.33,-.04},.009,true)
	paper(b,"#ffaf62",{-.41,.014, -.59,.09, -.72,.08, -.59,.049},.012)
	paper(b,gold,{-.38,-.045, -.21,-.06, -.105,-.18, .04,-.19, .16,-.102, .19,.056,
		.12,.195, -.025,.248, -.18,.143, -.044,.143, .045,.096, .073,.016,
		.02,-.065, -.064,-.074, -.126,.008, -.18,.057, -.39,.05},.016,true)
	paper(b,cream,{-.159,.142, -.025,.248, .12,.195, .19,.056, .116,.114, .014,.179},.019)
	paper(b,stock,{-.19,-.036, -.09,-.111, .036,-.119, .151,-.061, .041,-.183, -.102,-.173},.020)
	paper(b,cream,{-.33,.044, -.18,.047, -.132,.005, -.326,.011},.022)
	pin(b,-.343,0,.098,.024)
end

local function harness(b)
	paper(b,"#8c4336",{-.21,-.167, -.218,.089, -.136,.175, .194,.191, .218,.065, .19,-.227, -.085,-.248},.012,true)
	paper(b,stock,{-.209,.082, .194,.175, .16,.045, -.043,-.043},.016)
	paper(b,gold,{-.169,.127, -.1,.152, -.049,-.224, -.122,-.235},.018)
	pin(b,0,0,.11,.022)
end

local HINGE = .82
local function shoulder(b,c)
	paper(b,c.dark,{-.10,.087, .13,.197, .69,.23, .95,.117, .948,-.104, .62,-.347,
		.43,-.333, .31,-.414, .129,-.33, -.05,-.147},.012,true)
	paper(b,c.mid,{.033,.125, .319,.153, .46,-.261, .313,-.364, .099,-.241},.015)
	paper(b,c.light,{.305,.118, .516,.18, .669,-.236, .496,-.292},.017)
	paper(b,c.edge,{-.068,.083, .123,.189, .712,.214, .918,.132, .739,.109, .13,.115},.020)
	paper(b,gold,{.047,.061, .724,.08, .794,.012, .073,-.032},.022)
	for i=1,3 do
		local x=.212+.114*i
		paper(b,c.edge,{x,-.065,x+.055,-.065,x+.102,-.156,x+.045,-.149},.024)
	end
	pin(b,HINGE,0,.119,.026)
end

-- A feather is two differently painted faces folded along the shaft.
-- The angled bands continue across the fan when it is spread open.
local function feather(b,c,x,y,w,z)
	local length=math.sqrt(x*x+y*y)
	local dx,dy=-y*w/length,x*w/length
	local function paint(tint,depth,rim,...)
		local points={...}
		for i=1,#points,2 do
			local t,r=points[i],points[i+1]
			points[i],points[i+1]=t*x+r*dx,t*y+r*dy
		end
		paper(b,tint,points,z+depth,rim)
	end
	paint(c.dark,0,true, -.02,-.28, .36,-1, .77,-.73, .94,-.32, 1,0, .87,.68, .47,1, .08,.59)
	paint(c.mid,.002,false, .025,.08, .07,-.31, .362,-.91, .763,-.65, .95,-.16)
	paint(c.light,.004,false, .025,.08, .085,.55, .457,.959, .862,.621, .983,.02)
	paint(c.edge,.006,false, .55,-.77, .662,-.677, .75,.663, .65,.758)
	paint(c.tip,.008,false, .756,-.654, .918,-.304, .99,-.007, .862,.637, .802,.654)
	paint(gold,.010,false, .077,.071, .78,.107, .928,.009, .235,-.072)
end

local function fan(b,c)
	feather(b,c,.76,-.743,.169,.010)
	feather(b,c,1.097,-.544,.21,.03)
end

local function tip(b,c)
	feather(b,c,1.323,-.234,.23,.010)
	feather(b,c,1.466,.13,.224,.03)
	feather(b,c,1.57,.54,.216,.05)
end

local function mesh(surface,draw,c)
	local b={surface=surface,byColor={},layers={}}
	draw(b,c)
	local id,err=world.mesh(b.layers,{visible=false, solid=false, tag="travel-card"})
	assert(id,err)
	return id
end

function M.init(clock: number)
	local surface=94+clock
	for i=1,4 do
		local function wing(c)
			return {shoulder=mesh(surface,shoulder,c),fan=mesh(surface,fan,c),tip=mesh(surface,tip,c)}
		end
		local s={spans={},used=0,hook=mesh(surface,hook),pack=mesh(surface,harness),near=wing(near),far=wing(far)}
		for j=1,SPANS do s.spans[j]=mesh(surface,cord) end
		seats[i]=s
	end
end

local function show(id,x,y,z,a,w,h)
	world.set(id,{visible=true, pos=v(x,y,z),rot=v(0,0,a),size=v(w,h,1)})
end

local function off(id)
	world.set(id,{visible=false})
end

local function line(s,k,hand)
	local h=k.hook
	local n=0
	if h and hand then
		local ax,ay=h.x-hand.x,h.y-hand.y
		local direction=math.atan2(ay,ax)
		local time=game.time()
		local turn=direction+(if h.attached then 0 else .30*sin(time*36))
		local x,y=h.x-.343*cos(turn),h.y-.343*sin(turn)
		local dx,dy=x-hand.x,y-hand.y
		local d=math.sqrt(dx*dx+dy*dy)
		local depth=.544+k.wslot*.006
		-- The spool is measured from the torso, even as the arm reaches
		-- up. A change of grip should never make a taut line sag.
		local rx,ry=h.x-k.body.x,h.y-k.body.y-1.1
		local slack=math.max(0,h.length-math.sqrt(rx*rx+ry*ry)-.01)
		local sag=if h.attached then math.min(1.3,.46*math.sqrt(slack*(2*d+slack))) else math.min(.19,d*.06)
		local ripple=if h.attached then 0 else .093
		n=math.min(SPANS,math.max(1,math.ceil(d+2*sag)))
		local px,py=hand.x,hand.y
		for i=1,n do
			local t=i/n
			local bow=4*t*(1-t)
			local sway=ripple*bow*sin(time*26-9*t)
			local nx=hand.x+t*dx-sway*sin(direction)
			local ny=hand.y+t*dy+sway*cos(direction)-sag*bow
			local u,w=nx-px,ny-py
			show(s.spans[i],px,py,depth,math.atan2(w,u),math.max(.001,math.sqrt(u*u+w*w)),1)
			px,py=nx,ny
		end
		show(s.hook,h.x,h.y,depth,turn,1,1)
	elseif s.used>0 then
		off(s.hook)
	end
	for i=n+1,s.used do off(s.spans[i]) end
	s.used=n
end

-- With the wing stowed the outer feathers tuck back against the spar.
-- Each hinge has a separate phase lag so the paper tips trail the downbeat.
local function fly(s,k)
	local lift=clamp(k.lift or 0,0,1)
	if not k.wings or lift<.01 then
		if s.deployed then
			for _,id in s.near do off(id) end
			for _,id in s.far do off(id) end
			off(s.pack)
			s.deployed=false
		end
		return
	end
	s.deployed=true
	local b,face=k.body,k.face
	local x,y=b.x-.27*face,b.y+.865
	local open=lift*lift*(3-2*lift)
	local power=if k.flying then 1 else lift
	local phase=k.flap or 0
	local function side(p,dir,z,size,lag)
		local a=phase-lag
		local inner=1.36 + open*(-.84+.49*power*cos(a))
		local outer=-1.98 + open*(2.08+.67*power*cos(a-.53))
		local spread=outer+.31*(1-open)+.13*power*sin(a-.74)
		local jointX=x+dir*HINGE*size*cos(inner)
		local jointY=y+HINGE*size*sin(inner)
		show(p.shoulder,x,y,z+.131,dir*inner,dir*size,size)
		show(p.tip,jointX,jointY,z+.050,dir*outer,dir*size,size)
		show(p.fan,jointX,jointY,z,dir*spread,dir*size,size)
	end
	local scale=.44+.56*open
	side(s.near,-face,.159,scale,0)
	side(s.far,face,.002,scale*.92,.17)
	show(s.pack,x,y,.342,0,face,1)
end

function M.hide(slot:number)
	local s=seats[slot]
	line(s,{},nil)
	fly(s,{})
end

function M.show(k,hand:vector?)
	local s=seats[k.wslot]
	if not k.alive then M.hide(k.wslot) return end
	line(s,k,hand)
	fly(s,k)
end

return M
