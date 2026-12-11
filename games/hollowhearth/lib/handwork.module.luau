-- Sync the cutout puppet and its foley to simulation events. Only the
-- puppet holds a pose on contact. Everyone can still move on every tick.
local T = require("content/tiles")
local Cards = require("lib/strike-cards")
local PaperFX = require("lib/paper-fx")
local v = vector.create
local clamp, min, max = math.clamp, math.min, math.max
local M = {}

local wood = { [T.LOG]=true, [T.STEM]=true, [T.ROOT]=true, [T.DOOR]=true,
	[T.PLANKS]=true, [T.LADDER]=true, [T.PLATFORM]=true }
local rock = { [T.STONE]=true, [T.BRICK]=true, [T.BASALT]=true, [T.SANDSTONE]=true, [T.GRAVEL]=true }
local function material(id)
	if wood[id] then return 1 end
	if rock[id] then return 2 end
	if id==T.CRYSTAL or id==T.ICE or (id>=T.VERDIGRIS and id<=T.AMBER) then return 3 end
	return 0
end
local breaks = { [0]="pick-earth", "pick-wood", "pick-stone", "pick-ore" }
local scraps = { [0]="kraft", "kraft", "ash", "gold" }

local FLIGHT = .18
local gain = 0
function M.begin(dt: number, seats: number)
	Cards.tick(dt)
	-- Leave headroom for several players working at the same time.
	gain = 6 - 3*math.log(math.max(1,seats))/math.log(2)
end

function M.tick(k, dt)
	k.digging = false
	k.contact = nil
	k.fold = max(0, (k.fold or 0) - dt)
	k.land = max(0, (k.land or 0) - dt)
	if k.collect then
		k.collect -= dt
		if not k.alive then k.collect=0 end
		if k.wslot then Cards.collect(k.wslot,k.origin,k.body,1-k.collect/FLIGHT) end
		if k.collect <= 0 then
			k.collect = nil
			if k.alive then sound.play("pick-get", { at=v(k.body.x,k.body.y+1,0), db=gain }) end
		end
	end
end

function M.collect(k)
	-- A single cut can yield several items. Give them one audible arrival.
	if not k.collect then
		k.collect, k.origin = FLIGHT, k.stroke.target
	end
end

local function smooth(t)
	t = clamp(t,0,1)
	return t*t*(3-2*t)
end

-- The first tap comes early on hard stock. Space the rest evenly, with
-- the last one locked to the actual dig threshold, even on an upgrade.
function M.dig(k, duration: number)
	local m,b = k.mine,k.body
	local beats = math.ceil(duration/.36)
	local first = if beats==1 then duration else min(.19,duration/beats)
	local interval = (duration-first)/max(1,beats-1)
	local time = m.p*duration
	local beat = if time<first then 0 else min(beats-1, 1+math.floor((time-first)/max(.001,interval)))
	local finished = m.p>=1
	if finished then beat = beats end
	local nextHit = first+beat*interval
	local prevHit = if beat==0 then 0 else nextHit-interval
	local phase = if finished then 1 else (time-prevHit)/(nextHit-prevHit)
	local target = v(m.x+.5,m.y+.5,.67)
	local dx = target.x-b.x
	local face = if math.abs(dx)<.16 then k.face elseif dx>0 then 1 else -1
	local pitch = .93 + .14*min(1,m.p)
	local stroke = k.stroke or {}
	k.stroke, k.digging = stroke, true
	stroke.target, stroke.face, stroke.release = target, face, 0
	local resting = beat==0 and not m.chained
	local pull = if resting then smooth(phase/.50) else smooth((phase-.12)/.51)
	local sweep = smooth((phase-.65)/.35)
	stroke.wind = pull*(1-sweep)
	stroke.drive = if resting then sweep else 1-stroke.wind
	stroke.recoil = if resting then 0 else math.sin(math.pi*clamp((phase-.08)/.31,0,1))
	if not finished and nextHit-time<=.085 and m.air~=beat then
		m.air = beat
		sound.play("pick-air", { at=v(b.x,b.y+1,0), pitch=pitch, db=gain })
	end
	-- Releasing the trigger can decay progress past an earlier contact.
	-- Only play the next tap on a forward crossing of its threshold.
	local previous = m.hits
	m.hits = beat
	if not finished and beat<=previous then return end
	k.taps += 1
	k.contact = m.p
	stroke.wind, stroke.drive, stroke.recoil = 0,1,0
	local mat = material(m.id)
	if finished then
		sound.play(breaks[mat], { at=target, db=gain, pitch=if duration<.15 then 1.16 else 1 })
	else
		sound.play("pick-tap", { at=target, material=mat, db=gain, pitch=pitch })
	end
	players.rumble(k.id, if finished then .38 else .14, if finished then .09 else .04)
	local spray = v(-face*.72,1,0)
	PaperFX.scatter(target,scraps[mat],if finished then 8 else 3,if finished then 5.4 else 3.8,if finished then .16 else .095,spray)
end

function M.release(k,dt)
	local s = k.stroke
	if not s or k.digging then return end
	if s.release==0 then
		if k.wslot then Cards.clear(k.wslot) end
		s.fromWind, s.fromDrive = s.wind, s.drive
	end
	s.release += dt
	if s.release>=.21 or not k.alive or k.mode~="play" or k.roll>0 then
		k.stroke=nil
	else
		-- An interrupted wind-up settles where it started, without a false hit.
		local amount = 1-smooth((s.release-.045)/.165)
		s.wind, s.drive = s.fromWind*amount, s.fromDrive*amount
		s.recoil = s.fromDrive*math.sin(math.pi*clamp((s.release-.03)/.12,0,1))
	end
end

function M.step(k, floorId)
	k.leftFoot = not k.leftFoot
	local pitch = if material(floorId)>=2 then 1.11 elseif wood[floorId] then .88 else 1
	sound.play("step",{ at=v(k.body.x,k.body.y,0), db=gain, pitch=if k.leftFoot then pitch else pitch*.94 })
end

function M.push(k,rolling)
	local b = k.body
	k.land = 0
	sound.play(if rolling then "tumble" else "leap", { at=v(b.x,b.y+.3,0), db=gain })
	if b.grounded and k.wslot then Cards.land(k.wslot,v(b.x,b.y,0),.18) end
end

function M.land(k,speed)
	local b = k.body
	local weight = clamp((speed-5)/14,0,1)
	k.land, k.weight = .22,weight
	local at = v(b.x,b.y,0)
	sound.play("land",{ at=at, db=gain-7+8*weight, pitch=1.12-.27*weight })
	if weight>.55 then players.rumble(k.id,.22*weight,.06) end
	if k.wslot then Cards.land(k.wslot,at,weight) end
end

function M.fit(k,x,y,w,h)
	k.fold = .18
	k.foldFace = if x+w/2 < k.body.x then -1 else 1
	local room = w>1 or h>1
	sound.play(if room then "unfold" else "fit",{ at=v(x+w/2,y+h/2,0), db=gain })
	if k.wslot then Cards.fit(k.wslot,x,y,w,h) end
end

function M.craft(k)
	k.fold, k.foldFace = .24, k.face
	local b = k.body
	sound.play("craft",{ at=v(b.x,b.y+1,0), db=gain })
	PaperFX.scatter(v(b.x+.5*k.face,b.y+1,.75),"gold",5,3.8,.11,v(k.face*.2,1,0))
end

return M
