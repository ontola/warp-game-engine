-- One shaft and car per tower. Walker and camera move in world space with
-- the car. Only the landing at either end of a trip needs a furnished room.
local room = require("room")
local panel = require("lift_panel")
local lift = {}
local v = vector.create
local METAL, WOOD, TRIM, LAMP = "#253842", "#945e40", "#d0a063", "#ffedc5"
local CAB = {tag="lift"}

local function stop(city,tower,level)
	local id=tower.rooms[level]
	return city.buildings[id] or city.floors[id] or tower.roof
end

local function height(city,tower,level)
	local b=stop(city,tower,level)
	if b==tower.roof then return b.door.y end
	return if level==0 then b.y else b.y+.024
end

local function numberPanel(surface,n)
	return {surface=surface,color=METAL,metal=n/31}
end

function lift.build(city)
	for _,tower in city.towers do
		local lobby=city.buildings[tower.rooms[0]]
		local c={x=lobby.x,z=lobby.z+room.shaftZ,y=lobby.y,level=0,display=0,choice=0,open=0,
			top=#tower.rooms+1,calls={},doors={},dwell=0,names={}}
		for i=1,c.top-1 do c.names[i]=room.floorName(city.floors[tower.rooms[i]]) end
		tower.car=c
		c.root=world.spawn("cube",{pos=v(c.x,c.y,c.z),visible=false,solid=false})
		local function part(x,y,z,w,h,d,color,solid,glow,look)
			local opts=look or {color=color,emissive=glow}
			opts.pos,opts.size=v(x,y,z),v(w,h,d)
			opts.tag,opts.solid="lift",solid==true
			return world.spawn("cube",opts,c.root)
		end
		-- An enclosed bronze and walnut car. The inner doors and the landing
		-- leaves slide into separate pockets on either side of the opening.
		-- The block collision plane ends at lobby.y. Keep the walker
		-- flush with it but raise the visible finish above the street mesh.
		c.floor=part(0,-.045,0,3.7,.09,3.32,METAL,true)
		world.set(c.floor,{visible=false})
		c.finish=part(0,-.02,0,3.7,.088,3.58,METAL,false,.009)
		part(0,2.77,0,3.7,.12,3.32,METAL,true)
		part(0,2.69,0,2.9,.05,1.8,LAMP,false,.28)
		part(0,1.37,-1.59,3.7,2.74,.12,WOOD,true,.012)
		for _,s in {-1,1} do
			part(s*1.78,1.37,0,.12,2.74,3.28,WOOD,true,.012)
			part(s*1.67,.96,0,.09,.08,2.82,TRIM,false,.019)
			part(s*1.385,1.16,1.49,.9,2.32,.08,METAL,true,.018)
			c.doors[s]=part(s*.47,1.16,1.55,.94,2.32,.06,TRIM,true,.014)
		end
		part(0,2.53,1.49,3.7,.42,.08,METAL,true)
		-- The selected button and floor number are face materials on actual
		-- panels, readable from every camera without a modal menu.
		for n=0,c.top do
			for _,surface in {34,35} do world.warm("cube",numberPanel(surface,n)) end
		end
		panel.build(c,part,numberPanel)
		c.indicator=part(0,2.51,1.435,.75,.32,.04,nil,false,nil,numberPanel(35,0))
		c.rear=part(.68,2.22,-1.50,.78,.34,.06,nil,false,nil,numberPanel(35,0))
	end
end

function lift.location(city,p)
	if p.mode~="walk" then return nil end
	if p.inLift then
		local c=city.towers[p.inLift].car
		return p.inLift,c.level or c.display
	end
	local b=city.floors[p.building] or city.buildings[p.building]
	if b and b.lift then return b.lift,b.level end
	for index,tower in city.towers do
		local r,c=tower.roof,tower.car
		if math.abs(p.pos.y-r.door.y)<.45 and math.abs(p.pos.x-c.x)<r.w/2
			and math.abs(p.pos.z-(c.z-room.shaftZ))<r.d/2 then return index,c.top end
	end
end

local function landingDoors(b,x,open)
	if not b.leaves or b.slide==open then return end
	b.slide=open
	for _,leaf in b.leaves do
		world.place(leaf.id,leaf.pos+v(math.sign(leaf.pos.x-x)*.95*open,0,0))
	end
end

local function ride(city,tower,dt)
	local c=tower.car
	c.time=math.min(c.time+dt,c.duration)
	local t=c.time/c.duration
	local from,to=height(city,tower,c.origin),height(city,tower,c.dest)
	c.y=from+(to-from)*t*t*(3-2*t)
	world.place(c.root,v(c.x,c.y,c.z))
	local nearest=c.display
	for i=math.max(0,nearest-1),math.min(c.top,nearest+1) do
		if math.abs(height(city,tower,i)-c.y)<math.abs(height(city,tower,nearest)-c.y) then nearest=i end
	end
	if nearest~=c.display then
		c.display=nearest
		world.set(c.indicator,{metal=nearest/31})
		world.set(c.rear,{metal=nearest/31})
	end
	if t>=1 then
		c.level,c.dest,c.dwell=c.dest,nil,2.2
		c.calls[c.level]=nil
		panel.choose(c,c.level)
	end
end

local function update(city,tower,dt,occupied,threshold,approach)
	local c=tower.car
	if c.level==nil then ride(city,tower,dt); return end
	if not occupied and not c.dest then panel.choose(c,c.level) end
	c.dwell=math.max(0,c.dwell-dt)
	if c.level~=nil and c.calls[c.level] then
		c.calls[c.level]=nil
		c.dwell=math.max(c.dwell,1.5)
	end
	-- An empty car answers a call. Visitors on a different floor cannot
	-- send a waiting passenger away or change a trip already in progress.
	if not c.dest and not occupied and c.dwell==0 and not threshold and not c.hold then
		for i=0,c.top do
			if c.calls[i] and i~=c.level then c.dest=i; break end
		end
	end
	local opened=(not c.dest and (approach or occupied or c.dwell>0)) or threshold or c.hold
	local previous=c.open
	c.open=math.clamp(c.open+(if opened then dt else -dt)*2.1,0,1)
	if c.open~=previous then
		for side,id in c.doors do world.place(id,v(side*(.47+c.open*.95),1.16,1.55)) end
	end
	if c.dest and c.open==0 and not threshold and not c.hold then
		c.origin,c.level,c.time=c.level,nil,0
		local distance=math.abs(height(city,tower,c.dest)-c.y)
		c.duration=.92+distance/11
	end
end

-- Run before walking. Apply the same continuous platform displacement to
-- everybody inside, then let the ordinary controller walk on the moving floor.
function lift.input(state,input,dt)
	local city=state.city
	for index,tower in city.towers do
		local c=tower.car
		local occupied,threshold,approach=false,false,false
		local oldY,oldLevel=c.y,c.level
		for _,pl in players.list() do
			local p=state.fleet.players[pl.id]
			-- The hearing places the visitor near the upper landing. Leave
			-- the shared car where it is for anyone outside the scene.
			if not p or state.job.review==pl.id then continue end
			local dx,dz=math.abs(p.pos.x-c.x),p.pos.z-c.z
			local here=math.abs(p.pos.y-c.y)<.35 and p.mode=="walk"
			if p.inLift==index and (not here or dx>1.91 or dz>1.72 or dz< -1.7) then
				p.inLift,p.walk.query=nil,nil
				panel.release(p)
				p.arrived=nil
			end
			if p.mode~="walk" or dx>3.5 then
				if p.called==index then p.called=nil end
				continue
			end
			if here and dx<1.78 and dz<1.65 and dz> -1.54 then p.inLift=index end
			local riding=p.inLift==index
			local current,level=lift.location(city,p)
			local control=input[pl.id] or {}
			local key=control.pressed or {}
			if here and dx<1.3 and dz>1.07 and dz<2.17 then threshold=true end
			if riding then
				occupied=true
				p.called=nil
				if not c.dest and not p.impact and state.storyBoard.owner~=pl.id and not p.weaponWheelOpen then
					panel.input(p,c,control,dt)
				end
				input[pl.id]=panel.controls(p,control)
			elseif current==index and dz>1.5 and dz<5.7 and dx<2.6 and not p.nearby then
				if level==c.level then approach=true
				elseif not p.called or key.north then c.calls[level]=true; p.called=index end
				if key.north then input[pl.id]={} end
			elseif p.called==index then p.called=nil end
		end
		update(city,tower,dt,occupied,threshold,approach)
		c.hold=nil
		for _,p in state.fleet.players do
			if p.inLift~=index then continue end
			if c.dest then p.arrived=nil end
			if oldLevel==nil and c.level then p.arrived=true end
			if c.y~=oldY then
				p.pos+=v(0,c.y-oldY,0)
				world.place(p.body,p.pos+v(0,.85,0))
				-- The camera rig follows the same vertical delta.
				if p.cam.pos then
					p.cam.pos+=v(0,c.y-oldY,0)
					p.cam.target+=v(0,c.y-oldY,0)
				end
			end
			p.walk.query=if c.level==nil or c.open<.01 then CAB else nil
			p.floorId=if c.level and c.level>0 then tower.rooms[c.level] else nil
		end
		panel.update(c,index,state.fleet.players,dt)
	end
end

-- Update both sets of doors after the destination room has streamed in.
function lift.doors(city,active)
	for _,tower in city.towers do
		local c=tower.car
		for level,id in tower.rooms do
			if active[id] then landingDoors(stop(city,tower,level),c.x,if level==c.level then c.open else 0) end
		end
		landingDoors(tower.roof,c.x,if c.level==c.top then c.open else 0)
	end
end

local function name(n,c)
	return if n==0 then "Lobby" elseif n==c.top then "Roof" else string.format("%02d  %s",n,c.names[n])
end

function lift.hint(city,p)
	local index,level=lift.location(city,p)
	if not index then return end
	local c=city.towers[index].car
	if p.inLift then
		if c.dest then
			return "Lift  "..c.display.."   /   To "..name(c.dest,c), if c.level and p.pos.z>c.z+1.07 then "Move further into the car" else "Stay clear of the doors"
		end
		return name(c.choice,c), if c.choice==c.level then "Walk out through the doors" else "Destination selected"
	end
	if p.nearby and level==c.top then return end
	if math.abs(p.pos.x-c.x)<3.5 and p.pos.z-c.z<6 and p.pos.z>c.z then
		if c.level==level and not c.dest then return "Lift   /   Walk in", "Y / F   Use panel inside" end
		return "Lift   /   Floor "..c.display, if p.called then "Called   /   Wait for doors" else "Y / F   Call"
	end
	return if level==0 then "Lift   /   Straight ahead" else "Lift   /   Brass doors"
end

return lift
