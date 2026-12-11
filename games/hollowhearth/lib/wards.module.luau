-- Each planted torch marks the foot of a wind ward. The slate-blue pole and
-- the folded lantern wheel are separate, pre-cut pieces with one brass axle.
local Card = require("lib/cut-paper")
local T = require("content/tiles")
local v = vector.create
local M = { LIMIT = 12 }

local slots = {}
local count = 0
local axle = 2.04
local radius = 5
local toffee, ink, kraft = "#9c6546", "#63473b", "#d0a474"
local pine, sage = "#46716a", "#78a393"
local gold, honey, butter = "#dca64f", "#edbc68", "#fae1a0"
local red = "#b95c49"

local function polygon(b, dye, pts, depth)
	Card.face(b,dye,pts,Card.triangles(pts),0,0,depth,b.surface,false)
end

local function disc(b,dye,x,y,rx,ry,z)
	local p={}
	for n=1,10 do
		local a=n*math.pi/5
		table.insert(p,x+rx*math.cos(a)); table.insert(p,y+ry*math.sin(a))
	end
	polygon(b,dye,p,z)
end

local function post(surface)
	local b={byColor={},layers={},surface=surface}
	-- A torn foot, a sliver of exposed stock and two wraps of thread.
	polygon(b,ink,{-0.24,0,-0.15,0.12,-0.13,1.9,-0.07,2.13,0.08,2.19,0.18,2.05,0.13,0.13,0.23,0.04,0.21,0},0)
	polygon(b,pine,{-0.14,0.06,-0.09,1.86,-0.03,2.1,0.07,2.11,0.12,2.03,0.08,0.08},0.010)
	polygon(b,sage,{-0.124,0.09,-0.084,1.86,-0.045,1.97,-0.07,1.04,-0.087,0.21},0.019)
	polygon(b,kraft,{0.062,0.14,0.09,0.22,0.083,0.86,0.046,0.67},0.021)
	for _,y in {0.32,0.42,1.35} do polygon(b,toffee,{-0.14,y,0.12,y+0.047,0.12,y+0.105,-0.14,y+0.062},0.028) end
	-- A pennant hangs under the wheel. The narrow cream stripe is its turned hem.
	polygon(b,red,{-0.14,1.47,0.17,1.48,0.20,1.20,0.12,0.92,0.025,1.025,-0.10,0.83,-0.09,1.12},0.036)
	polygon(b,"#d98a68",{-0.13,1.46,-0.07,1.46,-0.04,1.12,-0.095,0.96,-0.085,1.2},0.043)
	polygon(b,kraft,{-0.18,1.46,0.17,1.51,0.18,1.45,-0.16,1.40},0.05)
	polygon(b,toffee,{-0.25,1.80,0.06,2.31,0.16,2.28,-0.13,1.74},0.033)
	disc(b,ink,0,axle,0.23,0.23,0.042)
	return b.layers
end

local function wheel(surface)
	local b={byColor={},layers={},surface=surface}
	-- Each sail is a bent, pointed pocket. The straight tip, dark reverse,
	-- perforations and one misaligned raised lip give every fold a direction.
	for i=0,4 do
		local a=(i/5+0.06)*2*math.pi
		local cs,sn=math.cos(a),math.sin(a)
		local function blade(dye,pts,z)
			local rotated={}
			for j=1,#pts,2 do
				local x,y=pts[j],pts[j+1]
				table.insert(rotated,x*cs-y*sn); table.insert(rotated,x*sn+y*cs)
			end
			polygon(b,dye,rotated,z)
		end
		blade(ink,{.07,-.12,.32,-.22,.55,-.15,.84,.065,.63,.24,.31,.26,.18,.18},0)
		blade(if i%2==0 then gold else honey,{.10,-.087,.34,-.18,.54,-.117,.79,.068,.59,.19,.30,.22,.21,.15},.010)
		blade(if i%2==0 then butter else "#f5d485",{.15,.017,.56,.052,.79,.068,.59,.19,.30,.22},.022)
		blade(toffee,{.34,-.18,.54,-.117,.77,.061,.55,-.010},.024)
		blade(if i==1 or i==4 then pine else "#bb7e4c",{.385,.081,.423,.127,.477,.094,.432,.070},.031)
		blade("#f8dea0",{.51,-.079,.54,-.077,.64,-.006,.60,-.025},.033)
	end
	disc(b,toffee,0,0,.214,.212,.04)
	disc(b,pine,-.007,.008,.176,.173,.05)
	disc(b,gold,-.006,.013,.126,.127,.057)
	polygon(b,butter,{-.076,.019,-.012,.094,.061,.025,.004,-.074},.065)
	disc(b,ink,.002,.013,.029,.03,.072)
	return b.layers
end

local function pooled(layers,tag)
	local id,err=world.mesh(layers,{visible=false,solid=false,tag=tag})
	assert(id,err)
	return id
end

function M.init(clock: number?)
	table.clear(slots)
	count=0
	local surface=88+(clock or 3)
	local stand,rotor=post(surface),wheel(surface)
	for i=1,M.LIMIT do
		slots[i]={post=pooled(stand,"ward-post"),rotor=pooled(rotor,"ward-star"),used=false}
	end
end

function M.count(): number
	return count
end

function M.built(x0: number,y0: number): boolean
	local free=nil
	for _,s in slots do
		if s.used and s.x0==x0 and s.y0==y0 then return true end
		if not s.used and not free then free=s end
	end
	if not free then return false end
	local x=x0+0.5
	free.used,free.x0,free.y0=true,x0,y0
	free.angle=((x0*7+y0*13)%16)*.045
	free.speed,free.wind=0,0
	world.set(free.post,{visible=true,pos=v(x,y0,-.17)})
	world.set(free.rotor,{visible=true,pos=v(x,y0+axle,-.055),rot=v(0,0,free.angle)})
	count+=1
	return true
end

-- Called for a creature's feet when applying the night slowdown. Two
-- overlapping lanterns both turn, while the creature receives one slowdown.
function M.covers(x: number,y: number): boolean
	local covered=false
	for _,s in slots do
		if s.used then
			local dx,dy=x-s.x0-0.5,y-s.y0
			if dx*dx+dy*dy<=radius*radius then
				covered=true
				s.wind=.18
			end
		end
	end
	return covered
end

function M.tick(dt: number,night: boolean)
	if count==0 then return end
	for _,s in slots do
		if not s.used then continue end
		-- The torch takes only the centre two cell columns of its tile. Read
		-- its actual stock so flood water or another object cannot stand in for it.
		local x,y=s.x0,s.y0
		if cells.count(x+.375,y,x+.625,y+.75,T.TORCH)==0 then
			world.set(s.post,{visible=false}); world.set(s.rotor,{visible=false})
			s.used=false; count-=1
			continue
		end
		local target=if night and s.wind>0 then 2.7 else 0
		s.wind=math.max(0,s.wind-dt)
		s.speed+=(target-s.speed)*math.min(1,dt*(if target>0 then 5.2 else 4.0))
		if s.speed>.025 then
			s.angle=(s.angle+s.speed*dt)%(2*math.pi)
			world.set(s.rotor,{rot=v(0,0,s.angle)})
		else
			s.speed=0
		end
	end
end

return M
