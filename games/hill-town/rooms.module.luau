-- Nothing here is allocated per distant house except its floor plan.
-- A nearby doorway loads ordinary prewarmed shapes. Multiple visitors
-- share the fixtures, their colliders and their two pools of light.
local B=require("kit/building")
local F=require("kit/footprint")
local v=vector.create
local up=v(0,1,0)
local rooms={}
local looks={
	wall={color="#f5deb3",surface=2}, beam={color="#77472d",surface=5},
	oak={color="#b66d40",surface=5}, floor={color="#c98256",surface=6},
	green={color="#3e7066"}, blue={color="#447a98"}, ink={color="#313031"},
	clay={color="#aa4429"}, flax={color="#ead6ad"}, milk={color="#fff1d2"},
	gold={color="#eeac42"}, cloth={color="#ad3632",surface=8},
}
local function roomLook(name)
	local opts=table.clone(looks[name])
	opts.tag="interior"
	return opts
end

local function point(h,x,y,d)
	return h.door+h.t*x+up*y-h.n*d
end

-- Follow the taper and lateral offset of each individual plot. u is
-- left to right and f is the fraction from the street to the rear wall.
local function anchor(h,u,f)
	local left=h.a+(h.b-h.a)*f
	local right=h.d+(h.c-h.d)*f
	local delta=left+(right-left)*u-h.door
	return vector.dot(delta,h.t),-vector.dot(delta,h.n)
end

function rooms.prepare(town)
	for _,look in looks do world.warm("cube",look) end
	local h=town.homes[town.gallery]
	local p=F.new()
	-- Cut away the front of the upper floor for the stairwell and the
	-- double-height sitting room. Leave the bedroom over the kitchen.
	local x,z=h.door.x,h.door.z
	F.add(p,F.rect(x,z-4.86,8.96,9.44),h.id)
	F.cut(p,F.rect(x-2.10,z-3.20,6.08,7.00))
	h.deck=B.level(h.building,F.finish(p),h.base+2.4,h.height-2.4)
end

local function settle(put,x,d)
	put(x,.23,d,1.96,.41,.76,"green",true)
	put(x,.60,d+.35,1.94,.83,.14,"green",true)
	for _,s in {-1,1} do
		put(x+s*.91,.42,d,.18,.55,.80,"green")
		put(x+s*.41,.46,d,.79,.14,.67,"blue")
		put(x+s*.56,.72,d+.14,.37,.38,.20,if s==1 then "gold" else "flax")
	end
	put(x,.22,d-1.04,.98,.40,.48,"beam",true)
	put(x,.46,d-1.04,1.17,.085,.65,"oak")
	put(x+.26,.548,d-1.04,.19,.082,.30,"milk")
end

local function kitchen(put,x,d)
	put(x,.5,d,.70,.97,2.50,"green",true)
	put(x,.996,d,.79,.076,2.62,"flax")
	for i=-1,1 do
		put(x-.37,.53,d+i*.81,.05,.79,.75,"oak")
		put(x-.413,.81,d+i*.81,.048,.045,.24,"gold")
		put(x,1.32,d+i*.81,.14,.58,.78,"blue")
	end
	put(x,1.046,d-.59,.49,.032,.88,"ink")
	put(x,1.77,d,.44,.07,2.47,"beam")
	for i=-3,3 do
		put(x,1.92,d+i*.32,.16,.22,.17,if i%2==0 then "clay" else "milk")
	end
end

local function bed(put,x,y,d)
	put(x,y+.28,d,1.51,.50,1.94,"beam",true)
	put(x,y+.6,d,1.47,.16,1.91,"milk")
	put(x,y+.69,d-.33,1.51,.085,1.29,"cloth")
	for _,s in {-1,1} do put(x+s*.34,y+.73,d+.60,.59,.19,.36,"flax") end
end

local function bathroom(put,x,d)
	put(x,.035,d,1.56,.058,1.47,"blue")
	put(x-.42,.27,d,.58,.49,.69,"milk",true)
	put(x-.42,.52,d,.48,.034,.56,"blue")
	put(x-.42,.56,d+.34,.56,.81,.19,"milk")
	put(x+.47,.43,d+.32,.53,.85,.51,"green",true)
	put(x+.47,.90,d+.32,.59,.11,.54,"milk")
	put(x+.47,.969,d+.30,.41,.032,.30,"blue")
end

local function grocery(put,h)
	-- Open shop floor, deep stock shelves, counter and striped runner.
	local cx,cd=anchor(h,.25,.35)
	put(cx,.51,cd,.78,1.01,2.52,"green",true)
	put(cx,1.04,cd,.97,.095,2.67,"flax")
	put(.06,.018,2.65,1.35,.028,4.7,"cloth")
	for _,u in {.25,.75} do
		local x,d=anchor(h,u,.75)
		put(x,1.06,d+.28,1.95,2.1,.08,"beam",true)
		for i=0,3 do
			put(x,.22+.52*i,d,1.93,.085,.58,"oak",true)
			for j=-2,2 do
				put(x+j*.35,.43+.52*i,d,.24,.31,.31,({"clay","green","gold","milk"})[1+(i+j)%4])
			end
		end
	end
end

local function cottage(put,h,add)
	settle(put,anchor(h,.25,.34))
	kitchen(put,anchor(h,.795,.28))
	-- The partition runs obliquely between the actual party walls. Its
	-- two doorways open separately to the bathroom and sleeping alcove.
	local a=h.a+(h.b-h.a)*.54
	local b=h.d+(h.c-h.d)*.56
	local c=a+(b-a)*.47
	for _,span in {{a,c},{c,b}} do
		add(B.opening({a=span[1],b=span[2]},h.base,h.height,.13,nil,1.12,0,2.22,roomLook("wall")))
	end
	add({B.wall(c,h.b+(h.c-h.b)*.51,h.base,h.height,.13,roomLook("wall"))})
	bathroom(put,anchor(h,.24,.775))
	local x,d=anchor(h,.765,.815)
	bed(put,x,0,d)
