-- Traversal belongs to the Keeper who made the gear. Resolve tension as
-- velocity before Body.move so the normal swept collision still owns position.
local Body = require("lib/body")
local T = require("content/tiles")
local FX = require("lib/paper-fx")
local v = vector.create
local abs, sqrt, min, max, clamp = math.abs, math.sqrt, math.min, math.max, math.clamp
local M = {}

-- @knobs
local REACH = 12.0 -- metres of twine on the spool
local CAST_SPEED = 38.0
local REEL = 5.5 -- metres per second
local FLIGHT = 2.15 -- seconds of powered flight on a full charge
local REFILL = 1.15 -- seconds on the ground to wind the wings back up
-- @end
local CHEST = 1.1
local MIN_LENGTH = 1.30
local TWO_PI = 2*math.pi

local function cue(k, name, at, db)
	local b = k.body
	sound.play(name, { at = at or v(b.x,b.y+CHEST,0), db = (db or 0) + 6 - 3*math.log(#players.list())/math.log(2) })
end

function M.reset(k)
	k.hook, k.coast = nil, 0
	k.flying, k.lift, k.flap = false, 0, 0
end

local function release(k)
	if k.hook.attached and not k.body.grounded then k.coast = .34 end
	k.hook = nil
	cue(k,"unhook")
end

-- Pass through smoke, water and loose props. The non-solid cutouts of
-- a tree are climbable too. Store the exact cell, even on a narrow lip.
local function holds(id)
	return id and (T.solid(id) or id==T.PLATFORM or id==T.LOG or id==T.STEM
		or id==T.LEAVES or id==T.PINE)
end

local function trace(x,y,tx,ty)
	local hx,hy,id = cells.ray(x,y,tx,ty,0)
	if holds(id) then return hx,hy end
	if id then return cells.ray(x,y,tx,ty,Body.SOLID+Body.PLATFORM) end
	return nil,nil
end

-- With the stick at rest, try an arc above the shoulder. A deliberate aim
-- always wins, including sideways catches just beyond a ledge.
local fan = {1.01, .76, 1.29, math.pi/2, .5, 1.93, 2.23}
local function launch(k,inp)
	local b = k.body
	local x,y = b.x,b.y+CHEST
	local ax,ay = inp.aim_x or 0,inp.aim_y or 0
	local mag = sqrt(ax*ax+ay*ay)
	if mag>.32 then
		ax,ay = ax/mag,ay/mag
	else
		ax,ay = k.face*.53,.848
		for _,a in fan do
			local dx,dy = math.cos(a)*k.face,math.sin(a)
			local hx,hy = trace(x,y,x+dx*REACH,y+dy*REACH)
			if hx and hy-y>MIN_LENGTH then ax,ay=dx,dy break end
		end
	end
	k.hook = { x=x, y=y, dx=ax, dy=ay, length=0, attached=false, clicks=0 }
	cue(k,"spool")
end

local function advance(k,dt)
	local h,b = k.hook,k.body
	local travel = min(CAST_SPEED*dt,REACH-h.length)
	local x,y = h.x+h.dx*travel,h.y+h.dy*travel
	local hx,hy = trace(h.x,h.y,x,y)
	if not hx then
		h.x,h.y,h.length = x,y,h.length+travel
		if h.length>=REACH then release(k) end
		return
	end
	local dx,dy = hx-b.x,hy-b.y-CHEST
	local dist = sqrt(dx*dx+dy*dy)
	if dist<1 or dist>REACH+1 then release(k) return end
	h.x,h.y,h.length,h.attached = hx,hy,dist,true
	-- Take up the first turn automatically to lift boots clear of the floor.
	h.takeup = if dy>1 then min(2.5,max(.65,dist-dy+1)) else .42
	cue(k,"fasten",v(hx,hy,0))
	FX.scatter(v(hx,hy,.75),"gold",5,3.8,.12,v(-h.dx,-h.dy,0))
	players.rumble(k.id,.22,.065)
end

-- Returns true if a jump press has already been used to push off the line.
function M.controls(k,inp,dt,canHook,swim,ladder,spring)
	local b = k.body
	local lt = inp.held.left_trigger
	local cast = lt and not k.spooling
	k.spooling = lt
	k.coast = max(0,k.coast-dt)
	if b.grounded then
		k.coast = 0
		k.charge = min(1,k.charge+dt/REFILL)
	end
	if k.mode~="play" or k.roll>0 or swim or k.recall>0 then
		M.reset(k)
		return false
	end
	if k.hook and k.hook.attached and inp.pressed.south then
		release(k)
		k.jumped = false
		b.vy = clamp(b.vy+5,10,17)
		cue(k,"leap")
		return true
	end
	if k.hook and (not lt or not canHook) then release(k) end
	if canHook and cast then launch(k,inp) end
	if k.hook then
		local h = k.hook
		local dx,dy = h.x-b.x,h.y-b.y-CHEST
		-- Losing the anchor (even to another Keeper's mining) drops the
		-- line. Never pull a teleported player back to the old position.
		if dx*dx+dy*dy>(REACH+1)^2 or (h.attached and not holds(cells.get(h.x,h.y))) then
			release(k)
		elseif not h.attached then
			advance(k,dt)
		end
	end

	-- The spring pin gets first use of an air press. Holding a jump never
	-- spends charge, and an exhausted pair cannot restart before landing.
	if spring or not k.wings or k.hook or b.grounded or ladder or k.charge<=0 or not inp.held.south then
		k.flying = false
	elseif inp.pressed.south and not k.flying then
		k.flying,k.jumped,k.coast,k.flap = true,false,0,0
		cue(k,"flap")
	end
	return false
end

local function pendulum(k,dt,mx,my)
	local b,h = k.body,k.hook
	local dx,dy = h.x-b.x,h.y-b.y-CHEST
	local dist = sqrt(dx*dx+dy*dy)
	local reel = if abs(my)>.28 then my else 0
	local old = h.length
	if reel~=0 then
		h.takeup = 0
		h.length -= reel*REEL*dt
	elseif h.takeup>0 then
		local turn = min(8*dt,h.takeup)
		h.length -= turn
		h.takeup -= turn
	end
	-- Stop the spool at a wall. It can't store up a large impulse.
	h.length = clamp(h.length,max(MIN_LENGTH,dist-.23),REACH+.99)
	if reel~=0 then
		h.clicks += abs(old-h.length)
		if h.clicks>=.92 then
			h.clicks -= .92
			cue(k,"winch")
		end
	end
	b.vx = clamp(b.vx*(1-.38*dt)+mx*23*dt,-15,15)
	-- Project the predicted position onto the string's circle only if
	-- taut. Tangential momentum survives the catch and the release.
	local px,py = dx-b.vx*dt,dy-b.vy*dt
	local predicted = sqrt(px*px+py*py)
	if predicted>h.length then
		local pull = (predicted-h.length)/(predicted*dt)
		b.vx += px*pull
		b.vy += py*pull
	end
end

function M.move(k,dt,mx,my)
	local b = k.body
	if k.hook and k.hook.attached then
		pendulum(k,dt,mx,my)
	elseif k.flying then
		k.charge = max(0,k.charge-dt/FLIGHT)
		k.flap += TWO_PI*dt/.32
		if k.flap>=TWO_PI then
			k.flap -= TWO_PI
			cue(k,"flap")
		end
		-- One downbeat lifts the puppet, the return stroke coasts.
		local climb = 6.4 + my*(if my<0 then 10.4 else 3.5) + 1.55*math.sin(k.flap)
		b.vy += clamp(climb-b.vy,-26*dt,94*dt)
		b.vx += clamp(mx*10-b.vx,-38*dt,38*dt)
		if k.charge<=0 then k.flying=false end
	end
	k.lift = clamp(k.lift + (if k.flying then 9 else -5.8)*dt,0,1)
end

return M
