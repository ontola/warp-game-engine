-- One static batch for the square, independent of the destructible houses.
-- Leave the existing sidewalk in charge of all walking and wheel contact.
local M = require("kit/masonry")
local v = vector.create
local X, Y, Z = v(1,0,0), M.up, v(0,0,1)
local cream, stone, sand = "#f2dbaf", "#d7b698", "#b69874"
local paver, clay, olive = "#c8ac89", "#ae5d42", "#305348"
local brass, iron, glow = "#e7ae4c", "#433631", "#fff1bd"
local water, spray = "#449b9e", "#a9e3df"
local square = {}

local function radial(i,count)
	local a = i*math.pi*2/count
	return v(math.cos(a),0,math.sin(a))
end

local function paving(origin)
	-- Kind 24 uses the town's metre-scaled stone joints. The inlaid
	-- sunburst and approach borders share edges with the field stones.
	local function strip(x0,x1,z0,z1,color)
		M.face(color,24,origin+v(x0,0,z0),origin+v(x0,0,z1),
			origin+v(x1,0,z1),origin+v(x1,0,z0))
	end
	for _,s in {-1,1} do
		local z0,z1 = if s<0 then -17.4 else 4.5, if s<0 then -4.5 else 17.4
		local w = if s<0 then 2.86 else 1.74
		strip(-w,w,z0,z1,paver)
		for _,k in {-1,1} do
			local a,b = w*k,(w+.19)*k
			strip(math.min(a,b),math.max(a,b),z0,z1,clay)
		end
		strip(-16.9,-w-.19,z0,z1,sand)
		strip(w+.19,16.9,z0,z1,sand)
	end
	strip(-16.9,-4.3,-4.5,4.5,paver)
	strip(1.1,16.9,-4.5,4.5,paver)
	strip(-4.3,1.1,-4.5,-2.7,paver)
	strip(-4.3,1.1,2.7,4.5,paver)
	local p = origin-X*1.6
	local function corner(d) return p+d*(2.7/math.max(math.abs(d.x),math.abs(d.z))) end
	for i=1,16 do
		local a,b = radial(i-1,16),radial(i,16)
		local l,r = p+a*1.36,p+b*1.36
		local u,w = p+a*2.19,p+b*2.19
		M.face(cream,nil,p,r,l)
		M.face(if i%2==0 then olive else clay,nil,l,r,w)
		M.face(cream,nil,l,w,u)
		M.face(clay,nil,u,w,p+b*2.38,p+a*2.38)
		M.face(paver,24,p+a*2.38,p+b*2.38,corner(b),corner(a))
	end
end

local function fountain(p,solid)
	solid(p+Y*.32,2.06,.64,2.06)
	solid(p+Y*1.26,.42,1.36,.42)
	M.turn(p,1.23,.12,1.23,sand,12)
	M.turn(p+Y*.12,.97,.43,1.13,stone,12)
	M.turn(p+Y*.55,1.18,.13,1.18,cream,12)
	M.turn(p+Y*.69,.26,.65,.14,sand,8)
	M.turn(p+Y*1.34,.14,.21,.53,cream,10)
	M.turn(p+Y*1.56,.12,.19,.085,stone,8)
	M.turn(p+Y*1.75,.14,.20,0,brass,8)
	for _,pool in {{.689,1.06,12},{1.559,.49,10}} do
		local c = p+Y*pool[1]
		for i=1,pool[3] do
			M.face(water,5,c,c+radial(i,pool[3])*pool[2],c+radial(i-1,pool[3])*pool[2])
		end
	end
	for i=1,6 do
		local d = radial(i,6)
		local prev = p+Y*1.56+d*.49
		for j=1,5 do
			local nextPoint = p+Y*(1.56-.036*j*j)+d*(.49+.074*j)
			M.beam(prev,nextPoint,.031,spray)
			prev = nextPoint
		end
	end
end

