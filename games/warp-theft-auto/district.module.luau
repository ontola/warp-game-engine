-- Shared round state. The structure owns its damage level, never a camera
-- or a streamed room. Detail only changes how the event is presented.
local city=require("world")
local rubble=require("destruction_fx")
local population=require("population")
local interiors=require("interiors")
local v=vector.create
local district={}

function district.new()
	local low=if game.graphics_level then game.graphics_level()<3 else game.phone()
	return {low=low,fx=rubble.new(low),charging={}}
end

function district.impact(state,b,contract)
	if not b or not b.structure or b.damage>=4 or (b.reserved and not contract) then return false end
	local stage=b.damage+1
	local d=state.district
	-- A real wave at the lot starts both reactions and visuals. A close
	-- fly-by which breaks off before the wave never disturbs the street.
	local before=b.top
	if not city.setDamage(state.city,b,stage) then return false end
	-- Parked aircraft sleep until the next pilot arrives. Wake a stranded
	-- one on any changed terrace, so normal flight physics finds the new roof.
	for _,craft in state.fleet.vehicles do
		if craft.kind~="helicopter" or not craft.grounded or craft.owner then continue end
		local pos=craft.pos
		if math.abs(pos.x-b.x)<=b.w/2+5 and math.abs(pos.z-b.z)<=b.d/2+5
			and pos.y>city.roof(state.city,pos.x,pos.z,0)+.08 then
			craft.grounded=false
		end
	end
	for _,id in b.debris or {} do world.remove(id) end
	b.debris=rubble.rubble(b,stage,d.low)
	rubble.impact(d.fx,b,stage,before)
	population.alarm(state.population,b.door,b.id)
	if stage==4 then
		local room=state.population.rooms[b.id]
		for _,index in room or {} do
			local c=state.population.residents[index]
			if c and c.active and not c.dead and not c.impact then
				population.evacuate(state.population,c,index,b.door)
			end
		end
		interiors.release(state.interiors,b)
		for _,lot in b.annexes or {} do interiors.release(state.interiors,lot) end
	end
	return true
end

-- The optional free-flight wave uses Back/Tab. A local crew can work
-- together but holding the button in two views never doubles the rate.
function district.tick(state,input,dt)
	local d=state.district
	local intro=state.job.intro
	local views,requested={},{}
	for id,p in state.fleet.players do
		if p.bot then continue end
		table.insert(views,p.pos)
		p.wave=nil
		if intro and intro.status=="active" then continue end
		if p.mode~="fly" or not p.vehicle or state.storyBoard.owner==id then continue end
		local craft=state.fleet.vehicles[p.vehicle]
		if not craft or craft.grounded or craft.owner~=id then continue end
		local closest,range=nil,23^2
		for _,b in state.city.buildings do
			if not b.structure or b.reserved or b.damage>=4 then continue end
			local dx,dz=craft.pos.x-b.x,craft.pos.z-b.z
			local r=dx*dx+dz*dz
			if r<range and craft.pos.y>b.y+1 and craft.pos.y<b.top+65 then
				closest,range=b,r
			end
		end
		local control=input[id]
		if not closest then continue end
		p.wave=closest.id
		if control and control.held and control.held.select then requested[closest.id]=true end
	end
	for id in d.charging do if not requested[id] then d.charging[id]=nil end end
	for id in requested do
		local elapsed=(d.charging[id] or 0)+dt
		if elapsed>=1.15 then
			district.impact(state,state.city.buildings[id])
			elapsed-=1.15
		end
		d.charging[id]=elapsed
	end
	rubble.tick(d.fx,dt,views,d.low)
end

return district
