-- Doors and their approach paths fit within the street block that owns them.
-- Each walker looks up only the ground floors on that block.
local city = require("world")
local room = require("room")
local architecture = require("architecture")
local oldTown = require("old_town")
local shells = require("building_shell")
local don = require("biscotti")
local interiors = {}
local ENTER, LEAVE, OPEN = 4.5, 7, 1.25
local BIAS = vector.create(.02,.02,.02)

function interiors.new(buildings)
	local lots, warmed = {}, {}
	for _, b in buildings do
		local key = city.block_index(b.x, b.z)
		lots[key] = lots[key] or {}
		table.insert(lots[key], b.id)
		if b.annexes then
			for _,lot in b.annexes do
				-- A former street can run through the middle of a house.
				-- Include both the room and its approach on either side.
				local x0,x1=lot.base.x0-4,lot.base.x1+4
				local z0,z1=lot.base.z0-4,lot.base.z1+4
				for ix=math.floor(x0/city.STEP),math.floor(x1/city.STEP) do
					for iz=math.floor(z0/city.STEP),math.floor(z1/city.STEP) do
						local k=city.block_index(ix*city.STEP,iz*city.STEP)
						lots[k] = lots[k] or {}
						table.insert(lots[k],lot.id)
					end
				end
			end
		end
		local surface = b.proxySurface or world.get(b.shell).surface
		local look = b.color .. tostring(surface)
		if not warmed[look] then
			-- New primitive looks rebuild the shared renderer. Preload the finite
			-- mask variants for closed shells and fading split-screen copies.
			for mask=0,7 do
				world.warm("cube",{color=b.color,surface=surface,metal=mask/7})
				world.warm("cube",{color=b.color,surface=surface,metal=mask/7,coverage=1})
			end
			warmed[look] = true
		end
	end
	room.warm(buildings)
	return {lots = lots, active = {}, activities = {}, facades = {}, contacts={}, count = 0}
end

local function smooth(x)
	x = math.clamp(x,0,1)
	return x*x*(3-2*x)
end

-- Full detail just before the opening. Details are completely covered at
-- the load radius, including on the way back through the hysteresis band.
local function detail(distance)
	return smooth((ENTER-distance)/(ENTER-OPEN))
end

local function visit(stream, layout, seat)
	seat.building, seat.doorway, seat.nearRoom = nil, nil, nil
	seat.doorBlend = 0
	local pos = seat.pos
	if seat.inLift then
		local tower=layout.towers[seat.inLift]
		local c=tower.car
		if not c.level then
			seat.doorBlend=1
			-- Furnish behind closed doors. Arrival alone grants occupancy.
			if c.duration-c.time<.55 then return tower.rooms[c.dest],0 end
			return nil
		end
	end
	-- A flight past an office never requests its room. Only lift passengers
	-- have a floor ticket, invalidated by a respawn or story relocation.
	local upper = layout.floors[seat.floorId]
	if upper then
		if seat.mode=="walk" and pos.y>=upper.y-.2 and pos.y<upper.y+upper.h
			and math.abs(pos.x-upper.x)<upper.w/2 and math.abs(pos.z-upper.z)<upper.d/2 then
			seat.building, seat.doorBlend = upper.id, 1
			return upper.id, 0
		end
		seat.floorId = nil
	end
	if seat.mode ~= "walk" then return nil end
	local ids = stream.lots[city.block_index(pos.x, pos.z)]
	if not ids then return nil end

	local nearest, door, best, second = nil, math.huge, math.huge, math.huge
	for _, id in ids do
		local b = city.groundRoom(layout,id)
		if b.damage==4 then continue end
		if pos.y<b.y-.5 or pos.y>b.y+(if b.court or b.shutter then b.h-.1 else 1.5) then continue end
		if architecture.inside(b,pos) then
			seat.building, seat.doorBlend = id, 1
			return id, 0
		end
		local radius = if stream.active[id] then LEAVE else ENTER
		if math.abs(pos.x-b.x)>b.w/2+radius or math.abs(pos.z-b.z)>b.d/2+radius then continue end
		local dx, dz = pos.x-b.door.x, pos.z-b.door.z
		local doorSq = dx*dx + dz*dz + (pos.y-b.door.y)^2
		local distanceSq = if b.shutter then doorSq else math.min(doorSq, room.window_distance_sq(b,pos))
		if b.shutter and doorSq > (if stream.active[id] then 4 else 2.6)^2 then continue end
		if distanceSq > radius*radius then continue end
		if distanceSq < best then
			second, best, nearest, door = best, distanceSq, id, doorSq
		else second = math.min(second,distanceSq) end
	end
	if not nearest then return nil end
	local radius = if stream.active[nearest] then LEAVE else ENTER
	seat.doorway = if door <= radius*radius then nearest else nil
	seat.nearRoom = nearest
	-- A player between two neighboring hotel windows can only stream one
	-- furnished room. Both views converge on their cheap facade at the bisector.
	local distance = math.sqrt(best)
	local handoff = smooth((math.sqrt(second)-distance)/1.25)
	seat.doorBlend = detail(math.sqrt(door))*handoff
	local remaining = 1-detail(distance)*handoff
	return nearest, math.floor(remaining*255+.5)
