-- Cosmetic rigid parts only. A walker supplies the same landmarks to both models.
local v = vector.create
local ink, shell, copper, ice = "#162133", "#30415a", "#ff6929", "#6efbff"
local ceramic, steel = "#f4ede0", "#657485"
local zero = v(0,0,0)
local function make(shape, color, size, glow)
	return world.spawn(shape, {
		size = size, solid = false, color = color, emissive = glow or 0,
		roughness = if color == ink then 0.41 else 0.32,
		metal = if color == steel then 0.78 else 0.18,
	})
end

local function build(robot)
	local body, legs = {}, {}
	local function part(shape, color, offset, size, glow)
		table.insert(body, {id = make(shape, color, size, glow), offset = offset})
	end
	if robot then
		-- An inspection platform with an armoured cab, rangefinder and engine vents.
		part("cube",ink,zero,v(0.86,0.28,1.08))
		part("cube",steel,v(0,-0.16,0),v(0.56,0.14,0.7))
		part("cube",ceramic,v(0,0.14,-0.09),v(0.93,0.34,0.95))
		part("cube",copper,v(0,0.33,-0.12),v(0.5,0.08,0.64))
		part("cube",ink,v(0,0.15,0.47),v(0.75,0.3,0.28))
		part("cube",ice,v(0,0.14,0.616),v(0.52,0.045,0.018),1.2)
		for s = -1,1,2 do
			part("cube",copper,v(s*0.428,0.035,0.14),v(0.14,0.34,0.25))
			part("cube",ink,v(s*0.36,0.45,-0.4),v(0.028,0.41,0.028))
			part("sphere",ice,v(s*0.36,0.66,-0.4),0.065,1.2)
			for i = 1,4 do
				part("cube",ink,v(s*0.468,0.165,-0.46+i*0.09),v(0.024,0.16,0.038))
			end
		end
	else
		-- The abdomen is layered so its transverse bands read in silhouette.
		part("sphere",ink,v(0,0.06,-0.36),v(0.73,0.58,0.82))
		part("sphere",copper,v(0,0.077,-0.45),v(0.74,0.584,0.49))
		part("sphere",ink,v(0,0.088,-0.52),v(0.714,0.55,0.48))
		part("sphere",shell,v(0,0.025,0.17),v(0.59,0.41,0.61))
		part("sphere",ink,v(0,0,0.405),v(0.53,0.32,0.32))
		for s = -1,1,2 do
			part("sphere",ice,v(s*0.075,0.047,0.553),0.088,1.3)
			part("sphere",ice,v(s*0.169,0.04,0.526),0.052,1)
			part("sphere",ice,v(s*0.215,0.071,0.477),0.037,1)
			part("sphere",steel,v(s*0.122,-0.108,0.51),v(0.077,0.16,0.079))
			part("sphere",copper,v(s*0.107,0.222,0.18),v(0.059,0.034,0.22))
		end
	end
	for i = 1, if robot then 4 else 8 do
		legs[i] = {
			hip = make("sphere",ink,if robot then 0.285 else 0.122),
			thigh = make(if robot then "cube" else "sphere",if robot then ceramic else shell,1),
			band = make(if robot then "cube" else "sphere",copper,1),
			knee = make("sphere",ink,if robot then 0.249 else 0.104),
			kneecap = make("sphere",if robot then copper else steel,if robot then 0.149 else 0.053),
			shin = make(if robot then "cube" else "sphere",ink,1),
			boot = make(if robot then "cube" else "sphere",if robot then steel else copper,1),
			foot = make(if robot then "cube" else "sphere",ink,if robot then v(0.26,0.11,0.34) else v(0.047,0.065,0.047)),
		}
	end
	return { body = body, legs = legs, robot = robot }
end

-- Orient each part's long (+Z) axis along the segment between its endpoints.
local function segment(id, a, b, width, overlap)
	local d = b - a
	local length = math.max(0.001,vector.magnitude(d))
	local rotation = v(-math.asin(math.clamp(d.y/length,-1,1)),math.atan2(d.x,d.z),0)
	world.set(id,{pos=(a+b)*0.5,rot=rotation,size=v(width,width,length*overlap)})
end

local function between(a,b,t)
	return a+(b-a)*t
end

local function pose(model,p)
	for _,item in model.body do
		local t = item.offset
		world.set(item.id,{pos=p.center+p.right*t.x+p.up*t.y+p.forward*t.z,rot=p.rot})
	end
	local robot = model.robot
	for i,leg in p.legs do
		local m = model.legs[i]
		local a,b,c = leg.hip,leg.knee,leg.foot
		local side = if i%2 == 1 then 1 else -1
		world.place(m.hip,a)
		world.place(m.knee,b)
		world.place(m.kneecap,b+p.right*side*(if robot then 0.091 else 0.041))
		segment(m.thigh,a,b,if robot then 0.177 else 0.089,if robot then 1 else 1.1)
		segment(m.band,between(a,b,0.63),between(a,b,0.8),if robot then 0.184 else 0.088,1)
		segment(m.shin,b,c,if robot then 0.095 else 0.059,if robot then 1 else 1.04)
		segment(m.boot,between(b,c,0.67),between(b,c,0.89),if robot then 0.135 else 0.05,1)
		world.place(m.foot,c+v(0,if robot then 0.055 else 0.02,0),p.rot.y)
	end
end

return { build = build, pose = pose }
