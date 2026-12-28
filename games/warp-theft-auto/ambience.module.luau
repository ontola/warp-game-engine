local util = require("kit/util")
local detachment = require("detachment")
local v = vector.create
local ambience = {}

local function inEarshot(pos, seats, range)
	for _, seat in seats do
		if vector.magnitude(seat.pos - pos) < range then return true end
	end
	return false
end

local idleRpm = {motor_sport=850, motor_wagon=800, motor_hatch=900, motor_mv6=1000, motor_van=750}

-- The full engine model costs about a tenth of a processor core per car. The
-- cars people drive have it, and with fewer than two of those also the traffic
-- closest by. The other cars run the cheap `_far` patches.
local FULL_VOICES = 2
local FULL_RANGE = 24

local function fullVoices(fleet)
	local full, traffic, count = {}, {}, 0
	for _, car in fleet.vehicles do
		if car.kind ~= "car" or car.wrecked then continue end
		local owner = car.owner and fleet.players[car.owner]
		if owner and not owner.bot then
			full[car] = true
			count += 1
		elseif car.owner or car.auto then
			local nearest = math.huge
			for _, seat in fleet.players do
				if not seat.bot then nearest = math.min(nearest, vector.magnitude(seat.pos - car.pos)) end
			end
			-- A car that has it keeps it a little longer: no swapping back and forth.
			if car.voice and car.voiceFull then nearest -= 6 end
			if nearest < FULL_RANGE then table.insert(traffic, {car = car, distance = nearest}) end
		end
	end
	table.sort(traffic, function(a, b) return a.distance < b.distance end)
	for i = 1, math.min(FULL_VOICES - count, #traffic) do full[traffic[i].car] = true end
	return full
end

local function feedEngine(car)
	sound.set_param(car.voice, "rpm", car.rpm or 900)
	sound.set_param(car.voice, "throttle", car.throttle or 0)
	sound.set_param(car.voice, "load", car.load)
	sound.set_param(car.voice, "gear", car.gear or 1)
	sound.set_param(car.voice, "cut", if car.cut then 1 else 0)
end

-- Every tick: the full engines hear each gear change (a sixth of a second at
-- most) and rev without steps between the calls of `ambience.tick`.
function ambience.engines(fleet)
	for _, car in fleet.vehicles do
		if car.voice and car.voiceFull and not car.runOn then feedEngine(car) end
	end
end

-- Car voices stay attached to their emitters across every listener's view.
function ambience.tick(fleet)
	local full = fullVoices(fleet)
	for _, car in fleet.vehicles do
		if car.owner or car.auto or car.storyDriver then car.runOn=nil end
		local audible = not car.wrecked and (car.owner or car.auto or car.runOn) and inEarshot(car.pos, fleet.players, if car.voice then 58 else 50)
		if audible then
			local engine = car.kind == "car"
			local isFull = full[car] or false
			if engine and car.voice and car.voiceFull ~= isFull and not car.runOn then
				sound.stop(car.voice)
				car.voice = nil
			end
			if not car.voice then
				local patch = if engine then (car.motorSound or "motor") .. (if isFull then "" else "_far") else "rotor"
				car.voiceFull = isFull
				car.voice = sound.play(patch, { at = car.pos, db = if engine then -1 else -4 })
			end
			sound.move_to(car.voice, car.pos)
			sound.set_param(car.voice, "speed", math.abs(car.speed or 0))
			if engine then
				local run = car.runOn
				if run then
					local idle, now = idleRpm[car.motorSound] or 900, game.time()
					run.rpm = idle + math.max(0,run.rpm-idle)*math.exp(-3.2*(now-run.at))
					run.at = now
					sound.set_param(car.voice, "rpm", run.rpm)
					sound.set_param(car.voice, "throttle", 0)
					sound.set_param(car.voice, "load", 0)
					sound.set_param(car.voice, "cut", 0)
				else
					feedEngine(car)
				end
				sound.set_param(car.voice, "slip", car.slip)
				sound.set_param(car.voice, "contact", car.contact)
				sound.set_param(car.voice, "loose", car.loose)
				sound.set_param(car.voice, "soft", car.soft)
				sound.set_param(car.voice, "wet", car.wet)
			else
				-- Local split screen shares its speakers. The occupied optic is the ear inside this rotor.
				local gunner = fleet.players[car.gunner]
				sound.set_param(car.voice, "cabin", if gunner and not gunner.bot then 1 else 0)
			end
		elseif car.voice then
			sound.stop(car.voice)
			car.voice = nil
		end
	end
end

-- One combined beam for the Toyama. Its foremost bumper vertex is at local Z = -2.221 m.
local CAR_LAMP = v(0,.31,-2.29)
local CAR_AIM = v(0,-.13,-1)
local function carHeadlight(car, level)
	local beam = {parent = car.body, pos = CAR_LAMP, dir = CAR_AIM,
		color = "#ffebcc", intensity = 6200 * level, angle = 25, range = 48}
	if not lights.supports_parent then
		-- Older hosts take world-space spots only. When reversing, the displayed
		-- bumper may be as far forward as its previous tick. Clear that pose too.
		beam.parent = nil
		beam.pos = detachment.worldPoint(car, CAR_LAMP)
		beam.dir = detachment.worldPoint(car, CAR_LAMP + CAR_AIM) - beam.pos
		if car.prevPos then
			local previous = car.prevPos - car.pos
			-- The slot renderer snaps movements over four metres in one tick.
			if vector.magnitude(previous) <= 4 then
				local forward = detachment.worldPoint(car, CAR_LAMP + v(0,0,-1)) - beam.pos
				beam.pos += forward * math.max(0, vector.dot(previous, forward))
			end
		end
	end
	return beam
end

function ambience.headlights(fleet, clock)
	local beams = {}
	for _, seat in fleet.players do
		if not seat.vehicle then continue end
		local forward = util.forward(seat.yaw)
		if seat.mode == "fly" and seat.flightRole ~= "gunner" then
			local heli = fleet.vehicles[seat.vehicle]
			if not heli.searchlight then continue end
			local nose = world.get(heli.searchlight).world_pos
			-- The lamp follows the nose in yaw but keeps illuminating the ground during pitch and roll.
			table.insert(beams, {pos = nose, dir = forward + v(0, -1.05, 0),
				color = "#ffefd9", intensity = 185000, angle = 15, inner = 9, range = 185})
		elseif seat.mode == "drive" and clock.lampLevel > 0 then
			table.insert(beams, carHeadlight(fleet.vehicles[seat.vehicle], clock.lampLevel))
		end
	end
	if #beams > 0 or clock.headlights then lights.spots(beams) end
	clock.headlights = #beams > 0
end

local phone = game.phone and game.phone()
function ambience.lamps(city, seats, clock, arrest, film)
	-- Paving and luminaires carry the full street pattern at every distance.
	-- Reserve analytic lights for close people and cars on larger devices.
	local lamps = {}
	-- Mission close-ups bring their own key and rim light.
	if film then for _,lamp in film do table.insert(lamps,lamp) end end
	-- Keep the arresting officer's eyes readable under the cap, even
	-- in the shade of a tower. Both lights leave with the patrol unit.
	if arrest and arrest.key then
		local level=1-.68*clock.lampLevel
		table.insert(lamps,{pos=arrest.key,color="#fff0db",intensity=1120*level,range=2.1})
		table.insert(lamps,{pos=arrest.rim,color="#b8dbff",intensity=440*level,range=1.55})
	end
	-- Bridge the daylight contrast at the cork board and the window behind
	-- the visitor in the hearing. Share each pair across all couch views.
	local lobby,suite,shop=false,false,false
	local tower=city.towers[1]
	for _,p in seats do
		if p.bot then continue end
		if p.building==city.station.room then lobby=true end
		if p.donutBreak then shop=true end
		if p.building==tower.rooms[13] then suite=true end
	end
	if lobby then
		for _,dx in {-1.65,1.65} do
			table.insert(lamps,{pos=city.station.pos+vector.create(dx,1.12,2.1),
				color="#fff1df",intensity=3600,range=5.8})
		end
	end
	if shop then
		-- Window bounce below the cap and a warm light over the pastry case.
		local seat=city.donutShop.seat
		table.insert(lamps,{pos=seat+v(.58,1.65,1.48),color="#fff0db",intensity=810,range=3.1})
		table.insert(lamps,{pos=seat+v(-.68,2.18,-1.05),color="#ffe7ca",intensity=720,range=4.2})
	end
	if suite then
		local b=city.floors[tower.rooms[13]]
		table.insert(lamps,{pos=vector.create(b.x+3.45,b.y+2.35,b.z+2.45),
			color="#fff0d9",intensity=1300,range=4.2})
		table.insert(lamps,{pos=vector.create(b.x+1.6,b.y+2.22,b.z+.65),
			color="#ffefd9",intensity=1700,range=4.6})
	end
	if clock.lampLevel > 0 and not phone then
		local selected = {}
		for _, seat in seats do
			if seat.bot or seat.building then continue end
			local near = {}
			for index, pos in city.lamps do
				local delta = pos - seat.pos
				local d2 = vector.dot(delta,delta)
				if d2 < 324 and city.lampRanges[index] > .5 then
					table.insert(near,{d2=d2,index=index})
				end
			end
			table.sort(near,function(a,b) return a.d2 < b.d2 or (a.d2 == b.d2 and a.index < b.index) end)
			-- A third candidate softens the weaker lamp before it loses its slot.
			local edge=if #near>2 then math.sqrt(near[3].d2) else 18
			for i=1,math.min(2,#near) do
				local hit = near[i]
				local t = math.clamp((edge-math.sqrt(hit.d2))/10,0,1)
				local weight = t*t*(3-2*t)
				local existing = selected[hit.index]
				local cd = 260 * clock.lampLevel * weight
				if existing then
					existing.intensity = math.max(existing.intensity,cd)
				else
					local light = {pos=city.lamps[hit.index],color="#ffd2aa",intensity=cd,range=city.lampRanges[hit.index]}
					selected[hit.index]=light
					table.insert(lamps,light)
				end
			end
		end
	end
	clock.streetLightsChanged = #lamps>0 or (clock.streetLights~=nil and #clock.streetLights>0)
	clock.streetLights = lamps
end

function ambience.weaponLights(clock,players)
	local combined
	for id=1,4 do
		local p=players[id]
		if p and p.muzzleLight and p.tip then
			combined=combined or table.clone(clock.streetLights or {})
			table.insert(combined,{pos=p.tip,color="#ffbc72",range=2.55,intensity=p.muzzleLight})
		end
	end
	if combined or clock.hadMuzzleLight or clock.streetLightsChanged then
		lights.set(combined or clock.streetLights or {})
	end
	clock.hadMuzzleLight,clock.streetLightsChanged=combined~=nil,false
end

return ambience