-- A small set of continuous strokes keeps the name legible from the road.
local strokes = {
	O={{1,0,3,0,4,1,4,5,3,6,1,6,0,5,0,1,1,0}},
	L={{0,6,0,0,4,0}},
	D={{0,0,0,6,2.5,6,4,4.5,4,1.5,2.5,0,0,0}},
	T={{0,6,4,6},{2,6,2,0}},
	W={{0,6,.7,0,2,3.8,3.3,0,4,6}},
	N={{0,0,0,6,4,0,4,6}},
}

local function plaque(p)
	M.block(p,3.86,.94,.18,olive)
	for _,s in {-1,1} do
		M.block(p+Y*(s*.44),3.94,.062,.22,brass)
		M.block(p+v(s*1.14,-.38,-.24),.135,.51,.51,iron)
	end
	for i,ch in string.split("OLD TOWN","") do
		if ch==" " then continue end
		local left = p+v((i-4.5)*.466-.157,-.262,.113)
		for _,path in strokes[ch] do
			for j=1,#path-2,2 do
				local a = left+v(path[j]*.0785,path[j+1]*.087,0)
				local b = left+v(path[j+2]*.0785,path[j+3]*.087,0)
				local along = vector.normalize(b-a)*.029
				local across = v(-along.y,along.x,0)
				a,b = a-along,b+along
				M.face(glow,31,a-across,b-across,b+across,a+across)
			end
		end
	end
end

local function gateway(p,solid)
	for _,s in {-1,1} do
		local pier = p+X*(2.31*s)
		solid(pier+Y*1.34,.82,2.68,.94)
		M.block(pier+Y*.15,.82,.30,.99,sand)
		for i=1,6 do
			M.block(pier+Y*(.3+(i-.5)*.36),.706,.354,.82,if i%3==0 then stone else cream)
		end
		M.block(pier+Y*2.57,.82,.22,1.04,stone)
		local pot = pier+Z*.91
		M.pot(pot,.94)
		solid(pot+Y*.24,.56,.48,.56)
	end
	local arch = p+Y*2.68
	M.arch(arch+Z*.41,X,Z,1.90,.82)
	plaque(p+Y*4.86+Z*.52)
	M.beam(p+Y*4.62,p+Y*3.94,.046,iron)
	M.turn(p+Y*3.86,.28,.16,0,iron,6)
	M.turn(p+Y*3.50,.14,.36,.21,glow,6)
	M.turn(p+Y*3.41,.08,.09,.19,iron,6)
end

local function stall(p,solid)
	-- The grocer rolls the fruit out into the sun beside the doorway.
	solid(p+Y*.42,1.08,.84,2.1)
	M.block(p+Y*.39,.92,.78,2.06,"#77472d")
	for i,color in {"#c83b28","#f8b32e","#809943"} do
		local c=p+Y*.83+Z*((i-2)*.7)
		M.block(c,1.05,.21,.65,"#cea569")
		for row=-1,1 do
			for j=-1,1 do
				M.turn(c+v(row*.289,.095,j*.188),.109,.16,.063,color,5)
			end
		end
		M.block(c+X*.54,.03,.13,.32,cream)
	end
end

local function cafe(p,solid,shade)
	-- A shaded table and two chairs leave a clear path to the counter.
	solid(p+Y*.41,.96,.82,.96)
	solid(p+Y*1.63,.085,1.64,.085)
	M.turn(p,.3,.085,.3,iron,8)
	M.turn(p+Y*.085,.084,.67,.084,iron,8)
	M.turn(p+Y*.75,.56,.07,.56,cream,12)
	M.turn(p+Y*.82,.04,1.90,.04,iron,7)
	for i=1,12 do
		local l,r=radial(i-1,12)*1.32,radial(i,12)*1.32
		local a,b=p+l+Y*2.15,p+r+Y*2.15
		local apex=p+Y*2.75
		local color=if i%2==1 then cream else shade or "#c54931"
		M.face(color,nil,apex,b,a)
		M.face(color,nil,apex-Y*.025,a-Y*.025,b-Y*.025)
		M.face(color,nil,a,b,b-Y*.16,a-Y*.16)
	end
	for _,s in {-1,1} do
		local at=p+X*(.88*s)
		solid(at+Y*.42,.55,.84,.54)
		for _,k in {-1,1} do
			M.block(at+v(.21*s,.45,.21*k),.056,.90,.056,olive)
			M.block(at+v(-.21*s,.21,.21*k),.056,.42,.056,olive)
		end
		M.block(at+Y*.47,.52,.085,.54,clay)
		M.block(at+v(.21*s,.8,0),.067,.18,.55,olive)
		M.turn(p+v(.26*s,.82,.11),.073,.115,.084,glow,6)
	end
