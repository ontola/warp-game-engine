local T = require("content/tiles")
local World = require("lib/world")
local Art = require("lib/hearth-cutouts")
local v = vector.create
local M = {}

local homes = {}
local yard
local at = {}
local spare = {}
local clock, age, check = 3, 0, 0

local function set(id, x, y, z, visible)
	world.set(id,{pos=v(x,y,z),visible=visible})
end

local function show(id, visible)
	world.set(id,{visible=visible})
end

local function store(key, id, visible, house)
	if house[key] ~= visible then
		show(id,visible)
		house[key]=visible
	end
end

local function put(h)
	local art=h.art
	set(art.roof,h.x,h.y,.51,true)
	set(art.back,h.x,h.y,.015,true)
	if h.kind ~= "hearth" then return end
	set(art.fire,h.x+3.5,h.y+1.09,.204,false)
	set(art.logs,h.x+.93,h.y+1.015,.207,false)
	set(art.stone,h.x+6.04,h.y+1.015,.21,false)
	set(art.lamps,h.x,h.y,.149,false)
	for i,flag in art.flags do
		local f=.078+(i-1)*.201
		set(flag,h.x+.32+6.36*f,h.y+3.30-.26*math.sin(math.pi*f),.673,true)
	end
end

local function unlink(h)
	local art=h.art
	if not art then return end
	show(art.roof,false)
	show(art.back,false)
	if art.fire then
		for _,part in {art.fire,art.logs,art.stone,art.lamps} do show(part,false) end
		for _,flag in art.flags do show(flag,false) end
	end
	table.insert(spare[h.kind],art)
	h.art=nil
	h.fireOn,h.lit,h.woodOn,h.stoneOn=nil,nil,nil,nil
end

local function attach(h)
	if h.art then return end
	h.art=table.remove(spare[h.kind]) or Art.new(h.kind,clock)
	put(h)
end

local function masonry(x,y)
	local t=World.get(x,y)
	return t==T.BRICK or t==T.DOOR
end

local function structure(h)
	-- The central brick in the roof and floor is the mounting point of this
	-- prop. Mining either leaves the underlying destructible tiles visible.
	local mid=if h.kind=="hearth" then 3 else 2
	return masonry(h.x+mid,h.y) and masonry(h.x+mid,h.y+3)
end

function M.built(id:string,x0:number,y0:number)
	if id~="room" and id~="workshop" and id~="hearth" then return end
	local key=x0..":"..y0
	local h=at[key]
	if h then
		if h.kind~=id then unlink(h) h.kind=id end
	else
		h={kind=id,x=x0,y=y0}
		at[key]=h
		table.insert(homes,h)
	end
	if structure(h) then attach(h) else unlink(h) end
end

function M.init(x0:number,y0:number,dayClock:number)
	clock,age,check=dayClock,0,0
	table.clear(homes)
	table.clear(at)
	spare={hearth={},room={},workshop={}}
	-- Warm one annex of each type alongside the initial cottage. Demolished
	-- buildings release their art for the next placement of that blueprint.
	table.insert(spare.room,Art.new("room",clock))
	table.insert(spare.workshop,Art.new("workshop",clock))
	M.built("hearth",x0,y0)
	yard=Art.yard(clock)
	set(yard.fence,x0+3.50,y0+.62,-2.62,true)
	set(yard.day,x0-6.25,y0+8.34,-5.27,false)
	set(yard.night,x0-6.25,y0+8.34,-5.27,false)
end

function M.sheltered(x:number,y:number):boolean
	for _,h in homes do
		if h.kind=="room" and h.art and x>h.x+.7 and x<h.x+5.3 and
			y>=h.y+.95 and y<h.y+1.5 and structure(h) then return true end
	end
	return false
end

function M.tick(dt:number,night:boolean,hearthHp:number,wood:number,stone:number)
	age+=dt
	check-=dt
	local recheck=check<=0
	if recheck then check=.28 end
	if yard.moon~=night then
		yard.moon=night
		show(yard.day,not night)
		show(yard.night,night)
	end
	for _,h in homes do
		if recheck then
			if structure(h) then attach(h) else unlink(h) end
			if h.kind=="hearth" then h.center=World.get(h.x+3,h.y+1)==T.HEARTH end
		end
		if h.kind~="hearth" then continue end
		local art=h.art
		for i,id in yard.smoke do
			local p=(age*.34+i/3)%1
			local size=.85*math.sin(p*math.pi)^.56
			world.set(id,{visible=art~=nil and hearthHp>0 and size>.04,
				pos=v(h.x+5.11+p*1.43,h.y+6.32+p*2.54,.50),
				size=v(size,size*.84,1),rot=v(0,0,.18*math.sin(age+i))})
		end
		if not art then continue end
		local heat=math.clamp(hearthHp/100,0,1)
		local lit=h.center==true and heat>0
		store("fireOn",art.fire,lit,h)
		store("lit",art.lamps,lit and night,h)
		store("woodOn",art.logs,wood>0,h)
		store("stoneOn",art.stone,stone>0,h)
		if lit then
			local flicker=.54*math.sin(age*7.9)+.32*math.sin(age*12.7)+.14*math.sin(age*19.0)
			world.set(art.fire,{rot=v(0,0,.063*flicker),size=v(.73+.22*heat-.033*flicker,.49+.40*heat+.079*flicker,1)})
		end
		for i,flag in art.flags do
			local flutter=math.sin(age*2.7+i*.79)+.27*math.sin(age*5.2+i*.55)
			world.set(flag,{rot=v(0,.15*flutter,.040*flutter),size=v(1,.96+.043*flutter,1)})
		end
	end
end

return M
