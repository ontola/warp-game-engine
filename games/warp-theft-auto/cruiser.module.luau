-- Both patrol units use the stock Toyama and its normal damage/door physics.
-- All trim lives under the chassis and is released along with it.
local v = vector.create
local cruiser = {}
local glyphs = {
	P={7,5,7,4,4}, O={7,5,5,5,7}, L={4,4,4,4,7},
	I={7,2,2,2,7}, C={7,4,4,4,7}, E={7,4,7,4,7},
}

-- One small generated decal per door. Keep the letters upright and readable
-- from either sidewalk. Distances are local to the sedan's axle origin.
local function decal(side)
	local navy = {positions={},normals={},indices={},color="#102342"}
	local gold = {positions={},normals={},indices={},color="#ffbb36"}
	local white = {positions={},normals={},indices={},color="#fffbe7"}
	local function rect(part,left,bottom,w,h,depth)
		local k = #part.positions
		local function corner(x,y)
			table.insert(part.positions,v(side*depth,y,-.235-side*x))
			table.insert(part.normals,v(side,0,0))
		end
		corner(left,bottom)
		corner(left+w,bottom)
		corner(left+w,bottom+h)
		corner(left,bottom+h)
		for _,i in {1,2,3,1,3,4} do table.insert(part.indices,k+i) end
	end
	rect(navy,-.465,.145,.93,.30,.857)
	rect(gold,-.465,.148,.93,.025,.859)
	rect(gold,-.465,.411,.93,.025,.859)
	local scale = .036
	for i,letter in {"P","O","L","I","C","E"} do
		for row,bits in glyphs[letter] do
			local x,y = ((i-1)*4-11.5)*scale,.382-row*scale
			if bits==7 then
				rect(white,x,y,3*scale,scale,.86)
			else
				for col=0,2 do
					if bit32.btest(bits,4/2^col) then rect(white,x+col*scale,y,scale,scale,.86) end
				end
			end
		end
	end
	return world.mesh({navy,gold,white},{tag="patrol-door",solid=false,visible=false})
end

-- Adding a mesh to the city during a call would rebuild the renderer.
-- Park two sets of door signs at init and reparent them between shifts.
function cruiser.warm(fleet)
	world.warm("assets/cars/sedan-pearl.gltf")
	world.warm("assets/cars/wagon-vermilion.gltf")
	for _,color in {"#10192c","#effaff","#ff193e","#1264ff"} do world.warm("cube",{color=color}) end
	for _,color in {"#ff193e","#1264ff"} do
		for _,emissive in {.08,2.2} do world.warm("cube",{color=color,emissive=emissive}) end
	end
	fleet.badges={{left=decal(-1),right=decal(1)},{left=decal(-1),right=decal(1)}}
end

function cruiser.detach(car)
	local lights=car.patrolLights
	if not lights then return end
	for _,id in {lights.left,lights.right} do
		world.set_parent(id,nil)
		world.set(id,{visible=false})
	end
end

local function fit(car)
	if car.paint~="pearl" then
		car.paint,car.model = "pearl","assets/cars/sedan-pearl.gltf"
		world.set(car.body,{shape=car.model})
	end
	local function bar(x,y,w,h,color)
		return world.spawn("cube",{pos=v(x,y,.25),size=v(w,h,.26),color=color,
			solid=false,tag="patrol-bar"},car.body)
	end
	bar(0,1.145,1.35,.065,"#10192c")
	bar(0,1.225,.17,.10,"#effaff")
	local marks=car.badges
	for _,id in marks do world.set_parent(id,car.body) end
	return {
		red=bar(-.37,1.225,.57,.11,"#ff193e"),
		blue=bar(.37,1.225,.57,.11,"#1264ff"),
		left=marks.left, right=marks.right,
	}
end

function cruiser.update(car,active)
	if not car or not car.body then return end
	local lights = car.patrolLights
	if not lights then
		lights = fit(car)
		car.patrolLights = lights
	end
	local mask = bit32.bor(car.missingParts or 0,car.openDoors or 0)
	if lights.mask~=mask then
		if lights.left then world.set(lights.left,{visible=not bit32.btest(mask,4)}) end
		if lights.right then world.set(lights.right,{visible=not bit32.btest(mask,8)}) end
		lights.mask=mask
	end
	local phase = if active and not car.wrecked then math.floor(game.time()*4)%2 else -1
	if lights.phase==phase then return end
	world.set(lights.red,{emissive=if phase==0 then 2.2 else .08})
	world.set(lights.blue,{emissive=if phase==1 then 2.2 else .08})
	lights.phase=phase
end

function cruiser.tick(fleet,active)
	fleet.vehicles[1].badges=fleet.badges[1]
	cruiser.update(fleet.vehicles[1],active)
end

return cruiser