end

local function gallery(put,h,add)
	local function here(x,d) return point(h,x,0,d) end
	add(B.slab(h.deck.plan,h.deck.base,.16,roomLook("oak")))
	add(B.steps(here(0,1.42),here(0,6.70),h.base,h.deck.base,1.68,roomLook("beam")))
	for _,s in {-1,1} do
		for i=1,16 do
			local d=1.42+(i-.5)*.33
			put(.81*s,i*.15+.43,d,.058,.86,.065,"beam",true)
		end
		put(.81*s,2.145,4.06,.091,.092,5.86,"oak",false,math.atan2(2.4,5.28))
	end
	-- The low rail keeps the lower room visible from the upper landing.
	put(-2.66,3.24,6.78,3.61,.10,.10,"beam",true)
	for i=0,13 do put(-4.4+i*.27,2.80,6.78,.05,.8,.05,"green",true) end
	put(1,3.24,3.43,.10,.10,6.51,"beam",true)
	for i=0,22 do put(1,2.80,.24+i*.29,.05,.8,.05,"green",true) end
	for _,d in {1.28,3.95,6.68,9.30} do
		put(0,h.height-.17,d,9.28,.33,.23,"beam")
	end
	put(-2.75,.026,3.56,2.94,.038,4.37,"cloth")
	settle(put,-2.76,4.60)
	kitchen(put,3.96,2.05)
	put(-2.89,1.83,6.56,2.91,1.86,.19,"beam",true)
	put(-2.89,1.83,6.44,2.66,1.59,.07,"blue")
	put(-2.61,1.68,6.36,2.04,.64,.11,"green")
	put(-3.52,2.18,6.34,.42,.42,.12,"gold")
	put(-3.92,4.48,2.54,.032,3.1,.032,"ink")
	put(-3.92,2.94,2.54,.66,.28,.66,"gold")
	put(-3.92,2.78,2.54,.53,.14,.53,"milk")
	put(4.29,3.43,3.22,.42,2.06,5.90,"beam",true)
	for i=1,6 do
		put(4.05,3.43,.34+i*.82,.08,1.96,.79,"oak")
		put(3.98,3.40,.64+i*.82,.09,.16,.053,"gold")
	end
	bed(put,3.05,2.4,2.45)
	put(3.13,2.415,5.08,2.18,.024,1.73,"cloth")
	put(2.94,3.61,6.58,2.89,2.42,.15,"wall",true)
	put(1.54,3.61,8.62,.14,2.42,1.84,"wall",true)
	bathroom(function(x,y,d,w,a,b,c,s) put(x,y+2.4,d,w,a,b,c,s) end,3.28,8.00)
end

local function furnish(h)
	local ids={}
	local function add(items) for _,id in items do table.insert(ids,id) end end
	local rot=v(0,math.atan2(h.n.x,h.n.z),0)
	local function put(x,y,d,w,height,depth,look,solid,pitch)
		local opts=roomLook(look)
		opts.pos,opts.size=point(h,x,y,d),v(w,height,depth)
		opts.rot=if pitch then v(pitch,rot.y,0) else rot
		opts.solid=solid or false
		table.insert(ids,world.spawn("cube",opts))
	end
	-- A border of the original stone paving surrounds the tile inset.
	local left=math.max(anchor(h,0,1),-h.width*.5)
	local right=math.min(anchor(h,1,1),h.width*.5)
	put((left+right)*.5,.006,h.depth*.47,right-left-.33,.01,h.depth*.88,"floor")
	if h.gallery then gallery(put,h,add)
	elseif h.kind=="shop" then grocery(put,h)
	else cottage(put,h,add) end
	return ids
end

local function nearby(h,visitors)
	for _,p in visitors do
		if p.overview then continue end
		if p.inside==h.id then return true end
		if p.inside then continue end
		local delta=p.feet-h.door
		local distance=vector.magnitude(delta)
		if distance<(if h.items then 3.5 else 2.45) then return true end
		-- An open front door gives an early sight line up the stairs.
		-- Only load from further out inside that view cone.
		if distance<5.2 and vector.dot(delta,h.n)>distance*.86
				and vector.dot(delta,p.facing)<-distance*(if h.items then .66 else .82) then
			return true
		end
	end
	return false
end

function rooms.stream(town,visitors)
	local changed=false
	for _,h in town.homes do
		if nearby(h,visitors) then
			if h.items then continue end
			h.items=furnish(h)
			town.open+=1
		elseif h.items then
			for _,id in h.items do world.remove(id) end
			h.items=nil
			town.open-=1
		else
			continue
		end
		changed=true
	end
	if not changed then return end
	local lightsHere={}
	for _,h in town.homes do
		if h.items then
			table.insert(lightsHere,{pos=point(h,-1.58,2.25,2.78),color="#ffdfaa",intensity=5400,range=5.5})
			table.insert(lightsHere,{pos=point(h,1.05,2.03,h.depth*.73),color="#ffdab1",intensity=4200,range=5})
			if h.gallery then
				table.insert(lightsHere,{pos=point(h,1.43,4.86,5.15),color="#ffe2c3",intensity=7600,range=7})
			end
		end
	end
	lights.set(lightsHere)
end

return rooms
