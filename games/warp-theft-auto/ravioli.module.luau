-- The Cat's Cut. All local pilots contribute to one clock and one wave.
-- Rivals are theatrical challenge actors, separate from the street cast.
local district=require("district")
local ravioli={}
local v=vector.create
local ruby,mint="#ff3359","#45f5ca"
local mark="outline4:0.095"
local function badge(shape,pos,size,color)
	return world.spawn(shape,{pos=pos,size=size,color=color,emissive=.52,roughness=1,
		tag="ravioli",solid=false})
end

function ravioli.warm()
	world.warm("cube",{surface=58,color="#b81b47"})
	for _,color in {ruby,mint} do
		world.warm(mark,{color=color,emissive=.52,roughness=1})
	end
end

function ravioli.reserve(city)
	local club
	for _,b in city.buildings do
		if b.structure and b.kind=="office" and b.damage==0 and
			(not club or (b.x-84)^2+(b.z-28)^2<(club.x-84)^2+(club.z-28)^2) then club=b end
	end
	club.reserved=true
	return {club=club.id,lot=club,crew={},rivals={},cleared=0}
end

local function retire(member)
	if member.actor then humans.remove(member.actor); member.actor=nil end
	if member.flag then world.remove(member.flag); member.flag=nil end
end
local function reset(w)
	for _,member in w.crew do retire(member) end
	for _,id in w.signs or {} do world.remove(id) end
	w.signs=nil
	for _,id in w.beacons or {} do world.remove(id) end
	w.beacons={}
	w.crew,w.rivals={},{}
end

-- A marquee on each side stays on the tallest remaining office terrace.
-- Reuse the four panels through the change of height, then retire them.
local function marquee(w)
	local b=w.lot
	local hit
	for _,piece in b.structure.parts do
		local h=piece.hit
		if h and (not hit or h.top>hit.top) then hit=h end
	end
	if not hit then return end
	local full=b.damage==0
	local x,z=if full then b.x else (hit.x0+hit.x1)/2, if full then b.z else (hit.z0+hit.z1)/2
	local width=if full then b.structure.w else hit.x1-hit.x0
	local depth=if full then b.structure.d else hit.z1-hit.z0
	local y=if full then b.structure.base.top+b.structure.h else hit.top
	w.signs=w.signs or {}
	for i=1,4 do
		local side=i%2==0
		local yaw=(i-1)*math.pi/2
		local reach=(if side then width else depth)/2+.11
		local span=(if side then depth else width)*.86
		local h=math.min(span*.17,(y-b.structure.base.top)*.58)
		local pos=v(x+math.sin(yaw)*reach,y-.25-h*.5,z+math.cos(yaw)*reach)
		local size=v(math.min(span,h*6),h,.18)
		if w.signs[i] then world.set(w.signs[i],{pos=pos,size=size})
		else
			w.signs[i]=world.spawn("cube",{pos=pos,size=size,rot=v(0,yaw,0),solid=false,
				tag="ravioli",surface=58,color="#b81b47"})
		end
	end
end
function ravioli.stop(w)
	reset(w)
	w.lot.reserved=nil
end

-- Each installed Cape layout has a fresh terminal record, even when
-- only its coastline changed. Keep the current wave and retired slots.
local function placeShip(w,city)
	w.terminal=city.cape.data.places.ferryTerminal
	local boat=world.get(city.ferry)
	local yaw=boat.rot.y
	local function deck(x,z)
		return boat.pos+v(x*math.cos(yaw)+z*math.sin(yaw),3.4,z*math.cos(yaw)-x*math.sin(yaw))
	end
	w.pos=deck(0,-6)
	for i,feet in {deck(-2.35,-15),deck(2.1,-9),deck(-2.35,3)} do
		if i<=w.cleared then continue end
		if w.crew[i] then
			w.crew[i].pos=feet
		else
			local actor=humans.spawn("ravioli",{pos=feet,yaw=yaw,look=i-1})
			w.crew[i]={actor=actor,pos=feet,flag=badge(mark,feet,v(1,.08,1.3),ruby)}
		end
		w.rivals[i-w.cleared]=feet
	end
