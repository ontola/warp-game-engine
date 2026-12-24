-- Port Meridian's waterline. The sea stays scenery so a wave never changes
-- collision, a flight limit, the result of a trace or a mission target.
local M = require("kit/masonry")
local v = vector.create
local harbor = {}
local SEA = -3.5

-- A dark wet skirt and a broken, sloping crown. All the shelves and their
-- smaller splinters go into a single noncolliding mesh.
local function stone(at,r,h,seed)
	local top=at+v(.21*r,h,-.14*r)
	local function edge(i)
		local a=i*math.pi/4+seed
		local radial=v(math.cos(a),0,math.sin(a))*r*(1+.115*math.sin(3*a+seed))
		local lip=at+radial+v(0,h*(.12+.05*math.cos(3*a)),0)
		local cap=top+radial*(.59+.14*math.sin(2*a)) - v(0,h*(.28+.22*math.sin(a+seed)),0)
		return at+radial*1.17-v(0,.64,0),lip,cap
	end
	local a,b,c=edge(0)
	for i=1,8 do
		local d,e,f=edge(i%8)
		M.face("#343e40",nil,a,b,e,d)
		M.face("#555954",nil,b,c,f)
		M.face("#5c5d56",nil,b,f,e)
		M.face("#747267",nil,c,top,f)
		a,b,c=d,e,f
	end
end

function harbor.breakwater()
	-- X/Z and effective radius also locate the breaks in surface.wgsl.
	for i,site in {{195,88,1.55},{200.5,94.2,1.10},{193,118,1.35},{189.4,124.6,.98}} do
		local at,r=v(site[1],SEA,site[2]),site[3]
		local side=v(math.sin(i*2.7),0,math.cos(i*2.7))*r
		stone(at,r,r*(.75+.16*math.cos(i*4)),i)
		stone(at+side*.83,r*.48,r*.36,i+.7)
		stone(at-side*.95,r*.34,r*.23,i+1.6)
	end
	M.flush()
end

-- A projectile only disturbs the sea when the resolved segment crosses it.
-- Aimed rays and cover hits above the surface never reach this branch.
function harbor.crossing(source,a,b,energy)
	if a.y>SEA and b.y<=SEA then
		fx.water(source,a+(b-a)*((a.y-SEA)/(a.y-b.y)),energy)
	end
end

function harbor.tick(fleet,onLand)
	-- Sparse pulses keep room in the shared wake history for impacts.
	local tick=game.tick()
	if tick%6~=0 then return end
	local time=game.time()
	if tick%12==0 then
		-- Read the live transform so a moved terminal carries its wash.
		local boat=world.get(fleet.layout.ferry)
		local c,s=math.cos(boat.rot.y),math.sin(boat.rot.y)
		for i,side in {-1,1} do
			local x=side*5.52
			local z=side*21+3.6*math.sin(time*1.12+side)
			local at=boat.pos+v(x*c+z*s,SEA,z*c-x*s)
			fx.water(10+i,at,.39+.16*math.sin(time*3+side))
		end
	end
	for i,car in fleet.vehicles do
		if car.kind~="helicopter" or not car.owner or car.grounded or car.wrecked then continue end
		-- The aircraft is held above the sea. Project its rotor downwash
		-- onto the water and dissipate the pressure with altitude.
		local p=world.get(car.rotor).world_pos
		local force=math.clamp(1-(p.y-SEA)/23,0,1)
		if force<=0 or onLand(p.x,p.z,0) then continue end
		local a=time*11+i
		fx.water(20+i,v(p.x+1.65*math.cos(a),SEA,p.z+1.65*math.sin(a)),force)
	end
end

return harbor