end

local function planter(p,solid)
	solid(p+Y*.35,1.24,.70,1.20)
	M.block(p+Y*.31,1.16,.62,1.12,clay)
	M.block(p+Y*.64,1.26,.13,1.22,cream)
	M.block(p+Y*.71,1.07,.04,1.04,iron)
	M.turn(p+Y*.73,.135,1.07,.085,iron,6)
	for i=0,2 do
		local at = p+Y*(1.15+.76*i)
		M.turn(at,.36,.37,.62-.09*i,olive,7)
		M.turn(at+Y*.37,.62-.09*i,1.46,0,if i==0 then olive else "#557644",7)
	end
	for i=1,9 do
		M.foliage(p+Y*.70+radial(i,9)*.43,.25,i,if i%3==0 then "#ef6552" else nil)
	end
end

-- Hang festival flags between iron standards so changing a house doesn't
-- leave the end of a cable suspended in midair.
local function flags(a,b,solid)
	for _,foot in {a,b} do
		solid(foot+Y*2.39,.16,4.78,.16)
		M.turn(foot,.145,.45,.124,olive,6)
		M.turn(foot+Y*.45,.072,4.33,.052,iron,6)
		M.turn(foot+Y*4.78,.104,.18,0,brass,6)
	end
	local function rope(t)
		return a+(b-a)*t+Y*(4.68-2.6*t*(1-t))
	end
	local count=math.floor(vector.magnitude(b-a)/.68)
	local palette={cream,"#b73f2d","#387876","#f1a434"}
	for i=1,count do
		local start,last = rope((i-1)/count),rope(i/count)
		M.beam(start,last,.024,iron)
		local l,r=rope((i-.87)/count),rope((i-.13)/count)
		local tip=(l+r)*.5+v(.045,-.55,.064)
		local color=palette[1+i%4]
		M.face(color,nil,l,r,tip)
		M.face(color,nil,r-Y*.01,l-Y*.01,tip-Y*.01)
	end
end

function square.build(s,x,y,z,obstacle)
	local p = v(x,y+.01,z)
	-- obstacle also feeds the roof query. Only register ground-supported
	-- masses here so that walking beneath the arch stays possible.
	local function solid(c,w,h,d)
		obstacle(s,c.x,c.y,c.z,w,h,d,stone,nil,{visible=false})
	end
	paving(p)
	fountain(p-X*1.6,solid)
	stall(p+v(-4.75,0,2.36),solid)
	cafe(p+v(3.60,0,2.42),solid)
	gateway(p+Z*16.3,solid)
	for _,k in {-1,1} do planter(p+v(k*3.54,0,-4.24),solid) end
	-- The bell square and the narrow streets have different sightlines.
	-- Leave the through routes open and group stalls in the wider pockets.
	local function at(x,z) return v(x,y+.01,z) end
	for _,q in {{46,100},{65.4,102.2},{49.7,119},{58.5,124.4},{88.2,105.5},
			{51.4,72.7},{87.6,79},{34,135.3},{66,134.5},{90.2,143.5}} do
		planter(at(q[1],q[2]),solid)
	end
	cafe(at(48.9,102.6),solid,"#397869")
	cafe(at(65.2,105.5),solid)
	stall(at(52,124),solid)
	flags(at(47,104.7),at(47.8,113.8),solid)
	flags(at(61.2,103.3),at(68,107.8),solid)
	flags(at(53,72.6),at(63.3,72.2),solid)
	flags(at(24,145.8),at(33.7,145.2),solid)
	M.flush()
end

return square
