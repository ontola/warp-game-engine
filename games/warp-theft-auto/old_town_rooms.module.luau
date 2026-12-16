-- The street supplies the masonry and open doorway. Distances into each
-- room start at that doorway, so the two sides of the street share a plan.
local rooms = {}
local v = vector.create
local looks = {
	plaster={color="#f5deb3",surface=26}, beam={color="#77472d",surface=25},
	oak={color="#b66d40",surface=25}, tile={color="#c98256",surface=24},
	stone={color="#e4d3b9",surface=24}, crate={color="#bf905c",surface=27},
	print={color="#528982",surface=28}, lamp={color="#fff0d9",emissive=.76},
	green={color="#3e7066"}, blue={color="#447a98"}, ink={color="#313031"},
	clay={color="#aa4429"}, flax={color="#ead6ad"}, milk={color="#fff1d2"},
	gold={color="#eeac42"}, red={color="#ad3632"},
}

function rooms.warm()
	for _,look in looks do world.warm("cube",look) end
end

local function grocery(put,span,depth,seed)
	-- A striped runner leads straight to three rows of pantry goods.
	put(0,.042,depth*.34,1.52,.02,depth*.54,"red")
	for _,s in {-1,1} do put(s*.62,.055,depth*.34,.065,.01,depth*.54,"flax") end
	local goods={"gold","milk","clay","green","red","blue"}
	put(0,1.40,depth-.43,4.76,2.74,.22,"beam",true)
	for row=0,2 do
		local y=.28+row*.76
		put(0,y,depth-.84,4.86,.10,.64,"oak",true)
		for i=1,6 do
			local h=.36+.10*((i+row)%3)
			local color=goods[1+(seed+i+row*2)%#goods]
			put((i-3.5)*.76,y+.05+h/2,depth-.82,.58,h,.40,color)
		end
	end
	put(0,2.56,depth-.84,4.86,.10,.64,"oak",true)
	local x,f=-span*.29,depth*.36
	put(x,.51,f,.85,.96,2.88,"green",true)
	put(x,1.04,f,1.04,.10,3.04,"flax",true)
	put(x,1.19,f-.68,.54,.20,.51,"ink")
	put(x,1.39,f-.78,.44,.20,.12,"gold")
	for _,s in {-1,1} do
		local z=f+s*.82
		put(-x,.40,z,1.16,.74,1.48,"crate",true)
		put(-x-.26,.85,z,.44,.19,1.23,if s<0 then "red" else "green")
		put(-x+.26,.85,z,.44,.19,1.23,"gold")
	end
end

local function espresso(put,span,depth)
	-- The machine faces the street. Both ends of the bar are open.
	local f=depth*.66
	put(0,.51,f,4.15,.96,.96,"green",true)
	put(0,.24,f-.51,4.17,.085,.07,"gold")
	put(0,.90,f-.51,4.17,.045,.07,"gold")
	put(0,1.04,f,4.35,.10,1.12,"stone",true)
	-- A brass-framed tricolore on the bar front, visible from the street.
	put(0,.57,f-.50,1.16,.52,.06,"gold")
	for i,color in {"green","milk","red"} do
		put((i-2)*.34,.57,f-.54,.34,.40,.03,color)
	end
	put(0,1.56,f+.18,1.52,.94,.46,"red",true)
	put(0,1.13,f-.21,1.52,.08,.32,"ink")
	put(0,1.84,f-.23,1.58,.33,.36,"red")
	for _,s in {-1,1} do
		local x=s*.37
		put(x,1.58,f-.24,.16,.20,.15,"ink")
		put(x+s*.18,1.60,f-.24,.40,.067,.08,"gold")
		put(x,1.25,f-.24,.16,.16,.16,"milk")
		-- Brass pendant shades frame the two groups of the espresso machine.
		put(s*1.53,3.43,f,.035,1.34,.035,"ink")
		put(s*1.53,2.65,f,.52,.22,.52,"gold")
	end
	put(0,2.42,depth-.28,2.74,1.62,.30,"beam")
	put(0,2.42,depth-.45,2.60,1.48,.05,"ink")
	for row=0,2 do
		put(-.08*row,2.91-row*.35,depth-.49,1.96-.39*row,.063,.036,if row==0 then "gold" else "flax")
	end
	for _,s in {-1,1} do
		-- Timber panelling and a pair of prints along each side wall.
		local wall=s*(span/2-.20)
		put(wall-s*.025,.43,depth*.5,.06,.80,depth-.39,"plaster")
		put(wall-s*.05,.87,depth*.5,.11,.08,depth-.39,"beam")
		put(wall-s*.036,2.10,depth*.65,.08,1.53,2.26,"print")
		-- Layer the saucer, handle and steam on two contrasting café posters.
		local paper=if s<0 then "green" else "red"
		local function poster(layer,y,offset,w,h,color)
			put(wall-s*layer,y,depth*.35+offset,.018,h,w,color)
		end
		put(wall-s*.03,2.12,depth*.35,.07,2.02,1.94,"beam")
		poster(.068,2.12,0,1.80,1.88,"flax")
		poster(.080,2.12,0,1.62,1.70,paper)
		poster(.092,1.96,.39,.33,.32,"milk")
		poster(.104,1.96,.39,.19,.16,paper)
		poster(.116,1.96,-.08,.82,.48,"milk")
		poster(.116,1.67,-.08,.54,.10,"milk")
		poster(.116,1.57,0,1.24,.10,"gold")
		poster(.092,2.53,-.21,.075,.41,"gold")
		poster(.092,2.47,.05,.075,.29,"gold")

		local x,z=s*span*.29,depth*.30
		put(x,.38,z,.28,.70,.28,"ink",true)
		put(x,.78,z,.95,.10,.86,"oak",true)
		put(x-.20,.91,z,.16,.16,.16,"milk")
		for _,seat in {-1,1} do
			put(x,.24,z+seat*.84,.32,.42,.32,"beam",true)
			put(x,.51,z+seat*.84,.52,.12,.52,"red",true)
		end
	end
end

local function cottage(put,span,depth,side)
	-- A transom over both doors borrows light for the small washroom.
	local wall=depth*.55
	local function partition(a,b)
		put((a+b)/2,1.22,wall,b-a,2.44,.14,"plaster",true)
	end
	partition(-span/2+.18,-.91)
	partition(.91,span*.25)
	partition(span*.25+1.17,span/2-.18)
	put(0,2.50,wall,span-.36,.12,.21,"beam",true)
	put(span*.16,1.22,(wall+depth-.2)/2,.14,2.44,depth-.2-wall,"plaster",true)

	local fabric=if side<0 then "blue" else "green"
	local x,f=-span*.26,wall-.77
	put(x,.26,f,2.02,.46,.88,fabric,true)
	put(x,.76,f+.37,2.02,.83,.15,fabric,true)
	for _,s in {-1,1} do
		put(x+s*.94,.48,f,.16,.46,.88,fabric)
		put(x+s*.56,.70,f+.15,.42,.42,.18,if s<0 then "gold" else "flax")
	end
	put(x,.042,f-1.10,2.34,.02,1.58,if side<0 then "red" else "gold")
	put(x,.24,f-1.10,1.10,.38,.54,"beam",true)
	put(x,.47,f-1.10,1.28,.08,.67,"oak")
	put(x+.26,.55,f-1.10,.24,.08,.32,"milk")

	local kitchen,z=span/2-.74,wall*.52
	put(kitchen,.49,z,.76,.92,2.52,fabric,true)
	put(kitchen,.99,z,.85,.08,2.64,"flax",true)
	put(kitchen,1.05,z-.62,.54,.04,.86,"ink")
	for _,s in {-1,1} do
		put(kitchen-.40,.49,z+s*.63,.05,.79,1.16,"oak")
		put(kitchen-.45,.79,z+s*.63,.05,.05,.34,"gold")
		put(kitchen+.30,1.99,z+s*.63,.58,.79,1.21,fabric,true)
	end

	local bed=depth-1.47
	put(0,.60,bed+1.01,1.76,1.15,.15,"beam",true)
	put(0,.25,bed,1.65,.44,1.96,"oak",true)
	put(0,.56,bed,1.63,.18,1.95,"milk",true)
	put(0,.70,bed-.31,1.65,.10,1.36,if side<0 then "red" else "blue")
	for _,s in {-1,1} do put(s*.40,.75,bed+.62,.66,.20,.41,"flax") end
	put(0,2.08,depth-.26,2.20,1.26,.24,"print")
	local sink=span*.32
	put(sink,.042,(wall+depth-.30)/2,span*.29,.02,depth-wall-.50,"stone")
	put(sink-.50,.27,bed+.68,.57,.48,.76,"milk",true)
	put(sink-.50,.53,bed+.68,.47,.04,.53,"blue")
	put(sink-.50,.78,bed+1,.54,.56,.14,"milk")
	put(sink+.51,.45,bed+.74,.79,.84,.63,fabric,true)
	put(sink+.51,.92,bed+.74,.87,.10,.70,"milk")
	put(sink+.51,.99,bed+.74,.56,.04,.43,"blue")
end

function rooms.build(lot,ids,panels)
	local span,depth=lot.d,lot.w
	local yaw=lot.yaw or 0
	local c,s=math.cos(yaw),math.sin(yaw)
	local rot=if yaw~=0 then v(0,yaw,0) else nil
	local function point(across,y,forward)
		local x=lot.side*(forward-depth/2)
		return v(lot.x+c*x+s*across,lot.y+y,lot.z-s*x+c*across)
	end
	local function put(across,y,forward,w,h,d,name,solid)
		local box=table.clone(looks[name])
		box.pos,box.rot,box.size=point(across,y,forward),rot,v(d,h,w)
		box.solid=solid or false
		box.tag=if solid then "city" else "interior_detail"
		table.insert(ids,world.spawn("cube",box))
	end
	local shop=lot.index==2
	put(0,.016,depth/2,span-.30,.032,depth-.30,if shop then "tile" else "oak")
	put(0,4.15,depth/2,span-.30,.10,depth-.30,"milk",true)
	for _,f in {.14,.55} do put(0,3.97,depth*f,span-.30,.26,.18,"beam") end
	for _,f in {.30,.77} do
		put(0,4.08,depth*f,.88,.04,.88,"lamp")
		table.insert(panels,{pos=point(0,4.035,depth*f),width=.88,depth=.88,
			color=looks.lamp.color,intensity=if shop then 840 else 660,range=10})
	end
	if not shop then cottage(put,span,depth,lot.side)
	elseif lot.side<0 then grocery(put,span,depth,math.floor(lot.seed))
	else espresso(put,span,depth) end
end

return rooms
