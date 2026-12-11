-- Nocturnal ember moths steal one coal apiece and fly home. A successful
-- defence works even when everyone is away: the moths use real house cells.
local Mobs = require("lib/mobs")
local World = require("lib/world")
local Body = require("lib/body")
local FX = require("lib/paper-fx")
local T = require("content/tiles")
local v = vector.create
local abs, min, max = math.abs, math.min, math.max
local M = {}
local hx, hy = 0, 0
local active = false
local report = { wave = 0, side = 0, count = 0, next = 6.0 }

function M.status(): any
	return report
end

function M.reset(x0: number, y0: number)
	for _, m in Mobs.list() do
		if m.raid and not m.dead then Mobs.remove(m) end
	end
	hx, hy = x0, y0
	active = false
	report.wave, report.side, report.count, report.next = 0, 0, 0, 6
end

local function clear_at(b: any, x: number, y: number): boolean
	return not Body.hits(x - b.w/2, y + 0.02, x + b.w/2, y + b.h, true)
end

local function depart(m: any)
	m.raid.mode, m.raid.timer = "leave", 1.65
end

local function flutter(m: any, dt: number, vx: number, vy: number): (boolean, boolean)
	local b = m.body
	local can_x = clear_at(b, b.x + vx*dt, b.y)
	if can_x then b.x += vx*dt end
	local can_y = clear_at(b, b.x, b.y + vy*dt)
	if can_y then b.y += vy*dt end
	return can_x, can_y
end

