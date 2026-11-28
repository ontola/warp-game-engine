-- Small paint marks use the same cutout as the street splats. The mark is a
-- chassis child; only a change to the damaged surface needs a new projection.
local cars=require("vehicles")
local stains={}
local v=vector.create
local SPLAT="assets/effects/blood-splat.glb"
local MAX_MARKS,PER_CAR=12,2

local function project(car,mark)
	local pos,normal=vehicles.surface_local(car.native,car.contactProfile,mark.origin,-mark.axis,.9)
	if not pos or vector.dot(mark.axis,normal)<.28 then return nil end
	-- If a panel comes off, don't leave the mark hanging over the opening
	-- or transfer it onto a seat behind the missing door.
	if mark.anchor and vector.magnitude(pos-mark.anchor)>.16 then return nil end
	mark.anchor=mark.anchor or pos
	mark.mask,mark.damage=car.missingParts or 0,car.damage.total
	local rot=v(math.acos(math.clamp(normal.y,-1,1)),math.atan2(normal.x,normal.z),0)
	return {pos=pos+normal*.009,rot=rot}
end

local function remove(list,index)
	world.remove(list[index].id)
	table.remove(list,index)
end

function stains.contact(ctx,car,hit)
	if not car or car.charred or car.wrecked or not hit.normal or hit.speed<8 then return end
	local pos=cars.localPoint(car,hit.pos)
	local axis=vector.normalize(cars.localPoint(car,hit.pos+hit.normal)-pos)
	local mark={car=car.index,body=car.body,origin=pos+axis*.45,axis=axis,life=90}
	local pose=project(car,mark)
	if not pose then return end
	local width=math.clamp(.12+hit.speed*.009,.18,.38)
	pose.size,pose.solid,pose.tag=v(width,1,width*.8),false,"car-stain"
	local list=ctx.carStains or {}
	ctx.carStains=list
	local same,oldest=0,nil
	for i,item in list do
		if item.body==car.body then same+=1; oldest=oldest or i end
	end
	if same>=PER_CAR then remove(list,oldest)
	elseif #list>=MAX_MARKS then remove(list,1) end
	mark.id=world.spawn(SPLAT,pose,car.body)
	table.insert(list,mark)
end

function stains.tick(ctx,fleet,dt)
	local list=ctx.carStains
	if not list then return end
	for i=#list,1,-1 do
		local mark=list[i]
		local car=fleet.vehicles[mark.car]
		mark.life-=dt
		if mark.life<=0 or not car or car.body~=mark.body or car.charred or car.wrecked then
			remove(list,i)
		elseif mark.mask~=(car.missingParts or 0) or mark.damage~=car.damage.total then
			local pose=project(car,mark)
			if pose then world.set(mark.id,pose) else remove(list,i) end
		end
	end
end

return stains