end

-- The original shell shows the most opaque view. Each less opaque view
-- that still needs shell pixels gets a private GPU coverage mask. Most
-- rooms need no extra entities at all, including one fully entered alone.
local function cover(b, facade, views, absent, riders)
	local highest = 0
	for _, view in views do
		highest = math.max(highest, if view.room==b.id then view.coverage else 255)
	end
	local hide = 0
	for i, view in views do
		local coverage = if view.room==b.id then view.coverage else 255
		local bit = 2^i
		if coverage<highest then hide += bit end
		local copy = facade.copies[i]
		if coverage>0 and coverage<highest then
			if not copy then
				local id = world.spawn("cube",{pos=vector.create(b.x,b.y+b.h/2,b.z), size=facade.size,
					color=b.color,surface=facade.surface,coverage=coverage/255,metal=absent/7,
					hide_views=255-bit,solid=false})
				facade.copies[i] = {id=id,coverage=coverage}
			elseif copy.coverage~=coverage then
				world.set(copy.id,{coverage=coverage/255})
				copy.coverage=coverage
			end
		elseif copy then world.remove(copy.id); facade.copies[i]=nil end
	end
	for i, copy in facade.copies do
		if not views[i] then world.remove(copy.id); facade.copies[i]=nil end
	end
	hide=bit32.bor(hide,riders or 0)
	if highest~=facade.coverage or hide~=facade.hide then
		world.set(b.shell,{size=facade.size,solid=false,visible=highest>0,hide_views=hide,
			coverage=if (b.level or 0)>0 then false else highest/255})
		facade.coverage, facade.hide = highest, hide
	end
end

local function lightRoom(b, pieces, panels, activities)
	-- A bake should not leave a permanent shadow of moving doors or pets.
	local moving,static={},{}
	for _,leaf in b.leaves or {} do moving[leaf.id]=true end
	local cat=activities[1] and activities[1].cat
	if cat then moving[cat.body],moving[cat.head],moving[cat.tail]=true,true,true end
	for _,id in pieces do if not moving[id] then table.insert(static,id) end end
	local lower, upper = room.light_bounds(b)
	lights.room(b.id, {min = lower, max = upper,
		entities = static, panels = panels})
end

-- Also used at the instant a lot is cleared, which may fall after this
-- tick's streaming pass. A discarded ceiling must never mask the ruins.
function interiors.release(stream,b)
	local id=b.id
	local pieces=stream.active[id]
	if not pieces then return end
	lights.room(id,nil)
	if b.stationBoard then
		world.set(b.stationBoard,{visible=false})
		world.set(b.donutCounter,{visible=false})
	end
	for _,piece in pieces do world.remove(piece) end
	local facade=stream.facades[id]
	if facade then
		for _,copy in facade.copies do world.remove(copy.id) end
		stream.facades[id]=nil
	end
	b.leaves,b.slide,b.mats,b.floorFinish=nil,nil,nil,nil
	stream.contacts[id]=nil
	local intact=b.damage~=4
	if b.shutter then
		shells.expose(b,false)
	else
		world.set(b.shell,{size=vector.create(b.w,b.h,b.d),visible=intact,solid=intact,
			hide_views=stream.riders[b.lift] or 0,coverage=false})
	end
	if b.court then
		for _,wing in b.court.wings do world.set(wing.id,{visible=intact,solid=intact}) end
	end
	stream.active[id],stream.activities[id]=nil,nil
	stream.count-=1
end

function interiors.release_unused(stream, layout, seats)
	local wanted, views, riders = {}, {}, {}
	-- View indices are reassigned when the roster changes. Player IDs survive
	-- those changes and cannot be used as bits in the renderer's view mask.
	for _, info in players.list() do
		local seat = seats[info.id]
		if not seat then continue end
		local id, coverage = visit(stream, layout, seat)
		if id then wanted[id] = true end
		if info.view~=nil and not views[info.view] then
			views[info.view] = {room=id,coverage=coverage}
			if seat.inLift then riders[seat.inLift]=(riders[seat.inLift] or 0)+2^info.view end
		end
	end
	-- The cheap closed block of a vacant floor fills the whole shaft.
	-- Only hide those blocks for the views inside its car.
	for index,tower in layout.towers do
		if riders[index]~=(stream.riders and stream.riders[index]) then
			for _,id in tower.rooms do
				if not stream.active[id] then
					local b=layout.buildings[id] or layout.floors[id]
					world.set(b.shell,{hide_views=riders[index] or 0})
				end
			end
		end
	end
	stream.riders=riders
	stream.facades = stream.facades or {}
	-- Release first so a four-player move between city blocks never needs eight rooms.
	for id in stream.active do
		if not wanted[id] then
			interiors.release(stream,city.groundRoom(layout,id) or layout.floors[id])
		end
	end
	return wanted, views
