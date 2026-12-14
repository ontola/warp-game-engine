-- Brass-eyed moth lanterns and the three little lights of Mooncap Wood.
local Cut = require("lib/cut-paper")
local Stamps = require("lib/heirloom-stamps")
local v = vector.create
local sin,cos = math.sin,math.cos
local M = {}
local flies, lamps = {}, {}
local ink, pine, gold, cream = "#352637", "#234f48", "#ffba32", "#fff4c4"

local function paint(b,color,points,z)
	Cut.face(b,color,points,Cut.triangles(points),0,0,z,b.surface,false)
end

local function oval(b,color,x,y,rx,ry,z)
	local p = {}
	for i=0,7 do
		local a = i*math.pi/4
		table.insert(p,x+rx*cos(a))
		table.insert(p,y+ry*sin(a))
	end
	paint(b,color,p,z)
end

-- Two stiff strips overlap at the hinge. Their paper vein stays bright
-- when the undersides turn against the blue moonlit stage.
local function forewing(b)
	paint(b,pine,{0,.016,.095,.082,.253,.088,.336,.027,.297,-.04,.158,-.074,.042,-.057},0)
	paint(b,"#7abfa3",{.028,.012,.104,.063,.246,.07,.309,.024,.178,-.021},.003)
	paint(b,cream,{.07,.03,.113,.063,.24,.068,.289,.036,.16,.026},.006)
	paint(b,"#6b99a0",{.018,-.015,.309,.024,.266,-.027,.149,-.052},.004)
	paint(b,gold,{.07,-.009,.276,.016,.193,.018},.008)
end

local function friend(b)
	-- The four folded facets come together at the luminous belly.
	paint(b,pine,{-.226,-.055,-.095,.055,.009,.139,.129,.048,.224,-.06,
		.116,-.144,.007,-.323,-.113,-.146},0)
	paint(b,"#ee8628",{-.191,-.057,.006,.097,.192,-.057,.097,-.128,.006,-.28,-.091,-.127},.003)
	paint(b,"#ffbe23",{-.191,-.057,.006,.097,.192,-.057,.004,-.074},.006)
	paint(b,"#ffe249",{-.191,-.057,.004,-.074,.006,-.28,-.091,-.127},.008)
	paint(b,cream,{-.092,-.088,-.03,-.065,.003,.008,.037,-.067,.099,-.09,.032,-.112,
		.002,-.202,-.025,-.113},.011)
	for _,s in {-1,1} do
		paint(b,pine,{s*.047,.183,s*.081,.293,s*.155,.323,s*.1,.277,s*.068,.179},.012)
		oval(b,gold,s*.147,.318,.032,.029,.015)
	end
	paint(b,pine,{-.195,.077,-.145,.192,-.035,.243,.107,.223,.181,.159,.196,.075,
		.128,.006,.007,-.022,-.131,.007},.018)
	paint(b,"#62976a",{-.133,.17,-.033,.231,.107,.214,.147,.179,.01,.198},.021)
	for _,s in {-1,1} do
		local x,y = s*.077,.111+s*.009
		oval(b,cream,x,y,.066,.081,.024)
		oval(b,ink,x+.014,y-.009,.035,.053,.027)
		oval(b,cream,x+.004,y+.012,.014,.017,.030)
	end
	paint(b,gold,{-.032,.043,.039,.043,.003,.008},.031)
end

-- Print the exact inventory dies into the world. The smaller stock uses
-- a narrow edge so the amber window stays legible at walking distance.
local function lantern(b,tier)
	local u,z = .0156,0
	local p = {}
	function p.cut(color,points,rim)
		local paper={}
		local cx,cy=0,0
		for i=1,#points,2 do
			local x,y=points[i]*u,-points[i+1]*u
			paper[i],paper[i+1]=x,y
			cx+=x
			cy+=y
		end
		if rim then
			local edge={}
			cx,cy=cx*2/#points,cy*2/#points
			for i=1,#points,2 do
				edge[i]=cx+(paper[i]-cx)*1.12
				edge[i+1]=cy+(paper[i+1]-cy)*1.12-.007
			end
			paint(b,ink,edge,z)
			z+=.001
		end
		paint(b,color,paper,z)
		z+=.001
	end
	function p.dot(color,x,y,r,rim)
		if rim then
			oval(b,ink,x*u,-y*u,(r+.7)*u,(r+.7)*u,z)
			z+=.001
		end
		oval(b,color,x*u,-y*u,r*u,r*u,z)
		z+=.001
	end
	function p.line(color,x,y,tx,ty,w,rim)
		local a=math.atan2(ty-y,tx-x)
		local dx,dy=-sin(a)*w*.5,cos(a)*w*.5
		p.cut(color,{x+dx,y+dy,tx+dx,ty+dy,tx-dx,ty-dy,x-dx,y-dy},rim)
	end
	Stamps.draw(p,"lantern",tier)
end

local function card(layers)
	local id,err=world.mesh(layers,{tag="light-friend",visible=false,solid=false})
	assert(id,err)
	return id
end

function M.init(clock: number)
	local function stamp(draw,tier)
		local b = {surface=94+clock,byColor={},layers={}}
		draw(b,tier)
		return b.layers
	end
	local body,wing=stamp(friend),stamp(forewing)
	for i=1,3 do
		flies[i]={body=card(body),left=card(wing),right=card(wing)}
	end
	for i=1,4 do lamps[i]={} end
	for tier=1,3 do
		local print=stamp(lantern,tier)
		for i=1,4 do lamps[i][tier]=card(print) end
	end
end

local function place(id,x,y,z,face,angle)
	world.set(id,{visible=true,pos=v(x,y,z),size=v(face,1,1),rot=v(0,0,angle)})
end

function M.fly(i,x,y,t)
	local f=flies[i]
	if not x then
		if f.visible then
			world.set(f.body,{visible=false})
			world.set(f.left,{visible=false})
			world.set(f.right,{visible=false})
			f.visible=false
		end
		return
	end
	f.visible=true
	local phase=t*(28+i)+i*2.15
	local lean=.12*sin(t*4+i)
	local z=.66+.05*i
	place(f.left,x-.092,y+.046,z,-1,lean-.24-.63*sin(phase))
	place(f.right,x+.092,y+.046,z,1,lean+.24+.63*sin(phase+.16))
	place(f.body,x,y,z+.016,1,lean)
end

function M.lamp(slot,x,y,face,tier,t)
	local s=lamps[slot]
	local id=if x then s[tier] else nil
	if s.active and s.active~=id then world.set(s.active,{visible=false}) end
	s.active=id
	if not id then return end
	local a=.17*sin(7*t+slot)+.07*sin(3*t)
	-- Turn about the top loop where the lamp hangs from the belt.
	place(id,x+face*.16*sin(a),y+.018*sin(9*t+slot),.459,face,face*a)
end

return M