local function wave(people: number, night: number)
	report.wave += 1
	report.side = if (report.wave + night) % 2 == 0 then -1 else 1
	report.next = max(36, 43 - min(6, night))
	local count = min(7 - report.count, 2 + math.floor((people - 1)/2) + min(2, (report.wave-1)//2))
	for i = 1, count do
		local x = hx + 3.5 + report.side * (12.7 + 1.55*i)
		local y = max(World.top(x) + 1.25, hy + 1.1) + 0.28 * ((i-1)%2)
		local raid = {
			mode="fly", timer=0, age=0, offset=i*1.9, side=report.side,
			stun=0, bite=0, blocked=0, hp=17 + min(8, night*2) + (i%2)*2,
			speed=2.2 + i*0.13, theft=7 + min(2, night//2), climb=false,
		}
		Mobs.spawn_raider(x, y, raid)
		report.count += 1
	end
	sound.play("groan", { at=v(hx + 3.5 + report.side*9, hy+2, 0), pitch=1.35, db=-8 })
end

local function near_hearth(b: any): boolean
	-- Reach the door, sill or roof of the original seven-by-four Hearth.
	-- A wall attached outside that footprint still blocks the final approach.
	local dx = max(0, hx - (b.x + b.w/2), b.x - b.w/2 - (hx+7))
	local dy = max(0, hy - (b.y + b.h), b.y - (hy+4))
	return dx*dx + dy*dy < 0.26*0.26
end

local function bite_target(b: any, keepers: any): boolean
	for _, k in keepers do
		if k.alive and Body.overlaps(k.body, b.x-1.10, b.y-0.2, b.x+1.10, b.y+1.05) then return true end
	end
	return false
end

local function tell(m: any, mode: string, duration: number)
	m.raid.mode, m.raid.timer = mode, duration
	m.body.vx, m.body.vy = 0, 0
	if mode == "steal" then
		FX.scatter(v(m.body.x, m.body.y+0.38, 0.6), "gold", 3, 1.6, 0.15)
		sound.play("swing", {at=v(m.body.x,m.body.y,0), pitch=0.76, db=-12})
	end
end

local function fly(m: any, dt: number, keepers: any, warded: boolean)
	local r, b = m.raid, m.body
	local speed = r.speed * (if warded then 0.48 else 1)
	local dx = hx+3.5-b.x
	local dir = if dx >= 0 then 1 else -1
	m.face = dir
	if near_hearth(b) then
		tell(m,"steal",if warded then 2.45 else 1.45)
		return
	end
	if r.bite <= 0 and bite_target(b,keepers) then tell(m,"bite",0.63) return end
	local targetY = hy+1.45+0.29*math.sin(r.age*2+r.offset)
	-- Fly around walls by following their top. Stay in the climb until
	-- both the nose and the wing clear the obstacle; otherwise a moth
	-- would oscillate against every other row of a tall player-built wall.
	if abs(dx)>0.42 then
		local probe = b.x + dir*0.42
		if not clear_at(b,probe,b.y) then r.climb = true end
		if r.climb and clear_at(b,probe,b.y-0.15) then r.climb = false end
	else
		r.climb = false
	end
	local vx = math.clamp(dx * 3, -speed, speed)
	local vy = if r.climb then speed*1.22 else math.clamp((targetY-b.y)*3, -speed, speed)
	local movedX, movedY = flutter(m,dt,vx,vy)
	if (not movedX and not movedY) or (abs(dx)<0.42 and not movedY) then
		r.blocked += dt
	else
		r.blocked = 0
	end
	-- A timber overhang can box the moth in. A delayed, interruptible
	-- gnaw opens only timber/door cells. Stone keeps a sealed room safe.
	if r.blocked > 0.55 then
		local gx = if abs(dx)>0.42 then b.x+dir*(b.w/2+0.18) else b.x
		local gy = if abs(dx)>0.42 then b.y+0.32 else b.y-0.15
		local mat = cells.get(gx,gy)
		if mat==T.DOOR or mat==T.PLANKS or mat==T.LOG then
			r.gx,r.gy,r.material=gx,gy,mat
			tell(m,"gnaw",if warded then 4.0 else 2.6)
		elseif r.blocked>4.5 then
			depart(m)
		end
	end
end

local function step(m: any, dt: number, keepers: any, damage: any, defence: any)
	local r, b = m.raid, m.body
	r.age += dt
	r.bite = max(0,r.bite-dt)
	if r.mode == "leave" then
		m.face = r.side
		flutter(m,dt,r.side*3.4,2.4)
		r.timer -= dt
		if r.timer<=0 then Mobs.remove(m) return end
	elseif r.stun > 0 then
		-- A real weapon hit interrupts a theft or a bite. Collision-only
		-- probes such as a passing bomb cannot reset the countdown.
		r.mode, r.blocked, r.stun = "fly",0,max(0,r.stun-dt)
		flutter(m,dt,b.vx*0.50,b.vy*0.50)
		b.vx, b.vy = b.vx*max(0,1-7*dt),b.vy*max(0,1-7*dt)
	elseif r.age > 65 then
		depart(m)
	elseif r.mode == "fly" then
		fly(m,dt,keepers,defence and defence(b.x,b.y+0.3))
	else
		r.timer -= dt
		if r.timer<=0 then
			if r.mode=="steal" and near_hearth(b) then
				-- Set departure first: a broken Hearth may reset the raid
				-- synchronously through the owner's damage callback.
				r.stolen = true
				depart(m)
				damage(r.theft)
				if m.dead then return end
				FX.scatter(v(b.x,b.y+0.42,0.65),"ember",5,3.8,0.17)
			elseif r.mode=="bite" then
				Mobs.raider_swipe(m,keepers)
				r.mode,r.bite="fly",3.0
			elseif r.mode=="gnaw" then
				cells.rect(r.gx-0.64,r.gy-0.55,r.gx+0.64,r.gy+0.62,T.AIR,r.material)
				FX.scatter(v(r.gx,r.gy,0.65),"kraft",5,2.6,0.16)
				r.mode,r.blocked="fly",0
			else
				r.mode="fly"
			end
		end
	end
	Mobs.pose_raider(m,r.mode=="steal" or r.mode=="gnaw" or r.mode=="bite")
end

function M.tick(dt: number, night: boolean, nightIndex: number, keepers: any, damageHearth: any, defence: any)
	if not night then
		if active then M.reset(hx,hy) end
		return
	end
	if #keepers==0 then return end
	active = true
	report.count=0
	for _,m in Mobs.list() do
		if m.raid and not m.dead and m.hp>0 then
			step(m,dt,keepers,damageHearth,defence)
			if not active then return end
			if not m.dead then report.count+=1 end
		end
	end
	report.next -= dt
	if report.next<=0 then wave(#keepers,max(1,nightIndex)) end
end

return M