end

function interiors.load_visible(stream, layout, wanted, views)
	for id in wanted do
		local b = city.groundRoom(layout,id) or layout.floors[id]
		if b.shutter then
			if not stream.active[id] then oldTown.open(stream,b) end
			continue
		end
		if not stream.active[id] then
			local pieces,activities,panels = room.build(b)
			if b.court then
				for _,wing in b.court.wings do world.set(wing.id,{visible=false,solid=false}) end
			end
			-- Built once alongside the exterior sign. Stream visibility only,
			-- so returning officers never rebuild the generated lettering.
			if b.stationBoard then
				world.set(b.stationBoard,{visible=true})
				world.set(b.donutCounter,{visible=true})
			end
			stream.active[id], stream.activities[id] = pieces,activities
			lightRoom(b,pieces,panels,activities)
			if b.suite then don.build(pieces,activities) end
			-- A small pool of moving contact shadows, shared across views.
			-- Full coverage suppresses shadow casting by the decals themselves.
			local slots={}
			stream.contacts[id]=slots
			for i=1,#activities+4 do
				local floor=b.floorFinish
				local part=world.spawn("cube",{color=floor.color,surface=floor.surface+12,coverage=1,
					size=vector.create(1.02,.002,1.32),visible=false,solid=false,tag="floor_contact"})
				table.insert(pieces,part)
				slots[i]={id=part}
			end
			stream.count += 1
		end
		if not stream.facades[id] then
			stream.facades[id] = {surface=b.proxySurface or b.surface,
				size=vector.create(b.w,b.h,b.d)+BIAS,copies={}}
		end
		-- An upper floor has only fully inside/outside views, so cover()
		-- never needs a fading copy. Keep the opaque tower in other views.
		cover(b,stream.facades[id],views,stream.windowAbsences and stream.windowAbsences[id] or 0,stream.riders[b.lift])
	end
end

-- Compact lighting profiles bake fixtures without moving people. Match
-- the grain and grout of the surface underneath a soft foot contact on
-- every profile. Keep these out of the static room lighting geometry.
local function contact(slot,b,pos)
	if not pos or math.abs(pos.y-b.y)>.12
		or math.abs(pos.x-b.x)>b.w/2-.49 or math.abs(pos.z-b.z)>b.d/2-.65 then
		if slot.at then world.set(slot.id,{visible=false}); slot.at=nil end
		return
	end
	if slot.at==pos then return end
	local y,finish=b.y+.024,b.floorFinish
	for _,mat in b.mats do
		if math.abs(pos.x-mat.pos.x)<mat.w/2-.51 and math.abs(pos.z-mat.pos.z)<mat.d/2-.66 then
			y,finish=mat.pos.y,mat.finish
		end
	end
	local center=vector.create(pos.x,y+.003,pos.z)
	if not slot.at or slot.finish~=finish then
		world.set(slot.id,{pos=center,visible=true,color=finish.color,
			surface=if finish.surface then finish.surface+12 else 38})
	else world.place(slot.id,center) end
	slot.at,slot.finish=pos,finish
end

function interiors.shadows(stream,cityState,pop,seats)
	for id,slots in stream.contacts do
		local b=cityState.buildings[id] or cityState.floors[id]
		local n=0
		for _,index in pop.rooms[id] do
			local c=pop.residents[index]
			n+=1
			contact(slots[n],b,if pop.pedestrians.active[index] and c.active and not c.impact then c.pos else nil)
		end
		for _,p in seats do
			if p.building~=id or p.inLift or p.impact or n==#slots then continue end
			n+=1
			contact(slots[n],b,p.pos)
		end
		for i=n+1,#slots do contact(slots[i],b,nil) end
	end
end

-- The window material reads three absence bits from metal. Preserve them on
-- the closed shell and on each view's fading copy as visitors come and go.
function interiors.update_occupants(stream, buildings, absent)
	local previous = stream.windowAbsences
	if previous then
		for id in previous do absent[id] = absent[id] or 0 end
	end
	for id, mask in absent do
		if not previous or previous[id]~=mask then
			local look = {metal=mask/7}
			world.set(buildings[id].shell,look)
			local facade = stream.facades[id]
			if facade then
				for _, copy in facade.copies do world.set(copy.id,look) end
			end
		end
		if mask==0 then absent[id]=nil end
	end
	stream.windowAbsences = absent
end

return interiors