end

local function muster(w,kind,fleet)
	reset(w)
	w.kind,w.elapsed,w.cleared,w.done=kind,0,0,false
	w.total=if kind=="ship" then 3 else 4
	if kind=="ship" then
		placeShip(w,fleet.layout)
	else
		local b=w.lot
		w.pos=v(b.x,b.top,b.z)
		marquee(w)
	end
	w.ceiling=w.pos.y+78
	-- A shared red pasta-diamond and a mint pulse tie both locations together.
	for _,color in {ruby,mint} do
		table.insert(w.beacons,badge(mark,w.pos,v(1,.08,1),color))
	end
end

local function burst(point,low,color)
	fx.particles(point,{preset="sparks",count=if low then 12 else 42,color=color,
		speed={3.5,9},life={.45,1.1},size={.07,.23},gravity=4,spread=2.2,radius=.75,glow=1.6})
end

local function closest(w,fleet)
	local pilot,best=nil,math.huge
	for _,p in fleet.players do
		if p.bot or p.impact or p.mode~="fly" or not p.vehicle then continue end
		local car=fleet.vehicles[p.vehicle]
		if not car or car.grounded or car.wrecked or not car.owner then continue end
		local d=car.pos-w.pos
		local distance=d.x*d.x+d.z*d.z
		if distance<best and d.y>-.5 and car.pos.y<w.ceiling then pilot,best=car.pos,distance end
	end
	return pilot,math.sqrt(best)
end

function ravioli.tick(w,kind,fleet,round,dt)
	if w.kind~=kind then muster(w,kind,fleet)
	elseif kind=="ship" and w.terminal~=fleet.layout.cape.data.places.ferryTerminal then
		placeShip(w,fleet.layout)
	end
	local pilot,range=closest(w,fleet)
	w.range,w.near=range,range<39
	local low=round.district.low
	local clock=game.time()
	local period=if kind=="ship" then 1.4 else 1.6
	if w.near then w.elapsed+=dt end
	local phase=w.elapsed/period
	local index=w.cleared+1
	local where=if kind=="ship" then w.crew[index].pos else w.pos
	for i,member in w.crew do
		if not member.flag then continue end
		local point=member.pos
		local target=(pilot or w.pos)-point
		local turn=math.atan2(target.x,target.z)
		local beat=math.sin(clock*(3+i*.55)+i)
		if member.actor then
			humans.set(member.actor,{pos=point,yaw=turn+.12*beat,
				pose=if w.near and beat>-.45 then "reach" else "idle"})
		end
		world.set(member.flag,{pos=point+v(0,2.7+.23*beat,0),rot=v(math.pi/2,turn,0)})
		-- A comic reply in the club colours before the next character bows out.
		if w.near and i==index and phase>.18 and not member.protested then
			member.protested=true
			burst(point+v(0,1.6,0),low,ruby)
		end
	end
	local wide=if kind=="ship" then 3.65 else w.lot.w*.64
	world.set(w.beacons[1],{pos=where+v(0,.27,0),size=v(wide,.12,wide),rot=v(0,clock*.25,0)})
	local diameter=wide*(1.42-1.16*phase)
	world.set(w.beacons[2],{visible=w.near,pos=where+v(0,.5+3*(1-phase),0),size=v(diameter,.12,diameter),
		rot=v(0,-clock*.72,0)})
	if not w.near or phase<1 then return end
	w.elapsed-=period
	burst(where+v(0,1.2,0),low,mint)
	if kind=="ship" then
		retire(w.crew[index])
		table.remove(w.rivals,1)
	else
		district.impact(round,w.lot,true)
		if w.lot.damage<4 then marquee(w) end
		w.pos=v(w.lot.x,w.lot.top,w.lot.z)
	end
	w.cleared=index
	w.done=index==w.total
	if not w.done then sound.play("dispatch",{db=-9,at=where}) end
end
return ravioli
